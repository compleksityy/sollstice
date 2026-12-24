//! Model Context Protocol (MCP) client.
//!
//! Supports two transports:
//! - `stdio`: a local MCP server started as a child process (line-delimited
//!   JSON-RPC on stdin/stdout).
//! - `http`: Streamable HTTP (JSON-RPC over POST; plain JSON or SSE answers).
//!
//! Only tools are used: the client calls `initialize`, sends
//! `notifications/initialized`, reads `tools/list` (with cursor pagination) and
//! calls `tools/call`. Resources, prompts and sampling are not requested.
//! Server tokens live in Windows Credential Manager and are only attached to
//! requests to the configured server URL.

use crate::rpc::{parse_sse_messages, rpc_error_text, StdioClient};
use crate::settings::McpServerConfig;
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const PROTOCOL_VERSION: &str = "2024-11-05";
const MAX_TOOLS: usize = 60;
const MAX_OUTPUT_CHARS: usize = 12_000;
/// Largest HTTP response body accepted from a remote MCP server.
const MAX_HTTP_BODY: usize = 4 * 1024 * 1024;

/// One tool discovered from an MCP server.
#[derive(Debug, Clone, Serialize)]
pub struct McpTool {
    /// Tool name as the server knows it.
    pub name: String,
    /// Namespaced, model-safe name: `mcp__<server-id>__<name>`.
    pub full_name: String,
    pub description: String,
    pub parameters: Value,
    /// True only when the server marks the tool `readOnlyHint: true`.
    pub read_only: bool,
}

/// Model-safe full name for an MCP tool. Server ids are at most 20 characters
/// and tool names are capped at 32, so the result fits the 64-character limit
/// that OpenAI-compatible providers use for function names.
pub fn tool_full_name(server_id: &str, raw_name: &str) -> String {
    let mut clean = String::new();
    for ch in raw_name.chars() {
        if clean.chars().count() >= 32 {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            clean.push(ch);
        } else {
            clean.push('_');
        }
    }
    let clean = clean.trim_matches('_');
    let clean = if clean.is_empty() { "tool" } else { clean };
    format!("mcp__{server_id}__{clean}")
}

fn valid_tool_name(name: &str) -> bool {
    let count = name.chars().count();
    (1..=64).contains(&count)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Turn an MCP `tools/call` result into text plus an error flag.
pub fn result_text(result: &Value) -> (String, bool) {
    let is_error = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut parts: Vec<String> = Vec::new();
    match result.get("content") {
        Some(Value::String(text)) => parts.push(text.clone()),
        Some(Value::Array(items)) => {
            for item in items {
                let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "text" => {
                        if let Some(text) = item.get("text").and_then(Value::as_str) {
                            parts.push(text.to_string());
                        }
                    }
                    "resource" => {
                        if let Some(text) = item.pointer("/resource/text").and_then(Value::as_str) {
                            parts.push(text.to_string());
                        } else {
                            parts.push("[embedded resource omitted]".into());
                        }
                    }
                    "image" | "audio" => parts.push("[binary content omitted]".into()),
                    _ => {}
                }
            }
        }
        _ => {}
    }
    if parts.is_empty() {
        if let Some(structured) = result.get("structuredContent") {
            if !structured.is_null() {
                parts
                    .push(serde_json::to_string_pretty(structured).unwrap_or_else(|_| "{}".into()));
            }
        }
    }
    let mut text = parts.join("\n").trim().to_string();
    if text.is_empty() {
        text = if is_error {
            "The tool reported an error without details.".into()
        } else {
            "The tool finished without returning text.".into()
        };
    }
    if text.chars().count() > MAX_OUTPUT_CHARS {
        let cut: String = text.chars().take(MAX_OUTPUT_CHARS).collect();
        text = format!(
            "{cut}\n[Output truncated: {} characters total.]",
            text.chars().count()
        );
    }
    (text, is_error)
}

// ---------------------------------------------------------------------------
// Streamable HTTP transport
// ---------------------------------------------------------------------------

struct HttpMcp {
    url: String,
    auth_header: String,
    token: Option<String>,
    http: reqwest::Client,
    session_id: Mutex<Option<String>>,
    next_id: AtomicU64,
}

fn valid_header_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name.len() <= 60
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn http_error_text(url: &str, err: reqwest::Error) -> String {
    let host = reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| url.to_string());
    if err.is_timeout() {
        format!("The MCP server at {host} did not answer in time.")
    } else if err.is_connect() {
        format!("Could not connect to the MCP server at {host}. Check that it is running and the URL is right.")
    } else {
        format!("Could not reach the MCP server at {host}: {err}")
    }
}

impl HttpMcp {
    fn new(url: &str, auth_header: &str, token: Option<String>) -> Result<Self, String> {
        let url = url.trim();
        let parsed = reqwest::Url::parse(url).map_err(|_| {
            "That MCP server URL is not valid. Use http:// or https://.".to_string()
        })?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("The MCP server URL must start with http:// or https://.".into());
        }
        let header = auth_header.trim();
        if !header.is_empty() && !valid_header_name(header) {
            return Err(
                "The auth header name can contain only letters, digits and hyphens.".into(),
            );
        }
        // Never follow redirects: a redirect could send a custom auth header
        // (not just Authorization) to a different host.
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("Could not prepare the HTTP client: {e}"))?;
        Ok(Self {
            url: url.to_string(),
            auth_header: header.to_string(),
            token: token.filter(|t| !t.trim().is_empty()),
            http,
            session_id: Mutex::new(None),
            next_id: AtomicU64::new(1),
        })
    }

    fn auth_value(&self) -> Option<(String, String)> {
        let token = self.token.as_deref()?.trim();
        if self.auth_header.is_empty() || token.is_empty() {
            return None;
        }
        let value = if self.auth_header.eq_ignore_ascii_case("authorization")
            && !token.to_ascii_lowercase().starts_with("bearer ")
        {
            format!("Bearer {token}")
        } else {
            token.to_string()
        };
        Some((self.auth_header.clone(), value))
    }

    async fn post(
        &self,
        method: &str,
        params: Value,
        id: Option<u64>,
        timeout: Duration,
    ) -> Result<Option<Value>, String> {
        let mut body = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        if let Some(id) = id {
            body["id"] = json!(id);
        }
        let mut req = self
            .http
            .post(&self.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", PROTOCOL_VERSION)
            .timeout(timeout)
            .json(&body);
        if let Some((name, value)) = self.auth_value() {
            req = req.header(name, value);
        }
        let session = self
            .session_id
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(session) = session {
            req = req.header("Mcp-Session-Id", session);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| http_error_text(&self.url, e))?;
        let status = resp.status();
        if let Some(session) = resp
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
            .filter(|s| !s.is_empty())
        {
            *self.session_id.lock().unwrap_or_else(|p| p.into_inner()) = Some(session.to_string());
        }
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut body_bytes: Vec<u8> = Vec::new();
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| http_error_text(&self.url, e))?;
            if body_bytes.len() + chunk.len() > MAX_HTTP_BODY {
                return Err("The MCP server's answer was too large (4 MB limit).".into());
            }
            body_bytes.extend_from_slice(&chunk);
        }
        let text = String::from_utf8_lossy(&body_bytes).to_string();
        if !status.is_success() {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                if let Some(error) = value.get("error") {
                    return Err(format!(
                        "MCP server error (HTTP {}): {}",
                        status.as_u16(),
                        rpc_error_text(error)
                    ));
                }
            }
            let snippet: String = text.trim().chars().take(160).collect();
            let message = match status.as_u16() {
                401 | 403 => format!(
                    "The MCP server rejected the request (HTTP {}). Check the token saved for this server.",
                    status.as_u16()
                ),
                404 => "The MCP server answered 404. Check the server URL.".to_string(),
                code if (300..400).contains(&code) => format!(
                    "The MCP server answered with a redirect (HTTP {code}). Enter the final server URL instead."
                ),
                code if snippet.is_empty() => format!("The MCP server answered HTTP {code}."),
                code => format!("The MCP server answered HTTP {code}: {snippet}"),
            };
            return Err(message);
        }
        let Some(want) = id else {
            return Ok(None);
        };
        let messages: Vec<Value> = if content_type.contains("text/event-stream") {
            parse_sse_messages(&text)
        } else {
            serde_json::from_str::<Value>(&text)
                .ok()
                .into_iter()
                .collect()
        };
        for message in messages {
            let same = message
                .get("id")
                .map(|v| v.as_u64() == Some(want) || *v == json!(want))
                .unwrap_or(false);
            if !same {
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(format!("MCP server error: {}", rpc_error_text(error)));
            }
            return Ok(Some(message.get("result").cloned().unwrap_or(Value::Null)));
        }
        Err("The MCP server answered, but not with a response for this request. It may not support Streamable HTTP.".into())
    }

    async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let result = self.post(method, params, Some(id), timeout).await?;
        Ok(result.unwrap_or(Value::Null))
    }

    async fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        self.post(method, params, None, Duration::from_secs(15))
            .await
            .map(|_| ())
    }
}

// ---------------------------------------------------------------------------
// Connection
// ---------------------------------------------------------------------------

enum Transport {
    Stdio(Arc<StdioClient>),
    Http(Arc<HttpMcp>),
}

impl Transport {
    async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        match self {
            Transport::Stdio(client) => client.request(method, params, timeout).await,
            Transport::Http(http) => http.request(method, params, timeout).await,
        }
    }

    async fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        match self {
            Transport::Stdio(client) => client.notify(method, params),
            Transport::Http(http) => http.notify(method, params).await,
        }
    }

    fn close(&self) {
        if let Transport::Stdio(client) = self {
            client.close();
        }
    }
}

async fn fetch_tools(transport: &Transport, server_id: &str) -> Result<Vec<McpTool>, String> {
    let mut tools = Vec::new();
    let mut seen_raw = std::collections::HashSet::new();
    let mut seen_full = std::collections::HashSet::new();
    let mut cursor: Option<String> = None;
    for _page in 0..10 {
        let params = match &cursor {
            Some(cursor) => json!({ "cursor": cursor }),
            None => json!({}),
        };
        let result = transport
            .request("tools/list", params, Duration::from_secs(15))
            .await?;
        if let Some(items) = result.get("tools").and_then(Value::as_array) {
            for item in items {
                if tools.len() >= MAX_TOOLS {
                    break;
                }
                let Some(raw_name) = item.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let raw_name = raw_name.trim();
                if !valid_tool_name(raw_name) || !seen_raw.insert(raw_name.to_string()) {
                    continue;
                }
                let full_name = tool_full_name(server_id, raw_name);
                if !seen_full.insert(full_name.clone()) {
                    continue;
                }
                let description: String = item
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(300)
                    .collect();
                let parameters = match item.get("inputSchema") {
                    Some(schema) if schema.is_object() => schema.clone(),
                    _ => json!({ "type": "object", "properties": {} }),
                };
                let read_only = item
                    .pointer("/annotations/readOnlyHint")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                tools.push(McpTool {
                    name: raw_name.to_string(),
                    full_name,
                    description: if description.is_empty() {
                        format!("MCP tool “{raw_name}”")
                    } else {
                        description
                    },
                    parameters,
                    read_only,
                });
            }
        }
        let next = result
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .map(str::to_string);
        match next {
            Some(next) if cursor.as_deref() != Some(next.as_str()) => cursor = Some(next),
            _ => break,
        }
    }
    Ok(tools)
}

/// A connected MCP server with its discovered tools.
pub struct McpConnection {
    pub server_name: String,
    pub protocol_version: String,
    pub tools: Vec<McpTool>,
    transport: Transport,
}

impl McpConnection {
    /// Re-read the tool list from the connected server (also acts as a health
    /// check without restarting a local process).
    pub async fn refresh_tools(&self, server_id: &str) -> Result<Vec<McpTool>, String> {
        fetch_tools(&self.transport, server_id).await
    }

    /// Call one tool. Returns the text output and whether the server marked it
    /// as an error.
    pub async fn call_tool(
        &self,
        original_name: &str,
        args: &Value,
    ) -> Result<(String, bool), String> {
        let result = self
            .transport
            .request(
                "tools/call",
                json!({ "name": original_name, "arguments": args }),
                Duration::from_secs(60),
            )
            .await?;
        Ok(result_text(&result))
    }

    pub fn close(&self) {
        self.transport.close();
    }

    /// False when a local server process has exited. HTTP connections are
    /// treated as alive between requests (a network failure is reported by the
    /// individual call).
    pub fn is_alive(&self) -> bool {
        match &self.transport {
            Transport::Stdio(client) => !client.is_closed(),
            Transport::Http(_) => true,
        }
    }
}

/// Start or connect to an MCP server, complete the handshake and read its tools.
/// On any failure the child process (if any) is stopped before returning.
pub async fn connect(
    config: &McpServerConfig,
    data_dir: &Path,
    token: Option<String>,
) -> Result<McpConnection, String> {
    let label = format!("MCP server “{}”", config.name);
    let transport = if config.transport == "http" {
        Transport::Http(Arc::new(HttpMcp::new(
            &config.url,
            &config.auth_header,
            token,
        )?))
    } else {
        let command = config.command.trim();
        if command.is_empty() {
            return Err("This MCP server has no start command. Add one in its settings.".into());
        }
        let dir = data_dir.join("mcp").join(&config.id);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not prepare the MCP server folder: {e}"))?;
        let dir_value = dir.to_string_lossy().to_string();
        // SITEM_MCP_DATA is kept for servers written for the earlier brand.
        let env = [
            ("SOLLSTICE_MCP_DATA", dir_value.clone()),
            ("SITEM_MCP_DATA", dir_value),
        ];
        let client = StdioClient::spawn(&label, command, &config.args, &dir, &env)?;
        Transport::Stdio(Arc::new(client))
    };
    let handshake = async {
        let init = transport
            .request(
                "initialize",
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": { "name": "Sollstice", "version": env!("CARGO_PKG_VERSION") }
                }),
                Duration::from_secs(20),
            )
            .await
            .map_err(|e| format!("{label} did not complete the MCP handshake: {e}"))?;
        let protocol_version = init
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if protocol_version.is_empty() {
            return Err(format!(
                "{label} answered initialize without a protocolVersion."
            ));
        }
        let server_name = init
            .pointer("/serverInfo/name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(80)
            .collect::<String>();
        transport
            .notify("notifications/initialized", json!({}))
            .await
            .map_err(|e| format!("{label} closed during the handshake: {e}"))?;
        let tools = fetch_tools(&transport, &config.id)
            .await
            .map_err(|e| format!("{label} did not return its tools: {e}"))?;
        Ok::<_, String>((server_name, protocol_version, tools))
    }
    .await;
    match handshake {
        Ok((server_name, protocol_version, tools)) => Ok(McpConnection {
            server_name,
            protocol_version,
            transport,
            tools,
        }),
        Err(e) => {
            transport.close();
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn names_are_sanitised_and_fit_provider_limits() {
        assert_eq!(
            tool_full_name("words", "word_count"),
            "mcp__words__word_count"
        );
        assert_eq!(tool_full_name("srv", "a.b/c d"), "mcp__srv__a_b_c_d");
        let long = "x".repeat(80);
        assert!(
            tool_full_name("a-server-id-12345678", &long)
                .chars()
                .count()
                <= 59
        );
    }

    #[test]
    fn result_text_joins_text_items_and_reports_errors() {
        let (text, is_error) = result_text(&json!({
            "content": [{ "type": "text", "text": "line one" }, { "type": "image", "data": "abc" }, { "type": "text", "text": "line two" }]
        }));
        assert_eq!(text, "line one\n[binary content omitted]\nline two");
        assert!(!is_error);
        let (text, is_error) = result_text(
            &json!({ "content": [{ "type": "text", "text": "bad" }], "isError": true }),
        );
        assert_eq!(text, "bad");
        assert!(is_error);
        let (text, _) = result_text(&json!({ "structuredContent": { "a": 1 } }));
        assert!(text.contains("\"a\": 1"));
    }

    async fn read_http_request(socket: &mut tokio::net::TcpStream) -> (String, Value) {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            let n = socket.read(&mut tmp).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..pos]).to_lowercase();
                let length: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
                while buf.len() < pos + 4 + length {
                    let n = socket.read(&mut tmp).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let body = &buf[pos + 4..(pos + 4 + length).min(buf.len())];
                return (
                    String::from_utf8_lossy(&buf[..pos]).to_string(),
                    serde_json::from_slice(body).unwrap_or(Value::Null),
                );
            }
        }
        (String::new(), Value::Null)
    }

    fn http_response(status: &str, content_type: &str, body: &str, extra: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn http_mcp_round_trip_uses_sse_session_and_auth() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen_headers = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = seen_headers.clone();
        let server = tokio::spawn(async move {
            for _ in 0..5 {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let (head, body) = read_http_request(&mut socket).await;
                seen.lock().unwrap().push(head.clone());
                let method = body.get("method").and_then(Value::as_str).unwrap_or("");
                let id = body.get("id").cloned().unwrap_or(Value::Null);
                let response = match method {
                    "initialize" => http_response(
                        "200 OK",
                        "application/json",
                        &json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"mock","version":"1"}}}).to_string(),
                        "Mcp-Session-Id: sess-42\r\n",
                    ),
                    "notifications/initialized" => {
                        "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    }
                    "tools/list" => {
                        let payload = json!({"jsonrpc":"2.0","id":id,"result":{"tools":[
                            {"name":"echo","description":"Echo text.","inputSchema":{"type":"object","properties":{"text":{"type":"string"}}},"annotations":{"readOnlyHint":true}},
                            {"name":"set.value","description":"Change a value.","inputSchema":{"type":"object"}}
                        ]}});
                        http_response(
                            "200 OK",
                            "text/event-stream",
                            &format!("event: message\ndata: {}\n\n", payload),
                            "",
                        )
                    }
                    "tools/call" => http_response(
                        "200 OK",
                        "application/json",
                        &json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":"echo: hi"}],"isError":false}}).to_string(),
                        "",
                    ),
                    _ => http_response("200 OK", "application/json", &json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}).to_string(), ""),
                };
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        let config = McpServerConfig {
            id: "mock".into(),
            name: "Mock".into(),
            transport: "http".into(),
            url: format!("http://{addr}/mcp"),
            auth_header: "Authorization".into(),
            ..Default::default()
        };
        let connection = connect(&config, &std::env::temp_dir(), Some("tok-secret".into()))
            .await
            .unwrap();
        assert_eq!(connection.server_name, "mock");
        let tools = connection.refresh_tools("mock").await.unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].full_name, "mcp__mock__echo");
        assert!(tools[0].read_only);
        assert_eq!(tools[1].name, "set.value");
        assert_eq!(tools[1].full_name, "mcp__mock__set_value");
        assert!(!tools[1].read_only);
        let (text, is_error) = connection
            .call_tool("echo", &json!({"text": "hi"}))
            .await
            .unwrap();
        assert_eq!(text, "echo: hi");
        assert!(!is_error);
        connection.close();
        let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
        let headers = seen_headers.lock().unwrap().clone();
        assert!(headers.iter().all(|h| h
            .to_ascii_lowercase()
            .contains("authorization: bearer tok-secret")));
        let later = &headers[2];
        assert!(later
            .to_ascii_lowercase()
            .contains("mcp-session-id: sess-42"));
    }
}

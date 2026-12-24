//! Optional OpenAI-compatible cloud chat provider.
//!
//! Off unless the user selects `provider = "openai"` in Settings → AI and
//! stores a key in Windows Credential Manager. The cloud path never receives
//! screenshots, and Sollstice only sends memories or desktop context when the user
//! turns on the separate sharing switches. Errors are mapped to plain-language
//! messages so an unavailable provider degrades gracefully.

use crate::models::{FunctionCall, ToolCall};
use crate::ollama::{ChatMessage, StreamDelta, StreamOutcome};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct CloudConfig {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl CloudConfig {
    pub fn chat_url(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim_end_matches('/'))
    }
    pub fn models_url(&self) -> String {
        format!("{}/models", self.base_url.trim_end_matches('/'))
    }
    pub fn is_configured(&self) -> bool {
        !self.base_url.trim().is_empty()
            && !self.model.trim().is_empty()
            && !self.api_key.trim().is_empty()
    }
}

pub fn unreachable_message(base_url: &str) -> String {
    format!(
        "Sollstice cannot reach the cloud provider at {base_url}. Check your internet connection and the base URL in Settings → AI, or switch back to the local Ollama provider."
    )
}

pub fn friendly_error(status: u16, body: &str, model: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(|m| m.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| body.trim().chars().take(300).collect());
    match status {
        401 | 403 => "The cloud provider rejected the API key. Check the key in Settings → AI. Sollstice keeps it in Windows Credential Manager and never writes it to settings.json.".into(),
        404 => format!(
            "The cloud provider could not find model `{model}` at this address. Check the model name and the base URL in Settings → AI."
        ),
        429 => "The cloud provider is rate-limiting requests (HTTP 429). Wait a moment and try again.".into(),
        s if s >= 500 => format!(
            "The cloud provider had a server error (HTTP {s}). Try again later, or switch to the local Ollama provider."
        ),
        _ => format!("The cloud provider returned an error (HTTP {status}): {detail}"),
    }
}

fn parse_arguments(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return json!({});
    }
    serde_json::from_str::<Value>(trimmed).unwrap_or_else(|_| Value::String(trimmed.to_string()))
}

/// Convert Sollstice's internal chat messages to OpenAI chat-completions messages.
/// Images are never included: the cloud provider does not receive screenshots.
pub fn to_openai_messages(messages: &[ChatMessage]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut pending_ids: Vec<String> = Vec::new();
    for m in messages {
        match m.role.as_str() {
            "system" => out.push(json!({ "role": "system", "content": m.content })),
            "user" => out.push(json!({ "role": "user", "content": m.content })),
            "assistant" => {
                pending_ids.clear();
                if m.tool_calls.is_empty() {
                    out.push(json!({ "role": "assistant", "content": m.content }));
                } else {
                    let calls: Vec<Value> = m
                        .tool_calls
                        .iter()
                        .enumerate()
                        .map(|(i, c)| {
                            let id =
                                c.id.clone()
                                    .filter(|s| !s.trim().is_empty())
                                    .unwrap_or_else(|| format!("call_{i}"));
                            pending_ids.push(id.clone());
                            let args = match &c.function.arguments {
                                Value::String(s) => s.clone(),
                                other => other.to_string(),
                            };
                            json!({
                                "id": id,
                                "type": "function",
                                "function": { "name": c.function.name, "arguments": args }
                            })
                        })
                        .collect();
                    let content = if m.content.is_empty() {
                        Value::Null
                    } else {
                        json!(m.content)
                    };
                    out.push(json!({
                        "role": "assistant",
                        "content": content,
                        "tool_calls": calls
                    }));
                }
            }
            "tool" => {
                let id = m
                    .tool_call_id
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        if pending_ids.is_empty() {
                            None
                        } else {
                            Some(pending_ids.remove(0))
                        }
                    })
                    .unwrap_or_else(|| "call_0".to_string());
                out.push(json!({
                    "role": "tool",
                    "tool_call_id": id,
                    "content": m.content
                }));
            }
            _ => {}
        }
    }
    out
}

pub fn build_request_body(
    model: &str,
    messages: &[ChatMessage],
    tools: Option<&[Value]>,
    temperature: f32,
    stream: bool,
) -> Value {
    let mut body = json!({
        "model": model,
        "messages": to_openai_messages(messages),
        "temperature": temperature,
        "stream": stream,
    });
    if let Some(tools) = tools {
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
            body["tool_choice"] = json!("auto");
        }
    }
    body
}

fn parse_tool_call(call: &Value) -> Option<ToolCall> {
    let function = call.get("function")?;
    let name = function.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let arguments = match function.get("arguments") {
        Some(Value::String(s)) => parse_arguments(s),
        Some(other) => other.clone(),
        None => json!({}),
    };
    let id = call
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|s| !s.is_empty());
    Some(ToolCall {
        id,
        function: FunctionCall { name, arguments },
    })
}

/// Tool calls arrive as fragments in streaming mode. Merge one delta entry.
#[derive(Debug, Default)]
pub struct PendingCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

pub fn apply_tool_delta(pending: &mut Vec<PendingCall>, delta: &Value) {
    let index = delta
        .get("index")
        .and_then(|v| v.as_u64())
        .unwrap_or(pending.len() as u64) as usize;
    while pending.len() <= index {
        pending.push(PendingCall::default());
    }
    let slot = &mut pending[index];
    if let Some(id) = delta.get("id").and_then(|v| v.as_str()) {
        if !id.is_empty() {
            slot.id = id.to_string();
        }
    }
    if let Some(function) = delta.get("function") {
        if let Some(name) = function.get("name").and_then(|v| v.as_str()) {
            slot.name.push_str(name);
        }
        if let Some(args) = function.get("arguments") {
            match args {
                Value::String(s) => slot.arguments.push_str(s),
                other => slot.arguments.push_str(&other.to_string()),
            }
        }
    }
}

fn pending_to_calls(pending: Vec<PendingCall>) -> Vec<ToolCall> {
    pending
        .into_iter()
        .filter(|p| !p.name.trim().is_empty())
        .map(|p| ToolCall {
            id: if p.id.trim().is_empty() {
                None
            } else {
                Some(p.id)
            },
            function: FunctionCall {
                name: p.name.trim().to_string(),
                arguments: parse_arguments(&p.arguments),
            },
        })
        .collect()
}

/// Extract the payload of one SSE line (`data: {...}`). Returns `None` for
/// comments, blank lines and the `[DONE]` marker.
pub fn sse_payload(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let data = trimmed.strip_prefix("data:")?.trim();
    if data.is_empty() || data == "[DONE]" {
        None
    } else {
        Some(data)
    }
}

fn map_transport_error(base_url: &str, err: reqwest::Error) -> String {
    if err.is_connect() || err.is_timeout() || err.is_request() {
        unreachable_message(base_url)
    } else {
        format!("Cloud provider request failed: {err}")
    }
}

/// Stream a chat completion from an OpenAI-compatible provider.
#[allow(clippy::too_many_arguments)]
pub async fn chat_stream<F>(
    http: &reqwest::Client,
    cfg: &CloudConfig,
    messages: &[ChatMessage],
    tools: Option<&[Value]>,
    temperature: f32,
    stream: bool,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    mut on_delta: F,
) -> Result<StreamOutcome, String>
where
    F: FnMut(StreamDelta),
{
    if cfg.model.trim().is_empty() {
        return Err("No cloud model is set. Enter a model name in Settings → AI or switch the provider back to Ollama.".into());
    }
    if cfg.api_key.trim().is_empty() {
        return Err("No cloud API key is saved. Add one in Settings → AI or switch the provider back to Ollama.".into());
    }
    let body = build_request_body(&cfg.model, messages, tools, temperature, stream);
    let request = http
        .post(cfg.chat_url())
        .header("Authorization", format!("Bearer {}", cfg.api_key.trim()))
        .timeout(Duration::from_secs(180))
        .json(&body)
        .send();
    let resp = match crate::ollama::unless_cancelled(cancel, request).await {
        Some(resp) => resp.map_err(|e| map_transport_error(&cfg.base_url, e))?,
        None => return Ok(StreamOutcome::default()),
    };
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(friendly_error(status.as_u16(), &text, &cfg.model));
    }

    let mut outcome = StreamOutcome::default();

    if !stream {
        let value: Value = resp
            .json()
            .await
            .map_err(|e| format!("The cloud provider sent an unreadable reply: {e}"))?;
        if let Some(err) = value.pointer("/error/message").and_then(|v| v.as_str()) {
            return Err(format!("The cloud provider returned an error: {err}"));
        }
        let message = value
            .pointer("/choices/0/message")
            .ok_or_else(|| "The cloud provider returned no reply choices.".to_string())?;
        if let Some(content) = message.get("content").and_then(|v| v.as_str()) {
            if !content.is_empty() {
                outcome.content.push_str(content);
                on_delta(StreamDelta::Content(content.to_string()));
            }
        }
        if let Some(calls) = message.get("tool_calls").and_then(|v| v.as_array()) {
            for call in calls {
                if let Some(parsed) = parse_tool_call(call) {
                    outcome.tool_calls.push(parsed);
                }
            }
        }
        if let Some(usage) = value.get("usage") {
            outcome.prompt_eval_count = usage.get("prompt_tokens").and_then(|v| v.as_u64());
            outcome.eval_count = usage.get("completion_tokens").and_then(|v| v.as_u64());
        }
        return Ok(outcome);
    }

    let mut buffer = String::new();
    let mut pending: Vec<PendingCall> = Vec::new();
    let mut byte_stream = resp.bytes_stream();
    let mut saw_done = false;

    let handle_payload = |payload: &str,
                          outcome: &mut StreamOutcome,
                          pending: &mut Vec<PendingCall>,
                          on_delta: &mut F|
     -> Result<(), String> {
        let chunk: Value = serde_json::from_str(payload)
            .map_err(|e| format!("The cloud provider sent an unreadable stream chunk: {e}"))?;
        if let Some(err) = chunk
            .get("error")
            .and_then(|e| e.get("message").or(Some(e)))
            .and_then(|m| m.as_str())
        {
            return Err(format!("The cloud provider returned an error: {err}"));
        }
        if let Some(usage) = chunk.get("usage") {
            if let Some(n) = usage.get("prompt_tokens").and_then(|v| v.as_u64()) {
                outcome.prompt_eval_count = Some(n);
            }
            if let Some(n) = usage.get("completion_tokens").and_then(|v| v.as_u64()) {
                outcome.eval_count = Some(n);
            }
        }
        if let Some(choice) = chunk.pointer("/choices/0") {
            // Some compatible servers answer a streaming request with a full message.
            if let Some(message) = choice.get("message") {
                if let Some(content) = message.get("content").and_then(|v| v.as_str()) {
                    if !content.is_empty() {
                        outcome.content.push_str(content);
                        on_delta(StreamDelta::Content(content.to_string()));
                    }
                }
                if let Some(calls) = message.get("tool_calls").and_then(|v| v.as_array()) {
                    for call in calls {
                        if let Some(parsed) = parse_tool_call(call) {
                            outcome.tool_calls.push(parsed);
                        }
                    }
                }
            }
            if let Some(delta) = choice.get("delta") {
                if let Some(content) = delta.get("content").and_then(|v| v.as_str()) {
                    if !content.is_empty() {
                        outcome.content.push_str(content);
                        on_delta(StreamDelta::Content(content.to_string()));
                    }
                }
                if let Some(calls) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                    for call in calls {
                        apply_tool_delta(pending, call);
                    }
                }
            }
        }
        Ok(())
    };

    loop {
        let next = match crate::ollama::unless_cancelled(cancel, byte_stream.next()).await {
            Some(next) => next,
            None => break,
        };
        let Some(next) = next else {
            break;
        };
        let bytes = next.map_err(|e| {
            if e.is_timeout() || e.is_connect() {
                "The connection to the cloud provider was interrupted while generating a reply."
                    .to_string()
            } else {
                format!("Cloud provider stream failed: {e}")
            }
        })?;
        buffer.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buffer.find('\n') {
            let line: String = buffer.drain(..=pos).collect();
            if let Some(payload) = sse_payload(&line) {
                handle_payload(payload, &mut outcome, &mut pending, &mut on_delta)?;
            }
            if line.trim() == "data: [DONE]" {
                saw_done = true;
                break;
            }
        }
        if saw_done {
            break;
        }
        if cancel
            .map(|f| f.load(std::sync::atomic::Ordering::SeqCst))
            .unwrap_or(false)
        {
            break;
        }
    }
    if !saw_done {
        if let Some(payload) = sse_payload(&buffer) {
            handle_payload(payload, &mut outcome, &mut pending, &mut on_delta)?;
        }
    }
    if outcome.tool_calls.is_empty() {
        outcome.tool_calls = pending_to_calls(pending);
    }
    Ok(outcome)
}

/// Result of a provider connection check.
pub enum ConnectionCheck {
    /// The provider answered and listed the models it offers (may be empty).
    Models(Vec<String>),
    /// The provider answered 404/405 on `/models`; the base URL may be wrong or
    /// the provider may not implement model listing.
    NoModelList,
}

/// Ask the provider which models it offers. A 404/405 on `/models` is reported
/// separately instead of as a healthy connection, because a wrong base URL
/// (for example a missing `/v1`) produces the same answer.
pub async fn check_connection(cfg: &CloudConfig) -> Result<ConnectionCheck, String> {
    if cfg.api_key.trim().is_empty() {
        return Err("No cloud API key is saved.".into());
    }
    let http = crate::ollama::build_http_client();
    let resp = http
        .get(cfg.models_url())
        .header("Authorization", format!("Bearer {}", cfg.api_key.trim()))
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| map_transport_error(&cfg.base_url, e))?;
    let status = resp.status();
    if status.as_u16() == 404 || status.as_u16() == 405 {
        return Ok(ConnectionCheck::NoModelList);
    }
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(friendly_error(status.as_u16(), &text, &cfg.model));
    }
    let value: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    let models = value
        .get("data")
        .and_then(|d| d.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|m| m.get("id").and_then(|v| v.as_str()).map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(ConnectionCheck::Models(models))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool_msg(name: &str, call_id: Option<&str>, content: &str) -> ChatMessage {
        let mut m = ChatMessage::tool(name, content);
        m.tool_call_id = call_id.map(str::to_string);
        m
    }

    #[test]
    fn messages_map_to_openai_tool_roles() {
        let mut assistant = ChatMessage::assistant(
            "",
            vec![ToolCall {
                id: Some("call_abc".into()),
                function: FunctionCall {
                    name: "read_file".into(),
                    arguments: json!({"path": "notes.txt"}),
                },
            }],
        );
        assistant.content = String::new();
        let messages = vec![
            ChatMessage::system("sys"),
            ChatMessage::user("hello"),
            assistant,
            // No explicit id: paired with the pending call id in order.
            tool_msg("read_file", None, "File: notes.txt"),
            tool_msg("search_memory", Some("call_xyz"), "done"),
        ];
        let mapped = to_openai_messages(&messages);
        assert_eq!(mapped[0]["role"], "system");
        assert_eq!(mapped[2]["tool_calls"][0]["id"], "call_abc");
        assert_eq!(
            mapped[2]["tool_calls"][0]["function"]["arguments"],
            "{\"path\":\"notes.txt\"}"
        );
        assert!(mapped[2]["content"].is_null());
        assert_eq!(mapped[3]["role"], "tool");
        assert_eq!(mapped[3]["tool_call_id"], "call_abc");
        assert_eq!(mapped[4]["tool_call_id"], "call_xyz");
    }

    #[test]
    fn tool_call_deltas_are_merged_by_index() {
        let mut pending: Vec<PendingCall> = Vec::new();
        apply_tool_delta(
            &mut pending,
            &json!({"index": 0, "id": "call_1", "function": {"name": "search_files", "arguments": "{\"que"}}),
        );
        apply_tool_delta(
            &mut pending,
            &json!({"index": 0, "function": {"arguments": "ry\": \"notes\"}"}}),
        );
        apply_tool_delta(
            &mut pending,
            &json!({"index": 1, "id": "call_2", "function": {"name": "system_info", "arguments": ""}}),
        );
        let calls = pending_to_calls(pending);
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].id.as_deref(), Some("call_1"));
        assert_eq!(calls[0].function.name, "search_files");
        assert_eq!(calls[0].function.arguments["query"], "notes");
        assert_eq!(calls[1].function.arguments, json!({}));
    }

    async fn mock_server(body: &'static str) -> (String, tokio::task::JoinHandle<()>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let _ = socket.read(&mut buf).await;
            let _ = socket.write_all(body.as_bytes()).await;
            let _ = socket.shutdown().await;
        });
        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn streams_content_and_tool_calls_from_a_provider() {
        let sse = concat!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"system_info\",\"arguments\":\"{\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"}\"}}]}}],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":3}}\n\n",
            "data: [DONE]\n\n"
        );
        let (base, handle) = mock_server(sse).await;
        let http = reqwest::Client::new();
        let cfg = CloudConfig {
            base_url: base,
            model: "test-model".into(),
            api_key: "sk-test".into(),
        };
        let mut streamed = String::new();
        let outcome = chat_stream(
            &http,
            &cfg,
            &[ChatMessage::user("hi")],
            None,
            0.2,
            true,
            None,
            |delta| {
                if let StreamDelta::Content(text) = delta {
                    streamed.push_str(&text);
                }
            },
        )
        .await
        .unwrap();
        handle.await.unwrap();
        assert_eq!(streamed, "Hello");
        assert_eq!(outcome.content, "Hello");
        assert_eq!(outcome.tool_calls.len(), 1);
        assert_eq!(outcome.tool_calls[0].id.as_deref(), Some("call_1"));
        assert_eq!(outcome.tool_calls[0].function.name, "system_info");
        assert_eq!(outcome.tool_calls[0].function.arguments, json!({}));
        assert_eq!(outcome.eval_count, Some(3));
    }

    #[tokio::test]
    async fn model_list_404_is_not_reported_as_connected() {
        let (base, handle) = mock_server(
            "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"error\":{\"message\":\"not found\"}}",
        )
        .await;
        let cfg = CloudConfig {
            base_url: base,
            model: "test-model".into(),
            api_key: "sk-test".into(),
        };
        let result = check_connection(&cfg).await.unwrap();
        handle.await.unwrap();
        assert!(matches!(result, ConnectionCheck::NoModelList));
    }

    #[test]
    fn sse_lines_and_errors_are_understood() {
        assert_eq!(sse_payload("data: {\"a\":1}\n"), Some("{\"a\":1}"));
        assert_eq!(sse_payload("data: [DONE]"), None);
        assert_eq!(sse_payload(": keep-alive"), None);
        assert_eq!(sse_payload(""), None);
        assert!(friendly_error(401, "{}", "gpt-x").contains("rejected the API key"));
        assert!(friendly_error(404, "{}", "gpt-x").contains("gpt-x"));
        assert!(friendly_error(429, "{}", "gpt-x").contains("rate-limiting"));
        assert!(friendly_error(503, "{}", "gpt-x").contains("server error"));
        let body = build_request_body("m", &[ChatMessage::user("hi")], None, 0.4, true);
        assert_eq!(body["stream"], true);
        assert!(body.get("tools").is_none());
    }
}

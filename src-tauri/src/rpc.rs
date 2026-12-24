//! JSON-RPC 2.0 transports shared by plugins and MCP servers.
//!
//! - [`StdioClient`]: starts a child process and exchanges one JSON object per
//!   line over stdin/stdout. Stderr is kept as a short tail for error messages.
//! - [`parse_sse_messages`]: splits a `text/event-stream` body into JSON
//!   messages (MCP Streamable HTTP responses can be plain JSON or SSE).
//!
//! Neither transport logs request or response bodies: plugin and MCP traffic
//! can contain private data, and the host must not write it to disk or stdout.

use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const MAX_STDERR_TAIL: usize = 1500;
/// Longest protocol line accepted from a child process. Longer lines are
/// discarded up to the next newline so a broken process cannot exhaust memory.
const MAX_LINE_BYTES: usize = 1024 * 1024;

/// Error text from a JSON-RPC error object, without echoing request data.
pub fn rpc_error_text(error: &Value) -> String {
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("unknown error");
    let code = error.get("code").and_then(Value::as_i64);
    match code {
        Some(code) => format!("{} (code {code})", message.trim()),
        None => message.trim().to_string(),
    }
}

/// Split an SSE body into parsed JSON payloads. Lines starting with `data:`
/// are joined per event; `event:`, `id:`, `retry:` and comments are ignored.
pub fn parse_sse_messages(body: &str) -> Vec<Value> {
    fn push_event(data: &mut Vec<String>, out: &mut Vec<Value>) {
        if data.is_empty() {
            return;
        }
        let joined = data.join("\n");
        data.clear();
        if let Ok(value) = serde_json::from_str::<Value>(&joined) {
            out.push(value);
        }
    }
    let mut out = Vec::new();
    let mut data: Vec<String> = Vec::new();
    for line in body.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            push_event(&mut data, &mut out);
        } else if let Some(rest) = line.strip_prefix("data:") {
            data.push(rest.trim_start().to_string());
        }
    }
    push_event(&mut data, &mut out);
    out
}

/// Windows: resolve how to launch `program` with `args`. Bare command names are
/// looked up on PATH using PATHEXT (so `npx` finds `npx.cmd`); `.cmd` and
/// `.bat` shims run through `cmd.exe /D /S /C` because CreateProcess cannot
/// start batch files directly. Other platforms launch the command unchanged.
#[cfg(windows)]
fn find_on_path(
    program: &str,
    path: Option<&std::ffi::OsStr>,
    pathext: Option<&str>,
) -> Option<std::path::PathBuf> {
    let exts: Vec<String> = pathext
        .unwrap_or(".COM;.EXE;.BAT;.CMD")
        .split(';')
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty())
        .collect();
    let has_ext = Path::new(program).extension().is_some();
    let mut candidates: Vec<String> = Vec::new();
    candidates.push(program.to_string());
    if !has_ext {
        for ext in &exts {
            candidates.push(format!("{program}{ext}"));
        }
    }
    let path = path?;
    for dir in std::env::split_paths(path) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        for candidate in &candidates {
            let full = dir.join(candidate);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

#[cfg(windows)]
fn quote_cmd_arg(arg: &str) -> String {
    let needs_quotes = arg.is_empty()
        || arg.chars().any(|c| {
            c.is_whitespace()
                || matches!(c, '"' | '&' | '|' | '<' | '>' | '^' | '%' | '!' | '(' | ')')
        });
    if !needs_quotes {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    for ch in arg.chars() {
        if ch == '"' {
            out.push_str("\\\"");
        } else {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

#[cfg(windows)]
fn resolve_launch(program: &str, args: &[String]) -> (String, Vec<String>, Option<String>) {
    let is_bare = !program.contains('/') && !program.contains('\\') && !program.starts_with('.');
    let found = if is_bare {
        let path = std::env::var_os("PATH");
        let pathext = std::env::var("PATHEXT").ok();
        find_on_path(program, path.as_deref(), pathext.as_deref())
    } else {
        let path = std::path::PathBuf::from(program);
        if path.is_file() {
            Some(path)
        } else {
            None
        }
    };
    let Some(found) = found else {
        return (program.to_string(), Vec::new(), None);
    };
    let ext = found
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "cmd" || ext == "bat" {
        // With `/S /C`, cmd.exe strips the first and the last quote of the
        // command text, so the whole line gets one extra pair of outer quotes:
        // `cmd.exe /D /S /C ""C:\\path\\shim.cmd" "arg""`.
        let mut line = format!("\"\"{}\"", found.display());
        for arg in args {
            line.push(' ');
            line.push_str(&quote_cmd_arg(arg));
        }
        line.push('"');
        return (
            "cmd.exe".to_string(),
            vec!["/D".into(), "/S".into(), "/C".into()],
            Some(line),
        );
    }
    if is_bare {
        (found.to_string_lossy().to_string(), Vec::new(), None)
    } else {
        (program.to_string(), Vec::new(), None)
    }
}

#[cfg(not(windows))]
fn resolve_launch(program: &str, _args: &[String]) -> (String, Vec<String>, Option<String>) {
    (program.to_string(), Vec::new(), None)
}

fn append_tail(tail: &Arc<Mutex<String>>, line: &str) {
    let mut guard = tail.lock().unwrap_or_else(|p| p.into_inner());
    if !guard.is_empty() {
        guard.push('\n');
    }
    guard.push_str(line);
    if guard.len() > MAX_STDERR_TAIL {
        let mut cut = guard.len() - MAX_STDERR_TAIL;
        while !guard.is_char_boundary(cut) {
            cut += 1;
        }
        *guard = guard[cut..].to_string();
    }
}

/// A JSON-RPC 2.0 client for a child process that speaks line-delimited JSON.
pub struct StdioClient {
    label: String,
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Child>,
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
    stderr_tail: Arc<Mutex<String>>,
}

impl StdioClient {
    /// Start `program` with `args` in `cwd` and begin reading its stdout.
    /// Extra environment variables are added to the inherited environment.
    pub fn spawn(
        label: &str,
        program: &str,
        args: &[String],
        cwd: &Path,
        envs: &[(&str, String)],
    ) -> Result<Self, String> {
        let (launch_program, prefix_args, raw_args) = resolve_launch(program, args);
        let mut cmd = Command::new(&launch_program);
        cmd.args(&prefix_args);
        if let Some(raw) = &raw_args {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.raw_arg(raw);
            }
            #[cfg(not(windows))]
            let _ = raw;
        } else {
            cmd.args(args);
        }
        cmd.current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in envs {
            cmd.env(key, value);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("`{program}` was not found on this PC. Install it or add it to PATH.")
            } else {
                format!("Could not start `{program}`: {e}")
            }
        })?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let pending: Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));
        let stderr_tail = Arc::new(Mutex::new(String::new()));

        if let Some(stdout) = stdout {
            let pending = pending.clone();
            let closed = closed.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stdout);
                let mut line: Vec<u8> = Vec::new();
                loop {
                    line.clear();
                    let mut too_long = false;
                    let mut eof = false;
                    loop {
                        // Copy only the next chunk (up to and including a newline)
                        // so an endless line without a newline never accumulates.
                        let chunk = match reader.fill_buf() {
                            Ok([]) => {
                                eof = true;
                                break;
                            }
                            Ok(buf) => match buf.iter().position(|&b| b == b'\n') {
                                Some(pos) => (buf[..=pos].to_vec(), true),
                                None => (buf.to_vec(), false),
                            },
                            Err(_) => {
                                eof = true;
                                break;
                            }
                        };
                        let (bytes, end_of_line) = chunk;
                        reader.consume(bytes.len());
                        if !too_long {
                            if line.len() + bytes.len() > MAX_LINE_BYTES {
                                too_long = true;
                                line.clear();
                            } else {
                                line.extend_from_slice(&bytes);
                            }
                        }
                        if end_of_line {
                            break;
                        }
                    }
                    if !too_long && !line.is_empty() {
                        let text = String::from_utf8_lossy(&line);
                        let trimmed = text.trim();
                        if !trimmed.is_empty() {
                            if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
                                if let Some(id) = value.get("id") {
                                    if !id.is_null() {
                                        let key = id.to_string();
                                        let sender = pending
                                            .lock()
                                            .unwrap_or_else(|p| p.into_inner())
                                            .remove(&key);
                                        if let Some(tx) = sender {
                                            let _ = tx.send(value);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if eof {
                        break;
                    }
                }
                closed.store(true, Ordering::SeqCst);
                // Dropping the senders wakes every waiting caller.
                pending.lock().unwrap_or_else(|p| p.into_inner()).clear();
            });
        }
        if let Some(stderr) = stderr {
            let tail = stderr_tail.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines() {
                    let Ok(line) = line else { break };
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        append_tail(&tail, trimmed);
                    }
                }
            });
        }
        Ok(Self {
            label: label.to_string(),
            stdin: Mutex::new(stdin),
            child: Mutex::new(child),
            pending,
            next_id: AtomicU64::new(1),
            closed,
            stderr_tail,
        })
    }

    /// True once the child's stdout has ended or `close` was called.
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn stderr_note(&self) -> String {
        let tail = self
            .stderr_tail
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if tail.is_empty() {
            String::new()
        } else {
            let last = tail.lines().rev().take(3).collect::<Vec<_>>();
            let joined = last.into_iter().rev().collect::<Vec<_>>().join(" | ");
            format!(" Last error output: {}", truncate_chars(&joined, 240))
        }
    }

    fn write_line(&self, line: &str) -> Result<(), String> {
        let mut guard = self.stdin.lock().unwrap_or_else(|p| p.into_inner());
        let Some(stdin) = guard.as_mut() else {
            return Err(format!(
                "{} is not accepting messages anymore.{}",
                self.label,
                self.stderr_note()
            ));
        };
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.flush())
            .map_err(|_| {
                format!(
                    "Could not send a message to {}.{}",
                    self.label,
                    self.stderr_note()
                )
            })
    }

    /// Send a request and wait for its response. Fails on timeout, transport
    /// error, process exit or a JSON-RPC error object.
    pub async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(format!(
                "{} is not running.{}",
                self.label,
                self.stderr_note()
            ));
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let key = id.to_string();
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key.clone(), tx);
        let line = format!(
            "{}\n",
            serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
        );
        if let Err(e) = self.write_line(&line) {
            self.pending
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&key);
            return Err(e);
        }
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(value)) => {
                if let Some(error) = value.get("error") {
                    Err(format!(
                        "{} rejected `{method}`: {}",
                        self.label,
                        rpc_error_text(error)
                    ))
                } else {
                    Ok(value.get("result").cloned().unwrap_or(Value::Null))
                }
            }
            Ok(Err(_)) => Err(format!(
                "{} stopped before it answered `{method}`.{}",
                self.label,
                self.stderr_note()
            )),
            Err(_) => {
                self.pending
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&key);
                Err(format!(
                    "{} did not answer `{method}` within {} seconds.{}",
                    self.label,
                    timeout.as_secs().max(1),
                    self.stderr_note()
                ))
            }
        }
    }

    /// Send a JSON-RPC notification (a message without an id). No response is
    /// expected or read.
    pub fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(format!(
                "{} is not running.{}",
                self.label,
                self.stderr_note()
            ));
        }
        let line = format!(
            "{}\n",
            serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params })
        );
        self.write_line(&line)
    }

    /// Close stdin, give the process a short moment to exit, then kill it.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        {
            let mut guard = self.stdin.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(mut stdin) = guard.take() {
                let _ = stdin.flush();
            }
        }
        let mut child = self.child.lock().unwrap_or_else(|p| p.into_inner());
        let deadline = Instant::now() + Duration::from_millis(350);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
        self.pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    }
}

impl Drop for StdioClient {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sse_events_are_parsed_across_multiple_data_lines() {
        let body = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\ndata: \"result\":{\"ok\":true}}\n\ndata: not json\n\ndata: {\"id\":2}\n\n";
        let messages = parse_sse_messages(body);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["id"], 1);
        assert_eq!(messages[0]["result"]["ok"], true);
        assert_eq!(messages[1]["id"], 2);
    }

    #[test]
    fn rpc_error_text_includes_code_and_message() {
        let err = json!({ "code": -32601, "message": "Method not found" });
        assert_eq!(rpc_error_text(&err), "Method not found (code -32601)");
    }

    #[tokio::test]
    async fn stdio_client_round_trip_and_error_status() {
        let dir = std::env::temp_dir();
        let script = r#"
const rl = require('readline').createInterface({ input: process.stdin });
rl.on('line', (line) => {
  const msg = JSON.parse(line);
  if (msg.id === undefined) { console.error('got notification ' + msg.method); return; }
  if (msg.method === 'echo') { console.log(JSON.stringify({ jsonrpc: '2.0', id: msg.id, result: { echoed: msg.params } })); }
  else { console.log(JSON.stringify({ jsonrpc: '2.0', id: msg.id, error: { code: -32601, message: 'Method not found' } })); }
});
rl.on('close', () => process.exit(0));
"#;
        let file = dir.join(format!("sollstice-rpc-test-{}.cjs", std::process::id()));
        std::fs::write(&file, script).unwrap();
        let args = vec![file.to_string_lossy().to_string()];
        let client = match StdioClient::spawn("test process", "node", &args, &dir, &[]) {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_file(&file);
                panic!("could not start node for the RPC test: {e}");
            }
        };
        let result = client
            .request("echo", json!({"value": "hello"}), Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(result["echoed"]["value"], "hello");
        let err = client
            .request("missing_method", json!({}), Duration::from_secs(10))
            .await
            .unwrap_err();
        assert!(err.contains("Method not found"));
        client.notify("note", json!({})).unwrap();
        client.close();
        let err = client
            .request("echo", json!({}), Duration::from_secs(2))
            .await
            .unwrap_err();
        assert!(err.contains("not running") || err.contains("stopped"));
        let _ = std::fs::remove_file(&file);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn windows_batch_shim_is_found_and_launched_through_cmd() {
        let dir = std::env::temp_dir().join(format!(
            "sollstice-rpc-shim-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("echo.cjs");
        std::fs::write(
            &script,
            r#"const rl = require('readline').createInterface({ input: process.stdin });
rl.on('line', (line) => { const m = JSON.parse(line); if (m.id !== undefined) console.log(JSON.stringify({ jsonrpc: '2.0', id: m.id, result: { shim: true, got: m.params } })); });
rl.on('close', () => process.exit(0));
"#,
        )
        .unwrap();
        let shim = dir.join("my-shim.cmd");
        std::fs::write(&shim, "@echo off\r\nnode \"%~dp0echo.cjs\" %*\r\n").unwrap();

        // PATH + PATHEXT lookup finds the .cmd shim for a bare name.
        let some_path = std::ffi::OsString::from(dir.as_os_str());
        let found = find_on_path("my-shim", Some(&some_path), Some(".EXE;.CMD"));
        assert_eq!(
            found.unwrap().canonicalize().unwrap(),
            shim.canonicalize().unwrap()
        );
        assert!(find_on_path(
            "no-such-sollstice-shim",
            Some(&some_path),
            Some(".EXE;.CMD")
        )
        .is_none());

        // Spawning a .cmd file goes through cmd.exe and still speaks JSON-RPC.
        let args = vec!["some arg".to_string()];
        let client =
            StdioClient::spawn("shim test", &shim.to_string_lossy(), &args, &dir, &[]).unwrap();
        let result = client
            .request("echo", json!({"value": "hi"}), Duration::from_secs(15))
            .await
            .unwrap();
        assert_eq!(result["shim"], true);
        assert_eq!(result["got"]["value"], "hi");
        client.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

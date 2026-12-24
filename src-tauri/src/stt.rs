//! Local speech recognition manager.
//!
//! The first dictation starts one warm Windows helper (`voice.ps1 -Mode stream`,
//! a small C# loop hosted by PowerShell that drives `System.Speech`). The helper
//! stays alive between utterances, which removes the PowerShell start-up delay
//! from later captures, and streams partial hypotheses so the Dynamic Island can
//! show live transcription. When the helper is idle it consumes no CPU.
//!
//! Commands written to the helper's stdin:
//! `START <max_secs> <silence_ms> <min_confidence> [device_id]`, `STOP`, `CANCEL`,
//! `QUIT`. When a device ID is present the helper records from that Windows
//! microphone and falls back to the Windows default if it is unavailable.
//! The helper writes JSON lines: ready, partial, final, empty, error, idle.

use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex;

const VOICE_SCRIPT: &str = include_str!("../scripts/voice.ps1");

struct SttProcess {
    stdin: ChildStdin,
    #[allow(dead_code)]
    child: Child,
    generation: u64,
}

#[derive(Default)]
pub struct SttManager {
    inner: Arc<Mutex<Option<SttProcess>>>,
    generation: AtomicU64,
}

fn helper_script(data_dir: &Path) -> Result<std::path::PathBuf, String> {
    let dir = data_dir.join("scripts");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not prepare the voice helper: {e}"))?;
    let path = dir.join("voice.ps1");
    let needs_write = std::fs::read_to_string(&path)
        .map(|existing| existing != VOICE_SCRIPT)
        .unwrap_or(true);
    if needs_write {
        std::fs::write(&path, VOICE_SCRIPT)
            .map_err(|e| format!("Could not write the voice helper: {e}"))?;
    }
    Ok(path)
}

impl SttManager {
    pub fn new() -> Self {
        Self::default()
    }

    async fn spawn_helper(&self, app: &AppHandle, data_dir: &Path) -> Result<SttProcess, String> {
        let script = helper_script(data_dir)?;
        let mut cmd = Command::new("powershell.exe");
        cmd.arg("-NoProfile")
            .arg("-NonInteractive")
            .arg("-ExecutionPolicy")
            .arg("Bypass")
            .arg("-File")
            .arg(&script)
            .arg("-Mode")
            .arg("stream")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = cmd.spawn().map_err(|e| {
            format!("Could not start Windows PowerShell for local speech recognition: {e}")
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Could not open the speech helper input.".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Could not read the speech helper output.".to_string())?;
        if let Some(stderr) = child.stderr.take() {
            let app_err = app.clone();
            tauri::async_runtime::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                let mut note = String::new();
                while let Ok(Some(line)) = lines.next_line().await {
                    note = line;
                }
                if !note.trim().is_empty() {
                    crate::logging::warn(
                        "stt",
                        format!(
                            "Windows speech helper: {}",
                            note.chars().take(200).collect::<String>()
                        ),
                    );
                    let _ = app_err.emit(
                        "voice:helper_stderr",
                        note.chars().take(500).collect::<String>(),
                    );
                }
            });
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let app_reader = app.clone();
        let shared = self.inner.clone();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            let mut saw_ready = false;
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim().trim_start_matches('\u{feff}');
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                let kind = value.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if kind == "ready" {
                    saw_ready = true;
                }
                let _ = app_reader.emit("voice:stt", value);
            }
            // The helper exited. Clear the handle so the next capture starts a fresh one.
            let mut guard = shared.lock().await;
            if guard.as_ref().map(|p| p.generation) == Some(generation) {
                *guard = None;
            }
            drop(guard);
            if !saw_ready {
                crate::logging::error(
                    "stt",
                    "The Windows speech helper stopped before it was ready",
                );
                let _ = app_reader.emit(
                    "voice:stt",
                    json!({
                        "type": "error",
                        "error": "The local speech helper stopped before it was ready. Local recognition needs Windows PowerShell 5.1 with System.Speech."
                    }),
                );
            }
            let _ = app_reader.emit("voice:stt", json!({ "type": "idle" }));
        });
        Ok(SttProcess {
            stdin,
            child,
            generation,
        })
    }

    async fn send(&self, command: &str) -> Result<(), String> {
        let mut guard = self.inner.lock().await;
        let Some(proc) = guard.as_mut() else {
            return Ok(());
        };
        proc.stdin
            .write_all(command.as_bytes())
            .await
            .map_err(|e| format!("Could not reach the speech helper: {e}"))?;
        proc.stdin
            .write_all(b"\n")
            .await
            .map_err(|e| format!("Could not reach the speech helper: {e}"))?;
        proc.stdin
            .flush()
            .await
            .map_err(|e| format!("Could not reach the speech helper: {e}"))?;
        Ok(())
    }

    /// Start a new local utterance. Spawns the warm helper on first use.
    /// `device_id` is a saved microphone endpoint ID; empty follows the Windows
    /// default, and a missing device falls back to the default in the helper.
    pub async fn start(
        &self,
        app: &AppHandle,
        data_dir: &Path,
        max_seconds: u32,
        silence_ms: u32,
        min_confidence: f32,
        device_id: &str,
    ) -> Result<(), String> {
        {
            let mut guard = self.inner.lock().await;
            if guard.is_none() {
                let proc = self.spawn_helper(app, data_dir).await?;
                *guard = Some(proc);
            }
        }
        let command = start_command(max_seconds, silence_ms, min_confidence, device_id);
        let result = self.send(&command).await;
        if result.is_err() {
            // Stale handle: drop it and retry once with a fresh helper.
            *self.inner.lock().await = None;
            let proc = self.spawn_helper(app, data_dir).await?;
            *self.inner.lock().await = Some(proc);
            self.send(&command).await?;
        }
        Ok(())
    }

    /// Finish the utterance. `cancel == false` is the hold-to-talk release:
    /// the helper waits briefly for a final result, then uses the last partial.
    pub async fn finish(&self, cancel: bool) {
        let _ = self.send(if cancel { "CANCEL" } else { "STOP" }).await;
    }

    pub async fn shutdown(&self) {
        let _ = self.send("QUIT").await;
    }

    /// Best-effort non-blocking stop for synchronous exit paths.
    pub fn shutdown_blocking(&self) {
        if let Ok(mut guard) = self.inner.try_lock() {
            if let Some(mut proc) = guard.take() {
                let _ = proc.child.start_kill();
            }
        }
    }
}

/// Build the line-protocol START command. The optional device ID is cleaned
/// so a saved value can never inject a second command or break the line.
fn start_command(
    max_seconds: u32,
    silence_ms: u32,
    min_confidence: f32,
    device_id: &str,
) -> String {
    let base = format!(
        "START {} {} {}",
        max_seconds.clamp(4, 60),
        silence_ms.clamp(300, 3000),
        min_confidence.clamp(0.0, 0.95)
    );
    let device = crate::voice::clean_device_id(device_id);
    if device.is_empty() {
        base
    } else {
        format!("{base} {device}")
    }
}

/// Parse one JSON line from the helper. Kept as a separate helper for tests.
pub fn parse_event_line(line: &str) -> Option<Value> {
    let trimmed = line.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return None;
    }
    let value: Value = serde_json::from_str(trimmed).ok()?;
    value.get("type")?.as_str()?;
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_command_carries_optional_microphone() {
        assert_eq!(start_command(15, 1200, 0.25, ""), "START 15 1200 0.25");
        assert_eq!(
            start_command(15, 1200, 0.25, "   \n\t "),
            "START 15 1200 0.25"
        );
        let endpoint = "{0.0.1.00000000}.{65216517-bd89-4001-a6ed-0f069f1203de}";
        assert_eq!(
            start_command(15, 1200, 0.25, &format!("  {endpoint}\r\n")),
            format!("START 15 1200 0.25 {endpoint}")
        );
        // Values are clamped the same way with or without a microphone.
        assert_eq!(start_command(1, 50, 2.0, "{dev}"), "START 4 300 0.95 {dev}");
    }

    #[test]
    fn parses_helper_event_lines() {
        let v = parse_event_line("{\"type\":\"partial\",\"text\":\"hello\"}\n").unwrap();
        assert_eq!(v["type"], "partial");
        assert_eq!(v["text"], "hello");
        assert!(parse_event_line("not json").is_none());
        assert!(parse_event_line("{\"text\":\"no type\"}").is_none());
        assert!(parse_event_line("\u{feff}{\"type\":\"ready\"}").is_some());
    }
}

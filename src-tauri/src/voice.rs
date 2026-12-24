//! Voice input and output.
//!
//! Speech recognition (STT) is Local Whisper (offline default via
//! `stt_engine.rs`) or an OpenAI-compatible endpoint. It never uses Windows
//! speech recognition. Speech output (TTS) is Gemini, an OpenAI-compatible
//! endpoint, or local Windows voices through a short PowerShell helper
//! (`System.Speech.Synthesis`). The optional OpenAI-compatible API key lives
//! in Windows Credential Manager (`secrets.rs`), never in settings.

use crate::models::{
    AudioInputDevice, AudioInputs, AudioOutputDevice, AudioOutputs, SpeechAudio, Transcript,
    VoiceInfo, VoiceStatus,
};
use crate::settings::Settings;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;

const VOICE_SCRIPT: &str = include_str!("../scripts/voice.ps1");

/// Write the embedded helper script into the app data folder and return its path.
fn ensure_script(data_dir: &Path) -> Result<PathBuf, String> {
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

fn parse_json_line(stdout: &str) -> Result<Value, String> {
    let cleaned = stdout.trim().trim_start_matches('\u{feff}');
    if let Ok(v) = serde_json::from_str::<Value>(cleaned) {
        return Ok(v);
    }
    for line in cleaned.lines().rev() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.starts_with('{') {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                return Ok(v);
            }
        }
    }
    Err("The voice helper returned an unreadable response.".into())
}

#[cfg(windows)]
async fn run_script(data_dir: &Path, args: &[String], timeout_secs: u64) -> Result<String, String> {
    use std::process::Stdio;
    use tokio::process::Command;

    let script = ensure_script(data_dir)?;
    let mut cmd = Command::new("powershell.exe");
    cmd.arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-File")
        .arg(&script)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .kill_on_drop(true);

    let child = cmd.spawn().map_err(|e| {
        format!("Could not start Windows PowerShell for local speech: {e}. Local voice needs Windows PowerShell 5.1.")
    })?;
    let output =
        match tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait_with_output())
            .await
        {
            Ok(Ok(out)) => out,
            Ok(Err(e)) => return Err(format!("The local speech helper failed: {e}")),
            Err(_) => return Err(
                "The local speech helper timed out. Try a shorter phrase or check your microphone."
                    .into(),
            ),
        };
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stdout.trim().is_empty() && !output.status.success() {
        return Err(if stderr.is_empty() {
            "The local speech helper stopped unexpectedly.".into()
        } else {
            format!(
                "The local speech helper failed: {}",
                stderr.chars().take(400).collect::<String>()
            )
        });
    }
    Ok(stdout)
}

#[cfg(not(windows))]
async fn run_script(
    _data_dir: &Path,
    _args: &[String],
    _timeout_secs: u64,
) -> Result<String, String> {
    Err("Local Windows voices are available on Windows only. Select the OpenAI-compatible text-to-speech provider in Voice settings to use cloud speech on this platform.".into())
}

fn arg(flag: &str, value: impl Into<String>) -> Vec<String> {
    vec![flag.to_string(), value.into()]
}

pub async fn list_voices(data_dir: &Path) -> Vec<VoiceInfo> {
    let args = arg("-Mode", "voices");
    let Ok(stdout) = run_script(data_dir, &args, 25).await else {
        return Vec::new();
    };
    let Ok(json) = parse_json_line(&stdout) else {
        return Vec::new();
    };
    let entries: Vec<Value> = match json.get("voices") {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Object(_)) => vec![json["voices"].clone()],
        _ => Vec::new(),
    };
    entries
        .into_iter()
        .filter_map(|v| {
            let name = v.get("name").and_then(|n| n.as_str())?.to_string();
            Some(VoiceInfo {
                name,
                culture: v
                    .get("culture")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string(),
                gender: v
                    .get("gender")
                    .and_then(|g| g.as_str())
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect()
}

fn audio_inputs_unavailable(detail: impl Into<String>) -> AudioInputs {
    AudioInputs {
        devices: Vec::new(),
        default_id: None,
        default_name: None,
        detail: Some(detail.into()),
    }
}

fn parse_audio_inputs(stdout: &str) -> Result<AudioInputs, String> {
    let json = parse_json_line(stdout)?;
    if json.get("ok").and_then(|b| b.as_bool()) != Some(true) {
        return Err(json
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("Windows did not list any microphones.")
            .to_string());
    }
    let mut devices = Vec::new();
    if let Some(entries) = json.get("devices").and_then(|d| d.as_array()) {
        for entry in entries {
            let id = entry
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let name = entry
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() || name.is_empty() {
                continue;
            }
            devices.push(AudioInputDevice {
                id,
                name,
                is_default: entry
                    .get("is_default")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            });
        }
    }
    let default_id = json
        .get("default_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| devices.iter().find(|d| d.is_default).map(|d| d.id.clone()));
    if let Some(id) = &default_id {
        for device in devices.iter_mut() {
            device.is_default = &device.id == id;
        }
    }
    let default_name = default_id
        .as_ref()
        .and_then(|id| devices.iter().find(|d| &d.id == id).map(|d| d.name.clone()));
    Ok(AudioInputs {
        devices,
        default_id,
        default_name,
        detail: None,
    })
}

/// List active Windows capture endpoints (microphones) with stable endpoint IDs,
/// friendly names and the current Windows default. Empty list with `detail` on
/// other platforms or when the helper cannot enumerate devices.
pub async fn list_audio_inputs(data_dir: &Path) -> AudioInputs {
    if !cfg!(windows) {
        return audio_inputs_unavailable(
            "Microphone selection is available on Windows only. Cloud speech records through the browser microphone instead.",
        );
    }
    let args = arg("-Mode", "mics");
    let stdout = match run_script(data_dir, &args, 25).await {
        Ok(s) => s,
        Err(e) => return audio_inputs_unavailable(e),
    };
    match parse_audio_inputs(&stdout) {
        Ok(inputs) => inputs,
        Err(e) => audio_inputs_unavailable(e),
    }
}

fn audio_outputs_unavailable(detail: impl Into<String>) -> AudioOutputs {
    AudioOutputs {
        devices: Vec::new(),
        default_id: None,
        default_name: None,
        detail: Some(detail.into()),
    }
}

fn parse_audio_outputs(stdout: &str) -> Result<AudioOutputs, String> {
    let json = parse_json_line(stdout)?;
    if json.get("ok").and_then(|b| b.as_bool()) != Some(true) {
        return Err(json
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("Windows did not list any speakers or headphones.")
            .to_string());
    }
    let mut devices = Vec::new();
    if let Some(entries) = json.get("devices").and_then(|d| d.as_array()) {
        for entry in entries {
            let id = entry
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let name = entry
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() || name.is_empty() {
                continue;
            }
            devices.push(AudioOutputDevice {
                id,
                name,
                is_default: entry
                    .get("is_default")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            });
        }
    }
    let default_id = json
        .get("default_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| devices.iter().find(|d| d.is_default).map(|d| d.id.clone()));
    if let Some(id) = &default_id {
        for device in devices.iter_mut() {
            device.is_default = &device.id == id;
        }
    }
    let default_name = default_id
        .as_ref()
        .and_then(|id| devices.iter().find(|d| &d.id == id).map(|d| d.name.clone()));
    Ok(AudioOutputs {
        devices,
        default_id,
        default_name,
        detail: None,
    })
}

/// List active Windows render endpoints (speakers and headphones) with stable
/// endpoint IDs, friendly names and the current Windows default output.
pub async fn list_audio_outputs(data_dir: &Path) -> AudioOutputs {
    if !cfg!(windows) {
        return audio_outputs_unavailable(
            "Output device selection is available on Windows only. The browser plays audio through the system default output.",
        );
    }
    let args = arg("-Mode", "outputs");
    let stdout = match run_script(data_dir, &args, 25).await {
        Ok(s) => s,
        Err(e) => return audio_outputs_unavailable(e),
    };
    match parse_audio_outputs(&stdout) {
        Ok(outputs) => outputs,
        Err(e) => audio_outputs_unavailable(e),
    }
}

/// Voice capabilities for the settings screen. `local_tts_available` reports
/// the Windows SAPI voices (TTS only); `local_stt_available` reports whether
/// the Local Whisper engine, VAD helper and selected model are fully installed.
pub async fn status(data_dir: &Path, settings: &Settings) -> VoiceStatus {
    let voices = if cfg!(windows) {
        list_voices(data_dir).await
    } else {
        Vec::new()
    };
    let (whisper_ready, _) =
        crate::stt_engine::local_readiness(data_dir, &settings.voice.stt_model);
    VoiceStatus {
        platform: std::env::consts::OS.to_string(),
        local_tts_available: cfg!(windows),
        local_stt_available: whisper_ready,
        voices,
        detail: if cfg!(windows) {
            None
        } else {
            Some("Local Windows voices and Local Whisper are available on Windows only. Cloud voice providers work on any platform once configured.".into())
        },
    }
}

fn clamp_speech_text(text: &str) -> String {
    let cleaned = text.trim();
    if cleaned.is_empty() {
        return String::new();
    }
    let max = 6000usize;
    if cleaned.chars().count() <= max {
        return cleaned.to_string();
    }
    let mut cut: String = cleaned.chars().take(max).collect();
    if let Some(pos) = cut.rfind(['.', '!', '?', '\n']) {
        if pos > max / 2 {
            cut.truncate(pos + 1);
        }
    }
    cut
}

pub async fn synthesize(
    data_dir: &Path,
    settings: &Settings,
    text: &str,
) -> Result<SpeechAudio, String> {
    let text = clamp_speech_text(text);
    if text.is_empty() {
        return Err("There is no text to speak.".into());
    }
    let v = &settings.voice;
    if !v.tts_enabled {
        return Err(
            "Text-to-speech is turned off. Turn it on in Voice settings to speak replies.".into(),
        );
    }
    match v.tts_provider.as_str() {
        "openai" => synthesize_openai(settings, &text).await,
        "gemini" => synthesize_gemini(settings, &text).await,
        _ => {
            if !cfg!(windows) {
                return Err("Local text-to-speech is available on Windows only. Choose the OpenAI-compatible provider in Voice settings to use cloud speech.".into());
            }
            let token = Uuid::new_v4();
            let text_path = std::env::temp_dir().join(format!("sollstice-speech-{token}.txt"));
            let wav_path = std::env::temp_dir().join(format!("sollstice-speech-{token}.wav"));
            std::fs::write(&text_path, text.as_bytes())
                .map_err(|e| format!("Could not prepare speech: {e}"))?;
            let mut args = arg("-Mode", "tts");
            args.extend(arg("-TextFile", text_path.to_string_lossy().to_string()));
            args.extend(arg("-OutFile", wav_path.to_string_lossy().to_string()));
            args.extend(arg("-VoiceName", v.voice_name.clone()));
            args.extend(arg("-Rate", v.rate.to_string()));
            args.extend(arg("-Volume", v.volume.to_string()));
            let result = run_script(data_dir, &args, 90).await;
            let _ = std::fs::remove_file(&text_path);
            let stdout = match result {
                Ok(s) => s,
                Err(e) => {
                    let _ = std::fs::remove_file(&wav_path);
                    return Err(e);
                }
            };
            if let Ok(json) = parse_json_line(&stdout) {
                if json.get("ok").and_then(|b| b.as_bool()) == Some(false) {
                    let _ = std::fs::remove_file(&wav_path);
                    return Err(json
                        .get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("Windows could not synthesise speech.")
                        .to_string());
                }
            }
            let bytes = match std::fs::read(&wav_path) {
                Ok(b) => b,
                Err(e) => {
                    let _ = std::fs::remove_file(&wav_path);
                    return Err(format!("Windows did not produce a speech file: {e}"));
                }
            };
            let _ = std::fs::remove_file(&wav_path);
            if bytes.len() <= 44 {
                return Err("Windows produced an empty speech file. Check that an installed voice is selected.".into());
            }
            Ok(SpeechAudio {
                audio_base64: STANDARD.encode(bytes),
                mime: "audio/wav".into(),
                provider: "windows".into(),
            })
        }
    }
}

fn openai_key_or_error(key: Option<String>) -> Result<String, String> {
    match key {
        Some(k) if !k.trim().is_empty() => Ok(k),
        _ => Err("Add an API key for the OpenAI-compatible speech provider in Voice settings, or choose a local provider.".into()),
    }
}

async fn synthesize_openai(settings: &Settings, text: &str) -> Result<SpeechAudio, String> {
    let v = &settings.voice;
    let key = openai_key_or_error(crate::secrets::openai_key()?)?;
    let url = format!("{}/audio/speech", v.openai_base_url.trim_end_matches('/'));
    let http = crate::ollama::build_http_client();
    let resp = http
        .post(&url)
        .bearer_auth(key.trim())
        .timeout(Duration::from_secs(90))
        .json(&serde_json::json!({
            "model": v.openai_tts_model,
            "input": text,
            "voice": v.openai_tts_voice,
            "response_format": "mp3",
            "speed": v.speed
        }))
        .send()
        .await
        .map_err(|e| format!("Could not reach the speech provider: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        let detail = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .and_then(|e| e.get("message").or(Some(e)))
                    .and_then(|m| m.as_str().map(str::to_string))
            })
            .unwrap_or_else(|| body.chars().take(200).collect());
        return Err(format!(
            "The speech provider refused the request (HTTP {status}): {detail}"
        ));
    }
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| "audio/mpeg".into());
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Could not read the speech audio: {e}"))?;
    if bytes.is_empty() {
        return Err("The speech provider returned empty audio.".into());
    }
    if bytes.len() > 25 * 1024 * 1024 {
        return Err("The speech provider returned an audio file that is too large.".into());
    }
    Ok(SpeechAudio {
        audio_base64: STANDARD.encode(&bytes),
        mime,
        provider: "openai".into(),
    })
}

// ---------------------------------------------------------------------------
// Google Gemini TTS
// ---------------------------------------------------------------------------
//
// Docs (December 2026): Gemini 3.8 Flash TTS (`gemini-3.8-flash-tts`) and
// Gemini 3.8 Flash-Lite TTS (`gemini-3.8-flash-lite-tts`) use the v1beta
// generateContent / streamGenerateContent endpoints. Single-speaker audio is
// requested with responseModalities ["AUDIO"], speechConfig.voiceConfig.voice,
// and an optional turn-level speech_metadata.style. Streaming returns headerless
// 24 kHz mono 16-bit little-endian PCM (AUDIO_L16) chunks. The 2.5 preview TTS
// models were shut down on 17 November 2026 and are not used.

use tauri::{AppHandle, Emitter};

/// Prebuilt Gemini 3.8 studio voices with their documented character.
pub const GEMINI_VOICES: [(&str, &str); 30] = [
    ("Zephyr", "Bright"),
    ("Puck", "Upbeat"),
    ("Charon", "Informative"),
    ("Kore", "Firm"),
    ("Fenrir", "Excitable"),
    ("Leda", "Youthful"),
    ("Orus", "Firm"),
    ("Aoede", "Breezy"),
    ("Callirrhoe", "Easy-going"),
    ("Autonoe", "Bright"),
    ("Enceladus", "Breathy"),
    ("Iapetus", "Clear"),
    ("Umbriel", "Easy-going"),
    ("Algieba", "Smooth"),
    ("Despina", "Smooth"),
    ("Erinome", "Clear"),
    ("Algenib", "Gravelly"),
    ("Rasalgethi", "Informative"),
    ("Laomedeia", "Upbeat"),
    ("Achernar", "Soft"),
    ("Alnilam", "Firm"),
    ("Schedar", "Even"),
    ("Gacrux", "Mature"),
    ("Pulcherrima", "Forward"),
    ("Achird", "Friendly"),
    ("Zubenelgenubi", "Casual"),
    ("Vindemiatrix", "Gentle"),
    ("Sadachbia", "Lively"),
    ("Sadaltager", "Knowledgeable"),
    ("Sulafat", "Warm"),
];

pub const GEMINI_SAMPLE_RATE: u32 = 24_000;

/// Base URL for the Gemini API. The environment override exists so local tests
/// can point Sollstice at a mock Gemini server.
pub fn gemini_base_url() -> String {
    std::env::var("SOLLSTICE_GEMINI_BASE_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://generativelanguage.googleapis.com".into())
}

fn pace_style(speed: f32) -> Option<&'static str> {
    if speed <= 0.8 {
        Some("speaking slowly")
    } else if speed >= 1.25 {
        Some("speaking rapidly")
    } else {
        None
    }
}

/// Delivery instructions sent with every Gemini TTS request. They keep the
/// voice clear and natural, ask for accurate technical pronunciation and
/// forbid adding or dropping words, which keeps audio consistent across turns.
const GEMINI_BASE_STYLE: &str = "clear natural delivery, accurate pronunciation of technical terms, read every word exactly as written and add no extra words";

/// Build the request body shared by unary and streaming Gemini TTS calls.
/// `streaming` requests headerless PCM; unary calls keep the default WAV output.
pub fn gemini_tts_body(v: &crate::settings::VoiceSettings, text: &str, streaming: bool) -> Value {
    // The baseline comes first so a user style can refine it, never remove it.
    let mut styles: Vec<String> = vec![GEMINI_BASE_STYLE.to_string()];
    let own = v.gemini_style.trim();
    if !own.is_empty() {
        styles.push(own.to_string());
    }
    if let Some(pace) = pace_style(v.speed) {
        let has_pace = own.to_ascii_lowercase().contains("speaking ");
        if !has_pace {
            styles.push(pace.to_string());
        }
    }
    let mut part = serde_json::Map::new();
    part.insert("text".into(), Value::String(text.to_string()));
    if !styles.is_empty() {
        part.insert(
            "speech_metadata".into(),
            serde_json::json!({ "style": styles.join(", ") }),
        );
    }
    let voice = if v.gemini_voice.trim().is_empty() {
        "Kore"
    } else {
        v.gemini_voice.trim()
    };
    let mut generation = serde_json::Map::new();
    generation.insert("responseModalities".into(), serde_json::json!(["AUDIO"]));
    generation.insert(
        "speechConfig".into(),
        serde_json::json!({ "voiceConfig": { "voice": voice } }),
    );
    if streaming {
        generation.insert(
            "responseFormat".into(),
            serde_json::json!({
                "audio": { "mimeType": "AUDIO_L16", "sampleRate": GEMINI_SAMPLE_RATE }
            }),
        );
    }
    serde_json::json!({
        "contents": [{ "role": "user", "parts": [Value::Object(part)] }],
        "generationConfig": Value::Object(generation),
    })
}

fn gemini_detail(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.get("error").and_then(|e| {
                e.get("message")
                    .and_then(|m| m.as_str())
                    .map(str::to_string)
            })
        })
        .unwrap_or_else(|| body.chars().take(240).collect());
    let lower = detail.to_ascii_lowercase();
    if lower.contains("api key not valid")
        || lower.contains("api_key_invalid")
        || status == 401
        || status == 403
    {
        return format!(
            "Gemini rejected the API key or the request (HTTP {status}). Check the key in Voice settings; create one at aistudio.google.com/api-keys. Details: {detail}"
        );
    }
    if lower.contains("not found") && lower.contains("model") {
        return format!(
            "Gemini does not offer this TTS model to your key (HTTP {status}). Pick another Gemini TTS model in Voice settings. Details: {detail}"
        );
    }
    if status == 429 {
        return "Gemini rate-limited the speech request (HTTP 429). Wait a moment and try again, or check your quota in Google AI Studio.".into();
    }
    format!("Gemini TTS refused the request (HTTP {status}): {detail}")
}

async fn gemini_unary(
    settings: &Settings,
    key: &str,
    text: &str,
) -> Result<(String, String), String> {
    gemini_unary_at(&gemini_base_url(), settings, key, text).await
}

async fn gemini_unary_at(
    base_url: &str,
    settings: &Settings,
    key: &str,
    text: &str,
) -> Result<(String, String), String> {
    let v = &settings.voice;
    let model = v.gemini_model.trim();
    if !crate::settings::GEMINI_MODELS.contains(&model) {
        return Err(
            "Choose a supported Gemini TTS model (Gemini 3.8 Flash TTS or Flash-Lite TTS) in Voice settings.".into(),
        );
    }
    let url = format!(
        "{}/v1beta/models/{}:generateContent",
        base_url.trim_end_matches('/'),
        model
    );
    let http = crate::ollama::build_http_client();
    let resp = http
        .post(&url)
        .header("x-goog-api-key", key)
        .header("content-type", "application/json")
        .timeout(Duration::from_secs(120))
        .json(&gemini_tts_body(v, text, false))
        .send()
        .await
        .map_err(|e| format!("Could not reach the Gemini API: {e}"))?;
    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Could not read the Gemini response: {e}"))?;
    if !status.is_success() {
        return Err(gemini_detail(status.as_u16(), &body));
    }
    let value: Value = serde_json::from_str(&body)
        .map_err(|_| "Gemini returned an unreadable response.".to_string())?;
    if let Some(err) = value.get("error") {
        return Err(gemini_detail(400, &err.to_string()));
    }
    let mut mime = String::new();
    let mut audio = String::new();
    if let Some(parts) = value
        .pointer("/candidates/0/content/parts")
        .and_then(|p| p.as_array())
    {
        for part in parts {
            if let Some(data) = part.pointer("/inlineData/data").and_then(|d| d.as_str()) {
                audio.push_str(data);
            }
            if let Some(m) = part
                .pointer("/inlineData/mimeType")
                .and_then(|m| m.as_str())
            {
                mime = m.to_string();
            }
        }
    }
    if audio.is_empty() {
        return Err("Gemini returned no audio. Try a shorter phrase or another voice.".into());
    }
    if mime.is_empty() {
        mime = "audio/wav".into();
    }
    // Unary requests default to WAV on Gemini 3.8 TTS models.
    if mime.contains("l16") || mime.contains("pcm") {
        if let Ok(pcm) = STANDARD.decode(&audio) {
            let wav = pcm16_to_wav(&pcm, GEMINI_SAMPLE_RATE);
            return Ok((STANDARD.encode(wav), "audio/wav".into()));
        }
    }
    Ok((audio, mime))
}

fn gemini_key_or_error(key: Option<String>) -> Result<String, String> {
    match key {
        Some(k) if !k.trim().is_empty() => Ok(k),
        _ => Err(
            "Add your Gemini API key in Voice settings to use Gemini text-to-speech, or switch to Local Windows voices or the OpenAI-compatible provider.".into(),
        ),
    }
}

async fn synthesize_gemini(settings: &Settings, text: &str) -> Result<SpeechAudio, String> {
    let key = gemini_key_or_error(crate::secrets::gemini_key()?)?;
    let (audio_base64, mime) = gemini_unary(settings, &key, text).await?;
    Ok(SpeechAudio {
        audio_base64,
        mime,
        provider: "gemini".into(),
    })
}

/// Wrap raw 16-bit little-endian mono PCM in a WAV container.
pub fn pcm16_to_wav(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let channels: u16 = 1;
    let bits: u16 = 16;
    let byte_rate = sample_rate * channels as u32 * bits as u32 / 8;
    let block_align = channels * bits / 8;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// Incremental parser for Server-Sent Events from `streamGenerateContent?alt=sse`.
#[derive(Default)]
pub struct SseDecoder {
    buffer: String,
    data_lines: Vec<String>,
}

impl SseDecoder {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buffer.push_str(&String::from_utf8_lossy(bytes));
        let mut events = Vec::new();
        while let Some(pos) = self.buffer.find('\n') {
            let line = self.buffer[..pos].trim_end_matches('\r').to_string();
            self.buffer.drain(..=pos);
            if line.is_empty() {
                if !self.data_lines.is_empty() {
                    events.push(self.data_lines.join("\n"));
                    self.data_lines.clear();
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("data:") {
                self.data_lines.push(rest.trim_start().to_string());
            }
        }
        events
    }

    pub fn finish(&mut self) -> Vec<String> {
        let mut events = Vec::new();
        let rest = self.buffer.trim().to_string();
        if let Some(data) = rest.strip_prefix("data:") {
            self.data_lines.push(data.trim_start().to_string());
        }
        if !self.data_lines.is_empty() {
            events.push(self.data_lines.join("\n"));
            self.data_lines.clear();
        }
        self.buffer.clear();
        events
    }
}

/// Extract decoded PCM bytes from one GenerateContentResponse chunk.
pub fn gemini_chunk_audio(value: &Value) -> Result<Vec<Vec<u8>>, String> {
    if let Some(err) = value.get("error") {
        return Err(gemini_detail(400, &err.to_string()));
    }
    let mut chunks = Vec::new();
    if let Some(parts) = value
        .pointer("/candidates/0/content/parts")
        .and_then(|p| p.as_array())
    {
        for part in parts {
            if let Some(data) = part.pointer("/inlineData/data").and_then(|d| d.as_str()) {
                if !data.is_empty() {
                    let pcm = STANDARD
                        .decode(data)
                        .map_err(|_| "Gemini returned invalid audio data.".to_string())?;
                    if !pcm.is_empty() {
                        chunks.push(pcm);
                    }
                }
            }
        }
    }
    Ok(chunks)
}

async fn wait_for_cancel(cancel: &std::sync::atomic::AtomicBool) {
    use std::sync::atomic::Ordering;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Stream Gemini TTS audio. Emits `tts:begin`, `tts:chunk` (base64 24 kHz mono
/// 16-bit PCM), and then `tts:done`, `tts:error` or `tts:cancelled`.
#[allow(clippy::too_many_arguments)]
pub async fn stream_gemini_speech(
    app: AppHandle,
    http: reqwest::Client,
    voice: crate::settings::VoiceSettings,
    api_key: String,
    text: String,
    utterance_id: String,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use futures_util::StreamExt;
    use std::sync::atomic::Ordering;

    let settings = Settings {
        voice,
        ..Settings::default()
    };
    let v = &settings.voice;
    let text = clamp_speech_text(&text);
    let model = v.gemini_model.trim().to_string();
    if text.is_empty() {
        let _ = app.emit(
            "tts:error",
            serde_json::json!({ "id": utterance_id, "error": "There is no text to speak." }),
        );
        return;
    }
    if !crate::settings::GEMINI_MODELS.contains(&model.as_str()) {
        let _ = app.emit(
            "tts:error",
            serde_json::json!({ "id": utterance_id, "error": "Choose a supported Gemini TTS model (Gemini 3.8 Flash TTS or Flash-Lite TTS) in Voice settings." }),
        );
        return;
    }
    let url = format!(
        "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
        gemini_base_url(),
        model
    );
    let _ = app.emit(
        "tts:begin",
        serde_json::json!({
            "id": utterance_id,
            "provider": "gemini",
            "sample_rate": GEMINI_SAMPLE_RATE,
            "mime": "audio/l16",
            "model": model,
        }),
    );

    let request = http
        .post(&url)
        .header("x-goog-api-key", api_key)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
        .timeout(Duration::from_secs(180))
        .json(&gemini_tts_body(v, &text, true))
        .send();

    let resp = tokio::select! {
        biased;
        _ = wait_for_cancel(&cancel) => {
            let _ = app.emit("tts:cancelled", serde_json::json!({ "id": utterance_id }));
            return;
        }
        r = request => r,
    };
    let resp = match resp {
        Ok(r) => r,
        Err(e) => {
            if cancel.load(Ordering::SeqCst) {
                let _ = app.emit("tts:cancelled", serde_json::json!({ "id": utterance_id }));
            } else {
                let _ = app.emit(
                    "tts:error",
                    serde_json::json!({ "id": utterance_id, "error": format!("Could not reach the Gemini API: {e}") }),
                );
            }
            return;
        }
    };

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let _ = app.emit(
            "tts:error",
            serde_json::json!({ "id": utterance_id, "error": gemini_detail(status.as_u16(), &body) }),
        );
        return;
    }

    let mut stream = resp.bytes_stream();
    let mut decoder = SseDecoder::default();
    let mut chunks_sent: u64 = 0;
    let mut bytes_sent: u64 = 0;
    let mut failure: Option<String> = None;
    let mut last_event_text = String::new();

    'outer: loop {
        let next = tokio::select! {
            biased;
            _ = wait_for_cancel(&cancel) => {
                let _ = app.emit("tts:cancelled", serde_json::json!({ "id": utterance_id }));
                return;
            }
            item = stream.next() => item,
        };
        let Some(item) = next else {
            break;
        };
        let bytes = match item {
            Ok(b) => b,
            Err(e) => {
                if cancel.load(Ordering::SeqCst) {
                    let _ = app.emit("tts:cancelled", serde_json::json!({ "id": utterance_id }));
                    return;
                }
                failure = Some(format!(
                    "The connection to Gemini was interrupted while speaking: {e}"
                ));
                break;
            }
        };
        for event in decoder.feed(&bytes) {
            if cancel.load(Ordering::SeqCst) {
                let _ = app.emit("tts:cancelled", serde_json::json!({ "id": utterance_id }));
                return;
            }
            match handle_gemini_sse_event(
                &app,
                &utterance_id,
                &event,
                &mut chunks_sent,
                &mut bytes_sent,
            ) {
                Ok(Some(text)) => last_event_text = text,
                Ok(None) => {}
                Err(e) => {
                    failure = Some(e);
                    break 'outer;
                }
            }
        }
    }
    if failure.is_none() {
        for event in decoder.finish() {
            match handle_gemini_sse_event(
                &app,
                &utterance_id,
                &event,
                &mut chunks_sent,
                &mut bytes_sent,
            ) {
                Ok(Some(text)) => last_event_text = text,
                Ok(None) => {}
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        }
    }
    if let Some(error) = failure {
        let _ = app.emit(
            "tts:error",
            serde_json::json!({ "id": utterance_id, "error": error }),
        );
        return;
    }
    if bytes_sent == 0 {
        let extra = if last_event_text.is_empty() {
            String::new()
        } else {
            format!(" Gemini said: {last_event_text}")
        };
        let _ = app.emit(
            "tts:error",
            serde_json::json!({
                "id": utterance_id,
                "error": format!("Gemini returned no audio.{extra} Try a shorter phrase or another voice.")
            }),
        );
        return;
    }
    let _ = app.emit(
        "tts:done",
        serde_json::json!({ "id": utterance_id, "chunks": chunks_sent, "bytes": bytes_sent }),
    );
}

/// Handle one SSE data payload. Returns an optional finish/refusal note.
fn handle_gemini_sse_event(
    app: &AppHandle,
    utterance_id: &str,
    event: &str,
    chunks_sent: &mut u64,
    bytes_sent: &mut u64,
) -> Result<Option<String>, String> {
    let value: Value = match serde_json::from_str(event) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    let audio = gemini_chunk_audio(&value)?;
    for pcm in audio {
        *chunks_sent += 1;
        *bytes_sent += pcm.len() as u64;
        let _ = app.emit(
            "tts:chunk",
            serde_json::json!({
                "id": utterance_id,
                "pcm": STANDARD.encode(&pcm),
                "seq": *chunks_sent,
            }),
        );
    }
    let note = value
        .pointer("/candidates/0/finishReason")
        .and_then(|f| f.as_str())
        .or_else(|| {
            value
                .pointer("/candidates/0/content/parts/0/text")
                .and_then(|t| t.as_str())
        })
        .map(|s| s.chars().take(200).collect::<String>());
    Ok(note)
}

fn extension_for_mime(mime: &str) -> &'static str {
    let m = mime.to_lowercase();
    if m.contains("wav") {
        "wav"
    } else if m.contains("ogg") {
        "ogg"
    } else if m.contains("mp4") || m.contains("m4a") || m.contains("aac") {
        "mp4"
    } else if m.contains("mpeg") || m.contains("mp3") {
        "mp3"
    } else {
        "webm"
    }
}

pub async fn transcribe_cloud(
    settings: &Settings,
    audio_base64: &str,
    mime: &str,
) -> Result<Transcript, String> {
    let v = &settings.voice;
    let key = openai_key_or_error(crate::secrets::openai_key()?)?;
    let bytes = STANDARD
        .decode(audio_base64)
        .map_err(|_| "The recorded audio could not be decoded.".to_string())?;
    if bytes.is_empty() {
        return Err(
            "The recording was empty. Hold the button a little longer and try again.".into(),
        );
    }
    if bytes.len() > 25 * 1024 * 1024 {
        return Err("That recording is too large (limit 25 MB).".into());
    }
    let url = format!(
        "{}/audio/transcriptions",
        v.openai_base_url.trim_end_matches('/')
    );
    let mime = if mime.trim().is_empty() {
        "audio/webm"
    } else {
        mime
    };
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(format!("speech.{}", extension_for_mime(mime)))
        .mime_str(mime)
        .map_err(|e| format!("Unsupported audio format: {e}"))?;
    // The OpenAI-compatible transcription endpoint accepts a `prompt` field as
    // a vocabulary hint, so the product name is spelled right from the start.
    let form = reqwest::multipart::Form::new()
        .text("model", v.openai_stt_model.clone())
        .text("prompt", crate::stt_engine::SPEECH_VOCAB_HINT)
        .part("file", part);
    let http = crate::ollama::build_http_client();
    let resp = http
        .post(&url)
        .bearer_auth(key.trim())
        .timeout(Duration::from_secs(120))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("Could not reach the speech provider: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        let detail = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .and_then(|e| e.get("message").or(Some(e)))
                    .and_then(|m| m.as_str().map(str::to_string))
            })
            .unwrap_or_else(|| body.chars().take(200).collect());
        return Err(format!(
            "The speech provider refused the recording (HTTP {status}): {detail}"
        ));
    }
    let value: Value = resp
        .json()
        .await
        .map_err(|e| format!("The speech provider returned an unreadable response: {e}"))?;
    let text = crate::stt_engine::correct_brand_words(
        value
            .get("text")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .trim(),
    );
    if text.is_empty() {
        return Err("No speech was recognised in the recording.".into());
    }
    Ok(Transcript {
        text,
        provider: "openai".into(),
        confidence: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_powershell_json_with_noise_and_bom() {
        let out = "WARNING: something\r\n{\"ok\":true,\"text\":\"hello\",\"confidence\":0.9}\r\n";
        let v = parse_json_line(out).unwrap();
        assert_eq!(v["text"], "hello");
        let v = parse_json_line("\u{feff}{\"ok\":true}").unwrap();
        assert_eq!(v["ok"], true);
    }

    #[test]
    fn clamps_long_speech_at_sentence_boundary() {
        let text = "This is a sentence. ".repeat(500);
        let out = clamp_speech_text(&text);
        assert!(out.chars().count() <= 6000);
        assert!(out.ends_with('.'));
    }

    #[test]
    fn audio_inputs_payload_maps_devices_and_default() {
        let payload = r#"{
            "ok": true,
            "default_id": "{0.0.1.00000000}.{default}",
            "devices": [
                { "id": "{0.0.1.00000000}.{default}", "name": "Microphone (Default USB)", "is_default": true },
                { "id": "{0.0.1.00000000}.{chosen}", "name": "Microphone (Chosen Wireless)", "is_default": false },
                { "id": "", "name": "Broken entry", "is_default": false }
            ]
        }"#;
        let inputs = parse_audio_inputs(payload).unwrap();
        assert_eq!(inputs.devices.len(), 2);
        assert_eq!(inputs.devices[0].name, "Microphone (Default USB)");
        assert!(inputs.devices[0].is_default);
        assert!(!inputs.devices[1].is_default);
        assert_eq!(
            inputs.default_id.as_deref(),
            Some("{0.0.1.00000000}.{default}")
        );
        assert_eq!(
            inputs.default_name.as_deref(),
            Some("Microphone (Default USB)")
        );
        assert!(inputs.detail.is_none());

        // A missing default_id still marks the entry flagged by Windows.
        let no_default_id = r#"{ "ok": true, "devices": [
            { "id": "{a}", "name": "Mic A", "is_default": false },
            { "id": "{b}", "name": "Mic B", "is_default": true }
        ] }"#;
        let inputs = parse_audio_inputs(no_default_id).unwrap();
        assert_eq!(inputs.default_id.as_deref(), Some("{b}"));
        assert_eq!(inputs.default_name.as_deref(), Some("Mic B"));
        assert!(!inputs.devices[0].is_default);
        assert!(inputs.devices[1].is_default);

        // Helper errors become a detail message instead of a hard failure.
        let err =
            parse_audio_inputs(r#"{ "ok": false, "error": "No audio service" }"#).unwrap_err();
        assert!(err.contains("No audio service"));
        let empty = audio_inputs_unavailable("test detail");
        assert!(empty.devices.is_empty());
        assert_eq!(empty.detail.as_deref(), Some("test detail"));
    }

    #[test]
    fn audio_outputs_payload_maps_devices_and_default() {
        let payload = r#"{
            "ok": true,
            "default_id": "{0.0.0.00000000}.{default}",
            "devices": [
                { "id": "{0.0.0.00000000}.{default}", "name": "Headphones (USB Mic)", "is_default": true },
                { "id": "{0.0.0.00000000}.{chosen}", "name": "FxSound Speakers (FxSound Audio Enhancer)", "is_default": false },
                { "id": "", "name": "Broken entry", "is_default": false }
            ]
        }"#;
        let outputs = parse_audio_outputs(payload).unwrap();
        assert_eq!(outputs.devices.len(), 2);
        assert_eq!(outputs.devices[0].name, "Headphones (USB Mic)");
        assert!(outputs.devices[0].is_default);
        assert!(!outputs.devices[1].is_default);
        assert_eq!(
            outputs.default_id.as_deref(),
            Some("{0.0.0.00000000}.{default}")
        );
        assert_eq!(
            outputs.default_name.as_deref(),
            Some("Headphones (USB Mic)")
        );
        let err =
            parse_audio_outputs(r#"{ "ok": false, "error": "No audio service" }"#).unwrap_err();
        assert!(err.contains("No audio service"));
        let empty = audio_outputs_unavailable("test detail");
        assert!(empty.devices.is_empty());
        assert_eq!(empty.detail.as_deref(), Some("test detail"));
    }

    #[test]
    fn mime_extensions_are_sensible() {
        assert_eq!(extension_for_mime("audio/webm;codecs=opus"), "webm");
        assert_eq!(extension_for_mime("audio/wav"), "wav");
        assert_eq!(extension_for_mime("audio/mpeg"), "mp3");
    }

    #[test]
    fn cloud_provider_requires_key() {
        // Speech provider keys live in Windows Credential Manager, so a real
        // key on the test machine must never make this unit test call a live
        // API. Check the missing-key helpers directly instead.
        let err = openai_key_or_error(None).unwrap_err();
        assert!(err.contains("API key"));
        assert!(openai_key_or_error(Some("   ".into())).is_err());
        assert_eq!(
            openai_key_or_error(Some("sk-test".into())).unwrap(),
            "sk-test"
        );
        let err = gemini_key_or_error(None).unwrap_err();
        assert!(
            err.to_lowercase().contains("gemini") && err.to_lowercase().contains("api key"),
            "unexpected error: {err}"
        );
        assert!(gemini_key_or_error(Some("   ".into())).is_err());
        assert_eq!(
            gemini_key_or_error(Some("test-key".into())).unwrap(),
            "test-key"
        );
    }

    #[test]
    fn tts_can_be_disabled_independently_of_dictation() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut s = Settings::default();
        s.voice.tts_enabled = false;
        assert!(s.voice.dictation_enabled);
        let err = rt
            .block_on(synthesize(Path::new("."), &s, "hello"))
            .unwrap_err();
        assert!(err.contains("turned off"));
    }

    #[test]
    fn gemini_body_uses_current_model_schema_and_audio_format() {
        let mut s = Settings::default();
        s.voice.gemini_voice = "Sulafat".into();
        s.voice.gemini_style = "warm and friendly".into();
        s.voice.speed = 1.5;
        let body = gemini_tts_body(&s.voice, "Hello there.", true);
        assert_eq!(
            body.pointer("/generationConfig/responseModalities/0")
                .and_then(|v| v.as_str()),
            Some("AUDIO")
        );
        assert_eq!(
            body.pointer("/generationConfig/speechConfig/voiceConfig/voice")
                .and_then(|v| v.as_str()),
            Some("Sulafat")
        );
        assert!(body
            .pointer("/generationConfig/speechConfig/prebuiltVoiceConfig")
            .is_none());
        assert_eq!(
            body.pointer("/generationConfig/responseFormat/audio/mimeType")
                .and_then(|v| v.as_str()),
            Some("AUDIO_L16")
        );
        assert_eq!(
            body.pointer("/generationConfig/responseFormat/audio/sampleRate")
                .and_then(|v| v.as_u64()),
            Some(24_000)
        );
        let style = body
            .pointer("/contents/0/parts/0/speech_metadata/style")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(style.contains(GEMINI_BASE_STYLE));
        assert!(style.contains("warm and friendly"));
        assert!(style.contains("speaking rapidly"));
        // Every request carries the baseline delivery hints, even without a
        // user style, so technical terms are read clearly and nothing is added.
        assert!(style.contains("accurate pronunciation of technical terms"));
        assert!(style.contains("add no extra words"));
        let plain = gemini_tts_body(&s.voice, "Hello.", true);
        let plain_style = plain
            .pointer("/contents/0/parts/0/speech_metadata/style")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(plain_style.starts_with("clear natural delivery"));
        assert_eq!(
            body.pointer("/contents/0/parts/0/text")
                .and_then(|v| v.as_str()),
            Some("Hello there.")
        );

        // Unary calls omit responseFormat so Gemini returns a complete WAV file.
        let unary = gemini_tts_body(&s.voice, "Hi", false);
        assert!(unary.pointer("/generationConfig/responseFormat").is_none());
    }

    #[test]
    fn gemini_models_are_current_not_deprecated() {
        for m in crate::settings::GEMINI_MODELS {
            assert!(m.starts_with("gemini-3.8-"), "{m}");
            assert!(!m.contains("2.5"), "{m} was shut down in November 2026");
        }
        assert_eq!(GEMINI_VOICES.len(), 30);
        assert!(GEMINI_VOICES.iter().any(|(n, _)| *n == "Kore"));
    }

    #[test]
    fn sse_decoder_handles_split_chunks_and_multiline_events() {
        let mut d = SseDecoder::default();
        let payload = "data: {\"a\":1}\n\ndata: {\"b\":\n";
        let ev = d.feed(payload.as_bytes());
        assert_eq!(ev, vec!["{\"a\":1}".to_string()]);
        // SSE multi-line data events repeat the `data:` prefix on each line.
        let ev = d.feed(b"data: 2}\r\n\r\n");
        assert_eq!(ev, vec!["{\"b\":\n2}".to_string()]);
        assert!(d.finish().is_empty());
    }

    #[test]
    fn sse_event_extracts_base64_pcm_and_errors() {
        let b64 = STANDARD.encode([1u8, 0, 2, 0]);
        let chunk = serde_json::json!({
            "candidates": [{ "content": { "parts": [{ "inlineData": { "mimeType": "audio/l16;rate=24000", "data": b64 } }] } }]
        });
        let out = gemini_chunk_audio(&chunk).unwrap();
        assert_eq!(out, vec![vec![1u8, 0, 2, 0]]);
        let err =
            gemini_chunk_audio(&serde_json::json!({ "error": { "message": "API key not valid" } }));
        assert!(err.unwrap_err().contains("rejected the API key"));
    }

    #[test]
    fn error_messages_are_actionable() {
        let key = gemini_detail(
            400,
            r#"{"error":{"message":"API key not valid. Please pass a valid API key."}}"#,
        );
        assert!(key.contains("aistudio.google.com/api-keys"));
        let quota = gemini_detail(429, "{}");
        assert!(quota.contains("rate-limited"));
        let missing = gemini_detail(
            404,
            r#"{"error":{"message":"models/foo is not found for API version v1beta"}}"#,
        );
        assert!(missing.contains("does not offer this TTS model"));
    }

    async fn mock_gemini(
        status: &'static str,
        body: String,
    ) -> (String, tokio::task::JoinHandle<String>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf: Vec<u8> = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut header_end: Option<usize> = None;
            let mut content_length = 0usize;
            loop {
                let n = sock.read(&mut tmp).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if header_end.is_none() {
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(p + 4);
                        let head = String::from_utf8_lossy(&buf[..p]).to_ascii_lowercase();
                        for line in head.lines() {
                            if let Some(v) = line.strip_prefix("content-length:") {
                                content_length = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
                if let Some(h) = header_end {
                    if buf.len() >= h + content_length {
                        break;
                    }
                }
            }
            let h = header_end.unwrap_or(buf.len());
            let request = format!(
                "{}\n\n{}",
                String::from_utf8_lossy(&buf[..h]),
                String::from_utf8_lossy(&buf[h..])
            );
            let response = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(response.as_bytes()).await;
            let _ = sock.shutdown().await;
            request
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn gemini_unary_round_trip_against_mock_server() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let wav_b64 = STANDARD.encode(b"RIFFmock-wav-bytes");
        let mock_body = serde_json::json!({
            "candidates": [{ "content": { "role": "model", "parts": [{ "inlineData": { "mimeType": "audio/wav", "data": wav_b64 } }] } }]
        })
        .to_string();
        rt.block_on(async {
            let (base, handle) = mock_gemini("200 OK", mock_body).await;
            let mut s = Settings::default();
            s.voice.gemini_model = "gemini-3.8-flash-tts".into();
            s.voice.gemini_voice = "Sulafat".into();
            let (audio, mime) = gemini_unary_at(&base, &s, "test-key-123", "Hello from the test.")
                .await
                .unwrap();
            assert_eq!(audio, wav_b64);
            assert_eq!(mime, "audio/wav");
            let req = handle.await.unwrap();
            let lower = req.to_ascii_lowercase();
            assert!(
                req.starts_with(
                    "POST /v1beta/models/gemini-3.8-flash-tts:generateContent HTTP/1.1"
                ),
                "{req}"
            );
            assert!(lower.contains("x-goog-api-key: test-key-123"), "{req}");
            assert!(req.contains("\"text\":\"Hello from the test.\""), "{req}");
            assert!(req.contains("\"voice\":\"Sulafat\""), "{req}");
            assert!(!req.contains("responseFormat"), "{req}");
        });
    }

    #[test]
    fn gemini_unary_maps_invalid_key_error() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let body = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}"#.to_string();
        rt.block_on(async {
            let (base, handle) = mock_gemini("400 Bad Request", body).await;
            let s = Settings::default();
            let err = gemini_unary_at(&base, &s, "AIza-invalid-key", "hi")
                .await
                .unwrap_err();
            assert!(err.contains("rejected the API key"), "{err}");
            assert!(err.contains("aistudio.google.com/api-keys"), "{err}");
            let req = handle.await.unwrap();
            assert!(req.contains("AIza-invalid-key"));
        });
    }

    #[test]
    fn pcm_is_wrapped_in_a_valid_wav_header() {
        let pcm = vec![0u8; 480];
        let wav = pcm16_to_wav(&pcm, 24_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 480);
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            24_000
        );
    }
}

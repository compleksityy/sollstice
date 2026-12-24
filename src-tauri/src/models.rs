//! Shared data types that cross the Rust <-> UI boundary.

use serde::{Deserialize, Serialize};
use serde_json::Value;

// ---------------------------------------------------------------------------
// Conversations and messages
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub message_count: i64,
    #[serde(default)]
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FunctionCall {
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolCall {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub function: FunctionCall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    /// One of: user, assistant, tool.
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default)]
    pub tool_name: Option<String>,
    #[serde(default)]
    pub meta: Value,
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// Memory and action log
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Memory {
    pub id: String,
    pub content: String,
    pub category: String,
    pub source: String,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionRecord {
    pub id: String,
    pub kind: String,
    pub summary: String,
    pub approved: bool,
    pub source: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DataStats {
    pub conversations: i64,
    pub messages: i64,
    pub memories: i64,
    pub actions: i64,
    pub database_bytes: u64,
    pub data_dir: String,
}

// ---------------------------------------------------------------------------
// Ollama
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaModel {
    pub name: String,
    pub size: u64,
    pub modified_at: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub parameter_size: String,
    #[serde(default)]
    pub quantization: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub supports_vision: bool,
    #[serde(default)]
    pub supports_tools: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaStatus {
    pub connected: bool,
    pub url: String,
    pub version: Option<String>,
    pub models: Vec<OllamaModel>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelInfo {
    pub capabilities: Vec<String>,
    pub context_length: Option<u64>,
    pub supports_tools: bool,
    pub supports_vision: bool,
}

// ---------------------------------------------------------------------------
// Computer use
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CursorPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ActiveWindow {
    pub title: String,
    pub app: String,
    pub pid: u32,
}

/// One visible top-level window, used for open-application awareness.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OpenWindow {
    pub title: String,
    pub app: String,
    pub pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MonitorInfo {
    pub name: String,
    /// Virtual-screen origin of the monitor in physical pixels. It is negative
    /// for a monitor placed left of or above the primary display.
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenCapture {
    /// PNG data URL for the UI preview (downscaled when large).
    pub preview: String,
    pub width: u32,
    pub height: u32,
    pub monitor_name: String,
    pub scale_factor: f64,
    pub active_window: ActiveWindow,
    pub monitors: Vec<MonitorInfo>,
    pub cursor: CursorPosition,
    pub captured_at: String,
    /// Virtual-screen origin of the captured monitor in physical pixels.
    #[serde(default)]
    pub monitor_x: i32,
    #[serde(default)]
    pub monitor_y: i32,
    /// Full-resolution PNG base64. Only kept in memory and never sent to the UI.
    #[serde(skip)]
    pub full_png_base64: String,
}

/// Result of one automatic screen observation during continuous conversation.
/// Screenshots are never stored: only this short text summary is kept in
/// memory and in the conversation context.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScreenObservation {
    /// False when the picture matches the previous check (no new capture work).
    pub changed: bool,
    /// Short text summary of what is visible (also used as context).
    pub summary: String,
    /// Local vision-model description of the screen, when one was made.
    pub description: String,
    pub active_app: String,
    pub active_title: String,
    pub pointer_x: i32,
    pub pointer_y: i32,
    pub width: u32,
    pub height: u32,
    pub monitor_name: String,
    pub captured_at: String,
    #[serde(default)]
    pub elements_count: usize,
    /// True when a Windows security or sign-in screen was in front and nothing
    /// was captured or read.
    #[serde(default)]
    pub skipped: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenAnalysis {
    pub answer: String,
    pub model: String,
    pub duration_ms: u64,
    pub capture: ScreenCapture,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResult {
    pub ok: bool,
    pub summary: String,
    pub output: String,
    #[serde(default)]
    pub denied: bool,
}

// ---------------------------------------------------------------------------
// Voice
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub name: String,
    pub culture: String,
    pub gender: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeechAudio {
    pub audio_base64: String,
    pub mime: String,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transcript {
    pub text: String,
    pub provider: String,
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceStatus {
    pub platform: String,
    pub local_tts_available: bool,
    pub local_stt_available: bool,
    pub voices: Vec<VoiceInfo>,
    pub detail: Option<String>,
}

/// One active Windows capture endpoint (microphone) with its stable Core Audio
/// endpoint ID, friendly name and whether Windows currently treats it as default.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioInputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Microphones available for voice input, plus the current Windows default.
/// `detail` explains why the list is empty (non-Windows platform or helper error).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioInputs {
    pub devices: Vec<AudioInputDevice>,
    pub default_id: Option<String>,
    pub default_name: Option<String>,
    pub detail: Option<String>,
}

/// One active Windows render endpoint (speakers or headphones) with its stable
/// Core Audio endpoint ID, friendly name and whether Windows treats it as default.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Speakers and headphones available for speech output, plus the Windows default.
/// `detail` explains why the list is empty (non-Windows platform or helper error).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioOutputs {
    pub devices: Vec<AudioOutputDevice>,
    pub default_id: Option<String>,
    pub default_name: Option<String>,
    pub detail: Option<String>,
}

/// One speech-recognition model Sollstice can run locally with whisper.cpp.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttModelInfo {
    pub id: String,
    pub label: String,
    pub description: String,
    /// Expected download size in bytes.
    pub size_bytes: u64,
    /// True when the model file is complete on disk.
    pub installed: bool,
    /// True when this is the model selected in Voice settings.
    pub selected: bool,
}

/// State of the local Whisper speech engine (binary, VAD helper, models and
/// the warm transcription server).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttEngineStatus {
    /// True when the whisper.cpp binaries are installed.
    pub engine_installed: bool,
    /// True when the NVIDIA CUDA build of the engine is installed.
    pub cuda_installed: bool,
    /// Version label of the bundled whisper.cpp build.
    pub engine_version: String,
    /// True when a warm transcription server is running.
    pub server_running: bool,
    /// True when the warm server is using the CUDA build.
    pub gpu_accelerated: bool,
    /// Model id selected in Voice settings.
    pub selected_model: String,
    /// True when the Silero VAD helper model is installed.
    pub vad_installed: bool,
    pub models: Vec<SttModelInfo>,
    /// Short explanation for the UI (for example what is not installed yet).
    pub detail: Option<String>,
}

// ---------------------------------------------------------------------------
// Dynamic Island overlay
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IslandMonitor {
    pub index: usize,
    pub name: String,
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub scale_factor: f64,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayGeometry {
    pub view: String,
    /// Physical pixel rectangle on the Windows desktop (virtual-screen coordinates).
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Logical size of the island window (CSS pixels inside the overlay).
    pub logical_width: f64,
    pub logical_height: f64,
    pub scale_factor: f64,
    pub monitor: String,
    pub monitor_width: i32,
    pub monitor_height: i32,
    pub monitor_x: i32,
    pub monitor_y: i32,
    pub visible: bool,
}

//! Persistent application settings.
//!
//! Settings live in `<app data>/settings.json`. API keys never live here: the
//! Gemini key, the OpenAI-compatible speech provider key and the optional cloud
//! AI key are kept in Windows Credential Manager (see `secrets.rs`). A key left
//! in an older settings file is moved to Credential Manager and removed on load.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub general: GeneralSettings,
    pub ai: AiSettings,
    pub privacy: PrivacySettings,
    pub voice: VoiceSettings,
    pub shortcuts: ShortcutSettings,
    pub overlay: OverlaySettings,
    pub memory: MemorySettings,
    pub tools: ToolSettings,
    pub plugins: PluginSettings,
    pub mobile: MobileSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    pub display_name: String,
    /// "dark", "light" or "system".
    pub theme: String,
    pub onboarding_complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub ollama_url: String,
    pub model: String,
    /// Model used to describe screenshots when the chat model has no vision.
    /// Empty means "try the chat model".
    pub vision_model: String,
    /// Small local model for background jobs such as automatic memory
    /// extraction. Empty means "use the chat model".
    pub utility_model: String,
    /// "ollama" (local, on this PC) or "openai" (optional OpenAI-compatible
    /// cloud provider; requires an API key and internet access).
    pub provider: String,
    pub cloud_base_url: String,
    pub cloud_model: String,
    /// Cloud only, off by default: send saved memories to the cloud provider.
    pub cloud_share_memory: bool,
    /// Cloud only, off by default: send desktop context (active app, window
    /// title, open apps) to the cloud provider.
    pub cloud_share_context: bool,
    /// Collect local desktop context (active app, window title, open apps) and
    /// give it to the model. Nothing is sent to a cloud provider unless
    /// `cloud_share_context` is also on.
    pub context_enabled: bool,
    pub context_include_apps: bool,
    /// Opt-in: read visible interface elements with Windows UI Automation.
    pub context_include_elements: bool,
    pub temperature: f32,
    pub num_ctx: u32,
    pub max_steps: u32,
    pub stream: bool,
    pub tool_calling: bool,
    pub system_prompt: String,
}

/// Long-term memory behaviour. Conversation text is never saved wholesale;
/// background extraction keeps only durable facts the user stated.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MemorySettings {
    /// Master switch: when off, no memories are recalled or saved.
    pub enabled: bool,
    /// Extract durable facts automatically after a reply (local model only).
    pub auto_extract: bool,
    /// Maximum memories injected into one model prompt.
    pub max_injected: u32,
    /// Count which applications the user switches to (names only, local).
    pub track_app_usage: bool,
}

/// Additional tool permissions. Dangerous tools stay behind an approval even
/// when enabled here.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolSettings {
    /// Allow `run_command` (always asks for approval, shows the exact command).
    pub terminal_enabled: bool,
    /// Allow `run_code` (always asks for approval, shows the exact snippet).
    pub code_execution_enabled: bool,
}

/// Installed plugins and MCP servers. This file never holds MCP tokens: they
/// live in Windows Credential Manager (`secrets.rs`). Plugin settings are
/// stored as plain JSON and are only meant for non-secret options.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginSettings {
    /// Per-plugin state keyed by plugin id.
    pub plugins: BTreeMap<String, PluginState>,
    pub mcp_servers: Vec<McpServerConfig>,
}

/// User decisions for one installed plugin. A plugin process starts only when
/// it is enabled and every permission its manifest asks for is approved.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginState {
    pub enabled: bool,
    /// Permissions the user approved (subset of the known permission names).
    pub approved_permissions: Vec<String>,
    /// Values for fields the plugin exposes through its settings schema.
    pub settings: BTreeMap<String, Value>,
    /// Tool names the user turned off for this plugin.
    pub disabled_tools: Vec<String>,
}

/// One configured MCP server. `transport` is `"stdio"` (local child process)
/// or `"http"` (Streamable HTTP). The optional token is stored separately in
/// Windows Credential Manager under `mcp_<id>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub url: String,
    pub enabled: bool,
    /// Request header that carries the token (for example `Authorization`).
    pub auth_header: String,
    /// Skip approval only for tools the server marks `readOnlyHint: true`.
    pub trust_read_only: bool,
    /// Tool names the user turned off for this server.
    pub disabled_tools: Vec<String>,
}

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            transport: "stdio".into(),
            command: String::new(),
            args: Vec::new(),
            url: String::new(),
            enabled: false,
            auth_header: "Authorization".into(),
            trust_read_only: false,
            disabled_tools: Vec::new(),
        }
    }
}

fn valid_extension_id(id: &str) -> bool {
    let count = id.chars().count();
    (2..=20).contains(&count)
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn valid_tool_name_len(name: &str) -> bool {
    let count = name.chars().count();
    (1..=64).contains(&count)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacySettings {
    /// Master switch for screen capture. Capture is always an explicit action.
    pub allow_screen_capture: bool,
    /// If true, keep Sollstice's own windows out of the screenshot when
    /// Sollstice is the focused window, so the screen behind it is captured.
    /// (The key name is kept from when the window was hidden for the capture.)
    pub hide_window_on_capture: bool,
    /// If true, screenshot pixels are stored in the conversation database.
    pub save_screenshots: bool,
    pub confirm_clicks: bool,
    pub confirm_typing: bool,
    pub confirm_launch: bool,
    pub confirm_files: bool,
    /// Auto-Allow Permissions: when true, the approval gate approves routine,
    /// non-destructive requests (reading a home-folder file, creating a
    /// folder, opening a registered application, opening an http(s) link)
    /// without a dialog. Writes, deletion, desktop input, clipboard, window
    /// changes, terminal, code, untrusted programs and every plugin or MCP
    /// tool still ask. Stored in settings.json, so the choice survives a
    /// restart. Default off.
    pub auto_allow_permissions: bool,
    /// Continuous screen observation: while continuous conversation is on,
    /// Sollstice looks at the screen when it changes and uses what it sees as
    /// context. Off by default; stops when continuous mode ends. Stored in
    /// settings.json, so the choice survives a restart.
    pub observe_screen_continuous: bool,
    /// Seconds between automatic screen checks during continuous observation.
    /// One of `OBSERVE_INTERVALS`; `sanitize` snaps any other value to the
    /// nearest allowed interval.
    pub observe_interval_secs: u32,
}

/// Allowed automatic screen-observation intervals, in seconds. The Settings
/// page offers exactly this list.
pub const OBSERVE_INTERVALS: [u32; 6] = [2, 3, 5, 10, 15, 30];

/// Snap any interval to the nearest allowed value so the UI and the backend
/// always agree.
pub fn snap_observe_interval(secs: u32) -> u32 {
    OBSERVE_INTERVALS
        .iter()
        .copied()
        .min_by_key(|allowed| allowed.abs_diff(secs))
        .unwrap_or(5)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceSettings {
    /// "local" (local Whisper engine, offline default) or "openai"
    /// (OpenAI-compatible endpoint). Older files that name the removed Windows
    /// speech provider are migrated to "local".
    pub stt_provider: String,
    /// Speech-recognition model for the selected provider. Local Whisper:
    /// "large-v3-turbo" (best accuracy) or "small" (lighter). The OpenAI STT
    /// model has its own field (`openai_stt_model`).
    pub stt_model: String,
    /// "local" is not a TTS provider: "windows" (offline SAPI), "openai" or
    /// "gemini".
    pub tts_provider: String,
    /// Master switch for spoken output. Independent of dictation.
    pub tts_enabled: bool,
    /// Master switch for microphone input. Independent of text-to-speech.
    pub dictation_enabled: bool,
    /// Windows Core Audio endpoint ID of the chosen microphone. Empty follows
    /// the Windows default input. A missing device falls back to the default
    /// without clearing this preference.
    pub input_device_id: String,
    /// Windows Core Audio endpoint ID of the chosen speakers or headphones for
    /// every TTS provider. Empty follows the Windows default output. A missing
    /// device falls back to the default without clearing this preference.
    pub output_device_id: String,
    pub voice_name: String,
    /// Windows SAPI rate, -10..10.
    pub rate: i32,
    /// Speaking speed for cloud TTS, 0.5..2.0.
    pub speed: f32,
    /// Output volume for every TTS provider, 0..100.
    pub volume: u32,
    pub auto_speak: bool,
    /// Voice-only conversation: replies are spoken and the island stays compact.
    pub voice_only_mode: bool,
    pub wake_word_enabled: bool,
    pub wake_word: String,
    pub wake_auto_send: bool,
    /// Voice activity detection: silence before an utterance is finished.
    pub vad_silence_ms: u32,
    /// Hard cap for one spoken utterance, in seconds.
    pub vad_max_seconds: u32,
    /// Gemini TTS model. Defaults to the quality-first Gemini 3.8 Flash TTS;
    /// Flash-Lite stays selectable for lower latency.
    pub gemini_model: String,
    pub gemini_voice: String,
    /// Optional short style hint (turn-level acting/pacing).
    pub gemini_style: String,
    /// Base URL of the optional OpenAI-compatible speech provider. Its API key
    /// lives only in Windows Credential Manager (`secrets.rs`).
    pub openai_base_url: String,
    pub openai_tts_model: String,
    pub openai_tts_voice: String,
    pub openai_stt_model: String,
}

/// System-wide shortcuts. Empty string disables a shortcut.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutSettings {
    /// Modifier-only chord held to dictate. Release to submit.
    pub hold_to_talk: String,
    /// Modifier-only chord tapped to start or stop continuous conversation.
    pub continuous_conversation: String,
    pub open_island: String,
    pub interrupt: String,
    pub toggle_mic: String,
    pub stop_task: String,
    pub open_history: String,
}

/// Floating Dynamic Island overlay.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    pub enabled: bool,
    /// "top-center", "top-left", "top-right", "bottom-center", "bottom-left", "bottom-right".
    pub position: String,
    /// "primary" or a monitor name from the monitor list.
    pub monitor: String,
    /// "compact", "standard" or "large".
    pub size: String,
    /// Window opacity, 40..100 (%).
    pub opacity: u32,
    /// "full", "subtle" or "off".
    pub animations: String,
    pub always_on_top: bool,
    pub auto_collapse: bool,
    /// Seconds of inactivity before an expanded island collapses.
    pub auto_collapse_seconds: u32,
    /// Launch Sollstice when the user signs in to Windows.
    pub launch_at_startup: bool,
    /// "island" (floating island only) or "full" (also open the main window).
    pub startup_view: String,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            display_name: String::new(),
            theme: "dark".into(),
            onboarding_complete: false,
        }
    }
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            ollama_url: "http://127.0.0.1:11434".into(),
            model: String::new(),
            vision_model: String::new(),
            utility_model: String::new(),
            provider: "ollama".into(),
            cloud_base_url: "https://api.openai.com/v1".into(),
            cloud_model: String::new(),
            cloud_share_memory: false,
            cloud_share_context: false,
            context_enabled: true,
            context_include_apps: true,
            context_include_elements: false,
            temperature: 0.6,
            num_ctx: 8192,
            max_steps: 8,
            stream: true,
            tool_calling: true,
            system_prompt: String::new(),
        }
    }
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            allow_screen_capture: true,
            hide_window_on_capture: true,
            save_screenshots: false,
            confirm_clicks: true,
            confirm_typing: true,
            confirm_launch: true,
            confirm_files: true,
            auto_allow_permissions: false,
            observe_screen_continuous: false,
            observe_interval_secs: 5,
        }
    }
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            stt_provider: "local".into(),
            stt_model: "large-v3-turbo".into(),
            tts_provider: "windows".into(),
            tts_enabled: true,
            dictation_enabled: true,
            input_device_id: String::new(),
            output_device_id: String::new(),
            voice_name: String::new(),
            rate: 0,
            speed: 1.0,
            volume: 100,
            auto_speak: false,
            voice_only_mode: false,
            wake_word_enabled: false,
            wake_word: "hey sollstice".into(),
            wake_auto_send: false,
            vad_silence_ms: 1200,
            vad_max_seconds: 15,
            gemini_model: "gemini-3.8-flash-tts".into(),
            gemini_voice: "Kore".into(),
            gemini_style: String::new(),
            openai_base_url: "https://api.openai.com/v1".into(),
            openai_tts_model: "gpt-4o-mini-tts".into(),
            openai_tts_voice: "alloy".into(),
            openai_stt_model: "whisper-1".into(),
        }
    }
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            hold_to_talk: "Ctrl+Alt".into(),
            continuous_conversation: "Ctrl+Win".into(),
            open_island: "Ctrl+Alt+Space".into(),
            interrupt: "Ctrl+Alt+X".into(),
            // Ctrl+Alt+M inserts a comment in Word and PowerPoint, so Sollstice uses
            // a four-key chord that common apps leave alone.
            toggle_mic: "Ctrl+Alt+Shift+M".into(),
            // Ctrl+Alt+S splits the window in Word, stops playback in OneNote
            // and runs "Save all" in Edge DevTools; use a safer chord.
            stop_task: "Ctrl+Alt+Shift+S".into(),
            open_history: "Ctrl+Alt+H".into(),
        }
    }
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            position: "top-center".into(),
            monitor: "primary".into(),
            size: "standard".into(),
            opacity: 96,
            animations: "full".into(),
            always_on_top: true,
            auto_collapse: true,
            auto_collapse_seconds: 8,
            launch_at_startup: false,
            startup_view: "island".into(),
        }
    }
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_extract: true,
            max_injected: 12,
            track_app_usage: true,
        }
    }
}

/// Mobile Access: the private HTTPS-less LAN/Tailscale API that the iPhone
/// companion app connects to. Off by default; never bound to a public address.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MobileSettings {
    pub enabled: bool,
    /// TCP port on the private Tailscale (or chosen local) address.
    pub port: u16,
    /// "tailscale" (preferred), "localhost" or "custom" (a private IP).
    pub bind_mode: String,
    /// Private IP used when bind_mode is "custom".
    pub bind_addr: String,
}

impl Default for MobileSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 48321,
            bind_mode: "tailscale".into(),
            bind_addr: String::new(),
        }
    }
}

pub const GEMINI_MODELS: [&str; 2] = ["gemini-3.8-flash-tts", "gemini-3.8-flash-lite-tts"];

impl Settings {
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("settings.json")
    }

    pub fn load(data_dir: &Path) -> Self {
        let path = Self::path(data_dir);
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(_) => return Settings::default(),
        };
        let mut value: Value = match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(err) => {
                crate::logging::warn(
                    "settings",
                    format!("settings.json is invalid; using defaults: {err}"),
                );
                return Settings::default();
            }
        };
        // Legacy fields are stripped from memory by serde; rewrite the file so
        // the old plaintext key field and removed settings disappear from disk
        // even when the saved key was empty.
        let legacy_fields = value.pointer("/voice/openai_api_key").is_some()
            || value.pointer("/voice/vad_confidence").is_some();
        let legacy_key = take_legacy_openai_key(&mut value);
        let legacy_stt = value
            .pointer("/voice/stt_provider")
            .and_then(Value::as_str)
            .map(|p| !["local", "openai"].contains(&p))
            .unwrap_or(false);
        let mut settings: Settings = match serde_json::from_value(value) {
            Ok(settings) => settings,
            Err(err) => {
                crate::logging::warn(
                    "settings",
                    format!("settings.json could not be read; using defaults: {err}"),
                );
                return Settings::default();
            }
        };
        settings.sanitize();
        let mut rewrite = legacy_stt || legacy_fields;
        if let Some(key) = legacy_key {
            rewrite = true;
            match crate::secrets::adopt_legacy_openai_key(&key) {
                Ok(true) => crate::logging::info(
                    "settings",
                    "Moved the OpenAI-compatible speech API key from settings.json to Windows Credential Manager",
                ),
                Ok(false) => crate::logging::info(
                    "settings",
                    "Removed a legacy speech API key from settings.json; a key is already saved in Windows Credential Manager",
                ),
                Err(e) => crate::logging::warn(
                    "settings",
                    format!("Removed a legacy speech API key from settings.json but could not save it in Windows Credential Manager: {e}. Enter the key again in Voice settings."),
                ),
            }
        }
        if rewrite {
            if let Err(e) = settings.save(data_dir) {
                crate::logging::warn(
                    "settings",
                    format!("Could not save the migrated settings file: {e}"),
                );
            }
        }
        settings
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(data_dir).map_err(|e| format!("Could not create data folder: {e}"))?;
        let path = Self::path(data_dir);
        let tmp = data_dir.join("settings.json.tmp");
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp, json).map_err(|e| format!("Could not write settings: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| format!("Could not save settings: {e}"))
    }

    /// Keep values inside safe ranges and normalise URLs.
    pub fn sanitize(&mut self) {
        if !["tailscale", "localhost", "custom"].contains(&self.mobile.bind_mode.as_str()) {
            self.mobile.bind_mode = "tailscale".into();
        }
        self.mobile.port = if self.mobile.port < 1024 {
            48321
        } else {
            self.mobile.port
        };
        self.mobile.bind_addr = self.mobile.bind_addr.trim().chars().take(64).collect();
        self.privacy.observe_interval_secs =
            snap_observe_interval(self.privacy.observe_interval_secs);
        self.ai.ollama_url = self.ai.ollama_url.trim().trim_end_matches('/').to_string();
        if self.ai.ollama_url.is_empty() {
            self.ai.ollama_url = "http://127.0.0.1:11434".into();
        }
        if !["ollama", "openai"].contains(&self.ai.provider.as_str()) {
            self.ai.provider = "ollama".into();
        }
        self.ai.cloud_base_url = self
            .ai
            .cloud_base_url
            .trim()
            .trim_end_matches('/')
            .to_string();
        if self.ai.cloud_base_url.is_empty() {
            self.ai.cloud_base_url = "https://api.openai.com/v1".into();
        }
        self.ai.cloud_model = self.ai.cloud_model.trim().chars().take(120).collect();
        self.ai.utility_model = self.ai.utility_model.trim().chars().take(120).collect();
        self.memory.max_injected = self.memory.max_injected.clamp(2, 30);
        self.ai.temperature = self.ai.temperature.clamp(0.0, 2.0);
        self.ai.num_ctx = self.ai.num_ctx.clamp(1024, 131_072);
        self.ai.max_steps = self.ai.max_steps.clamp(1, 20);
        if !["dark", "light", "system"].contains(&self.general.theme.as_str()) {
            self.general.theme = "dark".into();
        }
        // Speech recognition is Local Whisper (offline default) or an
        // OpenAI-compatible endpoint. Older builds also saved the removed
        // Windows speech provider; migrate that value to Local Whisper.
        if !["local", "openai"].contains(&self.voice.stt_provider.as_str()) {
            self.voice.stt_provider = "local".into();
        }
        // Endpoint IDs are opaque strings; strip control characters so they
        // stay safe for the line-based voice helper, trim and cap the length.
        let clean_endpoint = |raw: &str| -> String {
            raw.chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .chars()
                .take(256)
                .collect()
        };
        self.voice.input_device_id = clean_endpoint(&self.voice.input_device_id);
        self.voice.output_device_id = clean_endpoint(&self.voice.output_device_id);
        // Only the bundled local Whisper models are accepted here; the
        // OpenAI-compatible model name lives in `openai_stt_model`.
        if !["large-v3-turbo", "small"].contains(&self.voice.stt_model.as_str()) {
            self.voice.stt_model = "large-v3-turbo".into();
        }
        self.voice.openai_stt_model = self
            .voice
            .openai_stt_model
            .trim()
            .chars()
            .take(80)
            .collect();
        if self.voice.openai_stt_model.is_empty() {
            self.voice.openai_stt_model = "whisper-1".into();
        }
        self.voice.openai_tts_model = self
            .voice
            .openai_tts_model
            .trim()
            .chars()
            .take(80)
            .collect();
        if self.voice.openai_tts_model.is_empty() {
            self.voice.openai_tts_model = "gpt-4o-mini-tts".into();
        }
        self.voice.openai_tts_voice = self
            .voice
            .openai_tts_voice
            .trim()
            .chars()
            .take(60)
            .collect();
        if self.voice.openai_tts_voice.is_empty() {
            self.voice.openai_tts_voice = "alloy".into();
        }
        if !["windows", "openai", "gemini"].contains(&self.voice.tts_provider.as_str()) {
            self.voice.tts_provider = "windows".into();
        }
        self.voice.rate = self.voice.rate.clamp(-10, 10);
        self.voice.speed = if self.voice.speed.is_finite() {
            self.voice.speed.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.voice.volume = self.voice.volume.clamp(0, 100);
        self.voice.wake_word = self.voice.wake_word.trim().to_lowercase();
        // Saved settings from the earlier brand keep their default wake word
        // spelled the old way; upgrade it without touching a custom phrase.
        if self.voice.wake_word == "hey sitem" || self.voice.wake_word == "hey solstice" {
            self.voice.wake_word = "hey sollstice".into();
        }
        if self.voice.wake_word.is_empty() {
            self.voice.wake_word = "hey sollstice".into();
        }
        self.voice.vad_silence_ms = self.voice.vad_silence_ms.clamp(300, 3000);
        self.voice.vad_max_seconds = self.voice.vad_max_seconds.clamp(4, 60);
        if !GEMINI_MODELS.contains(&self.voice.gemini_model.as_str()) {
            self.voice.gemini_model = "gemini-3.8-flash-tts".into();
        }
        if self.voice.gemini_voice.trim().is_empty() {
            self.voice.gemini_voice = "Kore".into();
        }
        self.voice.gemini_voice = self.voice.gemini_voice.trim().to_string();
        self.voice.gemini_style = self
            .voice
            .gemini_style
            .trim()
            .chars()
            .take(160)
            .collect::<String>();
        self.voice.openai_base_url = self
            .voice
            .openai_base_url
            .trim()
            .trim_end_matches('/')
            .to_string();
        if self.voice.openai_base_url.is_empty() {
            self.voice.openai_base_url = "https://api.openai.com/v1".into();
        }

        // Shortcuts: trim only. Invalid or conflicting shortcuts are kept so the
        // settings UI can show the problem and the user can choose a new chord.
        let sc = &mut self.shortcuts;
        sc.hold_to_talk = sc.hold_to_talk.trim().to_string();
        sc.continuous_conversation = sc.continuous_conversation.trim().to_string();
        sc.open_island = sc.open_island.trim().to_string();
        sc.interrupt = sc.interrupt.trim().to_string();
        sc.toggle_mic = sc.toggle_mic.trim().to_string();
        sc.stop_task = sc.stop_task.trim().to_string();
        sc.open_history = sc.open_history.trim().to_string();

        // Overlay.
        let ov = &mut self.overlay;
        if ![
            "top-center",
            "top-left",
            "top-right",
            "bottom-center",
            "bottom-left",
            "bottom-right",
            "center",
        ]
        .contains(&ov.position.as_str())
        {
            ov.position = "top-center".into();
        }
        if ov.monitor.trim().is_empty() {
            ov.monitor = "primary".into();
        }
        ov.monitor = ov.monitor.trim().to_string();
        if !["compact", "standard", "large"].contains(&ov.size.as_str()) {
            ov.size = "standard".into();
        }
        ov.opacity = ov.opacity.clamp(40, 100);
        if !["full", "subtle", "off"].contains(&ov.animations.as_str()) {
            ov.animations = "full".into();
        }
        ov.auto_collapse_seconds = ov.auto_collapse_seconds.clamp(3, 60);
        if !["island", "full"].contains(&ov.startup_view.as_str()) {
            ov.startup_view = "island".into();
        }

        // Plugins and MCP servers.
        let ps = &mut self.plugins;
        ps.plugins.retain(|id, _| valid_extension_id(id));
        for state in ps.plugins.values_mut() {
            state.approved_permissions.retain(|p| {
                matches!(
                    p.as_str(),
                    "context.read" | "network" | "files" | "system" | "clipboard"
                )
            });
            state.approved_permissions.sort();
            state.approved_permissions.dedup();
            state
                .disabled_tools
                .retain(|tool| valid_tool_name_len(tool));
            state.disabled_tools.sort();
            state.disabled_tools.dedup();
            state.settings.retain(|key, value| {
                let count = key.chars().count();
                (1..=40).contains(&count)
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                    && matches!(
                        value,
                        Value::String(_) | Value::Bool(_) | Value::Number(_) | Value::Null
                    )
            });
            while state.settings.len() > 50 {
                if let Some(last) = state.settings.keys().next_back().cloned() {
                    state.settings.remove(&last);
                } else {
                    break;
                }
            }
            for value in state.settings.values_mut() {
                if let Value::String(text) = value {
                    if text.chars().count() > 2000 {
                        *text = text.chars().take(2000).collect();
                    }
                }
            }
        }
        let mut seen_servers: std::collections::HashSet<String> = std::collections::HashSet::new();
        ps.mcp_servers.retain_mut(|server| {
            server.id = server.id.trim().to_string();
            if !valid_extension_id(&server.id) || !seen_servers.insert(server.id.clone()) {
                return false;
            }
            server.name = server.name.trim().chars().take(60).collect();
            if server.name.is_empty() {
                server.name = server.id.clone();
            }
            if !["stdio", "http"].contains(&server.transport.as_str()) {
                server.transport = "stdio".into();
            }
            server.command = server.command.trim().chars().take(200).collect();
            server.args = server
                .args
                .iter()
                .map(|a| a.trim().chars().take(200).collect::<String>())
                .filter(|a| !a.is_empty())
                .take(20)
                .collect();
            server.url = server.url.trim().chars().take(500).collect();
            server.auth_header = server.auth_header.trim().chars().take(60).collect();
            if server.auth_header.is_empty()
                || !server
                    .auth_header
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                server.auth_header = "Authorization".into();
            }
            server
                .disabled_tools
                .retain(|tool| valid_tool_name_len(tool));
            server.disabled_tools.sort();
            server.disabled_tools.dedup();
            true
        });
        ps.mcp_servers.truncate(20);
    }

    /// A settings copy safe to export or show in shared logs. API keys are no
    /// longer part of settings at all; this stays as the single redaction point
    /// for future secret fields.
    pub fn redacted(&self) -> Settings {
        self.clone()
    }
}

/// Remove a legacy plaintext speech API key from a settings document and
/// return it so `Settings::load` can move it to Windows Credential Manager.
pub(crate) fn take_legacy_openai_key(value: &mut Value) -> Option<String> {
    let voice = value.get_mut("voice")?.as_object_mut()?;
    let key = voice.remove("openai_api_key")?;
    key.as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_default_wake_word_is_migrated() {
        let mut s = Settings::default();
        s.voice.wake_word = "Hey Sitem".into();
        s.sanitize();
        assert_eq!(s.voice.wake_word, "hey sollstice");
        s.voice.wake_word = "hey solstice".into();
        s.sanitize();
        assert_eq!(s.voice.wake_word, "hey sollstice");
        // A custom wake phrase that only contains the name is left alone.
        s.voice.wake_word = "ok sollstice".into();
        s.sanitize();
        assert_eq!(s.voice.wake_word, "ok sollstice");
        s.voice.wake_word = "  ".into();
        s.sanitize();
        assert_eq!(s.voice.wake_word, "hey sollstice");
    }

    #[test]
    fn legacy_settings_file_loads_and_migrates_the_wake_word() {
        let dir = std::env::temp_dir().join(format!(
            "sollstice-settings-migrate-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // Settings saved by the earlier brand: old wake word, real values and
        // the removed Windows speech provider value.
        let saved = serde_json::json!({
            "general": { "theme": "light", "onboarding_complete": true },
            "voice": { "wake_word": "hey sitem", "tts_provider": "windows", "stt_provider": "windows", "stt_model": "small" },
            "ai": { "model": "custom-model:7b" }
        });
        std::fs::write(dir.join("settings.json"), saved.to_string()).unwrap();
        let s = Settings::load(&dir);
        assert!(s.general.onboarding_complete);
        assert_eq!(s.general.theme, "light");
        assert_eq!(s.ai.model, "custom-model:7b");
        assert_eq!(s.voice.stt_model, "small");
        assert_eq!(s.voice.wake_word, "hey sollstice");
        assert_eq!(s.voice.stt_provider, "local");
        // The migration is written back, so the settings file no longer names
        // the removed provider.
        let migrated = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(
            migrated.contains("\"stt_provider\": \"local\""),
            "{migrated}"
        );
        assert!(
            !migrated.contains("\"stt_provider\": \"windows\""),
            "{migrated}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn defaults_are_private_and_local() {
        let s = Settings::default();
        assert!(s.privacy.confirm_clicks);
        assert!(s.privacy.confirm_typing);
        assert!(s.privacy.confirm_files);
        assert!(!s.privacy.auto_allow_permissions);
        assert!(!s.privacy.save_screenshots);
        assert_eq!(s.ai.ollama_url, "http://127.0.0.1:11434");
        assert_eq!(s.voice.wake_word, "hey sollstice");
        assert!(s.voice.tts_enabled);
        assert!(s.voice.dictation_enabled);
        assert_eq!(s.voice.tts_provider, "windows");
        assert_eq!(s.voice.gemini_model, "gemini-3.8-flash-tts");
        assert_eq!(s.voice.stt_provider, "local");
        assert_eq!(s.voice.stt_model, "large-v3-turbo");
        assert!(s.voice.input_device_id.is_empty());
        assert!(s.voice.output_device_id.is_empty());
        // 1.2 s lets a natural pause between sentences stay in one utterance.
        assert_eq!(s.voice.vad_silence_ms, 1200);
        assert_eq!(s.overlay.position, "top-center");
        assert_eq!(s.overlay.animations, "full");
        assert_eq!(s.ai.provider, "ollama");
        assert!(!s.ai.cloud_share_memory);
        assert!(!s.ai.cloud_share_context);
        assert!(s.ai.context_enabled);
        assert!(s.memory.enabled);
        assert!(s.memory.auto_extract);
        assert_eq!(s.memory.max_injected, 12);
        assert!(!s.tools.terminal_enabled);
        assert!(!s.tools.code_execution_enabled);
        assert!(s.plugins.plugins.is_empty());
        assert!(s.plugins.mcp_servers.is_empty());
    }

    #[test]
    fn screen_observation_is_off_by_default_and_intervals_snap_to_the_ui_list() {
        let mut s = Settings::default();
        assert!(!s.privacy.observe_screen_continuous);
        assert_eq!(s.privacy.observe_interval_secs, 5);
        assert!(OBSERVE_INTERVALS.contains(&s.privacy.observe_interval_secs));
        for (input, expected) in [
            (0, 2),
            (1, 2),
            (2, 2),
            (4, 3),
            (7, 5),
            (12, 10),
            (20, 15),
            (60, 30),
            (500, 30),
        ] {
            s.privacy.observe_interval_secs = input;
            s.sanitize();
            assert_eq!(s.privacy.observe_interval_secs, expected, "input {input}");
            assert!(OBSERVE_INTERVALS.contains(&s.privacy.observe_interval_secs));
        }
        // Old settings files without the new keys load with observation off.
        let parsed: Settings =
            serde_json::from_str("{\"privacy\":{\"allow_screen_capture\":true}}")
                .expect("partial settings must load");
        assert!(!parsed.privacy.observe_screen_continuous);
        assert_eq!(parsed.privacy.observe_interval_secs, 5);
        // The choice survives save and load.
        let dir = std::env::temp_dir().join(format!(
            "sollstice-settings-observe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut saved = Settings::default();
        saved.privacy.observe_screen_continuous = true;
        saved.privacy.observe_interval_secs = 10;
        saved.save(&dir).unwrap();
        let loaded = Settings::load(&dir);
        assert!(loaded.privacy.observe_screen_continuous);
        assert_eq!(loaded.privacy.observe_interval_secs, 10);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_allow_survives_a_restart_and_old_files_default_to_off() {
        let dir = std::env::temp_dir().join(format!(
            "sollstice-settings-auto-allow-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Settings::default();
        assert!(!s.privacy.auto_allow_permissions);
        s.privacy.auto_allow_permissions = true;
        s.save(&dir).unwrap();
        let loaded = Settings::load(&dir);
        assert!(loaded.privacy.auto_allow_permissions);
        // A settings.json written before this key existed keeps it off.
        let saved = serde_json::json!({
            "privacy": { "confirm_files": true, "confirm_clicks": true, "confirm_typing": true, "confirm_launch": true }
        });
        std::fs::write(dir.join("settings.json"), saved.to_string()).unwrap();
        let old = Settings::load(&dir);
        assert!(!old.privacy.auto_allow_permissions);
        assert!(old.privacy.confirm_files);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plugin_settings_are_sanitised() {
        let mut s = Settings::default();
        s.plugins
            .plugins
            .insert("Good-Id".into(), PluginState::default());
        s.plugins.plugins.insert(
            "good-id".into(),
            PluginState {
                enabled: true,
                approved_permissions: vec!["files".into(), "root".into(), "files".into()],
                settings: BTreeMap::from([
                    ("tag".to_string(), Value::String("x".repeat(2500))),
                    ("list".to_string(), Value::Array(vec![])),
                    ("bad key".to_string(), Value::Bool(true)),
                    ("flag".to_string(), Value::Bool(true)),
                ]),
                disabled_tools: vec!["ok_tool".into(), "bad tool!".into()],
            },
        );
        s.plugins.mcp_servers.push(McpServerConfig {
            id: "ok-server".into(),
            name: "  ".into(),
            transport: "carrier-pigeon".into(),
            command: "  node ".into(),
            args: vec![" a ".into(), "".into()],
            url: " https://example.test/mcp ".into(),
            enabled: true,
            auth_header: "Bad Header!".into(),
            trust_read_only: true,
            disabled_tools: vec!["t".into(), "bad tool!".into()],
        });
        s.plugins.mcp_servers.push(McpServerConfig {
            id: "ok-server".into(),
            ..Default::default()
        });
        s.plugins.mcp_servers.push(McpServerConfig {
            id: "../escape".into(),
            ..Default::default()
        });
        s.sanitize();
        assert!(!s.plugins.plugins.contains_key("Good-Id"));
        let state = &s.plugins.plugins["good-id"];
        assert_eq!(state.approved_permissions, vec!["files".to_string()]);
        assert_eq!(state.disabled_tools, vec!["ok_tool".to_string()]);
        assert_eq!(state.settings["tag"], Value::String("x".repeat(2000)));
        assert!(!state.settings.contains_key("list"));
        assert!(!state.settings.contains_key("bad key"));
        assert_eq!(state.settings["flag"], Value::Bool(true));
        assert_eq!(s.plugins.mcp_servers.len(), 1);
        let server = &s.plugins.mcp_servers[0];
        assert_eq!(server.id, "ok-server");
        assert_eq!(server.name, "ok-server");
        assert_eq!(server.transport, "stdio");
        assert_eq!(server.command, "node");
        assert_eq!(server.args, vec!["a".to_string()]);
        assert_eq!(server.auth_header, "Authorization");
        assert_eq!(server.disabled_tools, vec!["t".to_string()]);
        assert!(server.trust_read_only);
    }

    #[test]
    fn sanitize_clamps_values() {
        let mut s = Settings::default();
        s.ai.temperature = 99.0;
        s.ai.num_ctx = 10;
        s.ai.max_steps = 500;
        s.general.theme = "neon".into();
        s.voice.rate = 99;
        s.voice.speed = 9.0;
        s.voice.volume = 900;
        s.voice.vad_silence_ms = 50;
        s.voice.vad_max_seconds = 3;
        s.voice.stt_provider = "windows".into();
        s.voice.gemini_model = "gemini-2.5-flash-preview-tts".into();
        s.overlay.position = "middle".into();
        s.overlay.opacity = 5;
        s.overlay.animations = "warp".into();
        s.overlay.size = "huge".into();
        s.overlay.auto_collapse_seconds = 1;
        s.overlay.startup_view = "explode".into();
        s.sanitize();
        assert_eq!(s.ai.temperature, 2.0);
        assert_eq!(s.ai.num_ctx, 1024);
        assert_eq!(s.ai.max_steps, 20);
        assert_eq!(s.general.theme, "dark");
        assert_eq!(s.voice.rate, 10);
        assert_eq!(s.voice.speed, 2.0);
        assert_eq!(s.voice.volume, 100);
        assert_eq!(s.voice.vad_silence_ms, 300);
        assert_eq!(s.voice.vad_max_seconds, 4);
        assert_eq!(s.voice.stt_provider, "local");
        assert_eq!(s.voice.gemini_model, "gemini-3.8-flash-tts");
        assert_eq!(s.overlay.position, "top-center");
        assert_eq!(s.overlay.opacity, 40);
        assert_eq!(s.overlay.animations, "full");
        assert_eq!(s.overlay.size, "standard");
        assert_eq!(s.overlay.auto_collapse_seconds, 3);
        assert_eq!(s.overlay.startup_view, "island");
    }

    #[test]
    fn input_device_id_is_optional_and_sanitised() {
        let mut s = Settings::default();
        assert!(s.voice.input_device_id.is_empty());
        s.voice.input_device_id =
            "  {0.0.1.00000000}.{65216517-bd89-4001-a6ed-0f069f1203de}\n\t ".into();
        s.sanitize();
        assert_eq!(
            s.voice.input_device_id,
            "{0.0.1.00000000}.{65216517-bd89-4001-a6ed-0f069f1203de}"
        );
        s.voice.input_device_id = format!("  {}  ", "x".repeat(400));
        s.voice.output_device_id =
            "  {0.0.0.00000000}.{39e97d61-5614-4eb1-af19-00af0dc548bd}\n\t ".into();
        s.sanitize();
        assert_eq!(s.voice.input_device_id.chars().count(), 256);
        assert_eq!(
            s.voice.output_device_id,
            "{0.0.0.00000000}.{39e97d61-5614-4eb1-af19-00af0dc548bd}"
        );
        // Old settings files without the key follow the Windows default.
        let old: Settings = serde_json::from_str("{\"voice\":{\"auto_speak\":true}}").unwrap();
        assert!(old.voice.input_device_id.is_empty());
        assert!(old.voice.output_device_id.is_empty());
        // A saved choice survives load and sanitise.
        let saved: Settings = serde_json::from_str(
            "{\"voice\":{\"input_device_id\":\"{0.0.1.00000000}.{abc}\",\"output_device_id\":\"{0.0.0.00000000}.{xyz}\"}}",
        )
        .unwrap();
        assert_eq!(saved.voice.input_device_id, "{0.0.1.00000000}.{abc}");
        assert_eq!(saved.voice.output_device_id, "{0.0.0.00000000}.{xyz}");
    }

    #[test]
    fn deprecated_tts_models_are_replaced() {
        let mut s = Settings::default();
        s.voice.gemini_model = "gemini-2.5-flash-preview-tts".into();
        s.sanitize();
        assert_eq!(s.voice.gemini_model, "gemini-3.8-flash-tts");
        assert_eq!(s.voice.tts_provider, "windows");
        s.voice.tts_provider = "gemini".into();
        s.sanitize();
        assert_eq!(s.voice.tts_provider, "gemini");
    }

    #[test]
    fn legacy_speech_key_is_removed_from_settings_documents() {
        let mut doc = serde_json::json!({
            "voice": { "openai_api_key": " sk-legacy ", "openai_base_url": "https://example.test/v1" }
        });
        assert_eq!(
            take_legacy_openai_key(&mut doc).as_deref(),
            Some("sk-legacy")
        );
        assert!(doc.pointer("/voice/openai_api_key").is_none());
        assert_eq!(
            doc.pointer("/voice/openai_base_url")
                .and_then(Value::as_str),
            Some("https://example.test/v1")
        );
        assert!(take_legacy_openai_key(&mut doc).is_none());
        let mut empty = serde_json::json!({ "voice": { "openai_api_key": "   " } });
        assert!(take_legacy_openai_key(&mut empty).is_none());
        assert!(empty.pointer("/voice/openai_api_key").is_none());
    }

    #[test]
    fn legacy_fields_are_removed_from_the_settings_file_on_load() {
        let dir = std::env::temp_dir().join(format!(
            "sollstice-settings-legacy-strip-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("settings.json"),
            r#"{"voice":{"stt_provider":"windows","stt_model":"small","vad_confidence":0.4,"openai_api_key":""}}"#,
        )
        .unwrap();
        let loaded = Settings::load(&dir);
        assert_eq!(loaded.voice.stt_provider, "local");
        let raw = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(raw.contains("\"stt_provider\": \"local\""), "{raw}");
        assert!(!raw.contains("api_key"), "{raw}");
        assert!(!raw.contains("vad_confidence"), "{raw}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_settings_never_contain_an_api_key() {
        let dir = std::env::temp_dir().join(format!(
            "sollstice-settings-no-key-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Settings::default();
        s.voice.openai_base_url = "https://example.test/v1".into();
        s.save(&dir).unwrap();
        let raw = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(!raw.contains("api_key"), "{raw}");
        let loaded = Settings::load(&dir);
        assert_eq!(loaded.voice.openai_base_url, "https://example.test/v1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_settings_without_new_fields_still_load() {
        let old =
            r#"{"shortcuts":{"push_to_talk":"Control+Alt+Space"},"voice":{"auto_speak":true}}"#;
        let mut s: Settings = serde_json::from_str(old).unwrap();
        s.sanitize();
        assert_eq!(s.shortcuts.hold_to_talk, "Ctrl+Alt");
        assert_eq!(s.shortcuts.continuous_conversation, "Ctrl+Win");
        assert!(s.voice.auto_speak);
        assert!(s.voice.tts_enabled);
        assert!(s.overlay.enabled);
    }
}

//! Self-diagnostics: explain what is wrong and how to fix it.
//!
//! Everything here runs only when the user presses "Run diagnostics" in
//! Settings. Nothing polls in the background. Checks are grouped by subsystem,
//! each one reports `ok`, `warn`, `error` or `off` with a plain explanation and
//! a suggested fix, and each says whether it is local to this PC or needs the
//! internet.

use crate::db::ErrorEntry;
use crate::ollama;
use crate::plugins::PluginsStatus;
use crate::settings::Settings;
use crate::tools::ToolSpec;
use crate::{cloud, secrets, shortcuts, voice, AppState};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DiagCheck {
    pub id: String,
    /// "App", "AI", "Voice", "Desktop", "Tools" or "Memory".
    pub group: String,
    pub title: String,
    /// "ok", "warn", "error" or "off".
    pub status: String,
    pub detail: String,
    pub fix: Option<String>,
    /// "local" (this PC), "cloud" (needs internet) or "cloud-optional".
    pub scope: String,
}

/// One tool line in the diagnostics report: a built-in tool or a tool from a
/// connected plugin or MCP server.
#[derive(Debug, Clone, Serialize)]
pub struct DiagTool {
    pub name: String,
    pub group: String,
    pub description: String,
    /// "none", "policy", "auto" or "always".
    pub approval: String,
    pub enabled: bool,
    pub note: Option<String>,
}

impl DiagTool {
    fn builtin(spec: ToolSpec, settings: &Settings) -> Self {
        // While Auto-Allow Permissions is on, a policy tool that the gate may
        // approve by itself is shown as "auto" with the limit in its note.
        let auto_label = if settings.privacy.auto_allow_permissions && spec.approval == "policy" {
            crate::tools::auto_allow_label(spec.name)
        } else {
            None
        };
        let approval = if auto_label.is_some() {
            "auto"
        } else {
            spec.approval
        };
        let note = match (auto_label, spec.note) {
            (Some(label), Some(extra)) => Some(format!("{label} · {extra}")),
            (Some(label), None) => Some(label.to_string()),
            (None, Some(extra)) => Some(extra.to_string()),
            (None, None) => None,
        };
        Self {
            name: spec.name.into(),
            group: spec.group.into(),
            description: spec.description.into(),
            approval: approval.into(),
            enabled: spec.enabled,
            note,
        }
    }

    fn from_extension(ext: &crate::plugins::ExtTool) -> Self {
        let (group, note) = if ext.source == "plugin" {
            (
                format!("Plugin · {}", ext.source_name),
                "Separate process; permissions are managed on the Plugins page".to_string(),
            )
        } else {
            (
                format!("MCP · {}", ext.source_name),
                "MCP tool; results go to the AI model".to_string(),
            )
        };
        Self {
            name: ext.name.clone(),
            group,
            description: ext.description.clone(),
            approval: ext.approval.clone(),
            enabled: true,
            note: Some(note),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsReport {
    pub generated_at: String,
    /// "ok", "warn" or "error".
    pub overall: String,
    pub checks: Vec<DiagCheck>,
    pub recent_errors: Vec<ErrorEntry>,
    pub tools: Vec<DiagTool>,
    pub local_services: Vec<String>,
    pub cloud_services: Vec<String>,
}

/// Summary check for installed plugins and configured MCP servers. Off when
/// nothing is installed, ok when everything enabled is connected, warn when a
/// plugin or server reports an error.
fn plugins_check(status: &PluginsStatus) -> DiagCheck {
    let installed = status.plugins.len();
    let servers = status.mcp_servers.len();
    if installed == 0 && servers == 0 {
        return check(
            "plugins",
            "Plugins",
            "Plugins and MCP servers",
            "off",
            "No plugins or MCP servers are installed. Built-in tools work without them.",
            Some("Add the example plugin or example MCP server on the Plugins page to try extensions."),
            "local",
        );
    }
    let connected_plugins = status.plugins.iter().filter(|p| p.connected).count();
    let connected_servers = status.mcp_servers.iter().filter(|s| s.connected).count();
    let detail = format!(
        "{installed} plugin(s) installed, {connected_plugins} connected; {servers} MCP server(s) configured, {connected_servers} connected. {} plugin tool(s) and {} MCP tool(s) offered to the model.",
        status.plugin_tools_available, status.mcp_tools_available
    );
    let mut problems: Vec<String> = Vec::new();
    for plugin in &status.plugins {
        if let Some(error) = &plugin.error {
            let short: String = error.chars().take(140).collect();
            problems.push(format!("{}: {short}", plugin.name));
        }
    }
    for server in &status.mcp_servers {
        if let Some(error) = &server.error {
            let short: String = error.chars().take(140).collect();
            problems.push(format!("{}: {short}", server.name));
        }
    }
    if problems.is_empty() {
        check(
            "plugins",
            "Plugins",
            "Plugins and MCP servers",
            "ok",
            detail,
            None,
            "local",
        )
    } else {
        let shown = problems.into_iter().take(3).collect::<Vec<_>>().join(" · ");
        check(
            "plugins",
            "Plugins",
            "Plugins and MCP servers",
            "warn",
            format!("{detail} Problem(s): {shown}"),
            Some("Open the Plugins page to read the error and reconnect, or check the plugin or MCP server settings."),
            "local",
        )
    }
}

fn check(
    id: &str,
    group: &str,
    title: &str,
    status: &str,
    detail: impl Into<String>,
    fix: Option<&str>,
    scope: &str,
) -> DiagCheck {
    DiagCheck {
        id: id.into(),
        group: group.into(),
        title: title.into(),
        status: status.into(),
        detail: detail.into(),
        fix: fix.map(str::to_string),
        scope: scope.into(),
    }
}

/// Worst status wins: error > warn > ok. All-off counts as ok.
pub fn overall_status(checks: &[DiagCheck]) -> String {
    if checks.iter().any(|c| c.status == "error") {
        "error".into()
    } else if checks.iter().any(|c| c.status == "warn") {
        "warn".into()
    } else {
        "ok".into()
    }
}

/// Summarise failed tool runs from the recorded error log.
pub fn tool_failure_check(errors: &[ErrorEntry]) -> DiagCheck {
    let failures: Vec<&ErrorEntry> = errors.iter().filter(|e| e.kind == "tool").collect();
    if failures.is_empty() {
        return check(
            "tools-failures",
            "Tools",
            "Recent tool runs",
            "ok",
            "No failed tool runs are recorded.",
            None,
            "local",
        );
    }
    let latest = failures
        .first()
        .map(|e| e.message.chars().take(160).collect::<String>())
        .unwrap_or_default();
    check(
        "tools-failures",
        "Tools",
        "Recent tool runs",
        "warn",
        format!(
            "{} failed tool run(s) recorded. Latest: {latest}",
            failures.len()
        ),
        Some(
            "Read the message above. Common causes: a model without tool support, a missing app or file, or a denied approval. Check Settings → AI and the Computer page.",
        ),
        "local",
    )
}

fn data_dir_check(state: &AppState) -> DiagCheck {
    let probe = state.data_dir.join(".sollstice-write-probe");
    let writable =
        std::fs::create_dir_all(&state.data_dir).is_ok() && std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    if writable {
        check(
            "data-dir",
            "App",
            "Data folder",
            "ok",
            format!("Sollstice can write to {}.", state.data_dir.display()),
            None,
            "local",
        )
    } else {
        check(
            "data-dir",
            "App",
            "Data folder",
            "error",
            format!("Sollstice cannot write to {}.", state.data_dir.display()),
            Some("Check that the disk is not full and that your Windows account can write to this folder, then restart Sollstice."),
            "local",
        )
    }
}

fn database_check(state: &AppState) -> DiagCheck {
    let stats = state.db.stats(&state.data_dir);
    check(
        "database",
        "App",
        "Local database",
        "ok",
        format!(
            "{} conversation(s), {} memories, {} logged actions. Stored only on this PC.",
            stats.conversations, stats.memories, stats.actions
        ),
        None,
        "local",
    )
}

fn context_check(settings: &Settings) -> DiagCheck {
    let ai = &settings.ai;
    if !ai.context_enabled {
        return check(
            "context",
            "Memory",
            "Desktop context",
            "off",
            "Context awareness is off. Sollstice only knows what you type or attach.",
            Some("Turn on ‘Understand my desktop context’ in Settings → Intelligence to let Sollstice use the active app and window title."),
            "local",
        );
    }
    check(
        "context",
        "Memory",
        "Desktop context",
        "ok",
        format!(
            "On, local only: active app and window title; open applications {}; visible interface elements {}. Nothing is collected in the background.",
            if ai.context_include_apps { "on" } else { "off" },
            if ai.context_include_elements { "on (UI Automation)" } else { "off" },
        ),
        None,
        "local",
    )
}

fn memory_check(settings: &Settings, utility_model_ok: Option<bool>) -> DiagCheck {
    let m = &settings.memory;
    if !m.enabled {
        return check(
            "memory",
            "Memory",
            "Long-term memory",
            "off",
            "Long-term memory is off. Sollstice will not recall or save memories.",
            Some("Turn on long-term memory in Settings → Intelligence."),
            "local",
        );
    }
    if settings.ai.provider == "openai" {
        return check(
            "memory",
            "Memory",
            "Long-term memory",
            "ok",
            if settings.ai.cloud_share_memory {
                format!(
                    "On ({} memories max per reply). Automatic extraction is paused while the cloud provider is selected. Saved memories are shared with the cloud provider because ‘Share memories’ is on.",
                    m.max_injected
                )
            } else {
                format!(
                    "On ({} memories max per reply). Automatic extraction is paused while the cloud provider is selected, and saved memories are not shared with it.",
                    m.max_injected
                )
            },
            None,
            "local",
        );
    }
    if !m.auto_extract {
        return check(
            "memory",
            "Memory",
            "Long-term memory",
            "ok",
            format!(
                "On ({} memories max per reply). Automatic extraction is off, so only memories you add or the assistant saves with `remember` are kept.",
                m.max_injected
            ),
            None,
            "local",
        );
    }
    match utility_model_ok {
        Some(false) => check(
            "memory",
            "Memory",
            "Long-term memory",
            "warn",
            "Automatic memory extraction is on, but the utility model is not installed in Ollama.",
            Some("Pull the utility model, clear the utility-model field to use the chat model, or turn off automatic extraction in Settings → Intelligence."),
            "local",
        ),
        _ => check(
            "memory",
            "Memory",
            "Long-term memory",
            "ok",
            format!(
                "On. After a normal reply, a local model extracts at most 3 durable facts; duplicates, secrets and questions are filtered out. Up to {} memories are added to each prompt.",
                m.max_injected
            ),
            None,
            "local",
        ),
    }
}

fn shortcut_check(settings: &Settings) -> DiagCheck {
    let report = shortcuts::report(&settings.shortcuts);
    let active = report
        .shortcuts
        .iter()
        .filter(|s| !s.accelerator.trim().is_empty())
        .count();
    if report.hook_active {
        check(
            "shortcuts",
            "Desktop",
            "Global shortcuts",
            "ok",
            format!("The keyboard hook is active with {active} shortcut(s) configured."),
            None,
            "local",
        )
    } else {
        check(
            "shortcuts",
            "Desktop",
            "Global shortcuts",
            "error",
            "The global keyboard hook is not active, so Sollstice's shortcuts do nothing.",
            Some("Another app may use the same hook or block it. Restart Sollstice; if it still fails, check security software that blocks keyboard hooks."),
            "local",
        )
    }
}

/// Run every check. Network calls are limited to the configured AI provider
/// (Ollama or the cloud provider) and the voice helper; nothing else is polled.
pub async fn run(app: &AppHandle, state: &AppState) -> DiagnosticsReport {
    let settings = state.settings();
    let mut checks: Vec<DiagCheck> = Vec::new();

    checks.push(data_dir_check(state));
    checks.push(database_check(state));

    let cloud_provider = settings.ai.provider == "openai";

    if cloud_provider {
        checks.push(check(
            "ai-provider",
            "AI",
            "AI provider",
            "warn",
            format!(
                "Using the optional cloud provider at {}. Requests leave this PC and need internet access.",
                settings.ai.cloud_base_url
            ),
            Some("Switch ‘AI provider’ to Local Ollama in Settings → AI if you want everything to stay on this PC."),
            "cloud",
        ));
        let key = secrets::cloud_status();
        if key.configured {
            let cfg = cloud::CloudConfig {
                base_url: settings.ai.cloud_base_url.clone(),
                model: settings.ai.cloud_model.clone(),
                api_key: secrets::cloud_key().ok().flatten().unwrap_or_default(),
            };
            match cloud::check_connection(&cfg).await {
                Ok(cloud::ConnectionCheck::Models(models)) => {
                    let model_known = !models.is_empty()
                        && models
                            .iter()
                            .any(|m| m.eq_ignore_ascii_case(settings.ai.cloud_model.trim()));
                    let detail = if settings.ai.cloud_model.trim().is_empty() {
                        "Connected, but no cloud model name is set.".to_string()
                    } else if models.is_empty() {
                        format!(
                            "Connected. The provider does not list its models; Sollstice will try `{}` directly.",
                            settings.ai.cloud_model
                        )
                    } else if model_known {
                        format!(
                            "Connected. Model `{}` is listed by the provider.",
                            settings.ai.cloud_model
                        )
                    } else {
                        format!(
                            "Connected. Model `{}` is not in the provider's list ({} models available).",
                            settings.ai.cloud_model,
                            models.len()
                        )
                    };
                    let ok = !settings.ai.cloud_model.trim().is_empty()
                        && (models.is_empty() || model_known);
                    checks.push(check(
                        "cloud-connection",
                        "AI",
                        "Cloud AI connection",
                        if ok { "ok" } else { "warn" },
                        detail,
                        if ok {
                            None
                        } else {
                            Some("Enter a valid model name (and base URL) in Settings → AI, or switch back to local Ollama.")
                        },
                        "cloud",
                    ));
                }
                Ok(cloud::ConnectionCheck::NoModelList) => checks.push(check(
                    "cloud-connection",
                    "AI",
                    "Cloud AI connection",
                    "warn",
                    "The endpoint answered 404/405 for `/models`, so the base URL may be wrong (it usually ends with `/v1`) or the provider does not list its models.",
                    Some("Check the base URL in Settings → AI. If the provider supports chat but not model listing, send a short test message to confirm it works."),
                    "cloud",
                )),
                Err(e) => checks.push(check(
                    "cloud-connection",
                    "AI",
                    "Cloud AI connection",
                    "error",
                    e,
                    Some("Check your internet connection, the base URL and the API key in Settings → AI, or switch back to local Ollama."),
                    "cloud",
                )),
            }
        } else {
            checks.push(check(
                "cloud-connection",
                "AI",
                "Cloud API key",
                "error",
                "No cloud API key is saved in Windows Credential Manager.",
                Some("Add your key in Settings → AI, or switch the provider back to local Ollama."),
                "cloud",
            ));
        }
        checks.push(check(
            "ollama",
            "AI",
            "Local Ollama",
            "off",
            "Not used while the cloud provider is selected.",
            None,
            "local",
        ));
        checks.push(memory_check(&settings, Some(true)));
        checks.push(check(
            "memory-cloud",
            "Memory",
            "Memory sharing with cloud",
            if settings.ai.cloud_share_memory { "warn" } else { "ok" },
            if settings.ai.cloud_share_memory {
                "Saved memories are sent to the cloud provider with each request."
            } else {
                "Saved memories stay on this PC and are not sent to the cloud provider. `remember` and `search_memory` are withheld from the cloud model."
            },
            if settings.ai.cloud_share_memory {
                Some("Turn off ‘Share memories with the cloud provider’ in Settings → AI if you want memories to stay local.")
            } else {
                None
            },
            "cloud",
        ));
        checks.push(check(
            "context-cloud",
            "Memory",
            "Desktop context sharing with cloud",
            if settings.ai.cloud_share_context { "warn" } else { "ok" },
            if settings.ai.cloud_share_context {
                "Desktop context (active app, window title, open windows) is sent to the cloud provider."
            } else {
                "Desktop context stays local and is not sent to the cloud provider. `get_desktop_context` and `list_open_apps` are withheld from the cloud model."
            },
            if settings.ai.cloud_share_context {
                Some("Turn off ‘Share desktop context with the cloud provider’ in Settings → AI to keep it local.")
            } else {
                None
            },
            "cloud",
        ));
    } else {
        checks.push(check(
            "ai-provider",
            "AI",
            "AI provider",
            "ok",
            "Local Ollama. Chat, tools, vision and memory extraction run on this PC; no chat data leaves it.",
            None,
            "local",
        ));
        let status = ollama::status(&state.http, &settings.ai.ollama_url).await;
        if let Some(err) = &status.error {
            checks.push(check(
                "ollama",
                "AI",
                "Local Ollama connection",
                "error",
                err.clone(),
                Some("Start Ollama (open the Ollama app or run `ollama serve`), then check the address in Settings → AI. Sollstice works without it only in chat-only mode with another provider."),
                "local",
            ));
        } else {
            checks.push(check(
                "ollama",
                "AI",
                "Local Ollama connection",
                "ok",
                format!(
                    "Connected to Ollama {} at {} with {} installed model(s).",
                    status
                        .version
                        .clone()
                        .unwrap_or_else(|| "(unknown version)".into()),
                    settings.ai.ollama_url,
                    status.models.len()
                ),
                None,
                "local",
            ));
        }

        // Chat model.
        let model = settings.ai.model.trim();
        let mut chat_vision = false;
        if model.is_empty() {
            checks.push(check(
                "chat-model",
                "AI",
                "Chat model",
                "warn",
                "No chat model is selected.",
                Some("Choose a model in Settings → AI. If the list is empty, pull a model first (for example `qwen3:8b`)."),
                "local",
            ));
        } else if status.error.is_some() {
            checks.push(check(
                "chat-model",
                "AI",
                "Chat model",
                "error",
                format!("`{model}` cannot be checked because Ollama is not reachable."),
                Some("Start Ollama, then run diagnostics again."),
                "local",
            ));
        } else {
            match state.model_info(&settings.ai.ollama_url, model).await {
                Ok(info) => {
                    chat_vision = info.supports_vision;
                    let mut detail = format!("`{model}` is installed.");
                    detail.push_str(if info.supports_tools {
                        " Tool calling: yes."
                    } else {
                        " Tool calling: no (chat-only)."
                    });
                    detail.push_str(if info.supports_vision {
                        " Vision: yes."
                    } else {
                        " Vision: no."
                    });
                    checks.push(check(
                        "chat-model",
                        "AI",
                        "Chat model",
                        if info.supports_tools { "ok" } else { "warn" },
                        detail,
                        if info.supports_tools {
                            None
                        } else {
                            Some("Choose a model with tool support (for example a Qwen or Llama 3.1+ model) to let Sollstice act on the desktop.")
                        },
                        "local",
                    ));
                }
                Err(_) => checks.push(check(
                    "chat-model",
                    "AI",
                    "Chat model",
                    "error",
                    format!("Model `{model}` is not available in Ollama."),
                    Some("Pick another model in Settings → AI, or run the pull button next to this model."),
                    "local",
                )),
            }
        }

        // Vision model.
        let vision = settings.ai.vision_model.trim();
        if !vision.is_empty() {
            match state.model_info(&settings.ai.ollama_url, vision).await {
                Ok(info) if info.supports_vision => checks.push(check(
                    "vision-model",
                    "AI",
                    "Vision model",
                    "ok",
                    format!("`{vision}` is installed and can read screenshots."),
                    None,
                    "local",
                )),
                Ok(_) => checks.push(check(
                    "vision-model",
                    "AI",
                    "Vision model",
                    "error",
                    format!("`{vision}` is set as the vision model but cannot process images."),
                    Some("Pick a vision model such as `qwen3-vl:2b` in Settings → AI."),
                    "local",
                )),
                Err(_) => checks.push(check(
                    "vision-model",
                    "AI",
                    "Vision model",
                    "error",
                    format!("Vision model `{vision}` is not installed."),
                    Some("Pull the vision model in Settings → AI, or clear the field to use the chat model when it supports vision."),
                    "local",
                )),
            }
        } else if chat_vision {
            checks.push(check(
                "vision-model",
                "AI",
                "Vision model",
                "ok",
                "No separate vision model is set; the chat model can read screenshots itself.",
                None,
                "local",
            ));
        } else {
            checks.push(check(
                "vision-model",
                "AI",
                "Vision model",
                "warn",
                "No vision model is configured, so screenshots cannot be analysed.",
                Some("Choose or pull a vision model such as `qwen3-vl:2b` in Settings → AI."),
                "local",
            ));
        }

        // Utility model (automatic memory extraction).
        let utility = settings.ai.utility_model.trim();
        let utility_ok = if utility.is_empty() {
            None
        } else {
            Some(
                status.error.is_none()
                    && state
                        .model_info(&settings.ai.ollama_url, utility)
                        .await
                        .is_ok(),
            )
        };
        if let Some(ok) = utility_ok {
            checks.push(check(
                "utility-model",
                "AI",
                "Utility model (memory extraction)",
                if ok { "ok" } else { "warn" },
                if ok {
                    format!("`{utility}` is installed and handles background memory extraction.")
                } else {
                    format!("`{utility}` is not available in Ollama.")
                },
                if ok {
                    None
                } else {
                    Some("Pull the utility model in Settings → AI, or clear the field so the chat model is used.")
                },
                "local",
            ));
        }
        checks.push(memory_check(&settings, utility_ok));
    }

    checks.push(context_check(&settings));

    // Voice and microphone.
    let voice_status = voice::status(&state.data_dir).await;
    if voice_status.local_tts_available && voice_status.local_stt_available {
        checks.push(check(
            "voice-local",
            "Voice",
            "Local Windows speech",
            if voice_status.voices.is_empty() { "warn" } else { "ok" },
            if voice_status.voices.is_empty() {
                "Windows speech is present, but no voices were listed.".to_string()
            } else {
                format!(
                    "{} local voice(s) available. Dictation uses the offline Windows recogniser.",
                    voice_status.voices.len()
                )
            },
            if voice_status.voices.is_empty() {
                Some("Open Windows Settings → Time & language → Speech and add a voice, then restart Sollstice.")
            } else {
                None
            },
            "local",
        ));
        let inputs = voice::list_audio_inputs(&state.data_dir).await;
        let selected_id = settings.voice.input_device_id.trim();
        let selected = inputs.devices.iter().find(|d| d.id == selected_id);
        let default_name = inputs
            .default_name
            .clone()
            .unwrap_or_else(|| "Windows default".into());
        let (mic_status, mic_detail, mic_fix): (&str, String, String) = if inputs.devices.is_empty()
        {
            (
                "warn",
                format!(
                    "No active microphone was listed. {}. Connect a microphone or headset, then refresh the list in Voice settings.",
                    inputs.detail.clone().unwrap_or_else(|| "Windows returned an empty device list".into())
                ),
                "Connect a microphone or headset, open Voice settings and use Refresh microphones or Test microphone.".into(),
            )
        } else if !selected_id.is_empty() && selected.is_none() {
            (
                "warn",
                format!(
                    "The saved microphone is not connected. Sollstice falls back to the Windows default microphone ({default_name}) for Local Whisper, cloud speech, the Windows recogniser and wake-word listening. Reconnect the saved device or choose another microphone in Voice settings."
                ),
                "Open Voice settings and choose a connected microphone, or select Windows default.".into(),
            )
        } else if let Some(device) = selected {
            (
                "ok",
                format!(
                    "Selected microphone: {}. Sollstice uses it for Local Whisper, cloud speech, the Windows recogniser and wake-word listening. Use Test microphone in Voice settings to check the live input level.",
                    device.name
                ),
                "If no sound is detected: check that the microphone is not muted and that Windows Settings → Privacy & security → Microphone lets desktop apps use it.".into(),
            )
        } else {
            (
                "ok",
                format!(
                    "Using the Windows default microphone ({default_name}). Pick a specific microphone in Voice settings if needed; Test microphone shows the live input level."
                ),
                "If no sound is detected: check that the microphone is not muted and that Windows Settings → Privacy & security → Microphone lets desktop apps use it.".into(),
            )
        };
        checks.push(check(
            "microphone",
            "Voice",
            "Microphone and dictation",
            mic_status,
            mic_detail,
            Some(&mic_fix),
            "local",
        ));
    } else {
        checks.push(check(
            "voice-local",
            "Voice",
            "Local Windows speech",
            "error",
            voice_status
                .detail
                .clone()
                .unwrap_or_else(|| "Local speech is not available on this system.".into()),
            Some("Install the Windows speech components (Settings → Time & language → Speech) or configure a cloud voice provider in Voice settings."),
            "local",
        ));
    }
    match settings.voice.tts_provider.as_str() {
        "gemini" => {
            let configured = secrets::gemini_status().configured;
            checks.push(check(
                "tts-provider",
                "Voice",
                "Text-to-speech provider",
                if configured { "ok" } else { "error" },
                if configured {
                    "Gemini TTS is selected and an API key is saved. Speech audio is generated in the cloud and needs internet access."
                } else {
                    "Gemini TTS is selected, but no Gemini API key is saved."
                },
                if configured {
                    None
                } else {
                    Some("Add a Gemini API key in Voice settings, or choose Local Windows voices.")
                },
                "cloud",
            ));
        }
        "openai" => {
            let configured = !settings.voice.openai_api_key.trim().is_empty();
            checks.push(check(
                "tts-provider",
                "Voice",
                "Text-to-speech provider",
                if configured { "ok" } else { "error" },
                if configured {
                    "The OpenAI-compatible speech provider is selected and uses internet access."
                } else {
                    "The OpenAI-compatible speech provider is selected, but no API key is set."
                },
                if configured {
                    None
                } else {
                    Some("Add the provider key in Voice settings, or choose Local Windows voices.")
                },
                "cloud",
            ));
        }
        _ => checks.push(check(
            "tts-provider",
            "Voice",
            "Text-to-speech provider",
            "ok",
            "Local Windows voices. Speech never leaves this PC.",
            None,
            "local",
        )),
    }
    let gemini = secrets::gemini_status();
    checks.push(check(
        "gemini-key",
        "Voice",
        "Gemini API key (optional)",
        if gemini.configured { "ok" } else { "off" },
        if gemini.configured {
            "A Gemini key is saved in Windows Credential Manager.".to_string()
        } else {
            "No Gemini key is saved. It is only needed for Gemini voice features, not for chat."
                .to_string()
        },
        None,
        "cloud-optional",
    ));

    // Desktop: shortcuts, island window, screen capture, startup entry.
    checks.push(shortcut_check(&settings));
    let overlay_check = match app.get_webview_window("overlay") {
        Some(_win) if !settings.overlay.enabled => check(
            "island",
            "Desktop",
            "Dynamic Island window",
            "off",
            "The Dynamic Island is turned off in Settings → Island.",
            None,
            "local",
        ),
        Some(win) => {
            let visible = win.is_visible().unwrap_or(false);
            check(
                "island",
                "Desktop",
                "Dynamic Island window",
                if visible { "ok" } else { "warn" },
                if visible {
                    "The floating island window exists and is visible."
                } else {
                    "The island window exists but is currently hidden."
                },
                if visible {
                    None
                } else {
                    Some("Press the island shortcut (Ctrl+Alt+Space by default) or turn the island on in Settings → Island.")
                },
                "local",
            )
        }
        None => check(
            "island",
            "Desktop",
            "Dynamic Island window",
            "error",
            "The floating island window was not created.",
            Some("Restart Sollstice. If the problem continues, reinstall the app."),
            "local",
        ),
    };
    checks.push(overlay_check);
    if !settings.privacy.allow_screen_capture {
        checks.push(check(
            "screen-capture",
            "Desktop",
            "Screen capture",
            "off",
            "Screen capture is turned off in Settings → Privacy. ‘Use screen’ and screenshot analysis are unavailable.",
            Some("Turn on ‘Allow screen capture’ in Settings → Privacy if you want Sollstice to see your screen when you ask."),
            "local",
        ));
    } else {
        checks.push(check(
            "screen-capture",
            "Desktop",
            "Screen capture",
            "ok",
            "Screen capture is allowed on explicit request only; nothing is captured in the background.",
            None,
            "local",
        ));
    }
    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        if settings.overlay.launch_at_startup {
            let enabled = app.autolaunch().is_enabled().unwrap_or(false);
            checks.push(check(
                "startup",
                "Desktop",
                "Launch at sign-in",
                if enabled { "ok" } else { "warn" },
                if enabled {
                    "Sollstice is registered to start when you sign in to Windows."
                } else {
                    "‘Launch at startup’ is on, but Windows has no startup entry for Sollstice."
                },
                if enabled {
                    None
                } else {
                    Some("Turn ‘Launch at startup’ off and on again in Settings → Island.")
                },
                "local",
            ));
        }
    }

    // Tools and errors.
    let errors = state.db.recent_errors(20).unwrap_or_default();
    checks.push(tool_failure_check(&errors));
    let plugin_status = state.plugins.status(&settings);
    checks.push(plugins_check(&plugin_status));
    let mut catalog: Vec<DiagTool> = crate::tools::tool_catalog(&settings)
        .into_iter()
        .map(|spec| DiagTool::builtin(spec, &settings))
        .collect();
    for ext in state.plugins.tools(&settings) {
        catalog.push(DiagTool::from_extension(&ext));
    }
    let always = catalog.iter().filter(|t| t.approval == "always").count();
    let auto_allow = if settings.privacy.auto_allow_permissions {
        "Auto-Allow Permissions is on: reading a home-folder file, creating a folder, opening a registered application and opening an http(s) link run without a dialog; writes, deletion, clipboard, window changes, terminal, code, programs found on disk and plugin/MCP tools still ask whenever they need approval, and clicks, typing and key presses follow the Privacy switches and are never auto-approved"
    } else {
        "Auto-Allow Permissions is off: every gated action asks for approval"
    };
    checks.push(check(
        "tools-policy",
        "Tools",
        "Tool permissions",
        "ok",
        format!(
            "{} tools available. {always} always ask for approval (clipboard, window changes, deletion, terminal, code). {auto_allow}. Terminal {} · code execution {}.",
            catalog.iter().filter(|t| t.enabled).count(),
            if settings.tools.terminal_enabled { "on (always asks)" } else { "off" },
            if settings.tools.code_execution_enabled { "on (always asks)" } else { "off" },
        ),
        None,
        "local",
    ));

    let overall = overall_status(&checks);
    DiagnosticsReport {
        generated_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        overall,
        checks,
        recent_errors: errors,
        tools: catalog,
        local_services: vec![
            "Ollama chat, vision and memory extraction (127.0.0.1)".into(),
            "Windows speech recognition and local voices".into(),
            "SQLite database, memories and action log".into(),
            "Desktop context and UI Automation (read-only, on demand)".into(),
            "Plugins and local MCP servers (separate processes, only when you enable them)".into(),
        ],
        cloud_services: vec![
            "Optional OpenAI-compatible chat provider (only when selected)".into(),
            "Gemini speech and optional Gemini API key (voice features only)".into(),
            "OpenAI-compatible speech provider (only when selected)".into(),
            "Remote MCP servers over Streamable HTTP (only servers you add and enable)".into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: &str, message: &str) -> ErrorEntry {
        ErrorEntry {
            id: "1".into(),
            kind: kind.into(),
            message: message.into(),
            created_at: "now".into(),
        }
    }

    #[test]
    fn plugins_check_is_off_when_nothing_is_configured() {
        let status = PluginsStatus {
            plugins: Vec::new(),
            mcp_servers: Vec::new(),
            plugin_tools_available: 0,
            mcp_tools_available: 0,
        };
        let result = plugins_check(&status);
        assert_eq!(result.status, "off");
        assert_eq!(result.id, "plugins");
    }

    #[test]
    fn overall_status_takes_the_worst_check() {
        let ok = check("a", "G", "T", "ok", "fine", None, "local");
        let warn = check("b", "G", "T", "warn", "hmm", None, "local");
        let err = check("c", "G", "T", "error", "bad", None, "local");
        assert_eq!(overall_status(std::slice::from_ref(&ok)), "ok");
        assert_eq!(overall_status(&[ok.clone(), warn.clone()]), "warn");
        assert_eq!(overall_status(&[ok, warn, err]), "error");
    }

    #[test]
    fn tool_failures_are_summarised_for_diagnostics() {
        let none = tool_failure_check(&[entry("chat", "model missing")]);
        assert_eq!(none.status, "ok");
        let two = tool_failure_check(&[
            entry("tool", "read_file: access denied"),
            entry("tool", "open_application: not found"),
            entry("chat", "other"),
        ]);
        assert_eq!(two.status, "warn");
        assert!(two.detail.contains("2 failed tool run(s)"));
        assert!(two.detail.contains("read_file"));
        assert!(two.fix.is_some());
    }

    #[test]
    fn context_and_memory_checks_reflect_settings() {
        let mut settings = Settings::default();
        assert_eq!(context_check(&settings).status, "ok");
        settings.ai.context_enabled = false;
        assert_eq!(context_check(&settings).status, "off");

        let mut settings = Settings::default();
        assert_eq!(memory_check(&settings, None).status, "ok");
        settings.memory.auto_extract = false;
        assert_eq!(memory_check(&settings, Some(false)).status, "ok");
        settings.memory.auto_extract = true;
        assert_eq!(memory_check(&settings, Some(false)).status, "warn");
        settings.memory.enabled = false;
        assert_eq!(memory_check(&settings, Some(false)).status, "off");

        // With the cloud provider, extraction is paused and sharing is stated.
        let mut cloud = Settings::default();
        cloud.ai.provider = "openai".into();
        let check = memory_check(&cloud, Some(false));
        assert_eq!(check.status, "ok");
        assert!(check.detail.contains("paused"));
        assert!(check.detail.contains("not shared"));
        cloud.ai.cloud_share_memory = true;
        let check = memory_check(&cloud, Some(false));
        assert!(check.detail.contains("shared with the cloud provider"));
    }
}

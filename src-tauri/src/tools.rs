//! Tool declarations, approval policy and tool execution.
//!
//! The approval gate lives here (and in the agent loop), not in the prompt.
//! A model cannot talk its way past an approval: if a tool needs consent, the
//! loop waits for an explicit decision from the user.

use crate::db::Database;
use crate::models::ActionResult;
use crate::settings::Settings;
use crate::ui::{self, ControlRequest};
use crate::{context, memory, plan, system};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ApprovalSpec {
    pub title: String,
    pub summary: String,
    pub risk: String,
}

/// Public description of one tool for diagnostics and the permissions UI.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ToolSpec {
    pub name: &'static str,
    pub group: &'static str,
    pub description: &'static str,
    /// "none", "policy" (depends on a Privacy switch) or "always".
    pub approval: &'static str,
    /// False when the tool is off in Settings (for example terminal access).
    pub enabled: bool,
    pub note: Option<&'static str>,
}

/// Why a data-bearing tool is withheld or refused for the current provider and
/// privacy switches. One function decides this for the catalogue, the model
/// definitions and execution, so the three can never disagree.
pub fn tool_block_reason(name: &str, settings: &Settings) -> Option<&'static str> {
    let cloud = settings.ai.provider == "openai";
    match name {
        "get_desktop_context" => {
            if !settings.ai.context_enabled {
                Some("Desktop context is turned off in Settings → Intelligence")
            } else if cloud && !settings.ai.cloud_share_context {
                Some("Desktop context is not shared with the cloud provider")
            } else {
                None
            }
        }
        "list_open_apps" => {
            if cloud && !settings.ai.cloud_share_context {
                Some("Open windows are not shared with the cloud provider")
            } else {
                None
            }
        }
        "get_screen_context" => {
            if cloud {
                Some("Screen context is only available with local Ollama")
            } else {
                None
            }
        }
        "screenshot" => {
            if cloud {
                Some("Screenshots are only processed locally with Ollama")
            } else if !settings.privacy.allow_screen_capture {
                Some("Screen access is turned off in Settings → Privacy")
            } else {
                None
            }
        }
        "remember" | "search_memory" => {
            if !settings.memory.enabled {
                Some("Long-term memory is turned off in Settings → Intelligence")
            } else if cloud && !settings.ai.cloud_share_memory {
                Some("Memory is not shared with the cloud provider")
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The modular tool catalogue: every tool Sollstice can offer a model, with its
/// group, permission model and whether it is currently enabled.
pub fn tool_catalog(settings: &Settings) -> Vec<ToolSpec> {
    let p = &settings.privacy;
    let policy = |on: bool| if on { "policy" } else { "none" };
    let ui_control_policy = if p.confirm_clicks || p.confirm_typing {
        "policy"
    } else {
        "none"
    };
    let mut specs = vec![
        ToolSpec { name: "get_screen_context", group: "Desktop", description: "Live pointer position, screen size and focused window.", approval: "none", enabled: true, note: None },
        ToolSpec { name: "get_desktop_context", group: "Context", description: "Active app, window title, open applications and (opt-in) visible interface elements.", approval: "none", enabled: settings.ai.context_enabled, note: if settings.ai.context_enabled { None } else { Some("Context awareness is off") } },
        ToolSpec { name: "list_open_apps", group: "Context", description: "Lists visible application windows.", approval: "none", enabled: true, note: None },
        ToolSpec { name: "move_mouse", group: "Desktop", description: "Move the pointer without clicking.", approval: "none", enabled: true, note: None },
        ToolSpec { name: "click", group: "Desktop", description: "Click at screen coordinates.", approval: policy(p.confirm_clicks), enabled: true, note: None },
        ToolSpec { name: "type_text", group: "Desktop", description: "Type text into the focused window.", approval: policy(p.confirm_typing), enabled: true, note: None },
        ToolSpec { name: "press_key", group: "Desktop", description: "Press a key or key combination.", approval: policy(p.confirm_typing), enabled: true, note: None },
        ToolSpec { name: "scroll", group: "Desktop", description: "Scroll the mouse wheel at screen coordinates.", approval: policy(p.confirm_clicks), enabled: true, note: None },
        ToolSpec { name: "drag", group: "Desktop", description: "Drag with a mouse button between two screen points.", approval: policy(p.confirm_clicks), enabled: true, note: None },
        ToolSpec { name: "ui_control", group: "Desktop", description: "Act on a visible control by accessible name through Windows UI Automation (real click as fallback).", approval: ui_control_policy, enabled: true, note: None },
        ToolSpec { name: "screenshot", group: "Screen", description: "Take a fresh screenshot with visible controls, text and a local vision description (never saved).", approval: "none", enabled: true, note: None },
        ToolSpec { name: "open_application", group: "Desktop", description: "Launch an installed app or .exe by name, display name or full path (asks before unfamiliar files).", approval: policy(p.confirm_launch), enabled: true, note: None },
        ToolSpec { name: "open_url", group: "Browser", description: "Open an http/https link in the default browser.", approval: policy(p.confirm_launch), enabled: true, note: None },
        ToolSpec { name: "manage_window", group: "Windows", description: "Focus, minimise, restore, maximise, close, move or resize an open window.", approval: "always", enabled: true, note: None },
        ToolSpec { name: "clipboard_read", group: "Clipboard", description: "Read text from the clipboard.", approval: "always", enabled: true, note: Some("Clipboard text is sent to the AI model") },
        ToolSpec { name: "clipboard_set", group: "Clipboard", description: "Replace the clipboard text.", approval: "always", enabled: true, note: None },
        ToolSpec { name: "list_directory", group: "Files", description: "List the top level of a folder inside the home directory.", approval: "none", enabled: true, note: None },
        ToolSpec { name: "search_files", group: "Files", description: "Search files, folders and applications by name on all drives, the Start Menu and installed apps.", approval: "none", enabled: true, note: None },
        ToolSpec { name: "read_file", group: "Files", description: "Read a text file inside the home directory.", approval: policy(p.confirm_files), enabled: true, note: None },
        ToolSpec { name: "write_file", group: "Files", description: "Create, overwrite or append to a text file.", approval: policy(p.confirm_files), enabled: true, note: None },
        ToolSpec { name: "create_folder", group: "Files", description: "Create a folder inside the home directory.", approval: policy(p.confirm_files), enabled: true, note: None },
        ToolSpec { name: "delete_path", group: "Files", description: "Permanently delete one file or one empty folder.", approval: "always", enabled: true, note: Some("Permanent deletion; cannot be undone") },
        ToolSpec { name: "run_command", group: "Terminal", description: "Run a shell command in the home folder (25 s limit).", approval: "always", enabled: settings.tools.terminal_enabled, note: if settings.tools.terminal_enabled { Some("Arbitrary commands with your user rights") } else { Some("Turned off in Settings → Intelligence") } },
        ToolSpec { name: "run_code", group: "Code", description: "Run a short PowerShell, Python or JavaScript snippet (25 s limit).", approval: "always", enabled: settings.tools.code_execution_enabled, note: if settings.tools.code_execution_enabled { Some("Arbitrary code with your user rights") } else { Some("Turned off in Settings → Intelligence") } },
        ToolSpec { name: "system_info", group: "System", description: "OS, CPU count, display size and Sollstice version.", approval: "none", enabled: true, note: None },
        ToolSpec { name: "remember", group: "Memory", description: "Save a durable preference or instruction when the user asks to remember it.", approval: "none", enabled: settings.memory.enabled, note: if settings.memory.enabled { None } else { Some("Memory is off") } },
        ToolSpec { name: "search_memory", group: "Memory", description: "Search saved long-term memories.", approval: "none", enabled: settings.memory.enabled, note: if settings.memory.enabled { None } else { Some("Memory is off") } },
        ToolSpec { name: "update_plan", group: "Agent", description: "Create or update the step-by-step task plan.", approval: "none", enabled: true, note: None },
    ];
    for spec in &mut specs {
        if let Some(reason) = tool_block_reason(spec.name, settings) {
            spec.enabled = false;
            spec.note = Some(reason);
        }
    }
    specs
}

pub fn tool_definitions(settings: &Settings) -> Vec<Value> {
    let coord = "Physical screen pixel (virtual-screen; `screenshot` gives each display origin).";
    let mut defs = vec![
        json!({
            "type": "function",
            "function": {
                "name": "get_screen_context",
                "description": "Get live desktop context without a new screenshot: active window title and process, pointer position and primary screen size. Use it to map screenshot coordinates or check focus.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "move_mouse",
                "description": "Move the mouse pointer to screen coordinates without clicking. No approval needed.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x": { "type": "integer", "description": coord },
                        "y": { "type": "integer", "description": coord }
                    },
                    "required": ["x", "y"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "click",
                "description": "Move the pointer and click at screen coordinates. The user must approve each click before it runs.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x": { "type": "integer", "description": coord },
                        "y": { "type": "integer", "description": coord },
                        "button": { "type": "string", "enum": ["left", "right", "middle"], "description": "Mouse button. Default left." },
                        "double": { "type": "boolean", "description": "Double-click when true." }
                    },
                    "required": ["x", "y"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "type_text",
                "description": "Type text into the focused window with simulated keystrokes. Newlines press Enter. The user must approve before text is typed.",
                "parameters": {
                    "type": "object",
                    "properties": { "text": { "type": "string", "description": "The exact text to type." } },
                    "required": ["text"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "press_key",
                "description": "Press a key or combo in the focused window, for example ENTER, TAB, ESC, CTRL+L, CTRL+S, ALT+F4 or F5. The user must approve unless 'Ask before typing and key presses' is off.",
                "parameters": {
                    "type": "object",
                    "properties": { "key": { "type": "string", "description": "Key name or combo such as CTRL+L." } },
                    "required": ["key"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "scroll",
                "description": "Scroll the mouse wheel at screen coordinates. `amount` is notches (positive up; with horizontal true, positive right). The pointer moves to (x, y) first. The user must approve unless 'Ask before clicks' is off.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x": { "type": "integer", "description": coord },
                        "y": { "type": "integer", "description": coord },
                        "amount": { "type": "integer", "description": "Wheel notches from -50 to 50. Positive scrolls up (or right), negative scrolls down (or left)." },
                        "horizontal": { "type": "boolean", "description": "Scroll sideways instead. Default false." }
                    },
                    "required": ["x", "y", "amount"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drag",
                "description": "Press a button at (x1, y1), drag in small steps to (x2, y2) and release. Use for sliders, scrollbars, text selection, moving items or window edges. The user must approve unless 'Ask before clicks' is off.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x1": { "type": "integer", "description": coord },
                        "y1": { "type": "integer", "description": coord },
                        "x2": { "type": "integer", "description": coord },
                        "y2": { "type": "integer", "description": coord },
                        "button": { "type": "string", "enum": ["left", "right", "middle"], "description": "Mouse button to hold. Default left." },
                        "duration_ms": { "type": "integer", "description": "Drag duration in ms (120-4000, default 450)." }
                    },
                    "required": ["x1", "y1", "x2", "y2"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "ui_control",
                "description": "Act on a visible control through Windows UI Automation. Prefer this over blind clicks: give its accessible `name` (visible label, exact or part) and optionally `role` or `automation_id`; `window` targets another window. Actions: `invoke` (default, falls back to a click at the control centre), `click`, `double_click`, `right_click`, `set_text` (writes `value` into a non-password field), `focus`, `select`, `toggle`, `expand`, `collapse`. Several matches are listed; retry with `index` (1-based) or a fuller name. Password fields are never filled or read. The user must approve unless the matching click or typing confirmation is off.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["invoke", "click", "double_click", "right_click", "set_text", "focus", "select", "toggle", "expand", "collapse"], "description": "Action to run. Default invoke." },
                        "name": { "type": "string", "description": "Visible label or accessible name, e.g. 'Save'." },
                        "role": { "type": "string", "description": "Optional type: Button, Edit, CheckBox, ComboBox, ListItem, MenuItem, TabItem, Hyperlink, RadioButton, TreeItem, Text, Slider." },
                        "automation_id": { "type": "string", "description": "Optional id for controls without a readable name." },
                        "value": { "type": "string", "description": "Text for set_text." },
                        "index": { "type": "integer", "description": "Match number (1-based) when several match." },
                        "window": { "type": "string", "description": "Optional window title or app name; default active window." }
                    },
                    "required": []
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "screenshot",
                "description":             "Take a fresh screenshot of the active monitor and look at it. Returns the active window, pointer, displays, visible controls and text; a vision chat model also gets the picture. Use it before clicking visual targets and to verify actions. Never saved; local Ollama only.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "focus": { "type": "string", "description": "Optional: what to look for, e.g. 'did the Save As dialog open?'." },
                        "include_elements": { "type": "boolean", "description": "Read visible controls and text with UI Automation. Default true." }
                    },
                    "required": []
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "open_application",
                "description": "Launch an app by display name, executable name or absolute .exe path (for example notepad, calculator or chrome). Checks Start Menu shortcuts, Windows app registrations and installed programs first, then drives for a matching .exe. If several apps match, it picks the closest match itself; do not ask the user which executable to use. Shells, scripts and installers are refused. Exes found on disk need approval.",
                "parameters": {
                    "type": "object",
                    "properties": { "name": { "type": "string", "description": "Display name, executable name or absolute .exe path." } },
                    "required": ["name"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "open_url",
                "description": "Open an http(s) URL in the default browser. The user must approve.",
                "parameters": {
                    "type": "object",
                    "properties": { "url": { "type": "string", "description": "An http:// or https:// URL." } },
                    "required": ["url"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_directory",
                "description": "List the top level of one folder inside the user's home directory. Paths outside it are refused. Use search_files to find anything on the PC. No approval needed.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string", "description": "Folder path. Use ~ or a path relative to the home folder. Defaults to ~." } },
                    "required": []
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read a text file inside the user's home directory. Credential stores, browser profiles and Sollstice's own data are blocked. The user must approve each read.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string", "description": "File path inside the home folder." } },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Create, overwrite or append a text file inside the user's home directory. The user must approve each write. No backup is kept, so prefer new files when unsure.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "File path inside the home folder." },
                        "content": { "type": "string", "description": "Text to write." },
                        "append": { "type": "boolean", "description": "Append instead of overwriting. Default false." }
                    },
                    "required": ["path", "content"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "remember",
                "description": "Save a durable preference or instruction when the user explicitly asks you to remember it. Do not call this for ordinary questions, code answers or general facts. No approval needed.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "content": { "type": "string", "description": "A short, self-contained statement worth remembering." },
                        "category": { "type": "string", "enum": ["fact", "preference", "project", "contact", "instruction", "note"], "description": "Memory category. Default fact." }
                    },
                    "required": ["content"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "search_memory",
                "description": "Search saved long-term memories. No approval needed.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Keywords to search for." },
                        "limit": { "type": "integer", "description": "Maximum results, 1-20. Default 5." }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_plan",
                "description": "Create or update the task plan for a multi-step request. Send the full list of steps each time, marking the current step `in_progress` and finished steps `done` or `failed`. The plan is shown in the island. No approval needed.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "goal": { "type": "string", "description": "Short description of the request." },
                        "steps": {
                            "type": "array",
                            "description": "Ordered steps, 1-12.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "title": { "type": "string", "description": "Short, concrete step." },
                                    "status": { "type": "string", "enum": ["pending", "in_progress", "done", "failed", "skipped"], "description": "Step status. Default pending." }
                                },
                                "required": ["title"]
                            }
                        }
                    },
                    "required": ["steps"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_desktop_context",
                "description": "Read local desktop context: active app, active window title, screen size and (when enabled) open windows and visible elements. Read-only; no approval needed.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "include_open_apps": { "type": "boolean", "description": "Include open windows. Default true." },
                        "include_elements": { "type": "boolean", "description": "Read visible controls with UI Automation when enabled in Settings. Default false." }
                    },
                    "required": []
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_open_apps",
                "description": "List visible open application windows. No approval needed.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "search_files",
                "description":             "Find files, folders and apps anywhere on this PC by name (Start Menu apps, app registrations, installed programs, Windows Search index and all accessible local drives). Partial names, capitals, extensions and folder names match. Returns full paths; with several matches ask which one; if none match say where it searched. No approval needed.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Part of a file, folder or app name, e.g. `report`, `Acme launcher` or `.rs`." },
                        "path": { "type": "string", "description": "Optional folder, drive root or known folder (Downloads, Documents, Desktop, AppData) to limit the search. Empty searches apps and all local drives." },
                        "kind": { "type": "string", "enum": ["all", "files", "folders", "apps"], "description": "What to look for. Default all." },
                        "deep": { "type": "boolean", "description": "Skip the Windows Search index and scan drives directly. Default false." },
                        "refresh": { "type": "boolean", "description": "Ignore cached results and folder listings. Default false." },
                        "all_drives": { "type": "boolean", "description": "Also scan mapped network drives. Default false." }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "system_info",
                "description": "Get OS, CPU count, primary display size, home folder and local time. No approval needed.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "clipboard_read",
                "description": "Read the text currently on the user's clipboard. The user must approve every read because clipboard text is private.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "clipboard_set",
                "description": "Replace the clipboard text. The user must approve every change.",
                "parameters": {
                    "type": "object",
                    "properties": { "text": { "type": "string", "description": "Text to copy." } },
                    "required": ["text"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "manage_window",
                "description": "Focus, minimise, restore, maximise, close, move or resize a window. `close` sends the normal close request (the app may ask to save; check the result). If several windows match, the closest one is chosen by itself (executable/app match first, then the active window); do not ask the user which one. `move` needs x and y; `resize` needs width and height. Every action checks its result and reports errors. The user must approve every change.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["focus", "minimize", "restore", "maximize", "close", "move", "resize"], "description": "What to do with the window." },
                        "match": { "type": "string", "description": "App or executable name, or part of the window title, e.g. `notepad`, `chrome.exe` or `Report.docx`." },
                        "x": { "type": "integer", "description": "For move: new left edge in desktop pixels." },
                        "y": { "type": "integer", "description": "For move: new top edge in desktop pixels." },
                        "width": { "type": "integer", "description": "For resize: outer width in pixels (160-16000)." },
                        "height": { "type": "integer", "description": "For resize: outer height in pixels (90-16000)." }
                    },
                    "required": ["action", "match"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "create_folder",
                "description": "Create a folder inside the user's home directory. The user must approve.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string", "description": "Folder path inside the home folder, for example ~/Projects/NewApp." } },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "delete_path",
                "description": "PERMANENTLY delete one file or empty folder inside the user's home directory. Cannot be undone. Only when the user explicitly asks. The user must approve every deletion.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string", "description": "File or empty folder to delete." } },
                    "required": ["path"]
                }
            }
        }),
    ];
    if settings.tools.terminal_enabled {
        defs.push(json!({
            "type": "function",
            "function": {
                "name": "run_command",
                "description": "Run a shell command with cmd.exe /C in the user's home folder (25 second limit). The user sees the exact command and must approve it every time. Use only when no dedicated tool can do the job.",
                "parameters": {
                    "type": "object",
                    "properties": { "command": { "type": "string", "description": "The exact command line to run." } },
                    "required": ["command"]
                }
            }
        }));
    }
    if settings.tools.code_execution_enabled {
        defs.push(json!({
            "type": "function",
            "function": {
                "name": "run_code",
                "description": "Run a short code snippet on this PC with PowerShell, Python or JavaScript (25 second limit, 20 KB limit). The user sees the snippet and must approve it every time. Use for calculations or small scripts the user asked for.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "language": { "type": "string", "enum": ["powershell", "python", "javascript"], "description": "Language of the snippet." },
                        "code": { "type": "string", "description": "The code to run." }
                    },
                    "required": ["language", "code"]
                }
            }
        }));
    }
    defs.retain(|def| {
        def.pointer("/function/name")
            .and_then(Value::as_str)
            .map(|name| tool_block_reason(name, settings).is_none())
            .unwrap_or(true)
    });
    defs
}

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

/// Ollama normally sends an object, but some models emit a JSON string. Accept both.
pub fn normalise_arguments(arguments: &Value) -> Value {
    match arguments {
        Value::String(s) => serde_json::from_str::<Value>(s).unwrap_or_else(|_| json!({})),
        Value::Null => json!({}),
        other => other.clone(),
    }
}

fn arg_str(args: &Value, key: &str) -> Option<String> {
    match args.get(key) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Bool(b)) => Some(b.to_string()),
        _ => None,
    }
}

fn arg_i32(args: &Value, key: &str) -> Option<i32> {
    match args.get(key) {
        Some(Value::Number(n)) => n
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .or_else(|| n.as_f64().map(|f| f.round() as i32)),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok().map(|f| f.round() as i32),
        _ => None,
    }
}

fn arg_bool(args: &Value, key: &str, default: bool) -> bool {
    match args.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.to_lowercase().as_str(), "true" | "yes" | "1"),
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        _ => default,
    }
}

fn preview_text(text: &str, max: usize) -> String {
    let cleaned = text.replace('\n', "↵").replace('\t', "⇥");
    let mut out: String = cleaned.chars().take(max).collect();
    if cleaned.chars().count() > max {
        out.push('…');
    }
    out
}

fn display_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "~".into();
    }
    let home = system::home_dir();
    let home_str = home.to_string_lossy().to_string();
    let candidate = trimmed.replace('\\', "/");
    let home_norm = home_str.replace('\\', "/");
    if candidate
        .to_lowercase()
        .starts_with(&home_norm.to_lowercase())
    {
        let rest = &candidate[home_norm.len()..];
        let rest = rest.trim_start_matches('/');
        if rest.is_empty() {
            return "~".into();
        }
        return format!("~/{}", rest);
    }
    trimmed.to_string()
}

// ---------------------------------------------------------------------------
// Approval policy
// ---------------------------------------------------------------------------

/// Normalise a `ui_control` action name the same way for approval and
/// execution (trim + lower case), so a padded spelling cannot select a weaker
/// confirmation switch than the action that actually runs.
fn ui_control_action(args: &Value) -> String {
    arg_str(args, "action")
        .unwrap_or_else(|| "invoke".into())
        .trim()
        .to_lowercase()
}

/// Returns `Some` when the tool needs explicit user approval under `settings`.
pub fn approval_spec(name: &str, args: &Value, settings: &Settings) -> Option<ApprovalSpec> {
    let p = &settings.privacy;
    match name {
        "click" if p.confirm_clicks => {
            let x = arg_i32(args, "x").unwrap_or(0);
            let y = arg_i32(args, "y").unwrap_or(0);
            let button = arg_str(args, "button").unwrap_or_else(|| "left".into());
            let double = arg_bool(args, "double", false);
            Some(ApprovalSpec {
                title: "Click on your desktop".into(),
                summary: format!(
                    "{} at screen position ({x}, {y}).",
                    match (double, button.as_str()) {
                        (true, "left") => "Double-click".to_string(),
                        (true, other) => format!("Double-{other}-click"),
                        (false, "left") => "Click".to_string(),
                        (false, other) => format!("{other}-click"),
                    }
                ),
                risk: "Sollstice will move the pointer and send the click to whatever is at that position.".into(),
            })
        }
        "type_text" if p.confirm_typing => {
            let text = arg_str(args, "text").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Type text on your desktop".into(),
                summary: format!(
                    "Type {} characters into the focused window: “{}”",
                    text.chars().count(),
                    preview_text(&text, 180)
                ),
                risk: "Sollstice will send simulated keystrokes to the window that has focus after approval. The text is not sent to any website by Sollstice itself.".into(),
            })
        }
        "press_key" if p.confirm_typing => {
            let key = arg_str(args, "key").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Press a key on your desktop".into(),
                summary: format!("Press {} in the focused window.", key.to_uppercase()),
                risk: "A key combination can trigger actions such as saving, closing a window or submitting a form.".into(),
            })
        }
        "scroll" if p.confirm_clicks => {
            let x = arg_i32(args, "x").unwrap_or(0);
            let y = arg_i32(args, "y").unwrap_or(0);
            let amount = arg_i32(args, "amount").unwrap_or(0);
            let horizontal = arg_bool(args, "horizontal", false);
            let direction = match (horizontal, amount >= 0) {
                (false, true) => "up",
                (false, false) => "down",
                (true, true) => "right",
                (true, false) => "left",
            };
            Some(ApprovalSpec {
                title: "Scroll on your desktop".into(),
                summary: format!(
                    "Scroll {direction} by {} wheel notches at screen position ({x}, {y}).",
                    amount.abs()
                ),
                risk: "Sollstice will move the pointer there and send mouse-wheel input to whatever is under it.".into(),
            })
        }
        "drag" if p.confirm_clicks => {
            let x1 = arg_i32(args, "x1").unwrap_or(0);
            let y1 = arg_i32(args, "y1").unwrap_or(0);
            let x2 = arg_i32(args, "x2").unwrap_or(0);
            let y2 = arg_i32(args, "y2").unwrap_or(0);
            let button = arg_str(args, "button").unwrap_or_else(|| "left".into());
            Some(ApprovalSpec {
                title: "Drag on your desktop".into(),
                summary: format!("Hold the {button} mouse button and drag from ({x1}, {y1}) to ({x2}, {y2})."),
                risk: "Sollstice will press the mouse button, move the pointer and release it. This can select text, move items or files, or change sliders.".into(),
            })
        }
        "ui_control" => {
            let action = ui_control_action(args);
            let needs = if action == "set_text" { p.confirm_typing } else { p.confirm_clicks };
            if !needs {
                None
            } else {
                let name = arg_str(args, "name").unwrap_or_default();
                let role = arg_str(args, "role").unwrap_or_default();
                let automation_id = arg_str(args, "automation_id").unwrap_or_default();
                let window = arg_str(args, "window").unwrap_or_default();
                let target = if !name.trim().is_empty() {
                    if role.trim().is_empty() {
                        format!("“{}”", preview_text(&name, 90))
                    } else {
                        format!("{} “{}”", role.trim(), preview_text(&name, 90))
                    }
                } else {
                    format!("with automation id “{}”", preview_text(&automation_id, 90))
                };
                let where_ = if window.trim().is_empty() {
                    "the active window".to_string()
                } else {
                    format!("the window matching “{}”", preview_text(&window, 90))
                };
                let (verb, detail) = match action.as_str() {
                    "set_text" => (
                        "Set the text of",
                        format!(" to “{}”", preview_text(&arg_str(args, "value").unwrap_or_default(), 120)),
                    ),
                    "click" => ("Click", String::new()),
                    "double_click" => ("Double-click", String::new()),
                    "right_click" => ("Right-click", String::new()),
                    "focus" => ("Focus", String::new()),
                    "select" => ("Select", String::new()),
                    "toggle" => ("Toggle", String::new()),
                    "expand" => ("Expand", String::new()),
                    "collapse" => ("Collapse", String::new()),
                    _ => ("Invoke", String::new()),
                };
                let risk = if action == "set_text" {
                    "Sollstice will put this text into the matched control with UI Automation. It never fills password fields."
                } else {
                    "Sollstice will find the control with Windows UI Automation and act on it, using a real click on the control centre when no UI Automation action fits. If several controls match, it stops and lists them."
                };
                Some(ApprovalSpec {
                    title: if action == "set_text" {
                        "Write into a desktop control".into()
                    } else {
                        "Act on a desktop control".into()
                    },
                    summary: format!("{verb} {target}{detail} in {where_}."),
                    risk: risk.into(),
                })
            }
        }
        "open_application" => match crate::finder::launch_plan(&arg_str(args, "name").unwrap_or_default()) {
            // Refused or unknown names fail in `execute` with a clear message;
            // there is nothing to approve yet.
            crate::finder::LaunchPlan::Blocked(_)
            | crate::finder::LaunchPlan::NotFound(_) => None,
            crate::finder::LaunchPlan::Installed { label, where_, .. } => {
                if p.confirm_launch {
                    Some(ApprovalSpec {
                        title: "Open an application".into(),
                        summary: format!("Launch “{label}” ({where_})."),
                        risk: "Starts a program on your computer. Shells, scripts and installers are refused."
                            .into(),
                    })
                } else {
                    None
                }
            }
            crate::finder::LaunchPlan::FoundFile {
                label,
                path,
                trusted_location,
            } => {
                if !p.confirm_launch && trusted_location {
                    None
                } else {
                    let risk = if trusted_location {
                        "Starts a program from a standard program folder. Shells, scripts and installers are refused."
                    } else {
                        "This executable is not a registered application. It was only found by its file name on disk, so its identity is not verified. Approve only if you trust this file and expect it to run."
                    };
                    Some(ApprovalSpec {
                        title: if trusted_location {
                            "Open an application".into()
                        } else {
                            "Open a program found on disk".into()
                        },
                        summary: format!("Launch “{label}” from {}", path.to_string_lossy()),
                        risk: risk.into(),
                    })
                }
            }
        },
        "open_url" if p.confirm_launch => {
            let url = arg_str(args, "url").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Open a link in your browser".into(),
                summary: format!("Open {} in your default browser.", preview_text(&url, 220)),
                risk: "The page opens in your normal browser session, where you may be signed in."
                    .into(),
            })
        }
        "read_file" if p.confirm_files => {
            let path = arg_str(args, "path").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Let Sollstice read a file".into(),
                summary: format!("Read {}.", display_path(&path)),
                risk: "The file's text is sent to your configured AI model and may be stored in this conversation's history.".into(),
            })
        }
        "write_file" if p.confirm_files => {
            let path = arg_str(args, "path").unwrap_or_default();
            let content = arg_str(args, "content").unwrap_or_default();
            let append = arg_bool(args, "append", false);
            let verb = if append { "Append to" } else { "Write" };
            Some(ApprovalSpec {
                title: "Change a file on disk".into(),
                summary: format!(
                    "{verb} {} ({} characters, {} bytes).",
                    display_path(&path),
                    content.chars().count(),
                    content.len()
                ),
                risk: "This changes a file in your home folder. Sollstice does not keep an automatic backup, and existing content may be overwritten.".into(),
            })
        }
        "create_folder" if p.confirm_files => {
            let path = arg_str(args, "path").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Create a folder".into(),
                summary: format!("Create the folder {}.", display_path(&path)),
                risk: "This adds a new folder inside your home folder.".into(),
            })
        }
        "delete_path" => {
            let path = arg_str(args, "path").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Delete a file permanently".into(),
                summary: format!("Permanently delete {}.", display_path(&path)),
                risk: "Deletion is permanent: the item does not go to the Recycle Bin and cannot be restored by Sollstice. Sollstice only deletes one file or one empty folder at a time.".into(),
            })
        }
        "clipboard_read" => Some(ApprovalSpec {
            title: "Let Sollstice read your clipboard".into(),
            summary: "Read the current text on your clipboard.".into(),
            risk: "Clipboard text may contain private information such as passwords or messages. It is sent to your configured AI model and stored in this conversation.".into(),
        }),
        "clipboard_set" => {
            let text = arg_str(args, "text").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Replace your clipboard".into(),
                summary: format!(
                    "Put {} characters on the clipboard: “{}”",
                    text.chars().count(),
                    preview_text(&text, 120)
                ),
                risk: "This replaces whatever is on your clipboard right now.".into(),
            })
        }
        "manage_window" => {
            let action = arg_str(args, "action").unwrap_or_else(|| "focus".into());
            let target = arg_str(args, "match").unwrap_or_default();
            let act = action.to_lowercase();
            let verb = match act.as_str() {
                "minimize" | "minimise" => "Minimise".to_string(),
                "restore" => "Restore".to_string(),
                "maximize" | "maximise" => "Maximise".to_string(),
                "close" | "quit" => "Close".to_string(),
                "move" => format!(
                    "Move to ({}, {})",
                    arg_i32(args, "x").unwrap_or(0),
                    arg_i32(args, "y").unwrap_or(0)
                ),
                "resize" => format!(
                    "Resize to {}×{}",
                    arg_i32(args, "width").unwrap_or(0),
                    arg_i32(args, "height").unwrap_or(0)
                ),
                _ => "Bring to the front".to_string(),
            };
            let risk = if matches!(act.as_str(), "close" | "quit") {
                "Sollstice sends the window's normal close request, the same as clicking its X. The app may ask to save changes; Sollstice checks whether the window really closed and reports it if it is still open."
            } else {
                "This changes which window is in front, how it is shown or where it sits. Sollstice checks the result."
            };
            Some(ApprovalSpec {
                title: "Change a window".into(),
                summary: format!("{verb} the window matching “{}”.", preview_text(&target, 120)),
                risk: risk.into(),
            })
        }
        "run_command" => {
            let command = arg_str(args, "command").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Run a terminal command".into(),
                summary: format!("Run in cmd.exe from your home folder: `{}`", preview_text(&command, 260)),
                risk: "Commands run with your user rights. They can change or delete files, install software or contact the internet. Approve only if you understand what it does. The command stops after 25 seconds and its output is shown to the AI model.".into(),
            })
        }
        "run_code" => {
            let language = arg_str(args, "language").unwrap_or_else(|| "code".into());
            let code = arg_str(args, "code").unwrap_or_default();
            Some(ApprovalSpec {
                title: "Run code on your PC".into(),
                summary: format!(
                    "Run this {} snippet ({} characters): “{}”",
                    language.to_lowercase(),
                    code.chars().count(),
                    preview_text(&code, 200)
                ),
                risk: "The snippet runs as a local process with your user rights for up to 25 seconds. It can change files or use the network. Approve only if you trust it.".into(),
            })
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The approval gate (one policy for every tool)
// ---------------------------------------------------------------------------

/// What the approval gate decided for one tool call.
#[derive(Debug)]
pub enum GateDecision {
    /// No confirmation is needed under the current settings.
    Allow,
    /// Auto-Allow Permissions covers this routine, non-destructive call: it
    /// runs without a dialog. `reason` is short text for the log.
    AutoApproved { reason: &'static str },
    /// The user must confirm; this is the dialog content.
    Ask(ApprovalSpec),
}

/// Routine, non-destructive built-in calls that Auto-Allow Permissions may
/// approve by itself. This is the only list: every tool that is not named
/// here (writes, deletion, desktop input, clipboard, window changes, terminal,
/// code, executables found on disk, plugins, MCP servers and any future tool)
/// keeps its explicit confirmation. The file and application restrictions
/// still run unchanged in `execute`.
fn auto_allow_reason(name: &str, args: &Value) -> Option<&'static str> {
    match name {
        // Reading a home-folder file; credential stores, browser profiles and
        // Sollstice's own data stay blocked in `system::read_file`.
        "read_file" => Some("reading a file in the home folder"),
        // Adds one new folder; it never overwrites or removes anything.
        "create_folder" => Some("creating a folder in the home folder"),
        // Opens an http/https link in the default browser (scheme checked in
        // `system::open_url`).
        "open_url" => Some("opening an http(s) link"),
        // Registered applications only: Windows apps, App Paths entries and
        // Start Menu shortcuts with a verified program target. A file found
        // on disk is never covered, even in a program folder, because its
        // identity is not verified.
        "open_application" => {
            match crate::finder::launch_plan(&arg_str(args, "name").unwrap_or_default()) {
                crate::finder::LaunchPlan::Installed { .. } => {
                    Some("opening a registered application")
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Tool-level view of the Auto-Allow list for diagnostics and the tool table:
/// what Auto-Allow Permissions can approve by itself for this tool. `None`
/// means the tool is never auto-approved.
pub fn auto_allow_label(name: &str) -> Option<&'static str> {
    match name {
        "read_file" => Some("Auto-Allow approves reads of home-folder files"),
        "create_folder" => Some("Auto-Allow approves creating folders"),
        "open_url" => Some("Auto-Allow approves http(s) links"),
        "open_application" => {
            Some("Auto-Allow approves registered apps; executables found on disk still ask")
        }
        _ => None,
    }
}

/// The single approval gate for every tool call: built-in tools, plugins, MCP
/// servers and any future integration. The model cannot bypass it; only the
/// user's settings decide.
///
/// 1. Build the dialog content for the call (`None` means it never asks).
/// 2. If it asks and Auto-Allow Permissions is on, a routine built-in call
///    from `auto_allow_reason` is approved automatically. Extension tools are
///    third-party code, so they are never auto-approved.
/// 3. Otherwise the call waits for the user's explicit decision in the agent
///    loop (`chat:approval`), where denial, timeout and cancellation all mean
///    "no".
pub fn gate(
    ext: Option<&crate::plugins::ExtTool>,
    name: &str,
    args: &Value,
    settings: &Settings,
) -> GateDecision {
    let spec = match ext {
        Some(ext) => crate::plugins::extension_approval(ext, args),
        None => approval_spec(name, args, settings),
    };
    let Some(spec) = spec else {
        return GateDecision::Allow;
    };
    if ext.is_none() && settings.privacy.auto_allow_permissions {
        if let Some(reason) = auto_allow_reason(name, args) {
            return GateDecision::AutoApproved { reason };
        }
    }
    GateDecision::Ask(spec)
}

// ---------------------------------------------------------------------------
// Execution
// ---------------------------------------------------------------------------

fn fail(message: impl Into<String>) -> ActionResult {
    let message = message.into();
    ActionResult {
        ok: false,
        summary: message.clone(),
        output: format!("Error: {message}"),
        denied: false,
    }
}

/// Execute a tool after any required approval has already been granted.
/// Blocking Windows and filesystem calls run on a worker thread.
pub async fn execute(
    name: &str,
    raw_args: &Value,
    db: &Database,
    data_dir: &Path,
    settings: &Settings,
) -> ActionResult {
    let args = normalise_arguments(raw_args);
    if let Some(reason) = tool_block_reason(name, settings) {
        return fail(format!(
            "{reason}. Do not retry this tool; tell the user what is needed."
        ));
    }
    match name {
        "get_screen_context" => {
            let win = system::active_window();
            let cursor = system::cursor_position();
            let (w, h) = system::screen_size();
            let output = format!(
                "Active window: {} (app: {}, pid: {})\nPointer: ({}, {})\nPrimary screen: {}x{} physical pixels\nNote: this is live context. It does not include a new screenshot.",
                if win.title.is_empty() { "(untitled)" } else { &win.title },
                if win.app.is_empty() { "unknown" } else { &win.app },
                win.pid,
                cursor.x,
                cursor.y,
                w,
                h
            );
            ActionResult {
                ok: true,
                summary: format!(
                    "Checked desktop context: {} · pointer at ({}, {})",
                    if win.app.is_empty() {
                        "unknown app"
                    } else {
                        &win.app
                    },
                    cursor.x,
                    cursor.y
                ),
                output,
                denied: false,
            }
        }
        "move_mouse" => {
            let (Some(x), Some(y)) = (arg_i32(&args, "x"), arg_i32(&args, "y")) else {
                return fail("move_mouse needs integer x and y coordinates.");
            };
            match tokio::task::spawn_blocking(move || system::move_mouse(x, y)).await {
                Ok(Ok(())) => ActionResult {
                    ok: true,
                    summary: format!("Moved the pointer to ({x}, {y})"),
                    output: format!("Pointer moved to ({x}, {y})."),
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Pointer task failed: {e}")),
            }
        }
        "click" => {
            let (Some(x), Some(y)) = (arg_i32(&args, "x"), arg_i32(&args, "y")) else {
                return fail("click needs integer x and y coordinates.");
            };
            let button = arg_str(&args, "button").unwrap_or_else(|| "left".into());
            let double = arg_bool(&args, "double", false);
            let label = if double {
                format!("Double-clicked at ({x}, {y})")
            } else {
                format!("{}-clicked at ({x}, {y})", button)
            };
            match tokio::task::spawn_blocking(move || system::click(x, y, &button, double)).await {
                Ok(Ok(())) => ActionResult {
                    ok: true,
                    summary: label.clone(),
                    output: format!("{label}."),
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Mouse task failed: {e}")),
            }
        }
        "type_text" => {
            let Some(text) = arg_str(&args, "text") else {
                return fail("type_text needs a `text` string.");
            };
            let label = format!(
                "Typed {} characters: “{}”",
                text.chars().count(),
                preview_text(&text, 60)
            );
            match tokio::task::spawn_blocking(move || system::type_text(&text)).await {
                Ok(Ok(())) => ActionResult {
                    ok: true,
                    summary: label,
                    output: "Text was typed into the focused window.".into(),
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Keyboard task failed: {e}")),
            }
        }
        "press_key" => {
            let Some(key) = arg_str(&args, "key") else {
                return fail("press_key needs a `key` string, for example ENTER or CTRL+L.");
            };
            let shown = key.to_uppercase();
            match tokio::task::spawn_blocking(move || system::press_key(&key)).await {
                Ok(Ok(())) => ActionResult {
                    ok: true,
                    summary: format!("Pressed {shown}"),
                    output: format!("Pressed {shown} in the focused window."),
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Keyboard task failed: {e}")),
            }
        }
        "scroll" => {
            let (Some(x), Some(y), Some(amount)) =
                (arg_i32(&args, "x"), arg_i32(&args, "y"), arg_i32(&args, "amount"))
            else {
                return fail("scroll needs integer x, y and amount values (amount is in wheel notches).");
            };
            let horizontal = arg_bool(&args, "horizontal", false);
            let direction = match (horizontal, amount >= 0) {
                (false, true) => "up",
                (false, false) => "down",
                (true, true) => "right",
                (true, false) => "left",
            };
            let label = format!("Scrolled {direction} by {} notches at ({x}, {y})", amount.abs());
            match tokio::task::spawn_blocking(move || system::scroll(x, y, amount, horizontal)).await {
                Ok(Ok(())) => ActionResult {
                    ok: true,
                    summary: label.clone(),
                    output: format!("{label}. The pointer physically moved there and the wheel input was sent."),
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Scroll task failed: {e}")),
            }
        }
        "drag" => {
            let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                arg_i32(&args, "x1"),
                arg_i32(&args, "y1"),
                arg_i32(&args, "x2"),
                arg_i32(&args, "y2"),
            ) else {
                return fail("drag needs integer x1, y1, x2 and y2 coordinates.");
            };
            let button = arg_str(&args, "button").unwrap_or_else(|| "left".into());
            let duration_ms = arg_i32(&args, "duration_ms").unwrap_or(450).clamp(120, 4000) as u64;
            let label = format!("Dragged with the {button} button from ({x1}, {y1}) to ({x2}, {y2})");
            match tokio::task::spawn_blocking(move || {
                system::drag(x1, y1, x2, y2, &button, duration_ms)
            })
            .await
            {
                Ok(Ok(())) => ActionResult {
                    ok: true,
                    summary: label.clone(),
                    output: format!("{label}. The pointer physically moved along the path and the button was released at the end point."),
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Drag task failed: {e}")),
            }
        }
        "ui_control" => {
            let action = ui_control_action(&args);
            if !ui::CONTROL_ACTIONS.contains(&action.as_str()) {
                return fail(format!(
                    "Unknown ui_control action `{action}`. Use invoke, click, double_click, right_click, set_text, focus, select, toggle, expand or collapse."
                ));
            }
            let name = arg_str(&args, "name").unwrap_or_default();
            let automation_id = arg_str(&args, "automation_id").unwrap_or_default();
            if name.trim().is_empty() && automation_id.trim().is_empty() {
                return fail("ui_control needs the control's `name` (visible label) or its `automation_id`.");
            }
            if action == "set_text" && args.get("value").is_none() {
                return fail("ui_control with action set_text needs a `value` string.");
            }
            let request = ControlRequest {
                action: action.clone(),
                name,
                role: arg_str(&args, "role").unwrap_or_default(),
                automation_id,
                value: arg_str(&args, "value").unwrap_or_default(),
                index: arg_i32(&args, "index").map(|i| i.max(0) as u32),
                window: arg_str(&args, "window").unwrap_or_default(),
            };
            let data_dir = data_dir.to_path_buf();
            let outcome = tokio::task::spawn_blocking(move || {
                ui::control(&data_dir, system::current_pid(), &request)
            })
            .await;
            let outcome = match outcome {
                Ok(Ok(o)) => o,
                Ok(Err(e)) => return fail(e),
                Err(e) => return fail(format!("UI Automation task failed: {e}")),
            };
            let target = match &outcome.matched {
                Some(m) => {
                    if m.name.trim().is_empty() {
                        m.role.clone()
                    } else if m.role.trim().is_empty() {
                        format!("“{}”", preview_text(&m.name, 70))
                    } else {
                        format!("{} “{}”", m.role, preview_text(&m.name, 70))
                    }
                }
                None => "the control".to_string(),
            };
            if !outcome.ok {
                let mut message = outcome.message.clone();
                if !outcome.candidates.is_empty() {
                    message.push_str("\nCandidates:\n");
                    message.push_str(
                        &outcome
                            .candidates
                            .iter()
                            .map(|c| format!("- {c}"))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                }
                let mut result = fail(message);
                result.summary = if outcome.count > 1 {
                    format!("{} controls matched; nothing was done", outcome.count)
                } else {
                    "The UI control action did not run".to_string()
                };
                return result;
            }
            let how = if outcome.method.is_empty() {
                String::new()
            } else {
                format!(" via {}", outcome.method)
            };
            let window_part = if outcome.window.trim().is_empty() {
                String::new()
            } else {
                format!(" in “{}”", preview_text(&outcome.window, 80))
            };
            let method = match &outcome.matched {
                Some(m) if !m.bounds.is_empty() => format!(" Bounds: {}.", m.bounds),
                _ => String::new(),
            };
            ActionResult {
                ok: true,
                summary: format!("UI {action}: {target}"),
                output: format!(
                    "{}{how}{window_part}.{method} {}\nThe action was reported as done by Windows UI Automation; check the post-action result.",
                    if outcome.message.trim().is_empty() {
                        format!("Acted on {target}")
                    } else {
                        outcome.message.trim().to_string()
                    },
                    if outcome.count > 1 {
                        format!(" (match {} of {})", outcome.index, outcome.count)
                    } else {
                        String::new()
                    }
                ),
                denied: false,
            }
        }
        "screenshot" => fail(
            "The screenshot tool runs inside Sollstice's agent loop, which supplies the screenshot and the vision model. This fallback cannot take it.",
        ),
        "open_application" => {
            let Some(app) = arg_str(&args, "name") else {
                return fail("open_application needs an application `name`.");
            };
            match tokio::task::spawn_blocking(move || system::launch_application(&app)).await {
                Ok(Ok(msg)) => ActionResult {
                    ok: true,
                    summary: msg.trim_end_matches('.').to_string(),
                    output: msg,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Launch task failed: {e}")),
            }
        }
        "open_url" => {
            let Some(url) = arg_str(&args, "url") else {
                return fail("open_url needs a `url`.");
            };
            match tokio::task::spawn_blocking(move || system::open_url(&url)).await {
                Ok(Ok(msg)) => ActionResult {
                    ok: true,
                    summary: "Opened a link in the browser".into(),
                    output: msg,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Browser task failed: {e}")),
            }
        }
        "list_directory" => {
            let raw = arg_str(&args, "path").unwrap_or_else(|| "~".into());
            let data_dir = data_dir.to_path_buf();
            match tokio::task::spawn_blocking(move || system::list_directory(&raw, &data_dir)).await
            {
                Ok(Ok((summary, output))) => ActionResult {
                    ok: true,
                    summary,
                    output,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Folder task failed: {e}")),
            }
        }
        "read_file" => {
            let Some(raw) = arg_str(&args, "path") else {
                return fail("read_file needs a `path`.");
            };
            let data_dir = data_dir.to_path_buf();
            match tokio::task::spawn_blocking(move || system::read_file(&raw, &data_dir)).await {
                Ok(Ok((summary, output))) => ActionResult {
                    ok: true,
                    summary,
                    output,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("File task failed: {e}")),
            }
        }
        "write_file" => {
            let Some(raw) = arg_str(&args, "path") else {
                return fail("write_file needs a `path`.");
            };
            let Some(content) = arg_str(&args, "content") else {
                return fail("write_file needs `content`.");
            };
            let append = arg_bool(&args, "append", false);
            let data_dir = data_dir.to_path_buf();
            match tokio::task::spawn_blocking(move || {
                system::write_file(&raw, &content, append, &data_dir)
            })
            .await
            {
                Ok(Ok((summary, output))) => ActionResult {
                    ok: true,
                    summary,
                    output,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("File task failed: {e}")),
            }
        }
        "remember" => {
            if !settings.memory.enabled {
                return fail("Long-term memory is turned off in Settings → Intelligence. Ask the user to turn it on first.");
            }
            let Some(content) = arg_str(&args, "content") else {
                return fail("remember needs `content`.");
            };
            if memory::looks_secret(&content) {
                return fail(
                    "Sollstice does not save passwords, API keys or other secrets in memory.",
                );
            }
            let category = arg_str(&args, "category").unwrap_or_else(|| "fact".into());
            match db.upsert_memory(&content, &category, "agent") {
                Ok((m, true)) => ActionResult {
                    ok: true,
                    summary: format!("Saved a memory: “{}”", preview_text(&m.content, 70)),
                    output: format!(
                        "Saved to long-term memory (id {}, category {}).",
                        m.id, m.category
                    ),
                    denied: false,
                },
                Ok((m, false)) => ActionResult {
                    ok: true,
                    summary: format!("Already remembered: “{}”", preview_text(&m.content, 70)),
                    output: format!(
                        "An equivalent memory already exists (id {}, category {}). Sollstice refreshed it instead of adding a duplicate.",
                        m.id, m.category
                    ),
                    denied: false,
                },
                Err(e) => fail(e),
            }
        }
        "search_memory" => {
            if !settings.memory.enabled {
                return fail("Long-term memory is turned off in Settings → Intelligence.");
            }
            let Some(query) = arg_str(&args, "query") else {
                return fail("search_memory needs a `query`.");
            };
            let limit = arg_i32(&args, "limit").unwrap_or(5).clamp(1, 20) as usize;
            match db.list_memories(Some(&query), None) {
                Ok(memories) => {
                    let shown: Vec<_> = memories.into_iter().take(limit).collect();
                    if shown.is_empty() {
                        ActionResult {
                            ok: true,
                            summary: format!("No memories matched “{}”", preview_text(&query, 50)),
                            output: "No matching memories were found.".into(),
                            denied: false,
                        }
                    } else {
                        let output = shown
                            .iter()
                            .map(|m| format!("- [{}] {} (id: {})", m.category, m.content, m.id))
                            .collect::<Vec<_>>()
                            .join("\n");
                        ActionResult {
                            ok: true,
                            summary: format!(
                                "Found {} {} about “{}”",
                                shown.len(),
                                if shown.len() == 1 {
                                    "memory"
                                } else {
                                    "memories"
                                },
                                preview_text(&query, 50)
                            ),
                            output,
                            denied: false,
                        }
                    }
                }
                Err(e) => fail(e),
            }
        }
        "update_plan" => match plan::apply_update(None, &args) {
            Ok(p) => ActionResult {
                ok: true,
                summary: format!("Plan: {}", p.summary()),
                output: format!("Plan recorded.\n{}", plan::plan_reminder(&p)),
                denied: false,
            },
            Err(e) => fail(e),
        },
        "get_desktop_context" => {
            if !settings.ai.context_enabled {
                return fail(
                    "Desktop context awareness is turned off in Settings → Intelligence (Context).",
                );
            }
            let include_apps =
                arg_bool(&args, "include_open_apps", true) && settings.ai.context_include_apps;
            let want_elements = arg_bool(&args, "include_elements", false);
            let elements_allowed = settings.ai.context_include_elements;
            let data_dir = data_dir.to_path_buf();
            let ctx = tokio::task::spawn_blocking(move || {
                context::collect(
                    &data_dir,
                    context::shared_cache(),
                    include_apps,
                    want_elements && elements_allowed,
                    system::current_pid(),
                )
            })
            .await;
            let Ok(ctx) = ctx else {
                return fail("The desktop context task failed.");
            };
            let mut output = format!(
                "Active application: {}\nActive window title: {}\nPointer: ({}, {})\nPrimary screen: {}×{}\n",
                if ctx.active_app.is_empty() { "unknown" } else { &ctx.active_app },
                if ctx.active_title.is_empty() { "(none)" } else { &ctx.active_title },
                ctx.pointer_x,
                ctx.pointer_y,
                ctx.screen_width,
                ctx.screen_height
            );
            if include_apps {
                if ctx.open_windows.is_empty() {
                    output.push_str("Open windows: (none listed)\n");
                } else {
                    output.push_str(&format!(
                        "Open windows ({}):\n{}",
                        ctx.open_windows.len(),
                        context::format_window_list(&ctx.open_windows)
                            .split("; ")
                            .map(|w| format!("- {w}\n"))
                            .collect::<String>()
                    ));
                }
            }
            if want_elements {
                if !elements_allowed {
                    output.push_str("Visible interface elements: turned off. The user can enable UI Automation reading in Settings → Intelligence (Context).\n");
                } else if ctx.elements.is_empty() {
                    output.push_str(&format!(
                        "Visible interface elements: none read ({})\n",
                        ctx.elements_note.as_deref().unwrap_or("no details")
                    ));
                } else {
                    output.push_str(&format!(
                        "Visible interface elements ({}):\n{}\n",
                        ctx.elements.len(),
                        context::format_elements(&ctx.elements)
                    ));
                }
            }
            output.push_str("Note: this is live local context, collected read-only. It does not include a new screenshot.\n");
            ActionResult {
                ok: true,
                summary: format!(
                    "Desktop context: {} — {}",
                    if ctx.active_app.is_empty() {
                        "unknown app"
                    } else {
                        &ctx.active_app
                    },
                    preview_text(&ctx.active_title, 60)
                ),
                output,
                denied: false,
            }
        }
        "list_open_apps" => match tokio::task::spawn_blocking(system::list_open_windows).await {
            Ok(windows) => {
                if windows.is_empty() {
                    ActionResult {
                        ok: true,
                        summary: "No other windows are open".into(),
                        output: "No visible application windows were found.".into(),
                        denied: false,
                    }
                } else {
                    let output = windows
                        .iter()
                        .map(|w| format!("- {} — “{}”", w.app, w.title))
                        .collect::<Vec<_>>()
                        .join("\n");
                    ActionResult {
                        ok: true,
                        summary: format!("{} open windows", windows.len()),
                        output: format!("Open windows ({}):\n{output}", windows.len()),
                        denied: false,
                    }
                }
            }
            Err(e) => fail(format!("Window list task failed: {e}")),
        },
        "search_files" => {
            let Some(query) = arg_str(&args, "query") else {
                return fail("search_files needs a `query`.");
            };
            let raw = arg_str(&args, "path").unwrap_or_default();
            let options = crate::finder::SearchOptions {
                kind: crate::finder::SearchKind::parse(
                    &arg_str(&args, "kind").unwrap_or_else(|| "all".into()),
                ),
                refresh: arg_bool(&args, "refresh", false),
                deep: arg_bool(&args, "deep", false),
                include_network: arg_bool(&args, "all_drives", false),
            };
            let data_dir = data_dir.to_path_buf();
            match tokio::task::spawn_blocking(move || {
                crate::finder::search(&query, &raw, options, &data_dir)
            })
            .await
            {
                Ok(Ok(outcome)) => ActionResult {
                    ok: true,
                    summary: outcome.summary,
                    output: outcome.output,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("File search task failed: {e}")),
            }
        }
        "system_info" => {
            let (summary, output) = system::system_info();
            ActionResult {
                ok: true,
                summary,
                output,
                denied: false,
            }
        }
        "clipboard_read" => match tokio::task::spawn_blocking(system::clipboard_read).await {
            Ok(Ok(text)) => {
                if text.trim().is_empty() {
                    ActionResult {
                        ok: true,
                        summary: "Clipboard has no text".into(),
                        output: "The clipboard is empty or contains no text.".into(),
                        denied: false,
                    }
                } else {
                    let chars = text.chars().count();
                    let body: String = text.chars().take(8000).collect();
                    ActionResult {
                        ok: true,
                        summary: format!("Read {chars} characters from the clipboard"),
                        output: format!(
                            "Clipboard text ({chars} characters{}):\n{body}",
                            if chars > 8000 {
                                ", first 8,000 shown"
                            } else {
                                ""
                            }
                        ),
                        denied: false,
                    }
                }
            }
            Ok(Err(e)) => fail(e),
            Err(e) => fail(format!("Clipboard task failed: {e}")),
        },
        "clipboard_set" => {
            let Some(text) = arg_str(&args, "text") else {
                return fail("clipboard_set needs `text`.");
            };
            let count = text.chars().count();
            match tokio::task::spawn_blocking(move || system::clipboard_write(&text)).await {
                Ok(Ok(())) => ActionResult {
                    ok: true,
                    summary: format!("Copied {count} characters to the clipboard"),
                    output: format!("Copied {count} characters to the clipboard."),
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Clipboard task failed: {e}")),
            }
        }
        "manage_window" => {
            let Some(action) = arg_str(&args, "action") else {
                return fail(
                    "manage_window needs an `action` (focus, minimize, restore, maximize, close, move or resize).",
                );
            };
            let Some(target) = arg_str(&args, "match") else {
                return fail(
                    "manage_window needs a `match` string (app or executable name, or part of the window title).",
                );
            };
            let x = arg_i32(&args, "x");
            let y = arg_i32(&args, "y");
            let width = arg_i32(&args, "width");
            let height = arg_i32(&args, "height");
            match tokio::task::spawn_blocking(move || {
                system::manage_window_geometry(&action, &target, x, y, width, height)
            })
            .await
            {
                Ok(Ok(summary)) => ActionResult {
                    ok: true,
                    summary: summary.clone(),
                    output: format!("{summary}. The result was checked after the action."),
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Window task failed: {e}")),
            }
        }
        "create_folder" => {
            let Some(raw) = arg_str(&args, "path") else {
                return fail("create_folder needs a `path`.");
            };
            let data_dir = data_dir.to_path_buf();
            match tokio::task::spawn_blocking(move || system::create_folder(&raw, &data_dir)).await
            {
                Ok(Ok((summary, output))) => ActionResult {
                    ok: true,
                    summary,
                    output,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Folder task failed: {e}")),
            }
        }
        "delete_path" => {
            let Some(raw) = arg_str(&args, "path") else {
                return fail("delete_path needs a `path`.");
            };
            let data_dir = data_dir.to_path_buf();
            match tokio::task::spawn_blocking(move || system::delete_path(&raw, &data_dir)).await {
                Ok(Ok((summary, output))) => ActionResult {
                    ok: true,
                    summary,
                    output,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Delete task failed: {e}")),
            }
        }
        "run_command" => {
            if !settings.tools.terminal_enabled {
                return fail("Terminal access is turned off. The user can enable it in Settings → Intelligence → Tools & permissions. Even then, every command needs approval.");
            }
            let Some(command) = arg_str(&args, "command") else {
                return fail("run_command needs a `command`.");
            };
            match tokio::task::spawn_blocking(move || system::run_command(&command)).await {
                Ok(Ok((summary, output))) => ActionResult {
                    ok: true,
                    summary,
                    output,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Command task failed: {e}")),
            }
        }
        "run_code" => {
            if !settings.tools.code_execution_enabled {
                return fail("Code execution is turned off. The user can enable it in Settings → Intelligence → Tools & permissions. Even then, every snippet needs approval.");
            }
            let Some(language) = arg_str(&args, "language") else {
                return fail("run_code needs a `language` (powershell, python or javascript).");
            };
            let Some(code) = arg_str(&args, "code") else {
                return fail("run_code needs `code`.");
            };
            let data_dir = data_dir.to_path_buf();
            match tokio::task::spawn_blocking(move || system::run_code(&language, &code, &data_dir))
                .await
            {
                Ok(Ok((summary, output))) => ActionResult {
                    ok: true,
                    summary,
                    output,
                    denied: false,
                },
                Ok(Err(e)) => fail(e),
                Err(e) => fail(format!("Code task failed: {e}")),
            }
        }
        other => fail(format!("Unknown tool `{other}`.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names_of(defs: &[Value]) -> Vec<String> {
        defs.iter()
            .map(|d| {
                d["function"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn definitions_cover_expected_tools() {
        let defs = tool_definitions(&Settings::default());
        let names: Vec<String> = defs
            .iter()
            .map(|d| {
                d["function"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        for expected in [
            "get_screen_context",
            "move_mouse",
            "click",
            "type_text",
            "press_key",
            "open_application",
            "open_url",
            "list_directory",
            "read_file",
            "write_file",
            "remember",
            "search_memory",
            "update_plan",
            "get_desktop_context",
            "list_open_apps",
            "search_files",
            "system_info",
            "clipboard_read",
            "clipboard_set",
            "manage_window",
            "create_folder",
            "delete_path",
        ] {
            assert!(
                names.contains(&expected.to_string()),
                "missing tool {expected}"
            );
        }
        // Dangerous tools are opt-in.
        assert!(!names.contains(&"run_command".to_string()));
        assert!(!names.contains(&"run_code".to_string()));
        let mut settings = Settings::default();
        settings.tools.terminal_enabled = true;
        settings.tools.code_execution_enabled = true;
        let enabled = names_of(&tool_definitions(&settings));
        assert!(enabled.contains(&"run_command".to_string()));
        assert!(enabled.contains(&"run_code".to_string()));
    }

    #[test]
    fn catalog_matches_definitions_and_permission_model() {
        let mut settings = Settings::default();
        settings.tools.terminal_enabled = true;
        settings.tools.code_execution_enabled = true;
        let catalog = tool_catalog(&settings);
        let defined = names_of(&tool_definitions(&settings));
        assert_eq!(catalog.len(), defined.len());
        for spec in &catalog {
            assert!(
                defined.contains(&spec.name.to_string()),
                "catalog tool {} has no definition",
                spec.name
            );
        }
        for always in [
            "delete_path",
            "clipboard_read",
            "clipboard_set",
            "manage_window",
            "run_command",
            "run_code",
        ] {
            let spec = catalog.iter().find(|s| s.name == always).unwrap();
            assert_eq!(spec.approval, "always", "{always} must always ask");
        }
        // Turning every privacy confirmation off must not unlock the always-ask tools.
        settings.privacy.confirm_clicks = false;
        settings.privacy.confirm_typing = false;
        settings.privacy.confirm_launch = false;
        settings.privacy.confirm_files = false;
        assert!(approval_spec("delete_path", &json!({"path": "a.txt"}), &settings).is_some());
        assert!(approval_spec("clipboard_read", &json!({}), &settings).is_some());
        assert!(approval_spec("clipboard_set", &json!({"text": "x"}), &settings).is_some());
        assert!(approval_spec(
            "manage_window",
            &json!({"action": "focus", "match": "x"}),
            &settings
        )
        .is_some());
        assert!(approval_spec("run_command", &json!({"command": "dir"}), &settings).is_some());
        assert!(approval_spec(
            "run_code",
            &json!({"language": "python", "code": "print(1)"}),
            &settings
        )
        .is_some());
        assert!(approval_spec("search_files", &json!({"query": "notes"}), &settings).is_none());
        assert!(approval_spec("system_info", &json!({}), &settings).is_none());
        assert!(approval_spec("update_plan", &json!({"steps": []}), &settings).is_none());
    }

    #[test]
    fn danger_approvals_show_the_exact_payload() {
        let settings = Settings::default();
        let cmd = approval_spec(
            "run_command",
            &json!({"command": "del notes.txt"}),
            &settings,
        )
        .unwrap();
        assert!(cmd.summary.contains("del notes.txt"));
        assert!(cmd.risk.contains("user rights"));
        let del = approval_spec("delete_path", &json!({"path": "notes.txt"}), &settings).unwrap();
        assert!(del.summary.contains("notes.txt"));
        assert!(del.risk.contains("cannot be restored"));
        let code = approval_spec(
            "run_code",
            &json!({"language": "python", "code": "print('hi')"}),
            &settings,
        )
        .unwrap();
        assert!(code.summary.contains("python"));
        assert!(code.summary.contains("print('hi')"));
    }

    #[test]
    fn approval_policy_respects_settings() {
        let mut settings = Settings::default();
        let click = json!({"x": 10, "y": 20, "button": "left"});
        assert!(approval_spec("click", &click, &settings).is_some());
        assert!(approval_spec("move_mouse", &click, &settings).is_none());
        assert!(approval_spec("remember", &json!({"content":"x"}), &settings).is_none());
        assert!(approval_spec(
            "write_file",
            &json!({"path":"a.txt","content":"hi"}),
            &settings
        )
        .is_some());
        settings.privacy.confirm_clicks = false;
        assert!(approval_spec("click", &click, &settings).is_none());
        settings.privacy.confirm_files = false;
        assert!(approval_spec(
            "write_file",
            &json!({"path":"a.txt","content":"hi"}),
            &settings
        )
        .is_none());
    }

    #[test]
    fn untrusted_executables_always_need_approval() {
        let mut settings = Settings::default();
        settings.privacy.confirm_launch = false;
        // Known Windows apps stay quiet when the setting is off.
        assert!(
            approval_spec("open_application", &json!({"name": "notepad"}), &settings).is_none()
        );
        // Refused names fail in execute; they never open an approval dialog.
        assert!(approval_spec("open_application", &json!({"name": "cmd"}), &settings).is_none());
        let dir =
            std::env::temp_dir().join(format!("sollstice-approval-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("totally_safe_tool.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let spec = approval_spec(
            "open_application",
            &json!({"name": exe.to_string_lossy()}),
            &settings,
        )
        .expect("an executable outside the program folders must always ask");
        assert!(spec.risk.contains("not a registered application"));
        assert!(spec.summary.contains("totally_safe_tool.exe"));
        let _ = std::fs::remove_dir_all(&dir);
        settings.privacy.confirm_launch = true;
        assert!(
            approval_spec("open_application", &json!({"name": "notepad"}), &settings).is_some()
        );
    }

    #[test]
    fn approval_summaries_show_the_real_action() {
        let settings = Settings::default();
        let spec = approval_spec("type_text", &json!({"text": "hello\nworld"}), &settings).unwrap();
        assert!(spec.summary.contains("11 characters"));
        assert!(spec.summary.contains("hello↵world"));
        let spec = approval_spec(
            "open_url",
            &json!({"url": "https://example.com"}),
            &settings,
        )
        .unwrap();
        assert!(spec.summary.contains("https://example.com"));
    }

    #[test]
    fn auto_allow_only_covers_routine_actions() {
        let mut settings = Settings::default();
        // Off by default: a routine read asks.
        assert!(matches!(
            gate(None, "read_file", &json!({"path": "notes.txt"}), &settings),
            GateDecision::Ask(_)
        ));
        settings.privacy.auto_allow_permissions = true;

        // Routine, non-destructive calls run without a dialog.
        for (name, args) in [
            ("read_file", json!({"path": "notes.txt"})),
            ("create_folder", json!({"path": "New Folder"})),
            ("open_url", json!({"url": "https://example.com"})),
            ("open_application", json!({"name": "notepad"})),
        ] {
            assert!(
                matches!(
                    gate(None, name, &args, &settings),
                    GateDecision::AutoApproved { .. }
                ),
                "{name} should be auto-approved when Auto-Allow is on"
            );
        }

        // Destructive and sensitive calls always ask, even with Auto-Allow on
        // and every privacy confirmation left at its default.
        for (name, args) in [
            ("write_file", json!({"path": "a.txt", "content": "hi"})),
            (
                "write_file",
                json!({"path": "a.txt", "content": "hi", "append": true}),
            ),
            ("delete_path", json!({"path": "a.txt"})),
            ("click", json!({"x": 1, "y": 2})),
            ("type_text", json!({"text": "hi"})),
            ("press_key", json!({"key": "ENTER"})),
            ("clipboard_read", json!({})),
            ("clipboard_set", json!({"text": "x"})),
            ("manage_window", json!({"action": "focus", "match": "x"})),
            ("run_command", json!({"command": "dir"})),
            (
                "run_code",
                json!({"language": "python", "code": "print(1)"}),
            ),
        ] {
            assert!(
                matches!(gate(None, name, &args, &settings), GateDecision::Ask(_)),
                "{name} must still ask when Auto-Allow is on"
            );
        }

        // Tools that never ask stay quiet with Auto-Allow off and on.
        for name_args in [
            ("list_directory", json!({"path": "~"})),
            ("search_files", json!({"query": "notes"})),
            ("system_info", json!({})),
        ] {
            let (name, args) = name_args;
            assert!(matches!(
                gate(None, name, &args, &settings),
                GateDecision::Allow
            ));
        }

        // An executable found on disk is never auto-approved, even when
        // Auto-Allow is on.
        let dir =
            std::env::temp_dir().join(format!("sollstice-auto-allow-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("totally_safe_tool.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        assert!(matches!(
            gate(
                None,
                "open_application",
                &json!({"name": exe.to_string_lossy()}),
                &settings
            ),
            GateDecision::Ask(_)
        ));
        let _ = std::fs::remove_dir_all(&dir);

        // Refused names never need a dialog and are never auto-approved:
        // `execute` rejects them.
        assert!(matches!(
            gate(None, "open_application", &json!({"name": "cmd"}), &settings),
            GateDecision::Allow
        ));
        assert!(matches!(
            gate(None, "open_application", &json!({"name": ""}), &settings),
            GateDecision::Allow
        ));

        // Turning Auto-Allow off returns to the existing behaviour: the
        // routine read asks again.
        settings.privacy.auto_allow_permissions = false;
        assert!(matches!(
            gate(None, "read_file", &json!({"path": "notes.txt"}), &settings),
            GateDecision::Ask(_)
        ));
    }

    #[test]
    fn auto_allow_never_covers_extension_or_unknown_tools() {
        let mut settings = Settings::default();
        settings.privacy.auto_allow_permissions = true;
        let mut ext = crate::plugins::ExtTool {
            name: "mcp__notes__read_file".into(),
            original_name: "read_file".into(),
            description: "Read a note".into(),
            parameters: json!({"type": "object", "properties": {}}),
            approval: "always".into(),
            source: "mcp".into(),
            source_id: "notes".into(),
            source_name: "Notes".into(),
        };
        // A tool from an MCP server or plugin always asks, even when its name
        // or declared approval looks harmless: it is third-party code.
        assert!(matches!(
            gate(Some(&ext), &ext.name, &json!({"path": "a.txt"}), &settings),
            GateDecision::Ask(_)
        ));
        ext.source = "plugin".into();
        ext.name = "plugin__notes__create_folder".into();
        ext.original_name = "create_folder".into();
        assert!(matches!(
            gate(Some(&ext), &ext.name, &json!({"path": "x"}), &settings),
            GateDecision::Ask(_)
        ));
        // An extension tool whose effective approval is `none` still runs
        // without a dialog, as before.
        ext.approval = "none".into();
        ext.name = "mcp__notes__list_tags".into();
        assert!(matches!(
            gate(Some(&ext), &ext.name, &json!({}), &settings),
            GateDecision::Allow
        ));
        // Unknown or future tool names have no Auto-Allow entry.
        assert!(auto_allow_reason("future_integration", &json!({})).is_none());
        assert!(auto_allow_reason("click", &json!({"x": 1, "y": 2})).is_none());
        assert!(
            auto_allow_reason("write_file", &json!({"path": "a.txt", "content": "x"})).is_none()
        );
    }

    #[test]
    fn normalise_arguments_accepts_strings() {
        assert_eq!(normalise_arguments(&json!("{\"x\": 1}"))["x"], 1);
        assert_eq!(normalise_arguments(&Value::Null), json!({}));
    }

    #[tokio::test]
    async fn memory_tools_work_without_approval() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let settings = Settings::default();
        let r = execute(
            "remember",
            &json!({"content": "The user likes tea", "category": "preference"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok, "{}", r.output);
        let r = execute(
            "search_memory",
            &json!({"query": "tea"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok);
        assert!(r.output.contains("likes tea"));
        let r = execute(
            "search_memory",
            &json!({"query": "coffee"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok);
        assert!(r.output.contains("No matching"));
        // Duplicate detection keeps one copy.
        let r = execute(
            "remember",
            &json!({"content": "the user likes tea", "category": "preference"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok);
        assert!(r.output.contains("duplicate"));
        assert_eq!(db.list_memories(None, None).unwrap().len(), 1);
        // Secrets are refused.
        let r = execute(
            "remember",
            &json!({"content": "The user's password is hunter2"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);
        assert!(r.output.contains("secrets"));
        // Memory master switch off.
        let mut off = Settings::default();
        off.memory.enabled = false;
        let r = execute(
            "remember",
            &json!({"content": "The user has a dog"}),
            &db,
            &dir,
            &off,
        )
        .await;
        assert!(!r.ok);
        assert!(r.output.contains("turned off"));
    }

    #[tokio::test]
    async fn dangerous_tools_are_refused_when_switched_off() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let settings = Settings::default();
        let r = execute(
            "run_command",
            &json!({"command": "echo hi"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);
        assert!(r.output.contains("turned off"));
        let r = execute(
            "run_code",
            &json!({"language": "python", "code": "print(1)"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);
        assert!(r.output.contains("turned off"));
    }

    #[tokio::test]
    async fn plan_and_system_tools_work() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let settings = Settings::default();
        let r = execute(
            "update_plan",
            &json!({"goal": "Test", "steps": [{"title": "One", "status": "in_progress"}]}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok, "{}", r.output);
        assert!(r.summary.contains("Test"));
        let r = execute("update_plan", &json!({"steps": []}), &db, &dir, &settings).await;
        assert!(!r.ok);
        let r = execute("system_info", &json!({}), &db, &dir, &settings).await;
        assert!(r.ok);
        assert!(r.output.contains("Logical CPUs"));
    }

    #[test]
    fn provider_privacy_gates_data_tools() {
        let mut s = Settings::default();
        let names = |s: &Settings| names_of(&tool_definitions(s));
        assert!(names(&s).contains(&"search_memory".to_string()));
        assert!(names(&s).contains(&"get_desktop_context".to_string()));
        s.ai.context_enabled = false;
        assert!(!names(&s).contains(&"get_desktop_context".to_string()));
        assert!(
            !tool_catalog(&s)
                .iter()
                .find(|t| t.name == "get_desktop_context")
                .unwrap()
                .enabled
        );
        assert!(names(&s).contains(&"list_open_apps".to_string()));
        s.ai.context_enabled = true;
        s.memory.enabled = false;
        let list = names(&s);
        assert!(!list.contains(&"search_memory".to_string()));
        assert!(!list.contains(&"remember".to_string()));
        // Cloud provider with sharing off withholds every data-bearing tool.
        s.memory.enabled = true;
        s.ai.provider = "openai".into();
        let list = names(&s);
        for name in [
            "get_desktop_context",
            "list_open_apps",
            "get_screen_context",
            "remember",
            "search_memory",
        ] {
            assert!(
                !list.iter().any(|n| n == name),
                "{name} must be withheld from the cloud model"
            );
            let spec = tool_catalog(&s)
                .into_iter()
                .find(|t| t.name == name)
                .unwrap();
            assert!(!spec.enabled, "{name} must be shown as off");
            assert!(spec.note.is_some());
        }
        // Sharing each switch re-enables only the matching tools.
        s.ai.cloud_share_context = true;
        let list = names(&s);
        assert!(list.iter().any(|n| n == "get_desktop_context"));
        assert!(list.iter().any(|n| n == "list_open_apps"));
        assert!(
            !list.iter().any(|n| n == "get_screen_context"),
            "screen context stays local"
        );
        assert!(!list.iter().any(|n| n == "search_memory"));
        s.ai.cloud_share_memory = true;
        let list = names(&s);
        assert!(list.iter().any(|n| n == "search_memory"));
        assert!(list.iter().any(|n| n == "remember"));
    }

    #[tokio::test]
    async fn cloud_provider_refuses_unshared_data_tools() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let mut settings = Settings::default();
        settings.ai.provider = "openai".into();
        let cases = [
            ("search_memory", json!({"query": "tea"})),
            ("remember", json!({"content": "Likes tea"})),
            ("list_open_apps", json!({})),
            ("get_desktop_context", json!({})),
            ("get_screen_context", json!({})),
        ];
        for (name, args) in &cases {
            let r = execute(name, args, &db, &dir, &settings).await;
            assert!(!r.ok, "{name} must be refused while sharing is off");
            assert!(!r.denied);
            assert!(r.output.contains("cloud provider") || r.output.contains("local Ollama"));
        }
        settings.ai.cloud_share_memory = true;
        let r = execute(
            "search_memory",
            &json!({"query": "tea"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok, "{}", r.output);
        let r = execute(
            "remember",
            &json!({"content": "Likes tea"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok, "{}", r.output);
    }

    #[tokio::test]
    async fn file_tools_search_create_and_delete_work() {
        let db = Database::open_in_memory().unwrap();
        // A data folder that is not the temp folder itself, so the test folder
        // below is not treated as Sollstice's own data.
        let dir = std::env::temp_dir().join(format!(
            "sollstice-data-guard-sentinel-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let settings = Settings::default();
        let unique = format!(
            "sollstice-tooltest-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_millis()
        );
        let folder = std::env::temp_dir().join(&unique);
        let folder_arg = folder.to_string_lossy().to_string();

        let r = execute(
            "create_folder",
            &json!({ "path": folder_arg }),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok, "{}", r.output);
        assert!(folder.is_dir());

        // Sollstice's own data folder stays protected.
        let inside_data = dir.join("protected-child");
        let r = execute(
            "create_folder",
            &json!({ "path": inside_data.to_string_lossy() }),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);
        assert!(r.output.contains("data folder"));
        assert!(!inside_data.exists());

        let file = folder.join("sollstice-notes-about-tools.txt");
        std::fs::write(&file, "hello").unwrap();
        let r = execute(
            "search_files",
            &json!({ "query": "sollstice-notes-about-tools", "path": folder_arg }),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok, "{}", r.output);
        assert!(r.output.contains("sollstice-notes-about-tools.txt"));

        // Deleting a non-empty folder is refused.
        let r = execute(
            "delete_path",
            &json!({ "path": folder_arg }),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);

        // Deleting a single file works.
        let r = execute(
            "delete_path",
            &json!({ "path": file.to_string_lossy() }),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(r.ok, "{}", r.output);
        assert!(!file.exists());

        // Nothing outside the home folder can be deleted.
        let r = execute(
            "delete_path",
            &json!({ "path": "../sollstice-tooltest-outside" }),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);

        // The temp folder is empty now, so removing it succeeds.
        let r = execute(
            "delete_path",
            &json!({ "path": folder_arg }),
            &db,
            &dir,
            &settings,
        )
        .await;
        let _ = std::fs::remove_dir_all(&folder);
        assert!(r.ok, "{}", r.output);
        assert!(!folder.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn unknown_tool_and_bad_args_fail_cleanly() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let settings = Settings::default();
        let r = execute("launch_missiles", &json!({}), &db, &dir, &settings).await;
        assert!(!r.ok);
        let r = execute("move_mouse", &json!({"x": "abc"}), &db, &dir, &settings).await;
        assert!(!r.ok);
    }

    #[test]
    fn desktop_agent_tools_cover_mouse_keyboard_ui_and_screen() {
        let mut settings = Settings::default();
        let names = names_of(&tool_definitions(&settings));
        for expected in ["scroll", "drag", "ui_control", "screenshot"] {
            assert!(
                names.contains(&expected.to_string()),
                "missing tool {expected}"
            );
        }
        let defs = tool_definitions(&settings);
        let mw = defs
            .iter()
            .find(|d| d["function"]["name"] == "manage_window")
            .unwrap();
        let actions = mw["function"]["parameters"]["properties"]["action"]["enum"]
            .as_array()
            .unwrap();
        for action in [
            "focus", "minimize", "restore", "maximize", "close", "move", "resize",
        ] {
            assert!(
                actions.iter().any(|v| v == action),
                "missing action {action}"
            );
        }
        assert!(mw["function"]["parameters"]["properties"]["width"].is_object());
        let ui = defs
            .iter()
            .find(|d| d["function"]["name"] == "ui_control")
            .unwrap();
        let ui_actions = ui["function"]["parameters"]["properties"]["action"]["enum"]
            .as_array()
            .unwrap();
        for action in [
            "invoke",
            "click",
            "double_click",
            "right_click",
            "set_text",
            "select",
        ] {
            assert!(
                ui_actions.iter().any(|v| v == action),
                "missing ui action {action}"
            );
        }
        // The screenshot tool is local-only and needs screen access on.
        settings.ai.provider = "openai".into();
        assert!(!names_of(&tool_definitions(&settings)).contains(&"screenshot".to_string()));
        let mut off = Settings::default();
        off.privacy.allow_screen_capture = false;
        assert!(!names_of(&tool_definitions(&off)).contains(&"screenshot".to_string()));
        assert!(tool_block_reason("screenshot", &off).is_some());
        // Back on local Ollama the tool is offered again.
        settings.ai.provider = "ollama".into();
        assert!(names_of(&tool_definitions(&settings)).contains(&"screenshot".to_string()));
    }

    #[test]
    fn scroll_drag_and_ui_control_follow_click_and_typing_switches() {
        let mut s = Settings::default();
        let scroll = json!({"x": 10, "y": 20, "amount": -3});
        let drag = json!({"x1": 10, "y1": 20, "x2": 100, "y2": 200});
        let invoke = json!({"action": "invoke", "name": "Save"});
        let set_text = json!({"action": "set_text", "name": "File name", "value": "notes.txt"});
        assert!(approval_spec("scroll", &scroll, &s)
            .unwrap()
            .summary
            .contains("down by 3"));
        assert!(approval_spec("drag", &drag, &s)
            .unwrap()
            .summary
            .contains("(10, 20) to (100, 200)"));
        let invoke_spec = approval_spec("ui_control", &invoke, &s).unwrap();
        assert!(invoke_spec.summary.contains("“Save”"));
        assert!(approval_spec("ui_control", &set_text, &s)
            .unwrap()
            .summary
            .contains("notes.txt"));
        s.privacy.confirm_clicks = false;
        assert!(approval_spec("scroll", &scroll, &s).is_none());
        assert!(approval_spec("drag", &drag, &s).is_none());
        assert!(approval_spec("ui_control", &invoke, &s).is_none());
        // set_text still follows the typing switch, also with padded or
        // upper-case spelling (execution trims and lower-cases the action).
        assert!(approval_spec("ui_control", &set_text, &s).is_some());
        let padded = json!({"action": " SET_TEXT ", "name": "File name", "value": "notes.txt"});
        let padded_spec = approval_spec("ui_control", &padded, &s)
            .expect("a padded set_text must still ask for typing approval");
        assert!(padded_spec.title.contains("Write"));
        assert!(padded_spec.summary.contains("notes.txt"));
        let upper = json!({"action": "Set_Text", "name": "File name", "value": "x"});
        assert!(approval_spec("ui_control", &upper, &s).is_some());
        s.privacy.confirm_typing = false;
        assert!(approval_spec("ui_control", &set_text, &s).is_none());
        // Window changes always ask, even with every confirmation off.
        let close = approval_spec(
            "manage_window",
            &json!({"action": "close", "match": "Notepad"}),
            &s,
        )
        .unwrap();
        assert!(close.summary.contains("Close"));
        assert!(close.risk.contains("normal close request"));
        let resize = approval_spec(
            "manage_window",
            &json!({"action": "resize", "match": "Notepad", "width": 800, "height": 600}),
            &s,
        )
        .unwrap();
        assert!(resize.summary.contains("800×600"));
    }

    #[test]
    fn auto_allow_never_covers_new_desktop_controls() {
        let mut s = Settings::default();
        s.privacy.auto_allow_permissions = true;
        for (name, args) in [
            ("scroll", json!({"x": 1, "y": 2, "amount": 1})),
            ("drag", json!({"x1": 1, "y1": 2, "x2": 3, "y2": 4})),
            ("ui_control", json!({"action": "invoke", "name": "OK"})),
            (
                "manage_window",
                json!({"action": "close", "match": "Notepad"}),
            ),
        ] {
            let decision = gate(None, name, &args, &s);
            assert!(
                matches!(decision, GateDecision::Ask(_)),
                "{name} must keep asking even with Auto-Allow on"
            );
            assert!(auto_allow_label(name).is_none());
        }
        // The screenshot tool is a read-only screen look: no dialog when screen access is on.
        assert!(matches!(
            gate(None, "screenshot", &json!({}), &s),
            GateDecision::Allow
        ));
        assert!(auto_allow_label("screenshot").is_none());
    }

    #[tokio::test]
    async fn new_desktop_tools_validate_arguments_before_acting() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let settings = Settings::default();
        let r = execute("scroll", &json!({"x": 1}), &db, &dir, &settings).await;
        assert!(!r.ok);
        assert!(r.output.contains("amount"));
        let r = execute("drag", &json!({"x1": 1, "y1": 2}), &db, &dir, &settings).await;
        assert!(!r.ok);
        let r = execute(
            "ui_control",
            &json!({"action": "explode", "name": "OK"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);
        assert!(r.output.contains("Unknown ui_control action"));
        let r = execute(
            "ui_control",
            &json!({"action": "invoke"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);
        assert!(r.output.contains("automation_id"));
        let r = execute(
            "ui_control",
            &json!({"action": "set_text", "name": "Name"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);
        assert!(r.output.contains("`value`"));
        let r = execute(
            "manage_window",
            &json!({"action": "move", "match": "nothing-open"}),
            &db,
            &dir,
            &settings,
        )
        .await;
        assert!(!r.ok);
        let r = execute("screenshot", &json!({}), &db, &dir, &settings).await;
        assert!(!r.ok);
        assert!(r.output.contains("agent loop"));
    }
}

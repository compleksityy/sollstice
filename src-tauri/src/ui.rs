//! Windows UI Automation helpers shared by screen observation, the agent's
//! screenshot tool and the `ui_control` tool.
//!
//! Two bundled PowerShell helpers do the work with the Windows UI Automation
//! client:
//! - `inspect_ui.ps1` reads visible controls, their text and state (read-only).
//! - `ui_action.ps1` finds one control by accessible name/role and acts on it
//!   through UI Automation patterns, or with a real mouse click at the control
//!   centre as the fallback.
//!
//! Password fields are marked and their value is never read or written. The
//! scripts run hidden (`CREATE_NO_WINDOW`) with a fixed timeout.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

pub const INSPECT_SCRIPT: &str = include_str!("../scripts/inspect_ui.ps1");
pub const ACTION_SCRIPT: &str = include_str!("../scripts/ui_action.ps1");

/// Write a bundled PowerShell helper when it is missing or has changed, then
/// run it with the shared safety flags and a timeout. Returns its stdout.
pub fn run_powershell(
    data_dir: &Path,
    file_name: &str,
    source: &str,
    args: &[String],
    timeout: Duration,
) -> Result<String, String> {
    #[cfg(not(windows))]
    {
        let _ = (data_dir, file_name, source, args, timeout);
        Err("Windows UI Automation is available on Windows in this release.".into())
    }
    #[cfg(windows)]
    {
        use std::process::{Command, Stdio};
        use std::time::Instant;
        let dir = data_dir.join("scripts");
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not prepare the helper folder: {e}"))?;
        let script = dir.join(file_name);
        let needs_write = std::fs::read_to_string(&script)
            .map(|existing| existing != source)
            .unwrap_or(true);
        if needs_write {
            std::fs::write(&script, source)
                .map_err(|e| format!("Could not write the helper script: {e}"))?;
        }
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &script.to_string_lossy(),
        ])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start PowerShell for the interface helper: {e}"))?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if started.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(
                            "Reading or acting on interface elements took too long and was stopped."
                                .into(),
                        );
                    }
                    std::thread::sleep(Duration::from_millis(30));
                }
                Err(e) => {
                    return Err(format!("Could not wait for the interface helper: {e}"));
                }
            }
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("Could not read the interface helper output: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if !out.status.success() && stdout.trim().is_empty() {
            let err = String::from_utf8_lossy(&out.stderr);
            let first = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
            return Err(format!(
                "Windows UI Automation failed{}",
                if first.is_empty() {
                    ".".to_string()
                } else {
                    format!(": {}", first.trim().chars().take(200).collect::<String>())
                }
            ));
        }
        Ok(stdout)
    }
}

// ---------------------------------------------------------------------------
// Reading controls and text
// ---------------------------------------------------------------------------

fn default_true() -> bool {
    true
}

/// One control read from a window, with the small amount of text it shows.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiDetail {
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub name: String,
    /// Text inside an edit box or document (never for password fields).
    #[serde(default)]
    pub value: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub bounds: String,
    #[serde(default)]
    pub password: bool,
    #[serde(default)]
    pub focused: bool,
}

#[derive(Debug, Clone, Default)]
pub struct UiSnapshot {
    pub window: String,
    pub process: String,
    pub elements: Vec<UiDetail>,
}

fn clean_text(raw: &str, max: usize) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

fn detail_from_value(item: &Value) -> Option<UiDetail> {
    let role = clean_text(item.get("role").and_then(Value::as_str).unwrap_or(""), 40);
    let name = clean_text(item.get("name").and_then(Value::as_str).unwrap_or(""), 140);
    let password = item
        .get("password")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // Belt and braces: even if a helper ever sent text for a password field,
    // Sollstice never keeps it.
    let value = if password {
        String::new()
    } else {
        clean_text(item.get("value").and_then(Value::as_str).unwrap_or(""), 160)
    };
    if role.is_empty() && name.is_empty() && value.is_empty() && !password {
        return None;
    }
    Some(UiDetail {
        role,
        name,
        value,
        enabled: item.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        bounds: clean_text(item.get("bounds").and_then(Value::as_str).unwrap_or(""), 48),
        password,
        focused: item
            .get("focused")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// Parse the JSON printed by `inspect_ui.ps1`. Accepts the object shape
/// `{ window, process, elements }` and, defensively, a bare array of elements.
pub fn parse_inspect(raw: &str) -> Result<UiSnapshot, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(UiSnapshot::default());
    }
    let line = trimmed
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{') || l.trim_start().starts_with('['))
        .unwrap_or(trimmed);
    let value: Value = serde_json::from_str(line.trim())
        .map_err(|e| format!("The interface helper returned unreadable data: {e}"))?;
    if let Some(arr) = value.as_array() {
        let elements = arr.iter().filter_map(detail_from_value).take(120).collect();
        return Ok(UiSnapshot {
            elements,
            ..Default::default()
        });
    }
    let window = value
        .get("window")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(300)
        .collect();
    let process = value
        .get("process")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(80)
        .collect();
    let elements = value
        .get("elements")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(detail_from_value)
                .take(120)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(UiSnapshot {
        window,
        process,
        elements,
    })
}

/// One line for a control: role, name, state, position, focused flag and the
/// text it holds. Password fields are named but never show a value.
pub fn describe_element(d: &UiDetail) -> String {
    let name = if d.name.is_empty() {
        "(no name)"
    } else {
        &d.name
    };
    let state = if d.enabled { "enabled" } else { "disabled" };
    let mut out = format!("{} “{}” [{}]", d.role, name, state);
    if !d.bounds.is_empty() {
        out.push_str(&format!(" at {}", d.bounds));
    }
    if d.focused {
        out.push_str(" (focused)");
    }
    if d.password {
        out.push_str(" (password field; value not read)");
    } else if !d.value.is_empty() && d.value.to_lowercase() != d.name.to_lowercase() {
        out.push_str(&format!(" = “{}”", d.value));
    }
    out
}

pub fn format_details(items: &[UiDetail], max: usize) -> String {
    items
        .iter()
        .take(max)
        .map(|d| format!("- {}", describe_element(d)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Compact one-line control description for the agent's screenshot tool.
/// Enabled controls omit the state tag, focused controls add `*`, disabled
/// controls add `[disabled]`, and long values stop at 120 characters.
pub fn describe_compact(d: &UiDetail) -> String {
    let name = if d.name.is_empty() {
        "(no name)"
    } else {
        &d.name
    };
    let mut out = format!("{} “{}”", d.role, name);
    if !d.bounds.is_empty() {
        out.push_str(&format!(" @{}", d.bounds));
    }
    if !d.enabled {
        out.push_str(" [disabled]");
    }
    if d.focused {
        out.push('*');
    }
    if d.password {
        out.push_str(" (password; not read)");
    } else if !d.value.is_empty() && d.value.to_lowercase() != d.name.to_lowercase() {
        let cleaned = d.value.replace(['\n', '\r'], " ");
        let mut snippet: String = cleaned.chars().take(120).collect();
        if cleaned.chars().count() > 120 {
            snippet.push('…');
        }
        out.push_str(&format!(" = “{}”", snippet));
    }
    out
}

pub fn format_compact(items: &[UiDetail], max: usize) -> String {
    items
        .iter()
        .take(max)
        .map(|d| format!("- {}", describe_compact(d)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Read the visible controls and text of the foreground window (or a window
/// matched by `window`). Read-only.
pub fn inspect_ui(
    data_dir: &Path,
    exclude_pid: u32,
    window: &str,
    max_elements: usize,
) -> Result<UiSnapshot, String> {
    let mut args = vec![
        "-MaxElements".to_string(),
        max_elements.clamp(1, 120).to_string(),
        "-ExcludePid".to_string(),
        exclude_pid.to_string(),
    ];
    if !window.trim().is_empty() {
        args.push("-Window".into());
        args.push(window.trim().to_string());
    }
    let out = run_powershell(
        data_dir,
        "inspect_ui.ps1",
        INSPECT_SCRIPT,
        &args,
        Duration::from_secs(14),
    )?;
    parse_inspect(&out)
}

// ---------------------------------------------------------------------------
// Acting on a control
// ---------------------------------------------------------------------------

/// The actions `ui_action.ps1` understands.
pub const CONTROL_ACTIONS: [&str; 10] = [
    "invoke",
    "click",
    "double_click",
    "right_click",
    "set_text",
    "focus",
    "select",
    "toggle",
    "expand",
    "collapse",
];

#[derive(Debug, Clone, Default)]
pub struct ControlRequest {
    pub action: String,
    pub name: String,
    pub role: String,
    pub automation_id: String,
    pub value: String,
    pub index: Option<u32>,
    pub window: String,
}

impl ControlRequest {
    /// Script arguments in the order `ui_action.ps1` declares them. Values are
    /// passed as separate argv entries (never through a shell), so no quoting
    /// is needed.
    pub fn script_args(&self, exclude_pid: u32) -> Vec<String> {
        let mut args = vec!["-Action".to_string(), self.action.clone()];
        if !self.name.trim().is_empty() {
            args.push("-Name".into());
            args.push(self.name.trim().to_string());
        }
        if !self.role.trim().is_empty() {
            args.push("-Role".into());
            args.push(self.role.trim().to_string());
        }
        if !self.automation_id.trim().is_empty() {
            args.push("-AutomationId".into());
            args.push(self.automation_id.trim().to_string());
        }
        if self.action == "set_text" {
            args.push("-Value".into());
            args.push(self.value.clone());
        }
        if let Some(index) = self.index.filter(|i| *i > 0) {
            args.push("-Index".into());
            args.push(index.to_string());
        }
        if !self.window.trim().is_empty() {
            args.push("-Window".into());
            args.push(self.window.trim().to_string());
        }
        args.push("-ExcludePid".into());
        args.push(exclude_pid.to_string());
        args
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ControlMatched {
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub bounds: String,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
}

fn string_or_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Array(items)) => items
            .into_iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        Some(Value::String(text)) => vec![text],
        _ => Vec::new(),
    })
}

/// Result printed by `ui_action.ps1`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ControlOutcome {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub window: String,
    #[serde(default)]
    pub matched: Option<ControlMatched>,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub message: String,
    #[serde(default, deserialize_with = "string_or_list")]
    pub candidates: Vec<String>,
}

/// Parse the JSON printed by `ui_action.ps1` (the last JSON object line).
pub fn parse_control(raw: &str) -> Result<ControlOutcome, String> {
    let line = raw
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or("The UI helper did not return a result.")?;
    serde_json::from_str(line.trim())
        .map_err(|e| format!("The UI helper returned unreadable data: {e}"))
}

/// Find one control and act on it. The caller has already passed the approval
/// gate; the helper itself refuses password fields and unsupported patterns.
pub fn control(
    data_dir: &Path,
    exclude_pid: u32,
    request: &ControlRequest,
) -> Result<ControlOutcome, String> {
    let args = request.script_args(exclude_pid);
    let out = run_powershell(
        data_dir,
        "ui_action.ps1",
        ACTION_SCRIPT,
        &args,
        Duration::from_secs(16),
    )?;
    parse_control(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_inspection_snapshot_and_never_keeps_password_values() {
        let raw = r#"{"window":"Sign in","process":"app.exe","elements":[{"role":"Edit","name":"Password","value":"hunter2","enabled":true,"bounds":"10,20 200x30","password":true,"focused":true},{"role":"Button","name":"Sign in","enabled":false,"bounds":"10,60 80x28","password":false,"focused":false}]}"#;
        let snap = parse_inspect(raw).unwrap();
        assert_eq!(snap.window, "Sign in");
        assert_eq!(snap.process, "app.exe");
        assert_eq!(snap.elements.len(), 2);
        assert!(snap.elements[0].password);
        assert!(snap.elements[0].value.is_empty());
        assert!(snap.elements[0].focused);
        assert!(!snap.elements[1].enabled);
        let shown = describe_element(&snap.elements[0]);
        assert!(shown.contains("password field; value not read"));
        assert!(!shown.contains("hunter2"));
        let shown = describe_element(&snap.elements[1]);
        assert!(shown.contains("Button “Sign in” [disabled] at 10,60 80x28"));
    }

    #[test]
    fn parses_edits_with_text_and_a_bare_array() {
        let raw = r#"{"window":"Notes","elements":[{"role":"Edit","name":"Text editor","value":"hello world","enabled":true,"bounds":"0,0 100x50"},{"role":"Text","name":"hello world","enabled":true,"bounds":""}]}"#;
        let snap = parse_inspect(raw).unwrap();
        assert_eq!(snap.elements.len(), 2);
        assert!(describe_element(&snap.elements[0]).contains(" = “hello world”"));
        assert!(describe_element(&snap.elements[1]).contains("Text “hello world” [enabled]"));

        let bare = r#"[{"role":"Button","name":"OK"}]"#;
        let snap = parse_inspect(bare).unwrap();
        assert_eq!(snap.elements.len(), 1);
        assert_eq!(snap.elements[0].name, "OK");
        assert!(parse_inspect("not json").is_err());
    }

    #[test]
    fn parses_control_results_with_candidates() {
        let raw = "warning line\n{\"ok\":false,\"action\":\"invoke\",\"method\":\"\",\"window\":\"Notepad\",\"matched\":null,\"count\":2,\"index\":0,\"message\":\"2 controls match\",\"candidates\":[\"[1] Button \\\"Save\\\" at (10, 20)\",\"[2] Button \\\"Save as\\\" at (90, 20)\"]}";
        let outcome = parse_control(raw).unwrap();
        assert!(!outcome.ok);
        assert_eq!(outcome.count, 2);
        assert_eq!(outcome.candidates.len(), 2);
        // A single candidate string is accepted as a list of one.
        let single =
            r#"{"ok":false,"message":"Several windows match","candidates":"Notepad - unsaved"}"#;
        let outcome = parse_control(single).unwrap();
        assert_eq!(outcome.candidates, vec!["Notepad - unsaved".to_string()]);
        let ok = r#"{"ok":true,"action":"invoke","method":"InvokePattern","window":"Notepad","matched":{"role":"Button","name":"OK","bounds":"1,2 30x20","x":16,"y":12},"count":1,"index":1,"message":"Invoked Button “OK”."}"#;
        let outcome = parse_control(ok).unwrap();
        assert!(outcome.ok);
        assert_eq!(outcome.method, "InvokePattern");
        assert_eq!(outcome.matched.unwrap().x, 16);
    }

    #[test]
    fn control_script_refuses_password_fields_and_verifies_real_clicks() {
        // The bundled scripts are the last line of defence for password fields
        // and blind clicks: keep their guards in place.
        assert!(INSPECT_SCRIPT.contains("IsPassword"));
        assert!(INSPECT_SCRIPT.contains("password"));
        assert!(ACTION_SCRIPT.contains("IsPassword"));
        assert!(ACTION_SCRIPT.contains("does not fill or read password fields"));
        assert!(ACTION_SCRIPT.contains("ClickOn"));
        assert!(ACTION_SCRIPT.contains("GetForegroundWindow()"));
        assert!(ACTION_SCRIPT.contains("RootAt"));
        assert!(ACTION_SCRIPT.contains("Another window is in front"));
        // The invoke pattern fallback must refuse off-screen controls too.
        let invoke_arm = ACTION_SCRIPT
            .split("'invoke' {")
            .nth(1)
            .and_then(|s| s.split("'click' {").next())
            .expect("invoke arm");
        assert!(invoke_arm.contains("$chosen.offscreen"));
        assert!(invoke_arm.contains("ClickOn($target"));
    }

    #[test]
    fn control_script_args_keep_values_intact() {
        let req = ControlRequest {
            action: "set_text".into(),
            name: "File name".into(),
            role: "Edit".into(),
            automation_id: String::new(),
            value: "a \"quoted\" value; with $pecial chars".into(),
            index: Some(2),
            window: "Save As".into(),
        };
        let args = req.script_args(4242);
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-Action" && w[1] == "set_text"));
        let pos = args.iter().position(|a| a == "-Value").unwrap();
        assert_eq!(args[pos + 1], "a \"quoted\" value; with $pecial chars");
        let pos = args.iter().position(|a| a == "-Index").unwrap();
        assert_eq!(args[pos + 1], "2");
        let pos = args.iter().position(|a| a == "-ExcludePid").unwrap();
        assert_eq!(args[pos + 1], "4242");
        // Other actions never pass -Value.
        let invoke = ControlRequest {
            action: "invoke".into(),
            name: "OK".into(),
            value: "ignored".into(),
            ..Default::default()
        };
        assert!(!invoke.script_args(1).iter().any(|a| a == "-Value"));
    }
}

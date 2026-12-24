//! Manual remote control for paired phones: real Windows mouse and keyboard
//! input, window management and launching registered applications.
//!
//! These functions are the user's own hands on the PC, so they do not use the
//! agent's confirmation switches. They never expose files, shell commands,
//! code execution or arbitrary tools. AI actions keep the full approval gate.

use serde_json::Value;
use std::time::Duration;

/// Result of one manual action.
pub struct Outcome {
    pub summary: String,
    /// Non-pointer input cancels active AI runs so both never act at once.
    pub override_ai: bool,
    pub log_kind: Option<&'static str>,
    pub log_summary: Option<String>,
}

fn num(value: &Value, key: &str) -> Option<i64> {
    match value.get(key)? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.round() as i64)),
        Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f.round() as i64),
        _ => None,
    }
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn flag(value: &Value, key: &str) -> bool {
    match value.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.to_lowercase().as_str(), "true" | "1" | "yes"),
        _ => false,
    }
}

fn i32_arg(value: &Value, key: &str, what: &str) -> Result<i32, String> {
    let n = num(value, key).ok_or_else(|| format!("{what} needs an integer `{key}`."))?;
    i32::try_from(n).map_err(|_| format!("`{key}` is out of range."))
}

fn button_arg(value: &Value) -> Result<String, String> {
    let button = text(value, "button")
        .unwrap_or("left")
        .trim()
        .to_lowercase();
    match button.as_str() {
        "left" | "right" | "middle" => Ok(button),
        other => Err(format!(
            "Unknown mouse button `{other}`. Use left, right or middle."
        )),
    }
}

fn input_blocking(body: &Value) -> Result<Outcome, String> {
    let action = text(body, "action").unwrap_or("").trim().to_lowercase();
    match action.as_str() {
        "move" | "move_mouse" => {
            let x = i32_arg(body, "x", "Pointer movement")?;
            let y = i32_arg(body, "y", "Pointer movement")?;
            crate::system::move_mouse(x, y)?;
            Ok(Outcome {
                summary: format!("Pointer moved to ({x}, {y})"),
                override_ai: false,
                log_kind: None,
                log_summary: None,
            })
        }
        "click" => {
            let x = i32_arg(body, "x", "A click")?;
            let y = i32_arg(body, "y", "A click")?;
            let button = button_arg(body)?;
            let double = flag(body, "double");
            crate::system::click(x, y, &button, double)?;
            let summary = if double {
                format!("Double-clicked at ({x}, {y}) from iPhone")
            } else {
                format!("{button}-clicked at ({x}, {y}) from iPhone")
            };
            Ok(Outcome {
                summary: summary.clone(),
                override_ai: true,
                log_kind: Some("mobile_click"),
                log_summary: Some(summary),
            })
        }
        "scroll" => {
            let x = i32_arg(body, "x", "Scrolling")?;
            let y = i32_arg(body, "y", "Scrolling")?;
            let raw = i32_arg(body, "amount", "Scrolling")?;
            if raw == 0 {
                return Err("Scrolling needs a non-zero `amount`.".into());
            }
            let amount = raw.clamp(-40, 40);
            let horizontal = flag(body, "horizontal");
            crate::system::scroll(x, y, amount, horizontal)?;
            let summary = format!(
                "Scrolled {} {} notch(es) at ({x}, {y}) from iPhone",
                if horizontal {
                    "horizontally"
                } else {
                    "vertically"
                },
                amount.abs()
            );
            Ok(Outcome {
                summary: summary.clone(),
                override_ai: true,
                log_kind: Some("mobile_scroll"),
                log_summary: Some(summary),
            })
        }
        "drag" => {
            let x1 = i32_arg(body, "x1", "A drag")?;
            let y1 = i32_arg(body, "y1", "A drag")?;
            let x2 = i32_arg(body, "x2", "A drag")?;
            let y2 = i32_arg(body, "y2", "A drag")?;
            let button = button_arg(body)?;
            let duration = num(body, "duration_ms").unwrap_or(450).clamp(120, 4000) as u64;
            crate::system::drag(x1, y1, x2, y2, &button, duration)?;
            let summary = format!("Dragged from ({x1}, {y1}) to ({x2}, {y2}) from iPhone");
            Ok(Outcome {
                summary: summary.clone(),
                override_ai: true,
                log_kind: Some("mobile_drag"),
                log_summary: Some(summary),
            })
        }
        "type" | "type_text" => {
            let value = text(body, "text").ok_or("Typing needs a `text` string.")?;
            if value.is_empty() {
                return Err("Typing needs some text.".into());
            }
            if value.chars().count() > 4000 {
                return Err("Text typed from the phone is limited to 4,000 characters.".into());
            }
            crate::system::type_text(value)?;
            // Never store the typed text in logs: it can contain passwords.
            let summary = format!("Typed {} characters from iPhone", value.chars().count());
            Ok(Outcome {
                summary: summary.clone(),
                override_ai: true,
                log_kind: Some("mobile_type"),
                log_summary: Some(summary),
            })
        }
        "key" | "press_key" => {
            let key = text(body, "key").ok_or("A key press needs a `key` string.")?;
            let key = key.trim();
            if key.is_empty() || key.chars().count() > 80 {
                return Err(
                    "A key press needs a short `key` name, for example ENTER or CTRL+L.".into(),
                );
            }
            if !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '_' | ' '))
            {
                return Err(
                    "Key names may only use letters, digits, spaces, `+`, `-` and `_`.".into(),
                );
            }
            crate::system::press_key(key)?;
            let summary = format!("Pressed {} from iPhone", key.to_uppercase());
            Ok(Outcome {
                summary: summary.clone(),
                override_ai: true,
                log_kind: Some("mobile_key"),
                log_summary: Some(summary),
            })
        }
        _ => Err(format!("Unknown remote input action `{action}`.")),
    }
}

/// Apply one manual input action (mouse, wheel, drag, typing or key press).
pub async fn input(body: &Value) -> Result<Outcome, String> {
    let body = body.clone();
    tokio::task::spawn_blocking(move || input_blocking(&body))
        .await
        .map_err(|e| format!("Input task failed: {e}"))?
}

fn window_blocking(body: &Value) -> Result<Outcome, String> {
    let action = text(body, "action").unwrap_or("").trim().to_lowercase();
    if !matches!(
        action.as_str(),
        "focus"
            | "activate"
            | "switch"
            | "minimize"
            | "minimise"
            | "restore"
            | "maximize"
            | "maximise"
            | "close"
            | "move"
            | "resize"
    ) {
        return Err(format!(
            "Unknown window action `{action}`. Use focus, minimize, restore, maximize, close, move or resize."
        ));
    }
    let query = text(body, "match")
        .or_else(|| text(body, "query"))
        .or_else(|| text(body, "title"))
        .unwrap_or("")
        .trim()
        .to_string();
    if query.is_empty() {
        return Err("Window actions need part of a window title or app name in `match`.".into());
    }
    if query.chars().count() > 200 {
        return Err("The window match text is too long.".into());
    }
    let x = num(body, "x").map(|v| v.clamp(-32_000, 32_000) as i32);
    let y = num(body, "y").map(|v| v.clamp(-32_000, 32_000) as i32);
    let width = num(body, "width").map(|v| v.clamp(160, 16_000) as i32);
    let height = num(body, "height").map(|v| v.clamp(90, 16_000) as i32);
    if action == "move" && (x.is_none() || y.is_none()) {
        return Err("Moving a window needs `x` and `y`.".into());
    }
    if action == "resize" && (width.is_none() || height.is_none()) {
        return Err("Resizing a window needs `width` and `height`.".into());
    }
    let summary = crate::system::manage_window_geometry(&action, &query, x, y, width, height)?;
    Ok(Outcome {
        summary: summary.clone(),
        override_ai: true,
        log_kind: Some("mobile_window"),
        log_summary: Some(format!("{summary} (from iPhone)")),
    })
}

/// Focus, minimise, restore, maximise, close, move or resize a window.
pub async fn window(body: &Value) -> Result<Outcome, String> {
    let body = body.clone();
    tokio::task::spawn_blocking(move || window_blocking(&body))
        .await
        .map_err(|e| format!("Window task failed: {e}"))?
}

/// Launch a registered Windows application by name. Executables found only on
/// disk are refused here; those keep the agent's approval path on the desktop.
pub async fn launch(name: &str) -> Result<Outcome, String> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 200 {
        return Err("Enter an application name to launch.".into());
    }
    tokio::task::spawn_blocking(move || {
        use crate::finder::LaunchPlan;
        match crate::finder::launch_plan(&name) {
            LaunchPlan::Blocked(message) => Err(message),
            LaunchPlan::NotFound(message) => Err(message),
            LaunchPlan::Ambiguous { label, options } => Err(format!(
                "More than one application matches “{label}”. Type a more exact name. Matches: {}",
                options.join("; ")
            )),
            LaunchPlan::Installed { .. } => {
                let summary = crate::finder::launch_application(&name)?;
                Ok(Outcome {
                    summary: summary.clone(),
                    override_ai: true,
                    log_kind: Some("mobile_launch"),
                    log_summary: Some(format!("{summary} (from iPhone)")),
                })
            }
            LaunchPlan::FoundFile { .. } => Err(
                "Sollstice Mobile only launches registered Windows applications. Ask the Sollstice agent to open a program found on disk, or launch it on the PC."
                    .into(),
            ),
        }
    })
    .await
    .map_err(|e| format!("Launch task failed: {e}"))?
}

/// Small helper used by mobile tests and diagnostics: map a remote drag to the
/// desktop drag duration range.
pub fn clamp_drag_duration(ms: u64) -> Duration {
    Duration::from_millis(ms.clamp(120, 4000))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_unknown_and_malformed_actions() {
        assert!(input_blocking(&json!({"action": "shell", "command": "dir"})).is_err());
        assert!(input_blocking(&json!({"action": "click", "x": 10})).is_err());
        assert!(input_blocking(&json!({"action": "click", "x": "a", "y": 2})).is_err());
        assert!(
            input_blocking(&json!({"action": "click", "x": 1, "y": 2, "button": "side"})).is_err()
        );
        assert!(input_blocking(&json!({"action": "scroll", "x": 1, "y": 2, "amount": 0})).is_err());
        assert!(input_blocking(&json!({"action": "type", "text": ""})).is_err());
        assert!(input_blocking(&json!({"action": "key", "key": "ENTER; rm"})).is_err());
        assert!(window_blocking(&json!({"action": "delete", "match": "x"})).is_err());
        assert!(window_blocking(&json!({"action": "focus", "match": ""})).is_err());
        assert!(window_blocking(&json!({"action": "move", "match": "x", "x": 1})).is_err());
        assert!(window_blocking(&json!({"action": "resize", "match": "x", "width": 800})).is_err());
        assert_eq!(clamp_drag_duration(10), Duration::from_millis(120));
        assert_eq!(clamp_drag_duration(9000), Duration::from_millis(4000));
    }

    #[tokio::test]
    async fn launch_refuses_empty_names() {
        assert!(launch("   ").await.is_err());
        assert!(launch(&"a".repeat(300)).await.is_err());
    }
}

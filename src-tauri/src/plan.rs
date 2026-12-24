//! Task plans for multi-step autonomous work.
//!
//! The model creates a plan with the `update_plan` tool and updates step status
//! as it executes real tools. The plan is validated here, emitted to the UI (and
//! the Dynamic Island) as the `task:update` event, and summarised when the run
//! finishes so a half-done task is never reported as complete.

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_STEPS: usize = 12;
const MAX_TITLE_CHARS: usize = 160;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskStep {
    pub title: String,
    /// "pending", "in_progress", "done", "failed" or "skipped".
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskPlan {
    pub goal: String,
    pub steps: Vec<TaskStep>,
    pub updated_at: String,
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn normalise_status(raw: &str) -> String {
    match raw.trim().to_lowercase().replace([' ', '-'], "_").as_str() {
        "done" | "complete" | "completed" | "success" | "succeeded" | "finished" => "done",
        "failed" | "error" | "blocked" => "failed",
        "skipped" | "cancelled" | "canceled" | "not_needed" => "skipped",
        "in_progress" | "active" | "current" | "running" | "doing" => "in_progress",
        _ => "pending",
    }
    .to_string()
}

impl TaskPlan {
    /// `(done, failed, skipped, total)` step counts.
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let count = |s: &str| self.steps.iter().filter(|x| x.status == s).count();
        (
            count("done"),
            count("failed"),
            count("skipped"),
            self.steps.len(),
        )
    }

    /// "running" while steps remain, "completed" when every step is done or
    /// skipped without failures, "failed" when a step failed.
    pub fn status(&self) -> &'static str {
        let (_, failed, skipped, total) = self.counts();
        let finished = self
            .steps
            .iter()
            .all(|s| s.status == "done" || s.status == "failed" || s.status == "skipped");
        if !finished {
            "running"
        } else if failed > 0 || skipped == total {
            "failed"
        } else {
            "completed"
        }
    }

    /// Remaining unfinished steps (pending or in progress).
    pub fn unfinished(&self) -> Vec<&TaskStep> {
        self.steps
            .iter()
            .filter(|s| s.status == "pending" || s.status == "in_progress")
            .collect()
    }

    /// One-line progress used in notices and reports.
    pub fn summary(&self) -> String {
        let (done, failed, skipped, total) = self.counts();
        let mut parts = vec![format!("{done}/{total} steps done")];
        if failed > 0 {
            parts.push(format!("{failed} failed"));
        }
        if skipped > 0 {
            parts.push(format!("{skipped} skipped"));
        }
        format!("{} — {}", self.goal, parts.join(", "))
    }
}

/// Apply an `update_plan` tool call. A full list of steps replaces the plan;
/// the model is expected to resend all steps with their current status.
pub fn apply_update(current: Option<&TaskPlan>, args: &Value) -> Result<TaskPlan, String> {
    let goal = args
        .get("goal")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(|g| g.chars().take(MAX_TITLE_CHARS).collect::<String>())
        .or_else(|| current.map(|p| p.goal.clone()))
        .unwrap_or_else(|| "Task".to_string());
    let Some(raw_steps) = args.get("steps").and_then(|v| v.as_array()) else {
        return Err(
            "update_plan needs a `steps` array of objects like {\"title\": \"...\", \"status\": \"pending\"}."
                .into(),
        );
    };
    if raw_steps.is_empty() {
        return Err("A plan needs at least one step.".into());
    }
    if raw_steps.len() > MAX_STEPS {
        return Err(format!(
            "A plan can have at most {MAX_STEPS} steps. Group small actions together."
        ));
    }
    let mut steps: Vec<TaskStep> = Vec::with_capacity(raw_steps.len());
    for (idx, raw) in raw_steps.iter().enumerate() {
        let (title, status) = match raw {
            Value::String(s) => (s.trim().to_string(), "pending".to_string()),
            Value::Object(_) => {
                let title = raw
                    .get("title")
                    .or_else(|| raw.get("step"))
                    .or_else(|| raw.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let status = raw
                    .get("status")
                    .and_then(|v| v.as_str())
                    .map(normalise_status)
                    .unwrap_or_else(|| "pending".to_string());
                (title, status)
            }
            _ => (String::new(), "pending".to_string()),
        };
        if title.is_empty() {
            return Err(format!("Step {} has no title.", idx + 1));
        }
        let title: String = title.chars().take(MAX_TITLE_CHARS).collect();
        steps.push(TaskStep { title, status });
    }
    // Only one step may be in progress at a time.
    let mut seen_progress = false;
    for step in steps.iter_mut().rev() {
        if step.status == "in_progress" {
            if seen_progress {
                step.status = "pending".into();
            }
            seen_progress = true;
        }
    }
    Ok(TaskPlan {
        goal,
        steps,
        updated_at: now(),
    })
}

/// Guidance added to the system prompt when tools are enabled.
pub fn prompt_guidance() -> &'static str {
    "## Autonomous multi-step tasks\n\
- For a request that needs several actions (for example find files, read them, summarise, save the result), first call `update_plan` with a short goal and 2-8 steps, then carry them out with real tools.\n\
- Mark the step `in_progress` before starting and `done` after its tool result confirms success; on failure try one sensible alternative or mark it `failed` and explain. Call `update_plan` again with the full list whenever a status changes. Skip plans for simple questions or single-tool requests.\n\
- Never claim a step is done unless a tool result confirmed it. Finish with a short report of what was done, and state any failed or skipped steps plainly.\n"
}

/// Guidance appended while a plan is active, listing the current step states.
pub fn plan_reminder(plan: &TaskPlan) -> String {
    let mut out = String::from("Current task plan (keep it updated with `update_plan`):\n");
    for (i, step) in plan.steps.iter().enumerate() {
        out.push_str(&format!("{}. [{}] {}\n", i + 1, step.status, step.title));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn update_normalises_statuses_and_titles() {
        let plan = apply_update(
            None,
            &json!({
                "goal": "Prepare the report",
                "steps": [
                    {"title": "Find the notes", "status": "completed"},
                    {"title": "Summarise them", "status": "active"},
                    {"title": "Save the summary"}
                ]
            }),
        )
        .unwrap();
        assert_eq!(plan.goal, "Prepare the report");
        assert_eq!(plan.steps[0].status, "done");
        assert_eq!(plan.steps[1].status, "in_progress");
        assert_eq!(plan.steps[2].status, "pending");
        assert_eq!(plan.status(), "running");
        assert_eq!(plan.unfinished().len(), 2);
    }

    #[test]
    fn only_one_step_stays_in_progress() {
        let plan = apply_update(
            None,
            &json!({
                "goal": "g",
                "steps": [
                    {"title": "a", "status": "in_progress"},
                    {"title": "b", "status": "in_progress"}
                ]
            }),
        )
        .unwrap();
        assert_eq!(plan.steps[0].status, "pending");
        assert_eq!(plan.steps[1].status, "in_progress");
    }

    #[test]
    fn completion_requires_all_steps_finished() {
        let current = apply_update(
            None,
            &json!({"goal": "g", "steps": [{"title": "a"}, {"title": "b"}]}),
        )
        .unwrap();
        let done = apply_update(
            Some(&current),
            &json!({"steps": [
                {"title": "a", "status": "done"},
                {"title": "b", "status": "done"}
            ]}),
        )
        .unwrap();
        assert_eq!(done.goal, "g", "goal is kept when omitted");
        assert_eq!(done.status(), "completed");
        let failed = apply_update(
            Some(&done),
            &json!({"steps": [
                {"title": "a", "status": "done"},
                {"title": "b", "status": "failed"}
            ]}),
        )
        .unwrap();
        assert_eq!(failed.status(), "failed");
        assert_eq!(failed.summary(), "g — 1/2 steps done, 1 failed");
    }

    #[test]
    fn invalid_plans_are_rejected() {
        assert!(apply_update(None, &json!({"goal": "x"})).is_err());
        assert!(apply_update(None, &json!({"steps": []})).is_err());
        assert!(apply_update(None, &json!({"steps": [{"status": "done"}]})).is_err());
        let many: Vec<Value> = (0..13).map(|i| json!({"title": format!("s{i}")})).collect();
        assert!(apply_update(None, &json!({"steps": many})).is_err());
        let as_strings =
            apply_update(None, &json!({"goal": "g", "steps": ["one", "two"]})).unwrap();
        assert_eq!(as_strings.steps[0].title, "one");
    }
}

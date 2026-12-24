//! Long-term memory intelligence: duplicate detection, relevance scoring,
//! secret filtering and automatic extraction of durable facts.
//!
//! Sollstice never saves whole conversations. After a reply, a small local model is
//! asked for a short list of durable facts the user actually stated (at most
//! three). Anything that looks like a secret, a one-off question or a duplicate
//! is dropped before it reaches the database.

use crate::models::Memory;
use crate::ollama::{self, ChatMessage};
use chrono::{DateTime, Utc};
use serde_json::json;

pub const MAX_AUTO_MEMORIES: usize = 3;
const MAX_MEMORY_CHARS: usize = 240;

/// Lowercase, keep letters/digits, collapse everything else to single spaces.
pub fn normalise_text(text: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

/// Distinct words of two or more characters, in order of first appearance.
pub fn tokens(text: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for word in normalise_text(text).split_whitespace() {
        if word.chars().count() >= 2 && seen.insert(word.to_string()) {
            out.push(word.to_string());
        }
    }
    out
}

/// Two memories are duplicates when they read the same after normalisation, or
/// when their word sets overlap heavily (Dice similarity of 0.8 or more).
pub fn is_duplicate(a: &str, b: &str) -> bool {
    let na = normalise_text(a);
    let nb = normalise_text(b);
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if na == nb {
        return true;
    }
    let ta: std::collections::HashSet<String> = tokens(a).into_iter().collect();
    let tb: std::collections::HashSet<String> = tokens(b).into_iter().collect();
    if ta.len() < 3 || tb.len() < 3 {
        return false;
    }
    let common = ta.intersection(&tb).count() as f64;
    let total = (ta.len() + tb.len()) as f64;
    2.0 * common / total >= 0.8
}

/// True when a candidate memory probably contains a credential. Such text is
/// never stored automatically and never written by `remember`.
pub fn looks_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    const PHRASES: [&str; 16] = [
        "password",
        "passphrase",
        "api key",
        "api_key",
        "apikey",
        "access token",
        "auth token",
        "secret key",
        "private key",
        "seed phrase",
        "recovery phrase",
        "credit card",
        "card number",
        "cvv",
        "pin code",
        "bearer ",
    ];
    if PHRASES.iter().any(|p| lower.contains(p)) {
        return true;
    }
    // Common key shapes: sk-…, ghp_…, AKIA…, or a long unbroken token with digits.
    for raw in lower.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '"' | '\'')) {
        let token = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
        if token.len() >= 20
            && token.chars().any(|c| c.is_ascii_digit())
            && token.chars().any(|c| c.is_ascii_alphabetic())
            && !token.contains('/')
            && !token.contains('\\')
        {
            return true;
        }
        if token.starts_with("sk-") || token.starts_with("ghp_") || token.starts_with("akia") {
            return true;
        }
    }
    false
}

fn category_weight(category: &str) -> f64 {
    match category.to_lowercase().as_str() {
        "instruction" => 0.5,
        "preference" => 0.45,
        "project" => 0.35,
        "contact" => 0.2,
        _ => 0.15,
    }
}

fn recency_bonus(updated_at: &str, now: DateTime<Utc>) -> f64 {
    let Ok(parsed) = DateTime::parse_from_rfc3339(updated_at) else {
        return 0.1;
    };
    let age_days = (now - parsed.with_timezone(&Utc)).num_hours() as f64 / 24.0;
    if age_days <= 7.0 {
        1.5
    } else if age_days <= 30.0 {
        0.8
    } else {
        0.3
    }
}

/// Relevance score for injecting a memory into a prompt. Combines word overlap
/// with the current request, category importance, pinning and recency.
pub fn score_memory(memory: &Memory, query_tokens: &[String], now: DateTime<Utc>) -> f64 {
    let memory_tokens: std::collections::HashSet<String> =
        tokens(&memory.content).into_iter().collect();
    let query: Vec<&String> = query_tokens
        .iter()
        .filter(|t| t.chars().count() >= 3)
        .collect();
    let overlap = if query.is_empty() {
        0.0
    } else {
        let matched = query
            .iter()
            .filter(|t| memory_tokens.contains((**t).as_str()))
            .count();
        matched as f64 / query.len() as f64
    };
    let mut score = overlap * 4.0 + category_weight(&memory.category);
    if memory.pinned {
        score += 2.5;
    }
    score += recency_bonus(&memory.updated_at, now);
    if memory.source == "user" {
        score += 0.1;
    }
    score
}

/// Rank memories by relevance score and keep the best `limit`.
pub fn select_for_context(
    memories: Vec<Memory>,
    query: &str,
    limit: usize,
    now: DateTime<Utc>,
) -> Vec<Memory> {
    if limit == 0 {
        return Vec::new();
    }
    let q = tokens(query);
    let mut scored: Vec<(f64, Memory)> = memories
        .into_iter()
        .filter(|m| m.content.trim().len() >= 3)
        .map(|m| {
            let s = score_memory(&m, &q, now);
            (s, m)
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.1.updated_at.cmp(&a.1.updated_at))
    });
    scored.into_iter().take(limit).map(|(_, m)| m).collect()
}

// ---------------------------------------------------------------------------
// Automatic extraction
// ---------------------------------------------------------------------------

/// A memory candidate produced by the extraction model.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedMemory {
    pub content: String,
    pub category: String,
}

fn clean_category(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "preference" | "preferences" => "preference",
        "project" | "projects" => "project",
        "contact" | "contacts" => "contact",
        "instruction" | "instructions" | "rule" => "instruction",
        "note" | "notes" => "note",
        _ => "fact",
    }
    .to_string()
}

/// Keep only durable, safe, non-duplicated candidates.
pub fn sanitize_candidates(candidates: Vec<ExtractedMemory>) -> Vec<ExtractedMemory> {
    let mut kept: Vec<ExtractedMemory> = Vec::new();
    for candidate in candidates {
        let content: String = candidate
            .content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let content: String = content.chars().take(MAX_MEMORY_CHARS).collect();
        if content.chars().count() < 8 {
            continue;
        }
        if content.ends_with('?') || looks_secret(&content) {
            continue;
        }
        let lower = content.to_lowercase();
        if lower.starts_with("none") || lower == "nothing" {
            continue;
        }
        let category = clean_category(&candidate.category);
        if kept
            .iter()
            .any(|k| is_duplicate(&k.content, &content) || k.content == content)
        {
            continue;
        }
        kept.push(ExtractedMemory { content, category });
        if kept.len() >= MAX_AUTO_MEMORIES {
            break;
        }
    }
    kept
}

/// Parse the extraction model reply. Accepts a bare array, an object with a
/// `memories` array, or either wrapped in prose or a code fence.
pub fn parse_extractions(raw: &str) -> Vec<ExtractedMemory> {
    let Some(start) = raw.find('[') else {
        return Vec::new();
    };
    let Some(end) = raw.rfind(']') else {
        return Vec::new();
    };
    if end <= start {
        return Vec::new();
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw[start..=end]) else {
        return Vec::new();
    };
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    for item in items {
        let content = item
            .get("content")
            .and_then(|v| v.as_str())
            .or_else(|| item.as_str())
            .unwrap_or_default();
        let category = item
            .get("category")
            .and_then(|v| v.as_str())
            .unwrap_or("fact");
        if !content.trim().is_empty() {
            candidates.push(ExtractedMemory {
                content: content.trim().to_string(),
                category: category.to_string(),
            });
        }
    }
    sanitize_candidates(candidates)
}

/// Skip extraction for greetings and very short turns: there is nothing durable
/// in them and the extra model call would be wasted.
pub fn should_extract(user_text: &str, assistant_text: &str) -> bool {
    let user = user_text.trim();
    if user.chars().count() < 12 || assistant_text.trim().len() < 8 {
        return false;
    }
    let lower = normalise_text(user);
    !matches!(
        lower.as_str(),
        "hi" | "hello" | "hey" | "thanks" | "thank you" | "ok" | "okay" | "yes" | "no"
    )
}

pub fn extraction_messages(user_text: &str, assistant_text: &str) -> Vec<ChatMessage> {
    let system = "You extract long-term memories for a desktop assistant. Read one exchange between the user and the assistant. \
Return ONLY a JSON array (no prose, no code fence) with at most 3 objects: {\"content\": \"...\", \"category\": \"fact|preference|project|contact|instruction|note\"}. \
Save only durable information the USER explicitly stated that helps in future conversations: preferences, ongoing projects, personal context, people, recurring instructions (\"always ...\", \"never ...\"). \
Each content must be one short, self-contained sentence in the third person, written in the user's language. \
Never save passwords, API keys, tokens, card numbers or other secrets. Never save questions, small talk, one-off requests, answers the assistant gave, or guesses. \
If nothing is worth remembering, return [].";
    let user = format!(
        "User said:\n{}\n\nAssistant replied:\n{}\n\nReturn the JSON array.",
        user_text.chars().take(1200).collect::<String>(),
        assistant_text.chars().take(1600).collect::<String>()
    );
    vec![ChatMessage::system(system), ChatMessage::user(user)]
}

/// Ask a local Ollama model for memory candidates from one exchange.
pub async fn extract(
    http: &reqwest::Client,
    base_url: &str,
    model: &str,
    user_text: &str,
    assistant_text: &str,
) -> Result<Vec<ExtractedMemory>, String> {
    if !should_extract(user_text, assistant_text) {
        return Ok(Vec::new());
    }
    let messages = extraction_messages(user_text, assistant_text);
    let options = json!({ "temperature": 0.1, "num_ctx": 4096 });
    let outcome = ollama::chat_stream(
        http,
        base_url,
        model,
        &messages,
        None,
        options,
        false,
        None,
        |_| {},
    )
    .await?;
    Ok(parse_extractions(&outcome.content))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(content: &str, category: &str, pinned: bool, updated_at: &str) -> Memory {
        Memory {
            id: content.len().to_string(),
            content: content.into(),
            category: category.into(),
            source: "user".into(),
            pinned,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: updated_at.into(),
        }
    }

    #[test]
    fn normalisation_and_duplicate_detection() {
        assert_eq!(normalise_text("  Likes   RUST!! "), "likes rust");
        assert!(is_duplicate("The user likes tea.", "the user likes tea"));
        assert!(is_duplicate(
            "The user prefers Rust for desktop apps",
            "The user prefers Rust for desktop applications"
        ));
        assert!(!is_duplicate(
            "The user prefers Rust for desktop apps",
            "The user works on a game called Starfall"
        ));
        assert!(!is_duplicate("likes tea", "likes coffee"));
        assert!(is_duplicate("Short", "short"));
    }

    #[test]
    fn secrets_are_detected() {
        assert!(looks_secret("My password is hunter2"));
        assert!(looks_secret("api key placeholder1234567890abcdef"));
        assert!(looks_secret("the token is a1b2c3d4e5f6g7h8i9j0k1l2"));
        assert!(!looks_secret("The user prefers dark mode"));
        assert!(!looks_secret(
            "Works in C:\\Users\\example\\Desktop\\Sollstice on Rust projects"
        ));
    }

    #[test]
    fn scoring_prefers_relevant_pinned_and_recent_memories() {
        let now = DateTime::parse_from_rfc3339("2026-12-23T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let relevant = memory(
            "Prefers Rust examples",
            "preference",
            false,
            "2026-12-20T00:00:00Z",
        );
        let unrelated_old = memory(
            "Has a cat named Mochi",
            "fact",
            false,
            "2025-01-01T00:00:00Z",
        );
        let pinned = memory("Lives in Berlin", "fact", true, "2025-01-01T00:00:00Z");
        let q = tokens("show me a rust snippet");
        let s_rel = score_memory(&relevant, &q, now);
        let s_old = score_memory(&unrelated_old, &q, now);
        let s_pin = score_memory(&pinned, &q, now);
        assert!(s_rel > s_old);
        assert!(s_rel > s_pin);
        assert!(s_pin > s_old, "pinned memories outrank old unrelated ones");

        let picked = select_for_context(
            vec![unrelated_old.clone(), pinned.clone(), relevant.clone()],
            "rust snippet",
            2,
            now,
        );
        assert_eq!(picked.len(), 2);
        assert_eq!(picked[0].content, "Prefers Rust examples");
        assert_eq!(picked[1].content, "Lives in Berlin");
    }

    #[test]
    fn parsing_accepts_fences_and_filters_bad_candidates() {
        let raw = "Here you go:\n```json\n[\
            {\"content\":\"The user is building a Rust desktop app called Sollstice\",\"category\":\"project\"},\
            {\"content\":\"My password is hunter2\",\"category\":\"fact\"},\
            {\"content\":\"The user prefers short answers\",\"category\":\"preference\"},\
            {\"content\":\"The user prefers short answers\",\"category\":\"preference\"},\
            {\"content\":\"What is the weather?\",\"category\":\"fact\"},\
            {\"content\":\"The user uses VS Code every day\",\"category\":\"preference\"},\
            {\"content\":\"Extra fourth memory that must be dropped\",\"category\":\"fact\"}\
        ]\n```";
        let parsed = parse_extractions(raw);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].category, "project");
        assert!(parsed.iter().all(|p| !p.content.contains("password")));
        assert!(parsed.iter().all(|p| !p.content.ends_with('?')));
        assert!(parse_extractions("no json here").is_empty());
        assert!(parse_extractions("[]").is_empty());
    }

    #[test]
    fn extraction_skips_small_talk() {
        assert!(!should_extract("hi", "Hello! How can I help?"));
        assert!(!should_extract("thanks", "You are welcome."));
        assert!(should_extract(
            "I am building a Rust app called Sollstice and I prefer concise answers.",
            "Good to know."
        ));
    }
}

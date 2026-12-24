//! Structured diagnostic logging.
//!
//! One process-wide logger keeps the most recent entries in memory (so the
//! Settings → Diagnostics screen can show them without touching the disk) and
//! appends every entry to `<app data>/logs/sollstice.log`. The file is rotated at
//! about 1.5 MB and the newest few files are kept. Logging never panics and
//! never fails a command: a full disk or a locked file only marks the sink as
//! unhealthy.
//!
//! Secrets must never be logged. Callers pass only ids, counts, error strings
//! and labels; the logger strips control characters and caps every field.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

const MAX_ENTRIES: usize = 2000;
const MAX_MESSAGE_CHARS: usize = 400;
const MAX_DETAIL_CHARS: usize = 1500;
const MAX_FILE_BYTES: u64 = 1_500_000;
const KEEP_FILES: usize = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LogEntry {
    /// Monotonic sequence number (unique key for the UI).
    pub seq: u64,
    /// UTC timestamp, RFC 3339 with milliseconds.
    pub ts: String,
    /// `debug`, `info`, `warn` or `error`.
    pub level: String,
    /// `app`, `ui`, `command`, `chat`, `voice`, `stt`, `tts`, `api`, `plugin`,
    /// `mcp`, `model`, `db`, `frontend`, `security`, `settings`, `shortcut`,
    /// `diagnostics`, …
    pub category: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl LogEntry {
    /// One line for the text log file.
    fn line(&self) -> String {
        let mut line = format!(
            "{} {:<5} [{}] {}",
            self.ts,
            self.level.to_uppercase(),
            self.category,
            self.message
        );
        if let Some(detail) = &self.detail {
            line.push_str(" | ");
            line.push_str(detail);
        }
        line
    }
}

fn now_ts() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Single line, no control characters, capped length.
fn clean_field(input: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if out.chars().count() >= max_chars {
            out.push('…');
            break;
        }
        match ch {
            '\r' | '\n' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

fn normalise_level(level: &str) -> &'static str {
    match level.trim().to_ascii_lowercase().as_str() {
        "debug" => "debug",
        "warn" | "warning" => "warn",
        "error" | "fatal" => "error",
        _ => "info",
    }
}

fn normalise_category(category: &str) -> String {
    let cleaned = clean_field(category, 24).to_ascii_lowercase();
    let cleaned: String = cleaned
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if cleaned.is_empty() {
        "app".into()
    } else {
        cleaned
    }
}

struct Logger {
    entries: VecDeque<LogEntry>,
    dir: PathBuf,
    seq: u64,
    /// Set when the log file could not be written (shown in diagnostics).
    write_error: Option<String>,
}

impl Logger {
    fn new(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        Self {
            entries: VecDeque::new(),
            dir,
            seq: 0,
            write_error: None,
        }
    }

    fn file_path(&self) -> PathBuf {
        self.dir.join("sollstice.log")
    }

    fn rotate(&self) {
        let current = self.file_path();
        let oldest = self.dir.join(format!("sollstice.{KEEP_FILES}.log"));
        let _ = fs::remove_file(&oldest);
        for index in (1..KEEP_FILES).rev() {
            let from = self.dir.join(format!("sollstice.{index}.log"));
            let to = self.dir.join(format!("sollstice.{}.log", index + 1));
            if from.exists() {
                let _ = fs::rename(&from, &to);
            }
        }
        if current.exists() {
            let _ = fs::rename(&current, self.dir.join("sollstice.1.log"));
        }
    }

    fn write_line(&mut self, line: &str) {
        let path = self.file_path();
        let too_big = fs::metadata(&path)
            .map(|m| m.len() > MAX_FILE_BYTES)
            .unwrap_or(false);
        if too_big {
            self.rotate();
        }
        let result = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut file| writeln!(file, "{line}"));
        match result {
            Ok(()) => self.write_error = None,
            Err(e) => {
                // Keep logging to memory even when the file is unavailable.
                let message = format!("Could not write the log file: {e}");
                if self.write_error.as_deref() != Some(message.as_str()) {
                    eprintln!("[sollstice] {message}");
                }
                self.write_error = Some(message);
            }
        }
    }

    fn push(
        &mut self,
        level: &str,
        category: &str,
        message: &str,
        detail: Option<&str>,
    ) -> LogEntry {
        self.seq += 1;
        let entry = LogEntry {
            seq: self.seq,
            ts: now_ts(),
            level: normalise_level(level).to_string(),
            category: normalise_category(category),
            message: clean_field(message, MAX_MESSAGE_CHARS),
            detail: detail
                .map(|d| clean_field(d, MAX_DETAIL_CHARS))
                .filter(|d| !d.is_empty()),
        };
        let line = entry.line();
        self.entries.push_back(entry.clone());
        while self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.write_line(&line);
        entry
    }

    fn recent(&self, limit: usize, level: Option<&str>, category: Option<&str>) -> Vec<LogEntry> {
        let want_level = level.map(normalise_level);
        let want_category = category
            .map(|c| c.trim().to_ascii_lowercase())
            .filter(|c| !c.is_empty() && *c != "all");
        self.entries
            .iter()
            .rev()
            .filter(|e| want_level.map(|l| e.level == l).unwrap_or(true))
            .filter(|e| {
                want_category
                    .as_ref()
                    .map(|c| e.category == *c)
                    .unwrap_or(true)
            })
            .take(limit.clamp(1, MAX_ENTRIES))
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }
}

static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();

fn logger() -> Option<&'static Mutex<Logger>> {
    LOGGER.get()
}

/// Start the process-wide logger. Safe to call more than once; later calls are
/// ignored. Returns the log folder.
pub fn init(data_dir: &Path) -> PathBuf {
    let dir = data_dir.join("logs");
    let _ = fs::create_dir_all(&dir);
    let _ = LOGGER.get_or_init(|| Mutex::new(Logger::new(dir.clone())));
    dir
}

/// True when the logger was initialised.
pub fn is_ready() -> bool {
    LOGGER.get().is_some()
}

pub fn write(level: &str, category: &str, message: &str, detail: Option<&str>) {
    let Some(lock) = logger() else {
        // Before `init` (very early startup) fall back to stderr only.
        eprintln!("[sollstice] [{category}] {message}");
        return;
    };
    let mut guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    guard.push(level, category, message, detail);
}

/// Panic-hook writer: never blocks. If the logger lock is already held (a
/// panic inside logging itself), the message goes to stderr only.
pub fn write_panic(message: &str, location: &str) {
    use std::sync::TryLockError;
    let detail = format!("at {location}");
    match logger().map(|lock| lock.try_lock()) {
        Some(Ok(mut guard)) => {
            guard.push("error", "panic", message, Some(&detail));
        }
        Some(Err(TryLockError::Poisoned(poisoned))) => {
            let mut guard = poisoned.into_inner();
            guard.push("error", "panic", message, Some(&detail));
        }
        _ => eprintln!("[sollstice] panic: {message} ({location})"),
    }
}

pub fn debug(category: &str, message: impl AsRef<str>) {
    write("debug", category, message.as_ref(), None);
}

pub fn info(category: &str, message: impl AsRef<str>) {
    write("info", category, message.as_ref(), None);
}

pub fn warn(category: &str, message: impl AsRef<str>) {
    write("warn", category, message.as_ref(), None);
}

pub fn error(category: &str, message: impl AsRef<str>) {
    write("error", category, message.as_ref(), None);
}

/// Log with a structured detail string (for example compact JSON).
pub fn with_detail(level: &str, category: &str, message: &str, detail: &str) {
    write(level, category, message, Some(detail));
}

/// Recent entries in chronological order, optionally filtered by minimum-ish
/// exact level or category.
pub fn recent(limit: usize, level: Option<&str>, category: Option<&str>) -> Vec<LogEntry> {
    let Some(lock) = logger() else {
        return Vec::new();
    };
    let guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    guard.recent(limit, level, category)
}

/// Folder that holds `sollstice.log` and its rotated copies.
pub fn log_dir() -> Option<PathBuf> {
    let lock = logger()?;
    let guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    Some(guard.dir.clone())
}

/// Path of the active log file.
pub fn log_file() -> Option<PathBuf> {
    log_dir().map(|d| d.join("sollstice.log"))
}

/// Last file-write problem, if any (shown in Settings → Diagnostics).
pub fn sink_problem() -> Option<String> {
    let lock = logger()?;
    let guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    guard.write_error.clone()
}

/// Append one entry without the global logger; used by tests.
#[cfg(test)]
impl Logger {
    fn all(&self) -> Vec<LogEntry> {
        self.entries.iter().cloned().collect()
    }
}

/// Where the log lives and whether the last disk write worked.
#[derive(Debug, Clone, Serialize)]
pub struct LogInfo {
    pub folder: String,
    pub file: String,
    pub entries: usize,
    pub write_error: Option<String>,
}

/// Snapshot for Settings → Diagnostics.
pub fn snapshot() -> LogInfo {
    let Some(lock) = logger() else {
        return LogInfo {
            folder: String::new(),
            file: String::new(),
            entries: 0,
            write_error: None,
        };
    };
    let guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let file = guard.file_path();
    LogInfo {
        folder: guard.dir.to_string_lossy().to_string(),
        file: file.to_string_lossy().to_string(),
        entries: guard.entries.len(),
        write_error: guard.write_error.clone(),
    }
}

/// Unix milliseconds for duration fields in log details.
pub fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_logger(name: &str) -> (Logger, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "sollstice-log-{name}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        (Logger::new(dir.clone()), dir)
    }

    #[test]
    fn writes_structured_entries_to_memory_and_file() {
        let (mut logger, dir) = temp_logger("basic");
        let entry = logger.push("info", "UI", "clicked \"Send\"", Some("page=home"));
        assert_eq!(entry.level, "info");
        assert_eq!(entry.category, "ui");
        assert_eq!(entry.message, "clicked \"Send\"");
        assert_eq!(entry.detail.as_deref(), Some("page=home"));
        logger.push("warning", "voice", "helper stopped", None);
        logger.push("fatal", "plugin", "bad manifest", None);
        let all = logger.all();
        assert_eq!(all.len(), 3);
        assert_eq!(all[1].level, "warn");
        assert_eq!(all[2].level, "error");
        assert!(all[0].seq < all[1].seq);
        let file = fs::read_to_string(dir.join("sollstice.log")).unwrap();
        let lines: Vec<&str> = file.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("INFO  [ui] clicked \"Send\" | page=home"));
        assert!(lines[1].contains("WARN  [voice] helper stopped"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn filters_and_limits_recent_entries() {
        let (mut logger, dir) = temp_logger("filter");
        logger.push("info", "ui", "one", None);
        logger.push("error", "api", "two", None);
        logger.push("info", "api", "three", None);
        logger.push("error", "api", "four", None);
        let errors = logger.recent(10, Some("error"), None);
        assert_eq!(
            errors
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>(),
            vec!["two", "four"]
        );
        let api = logger.recent(2, None, Some("api"));
        assert_eq!(
            api.iter().map(|e| e.message.as_str()).collect::<Vec<_>>(),
            vec!["three", "four"]
        );
        let all = logger.recent(50, None, Some("all"));
        assert_eq!(all.len(), 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitises_control_characters_and_caps_length() {
        let (mut logger, dir) = temp_logger("clean");
        let long = "a".repeat(1000);
        let entry = logger.push(
            "info",
            "bad category!!",
            "line one\nline two\u{0007}",
            Some(&format!("x\ty\n{long}")),
        );
        assert_eq!(entry.category, "badcategory");
        assert_eq!(entry.message, "line one line two");
        let detail = entry.detail.unwrap();
        assert!(!detail.contains('\n'));
        assert!(detail.chars().count() <= MAX_DETAIL_CHARS + 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotates_the_log_file_when_it_is_full() {
        let (mut logger, dir) = temp_logger("rotate");
        let path = dir.join("sollstice.log");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, vec![b'x'; (MAX_FILE_BYTES as usize) + 10]).unwrap();
        logger.push("info", "app", "after rotation", None);
        assert!(dir.join("sollstice.1.log").exists());
        let fresh = fs::read_to_string(&path).unwrap();
        assert!(fresh.contains("after rotation"));
        assert!(!fresh.contains("xxxx"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_a_bounded_ring_buffer() {
        let (mut logger, dir) = temp_logger("ring");
        for i in 0..(MAX_ENTRIES + 25) {
            logger.push("debug", "app", &format!("entry {i}"), None);
        }
        let all = logger.all();
        assert_eq!(all.len(), MAX_ENTRIES);
        assert_eq!(all.first().unwrap().message, "entry 25");
        let _ = fs::remove_dir_all(&dir);
    }
}

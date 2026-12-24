//! Whole-PC discovery: installed applications, Start Menu shortcuts, registry
//! registrations, and a cached, bounded name search across every accessible
//! local drive. Windows Search is tried first as an optimisation; if it is
//! unavailable or finds nothing, an exhaustive walk runs instead.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

const APPS_TTL: Duration = Duration::from_secs(120);
const DIR_TTL: Duration = Duration::from_secs(45);
const RESULT_TTL: Duration = Duration::from_secs(20);
const LAUNCH_TTL: Duration = Duration::from_secs(60);
const MAX_MATCHES: usize = 40;
const WALK_TIME_LIMIT: Duration = Duration::from_secs(20);
const WALK_MAX_ENTRIES: usize = 600_000;
const WALK_MAX_DEPTH: usize = 14;
const WSEARCH_TIMEOUT: Duration = Duration::from_secs(6);

fn cache<T>(slot: &'static OnceLock<Mutex<Option<(Instant, T)>>>, ttl: Duration) -> Option<T>
where
    T: Clone,
{
    let guard = slot
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    match &*guard {
        Some((at, value)) if at.elapsed() < ttl => Some(value.clone()),
        _ => None,
    }
}

fn store_cache<T>(slot: &'static OnceLock<Mutex<Option<(Instant, T)>>>, value: T) {
    let mut guard = slot
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    *guard = Some((Instant::now(), value));
}

// ---------------------------------------------------------------------------
// Name matching
// ---------------------------------------------------------------------------

/// Lowercase words separated by single spaces: `"7-Zip File Manager"` becomes
/// `"7 zip file manager"`.
pub fn normalize_name(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Every word of the query, split the same way as `normalize_name`.
fn query_words(query: &str) -> Vec<String> {
    normalize_name(query)
        .split_whitespace()
        .map(|s| s.to_string())
        .collect()
}

/// Score how well `candidate` (a file, folder or application name) matches the
/// query. `None` means it does not match at all. Higher is better.
pub fn score_name(candidate: &str, query_words: &[String], query_norm: &str) -> Option<i32> {
    if query_words.is_empty() {
        return None;
    }
    let name_norm = normalize_name(candidate);
    if name_norm.is_empty() {
        return None;
    }
    let name_compact = compact(&name_norm);
    let query_compact = compact(query_norm);
    if name_norm == query_norm {
        return Some(100);
    }
    if !query_compact.is_empty() && name_compact == query_compact {
        return Some(93);
    }
    if name_norm.starts_with(query_norm) {
        return Some(
            if name_norm.as_bytes().get(query_norm.len()) == Some(&b' ') {
                86
            } else {
                80
            },
        );
    }
    if !query_compact.is_empty() && name_compact.starts_with(&query_compact) {
        return Some(76);
    }
    let name_words: Vec<&str> = name_norm.split_whitespace().collect();
    // Every query word starts a word of the name ("acme lau" -> "ACME launcher").
    let all_words = query_words.iter().all(|q| {
        name_words
            .iter()
            .any(|w| w.starts_with(q.as_str()) || w.contains(q.as_str()))
    });
    if all_words {
        let all_start = query_words
            .iter()
            .all(|q| name_words.iter().any(|w| w.starts_with(q.as_str())));
        return Some(if all_start { 68 } else { 58 });
    }
    // Compact match in any order ("acmelauncher").
    if !query_compact.is_empty() && name_compact.contains(&query_compact) {
        return Some(54);
    }
    // Last resort: all query words appear somewhere in the normalised name.
    if query_words
        .iter()
        .all(|q| name_norm.contains(q.as_str()) || name_compact.contains(&compact(q)))
    {
        return Some(48);
    }
    None
}

// ---------------------------------------------------------------------------
// PowerShell helper (app registrations and the Windows Search index)
// ---------------------------------------------------------------------------

fn run_powershell(script: &str, env: &[(&str, &str)], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        text
    });
    let started = Instant::now();
    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {}
            Err(_) => break false,
        }
        if started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(35));
    };
    let text = reader.join().unwrap_or_default();
    if ok {
        Some(text)
    } else {
        None
    }
}

const APPS_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$out = @{ start = @(); paths = @(); uninstall = @() }
$out.start = @(Get-StartApps | ForEach-Object { @{ n = [string]$_.Name; a = [string]$_.AppID } })
$keys = @(
  'HKLM:\Software\Microsoft\Windows\CurrentVersion\App Paths\*',
  'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths\*',
  'HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\*'
)
foreach ($k in $keys) {
  Get-ItemProperty -Path $k | ForEach-Object {
    $p = $_.'(default)'
    if ($p) { $out.paths += @{ n = [string]$_.PSChildName; p = [string]$p } }
  }
}
$uks = @(
  'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
)
foreach ($k in $uks) {
  Get-ItemProperty -Path $k | Where-Object { $_.DisplayName } | ForEach-Object {
    $out.uninstall += @{ n = [string]$_.DisplayName; i = [string]$_.DisplayIcon; l = [string]$_.InstallLocation }
  }
}
if ($out.uninstall.Count -gt 400) { $out.uninstall = @($out.uninstall | Select-Object -First 400) }
$out | ConvertTo-Json -Depth 4 -Compress
"#;

// ---------------------------------------------------------------------------
// Application index
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum LaunchHow {
    Exe(PathBuf),
    Shortcut(PathBuf),
    AppId(String),
}

#[derive(Clone, Debug)]
pub struct AppEntry {
    pub name: String,
    /// `windows-app`, `start-menu`, `desktop-shortcut`, `registry`, `installed`
    pub source: String,
    pub name_norm: String,
    pub how: Option<LaunchHow>,
    /// Extra searchable text: shortcut folder names, target file name.
    pub extra: String,
}

#[derive(Clone, Debug)]
pub struct AppIndex {
    pub built: SystemTime,
    pub entries: Vec<AppEntry>,
    pub start_menu_count: usize,
    pub registered_count: usize,
    pub source_note: String,
}

static APPS_CACHE: OnceLock<Mutex<Option<(Instant, AppIndex)>>> = OnceLock::new();

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn expand_env(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            let value = std::env::vars_os().find_map(|(k, v)| {
                if k.to_string_lossy().eq_ignore_ascii_case(name) {
                    Some(v.to_string_lossy().to_string())
                } else {
                    None
                }
            });
            match value {
                Some(v) if !name.is_empty() => out.push_str(&v),
                _ => {
                    out.push('%');
                    out.push_str(name);
                    out.push('%');
                }
            }
            rest = &after[end + 1..];
        } else {
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Read the local target path out of a Windows `.lnk` shell link file.
/// Returns `None` when the shortcut only stores an ID list (for example some
/// Store app shortcuts); those still launch through their `.lnk` file.
pub fn resolve_lnk(path: &Path) -> Option<PathBuf> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 0x4C || u32::from_le_bytes([data[0], data[1], data[2], data[3]]) != 0x4C {
        return None;
    }
    let flags = u32::from_le_bytes([data[20], data[21], data[22], data[23]]);
    let is_unicode = flags & 0x80 != 0;
    let cstr_ansi = |at: usize| -> Option<String> {
        if at >= data.len() {
            return None;
        }
        let end = data[at..].iter().position(|b| *b == 0)? + at;
        Some(data[at..end].iter().map(|b| *b as char).collect())
    };
    let cstr_utf16 = |at: usize| -> Option<String> {
        if at + 1 >= data.len() {
            return None;
        }
        let mut units = Vec::new();
        let mut i = at;
        while i + 1 < data.len() {
            let u = u16::from_le_bytes([data[i], data[i + 1]]);
            if u == 0 {
                break;
            }
            units.push(u);
            i += 2;
        }
        if units.is_empty() {
            None
        } else {
            Some(String::from_utf16_lossy(&units))
        }
    };

    let mut off = 0x4Cusize;
    // Skip the optional target ID list.
    if flags & 0x01 != 0 {
        let idl_size = u16::from_le_bytes([*data.get(off)?, *data.get(off + 1)?]) as usize;
        off += 2 + idl_size;
    }
    let mut target: Option<String> = None;
    if flags & 0x02 != 0 {
        let li = off;
        let li_size = u32::from_le_bytes(data.get(li..li + 4)?.try_into().ok()?) as usize;
        let header_size = u32::from_le_bytes(data.get(li + 4..li + 8)?.try_into().ok()?) as usize;
        let li_flags = u32::from_le_bytes(data.get(li + 8..li + 12)?.try_into().ok()?);
        if li_flags & 0x01 != 0 {
            // VolumeIDAndLocalBasePath
            let base_off =
                u32::from_le_bytes(data.get(li + 16..li + 20)?.try_into().ok()?) as usize;
            let suffix_off =
                u32::from_le_bytes(data.get(li + 24..li + 28)?.try_into().ok()?) as usize;
            let (mut base, mut suffix) = (None, None);
            if header_size >= 0x24 {
                let base_u =
                    u32::from_le_bytes(data.get(li + 28..li + 32)?.try_into().ok()?) as usize;
                let suffix_u =
                    u32::from_le_bytes(data.get(li + 32..li + 36)?.try_into().ok()?) as usize;
                if base_u > 0 {
                    base = cstr_utf16(li + base_u);
                }
                if suffix_u > 0 {
                    suffix = cstr_utf16(li + suffix_u);
                }
            }
            if base.is_none() && base_off > 0 {
                base = cstr_ansi(li + base_off);
            }
            if suffix.is_none() && suffix_off > 0 {
                suffix = cstr_ansi(li + suffix_off);
            }
            if let Some(b) = base {
                let mut full = b;
                if let Some(s) = suffix {
                    if !s.is_empty() {
                        if !full.ends_with('\\') && !full.ends_with('/') {
                            full.push('\\');
                        }
                        full.push_str(s.trim_start_matches('\\'));
                    }
                }
                target = Some(full);
            }
        }
        off = li + li_size;
    }
    // Optional string data follows LinkInfo in this fixed order.
    let skip_string = |off: &mut usize| -> Option<String> {
        if is_unicode {
            let text = cstr_utf16(*off)?;
            *off += (text.encode_utf16().count() + 1) * 2;
            Some(text)
        } else {
            let text = cstr_ansi(*off)?;
            *off += text.len() + 1;
            Some(text)
        }
    };
    if flags & 0x04 != 0 {
        skip_string(&mut off);
    }
    let mut relative = None;
    if flags & 0x08 != 0 {
        relative = skip_string(&mut off);
    }
    if target.is_none() {
        if let Some(rel) = relative {
            let candidate = path.parent().map(|p| p.join(&rel));
            if let Some(c) = candidate {
                if c.exists() {
                    target = Some(c.to_string_lossy().to_string());
                }
            }
        }
    }
    let target = expand_env(&target?);
    let cleaned = target.trim().trim_matches('"').to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(PathBuf::from(cleaned))
    }
}

fn is_noise_app(name: &str, target: Option<&Path>) -> bool {
    let n = normalize_name(name);
    const NOISE: [&str; 12] = [
        "uninstall",
        "readme",
        "release notes",
        "help",
        "documentation",
        "website",
        "homepage",
        "license",
        "changelog",
        "manual",
        "what s new",
        "user guide",
    ];
    if NOISE.iter().any(|w| n.contains(w)) {
        return true;
    }
    if let Some(t) = target {
        let ext = t
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if ["chm", "url", "txt", "html", "htm", "pdf", "rtf"].contains(&ext.as_str()) {
            return true;
        }
    }
    false
}

fn push_entry(entries: &mut Vec<AppEntry>, seen: &mut HashSet<String>, entry: AppEntry) {
    let key = match &entry.how {
        Some(LaunchHow::Exe(p)) => format!("exe:{}", p.to_string_lossy().to_lowercase()),
        Some(LaunchHow::AppId(id)) => format!("appid:{}", id.to_lowercase()),
        Some(LaunchHow::Shortcut(p)) => format!("lnk:{}", p.to_string_lossy().to_lowercase()),
        None => format!("name:{}|{}", entry.source, entry.name_norm),
    };
    if !seen.insert(key) {
        return;
    }
    entries.push(entry);
}

fn short_path_key(text: &str) -> String {
    text.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .to_lowercase()
}

fn scan_shortcuts(
    dir: &Path,
    depth: usize,
    source: &str,
    out: &mut Vec<AppEntry>,
    budget: &mut usize,
) {
    if depth > 4 || *budget == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if *budget == 0 {
            break;
        }
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if !ft.is_symlink() {
                scan_shortcuts(&path, depth + 1, source, out, budget);
            }
            continue;
        }
        if path
            .extension()
            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("lnk"))
            != Some(true)
        {
            continue;
        }
        *budget = budget.saturating_sub(1);
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let target = resolve_lnk(&path);
        let target_exe = target
            .as_ref()
            .filter(|t| {
                t.is_file()
                    && t.extension()
                        .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                        == Some(true)
            })
            .cloned();
        // A shortcut that points straight at a script, installer or link file
        // is never offered as a launch candidate.
        let script_target = target
            .as_ref()
            .map(|t| {
                let ext = t
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                ["bat", "cmd", "ps1", "vbs", "js", "msi", "reg", "scr", "url"]
                    .contains(&ext.as_str())
            })
            .unwrap_or(false);
        // Never offer a shell, script host, registry tool or installer as an
        // app, even when the shortcut has an ordinary title.
        if target_exe
            .as_deref()
            .map(|t| blocked_target_reason(t).is_some())
            .unwrap_or(false)
        {
            continue;
        }
        let noise =
            script_target || is_noise_app(&name, target_exe.as_deref().or(target.as_deref()));
        let folder_hint = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let how = match &target_exe {
            Some(exe) => LaunchHow::Exe(exe.clone()),
            None => LaunchHow::Shortcut(path.clone()),
        };
        out.push(AppEntry {
            name_norm: normalize_name(&name),
            name,
            source: if noise {
                "noise-shortcut".to_string()
            } else {
                source.to_string()
            },
            how: Some(how),
            extra: format!(
                "{} {} {}",
                folder_hint,
                target_exe
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
                path.to_string_lossy()
            ),
        });
    }
}

fn resolve_path_like_app_id(app_id: &str) -> Option<PathBuf> {
    // Classic Win32 entries in Get-StartApps look like
    // "{6D809377-...}\7-Zip\7zFM.exe" where the GUID is a known folder.
    let (guid, rest) = app_id.split_once('\\')?;
    if !rest.to_lowercase().ends_with(".exe") {
        return None;
    }
    let guid = guid.to_lowercase();
    let bases: Vec<PathBuf> = match guid.as_str() {
        "{6d809377-6af0-444b-8957-a3773f02200e}" => {
            vec![std::env::var_os("ProgramW6432")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\Program Files"))]
        }
        "{7c5a40ef-a0fb-4bfc-874a-c0f2e0b9fa8e}" => vec![std::env::var_os("ProgramFiles(x86)")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\Program Files (x86)"))],
        "{905e63b6-c1bf-494e-b29c-65b732d3d21a}" => vec![std::env::var_os("ProgramFiles(x86)")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\Program Files (x86)"))],
        _ => vec![
            std::env::var_os("ProgramFiles")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\Program Files")),
            std::env::var_os("ProgramFiles(x86)")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\Program Files (x86)")),
            std::env::var_os("LOCALAPPDATA")
                .map(|p| PathBuf::from(p).join("Programs"))
                .unwrap_or_else(|| PathBuf::from("C:\\Program Files")),
            std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\Windows")),
        ],
    };
    for base in bases {
        let candidate = base.join(rest);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn as_array(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(_)) => vec![value.cloned().unwrap_or(Value::Null)],
        _ => Vec::new(),
    }
}

fn build_app_index() -> AppIndex {
    let mut entries: Vec<AppEntry> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut registered = 0usize;

    // 1. Start Menu and Desktop shortcuts (targets are real .exe paths when
    //    the shortcut stores one).
    let mut budget = 4000usize;
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let program_data = std::env::var_os("ProgramData").map(PathBuf::from);
    let home = home_dir();
    let mut dirs: Vec<(PathBuf, &str)> = Vec::new();
    if let Some(r) = &roaming {
        dirs.push((
            r.join("Microsoft\\Windows\\Start Menu\\Programs"),
            "start-menu",
        ));
    }
    if let Some(p) = &program_data {
        dirs.push((
            p.join("Microsoft\\Windows\\Start Menu\\Programs"),
            "start-menu",
        ));
    }
    dirs.push((home.join("Desktop"), "desktop-shortcut"));
    for (dir, source) in dirs {
        scan_shortcuts(&dir, 0, source, &mut entries, &mut budget);
    }
    let shortcut_count = entries.len();

    // 2. Windows app registrations, App Paths and installed-programs metadata.
    let mut ps_ok = false;
    if let Some(text) = run_powershell(APPS_SCRIPT, &[], Duration::from_secs(12)) {
        if let Ok(value) = serde_json::from_str::<Value>(text.trim()) {
            ps_ok = true;
            for item in as_array(value.get("start")) {
                let name = item
                    .get("n")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let app_id = item
                    .get("a")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() || app_id.is_empty() {
                    continue;
                }
                let exe = resolve_path_like_app_id(&app_id);
                let how = match &exe {
                    Some(p) => LaunchHow::Exe(p.clone()),
                    None => LaunchHow::AppId(app_id.clone()),
                };
                let noise = is_noise_app(&name, exe.as_deref());
                push_entry(
                    &mut entries,
                    &mut seen,
                    AppEntry {
                        name_norm: normalize_name(&name),
                        name,
                        source: if noise {
                            "noise-app".into()
                        } else {
                            "windows-app".into()
                        },
                        how: Some(how),
                        extra: format!(
                            "{} {}",
                            app_id,
                            exe.as_ref()
                                .map(|p| p.to_string_lossy().to_string())
                                .unwrap_or_default()
                        ),
                    },
                );
            }
            for item in as_array(value.get("paths")) {
                let name = item
                    .get("n")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let raw = item
                    .get("p")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() || raw.is_empty() {
                    continue;
                }
                let expanded = PathBuf::from(expand_env(raw.trim_matches('"')));
                if !expanded.is_file() {
                    continue;
                }
                registered += 1;
                let stem = name
                    .trim_end_matches(".exe")
                    .trim_end_matches(".EXE")
                    .to_string();
                let display = if stem.is_empty() { name.clone() } else { stem };
                let noise = is_noise_app(&display, Some(&expanded));
                push_entry(
                    &mut entries,
                    &mut seen,
                    AppEntry {
                        name_norm: normalize_name(&display),
                        name: display,
                        source: if noise {
                            "noise-app".into()
                        } else {
                            "registry".into()
                        },
                        how: Some(LaunchHow::Exe(expanded.clone())),
                        extra: format!("{} {}", name, expanded.to_string_lossy()),
                    },
                );
            }
            for item in as_array(value.get("uninstall")) {
                let name = item
                    .get("n")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let icon = item
                    .get("i")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let location = item
                    .get("l")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    continue;
                }
                // DisplayIcon often points at the main executable ("C:\...\app.exe,0").
                let mut exe: Option<PathBuf> = None;
                let icon_path = icon
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"');
                if !icon_path.is_empty() {
                    let p = PathBuf::from(expand_env(icon_path));
                    if p.extension()
                        .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                        == Some(true)
                        && p.is_file()
                    {
                        exe = Some(p);
                    }
                }
                if exe.is_none() && !location.is_empty() {
                    let dir = PathBuf::from(expand_env(location.trim_matches('"')));
                    if dir.is_dir() {
                        let want = normalize_name(&name);
                        let first = want.split_whitespace().next().unwrap_or("").to_string();
                        let mut best: Option<(usize, PathBuf)> = None;
                        if let Ok(rd) = std::fs::read_dir(&dir) {
                            for e in rd.flatten().take(300) {
                                let p = e.path();
                                if p.extension()
                                    .map(|x| x.to_string_lossy().eq_ignore_ascii_case("exe"))
                                    != Some(true)
                                {
                                    continue;
                                }
                                let stem = p
                                    .file_stem()
                                    .map(|s| s.to_string_lossy().to_lowercase())
                                    .unwrap_or_default();
                                if [
                                    "unins", "setup", "update", "crash", "helper", "vcredist",
                                    "install",
                                ]
                                .iter()
                                .any(|w| stem.contains(w))
                                {
                                    continue;
                                }
                                let n = normalize_name(&stem);
                                let score = if n == want {
                                    3
                                } else if !first.is_empty() && n.contains(&first) {
                                    2
                                } else if want.split_whitespace().all(|w| n.contains(w)) {
                                    1
                                } else {
                                    0
                                };
                                if score > 0
                                    && best.as_ref().map(|(s, _)| score > *s).unwrap_or(true)
                                {
                                    best = Some((score, p));
                                }
                            }
                        }
                        exe = best.map(|(_, p)| p);
                    }
                }
                let Some(exe) = exe else { continue };
                registered += 1;
                let noise = is_noise_app(&name, Some(&exe));
                push_entry(
                    &mut entries,
                    &mut seen,
                    AppEntry {
                        name_norm: normalize_name(&name),
                        name,
                        source: if noise {
                            "noise-app".into()
                        } else {
                            "installed".into()
                        },
                        how: Some(LaunchHow::Exe(exe.clone())),
                        extra: exe.to_string_lossy().to_string(),
                    },
                );
            }
        }
    }
    let source_note = if ps_ok {
        format!(
            "{} Start Menu/Desktop shortcuts, {registered} registry registrations",
            shortcut_count
        )
    } else {
        format!(
            "{shortcut_count} Start Menu/Desktop shortcuts (Windows app registrations unavailable)"
        )
    };
    AppIndex {
        built: SystemTime::now(),
        entries,
        start_menu_count: shortcut_count,
        registered_count: registered,
        source_note,
    }
}

pub fn app_index(refresh: bool) -> AppIndex {
    if !refresh {
        if let Some(index) = cache(&APPS_CACHE, APPS_TTL) {
            return index;
        }
    }
    let index = build_app_index();
    store_cache(&APPS_CACHE, index.clone());
    index
}

// ---------------------------------------------------------------------------
// Launch planning and execution
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum LaunchPlan {
    /// Refused for safety or invalid input.
    Blocked(String),
    /// A known Windows app or registered/installed application.
    Installed {
        label: String,
        how: LaunchHow,
        where_: String,
    },
    /// An executable found on disk that is not a registered application.
    FoundFile {
        label: String,
        path: PathBuf,
        trusted_location: bool,
    },
    /// Nothing suitable was found anywhere searched.
    NotFound(String),
}

type PlanCache = OnceLock<Mutex<Option<(Instant, Vec<(String, LaunchPlan)>)>>>;
static PLAN_CACHE: PlanCache = OnceLock::new();

fn builtin_store_app(lower: &str) -> Option<(&'static str, &'static str)> {
    match lower {
        "notepad" | "notepad.exe" => {
            Some(("notepad", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"))
        }
        "calculator" | "calc" | "calc.exe" => Some((
            "calculator",
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
        )),
        "paint" | "mspaint" | "mspaint.exe" => Some(("paint", "Microsoft.Paint_8wekyb3d8bbwe!App")),
        "snipping tool" | "snippingtool" | "snippingtool.exe" | "snip" => {
            Some(("Snipping Tool", "Microsoft.ScreenSketch_8wekyb3d8bbwe!App"))
        }
        _ => None,
    }
}

/// Executables Sollstice never launches, whatever name a shortcut, registration
/// or query tries to give them.
fn blocked_target_reason(path: &Path) -> Option<&'static str> {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match stem.as_str() {
        "cmd" | "powershell" | "powershell_ise" | "pwsh" | "pwsh-preview" | "wsl" | "wt"
        | "conhost" | "bash" => {
            Some("Sollstice does not launch command shells. Use a normal desktop app.")
        }
        "wscript" | "cscript" | "mshta" | "rundll32" | "regsvr32" | "installutil" | "msiexec" => {
            Some("Sollstice does not launch script hosts or installers. Use a normal desktop app.")
        }
        "regedit" | "regedt32" | "reg" => {
            Some("Sollstice does not launch Registry tools. Use a normal desktop app.")
        }
        "schtasks" | "certutil" | "bitsadmin" | "takeown" | "icacls" => {
            Some("Sollstice does not launch system maintenance tools. Use a normal desktop app.")
        }
        _ => None,
    }
}

fn blocked_app_id(app_id: &str) -> bool {
    let l = app_id.to_lowercase();
    [
        "microsoft.windowsterminal",
        "microsoft.powershell",
        "microsoft.windowsconsole",
        "command prompt",
        "powershell",
        "registry editor",
        "regedit",
    ]
    .iter()
    .any(|w| l.contains(w))
}

fn blocked_how(how: Option<&LaunchHow>) -> bool {
    match how {
        Some(LaunchHow::Exe(p)) => blocked_target_reason(p).is_some(),
        Some(LaunchHow::AppId(id)) => blocked_app_id(id),
        _ => false,
    }
}

/// Canonical path without the `\\?\` prefix, so `..` segments and junctions
/// are resolved before any location check.
fn canonical_display(path: &Path) -> String {
    let raw = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = raw.to_string_lossy().to_string();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s
    }
}

fn is_trusted_location(path: &Path) -> bool {
    let lower = short_path_key(&canonical_display(path));
    let mut roots: Vec<String> = Vec::new();
    for var in [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
        "WINDIR",
    ] {
        if let Some(v) = std::env::var_os(var) {
            roots.push(short_path_key(&v.to_string_lossy()));
        }
    }
    if let Some(v) = std::env::var_os("LOCALAPPDATA") {
        roots.push(short_path_key(&format!(
            "{}\\Programs",
            v.to_string_lossy()
        )));
        roots.push(short_path_key(&format!(
            "{}\\Microsoft\\WindowsApps",
            v.to_string_lossy()
        )));
    }
    if lower.contains("\\windows\\temp\\") {
        return false;
    }
    roots.iter().any(|r| {
        !r.is_empty()
            && (lower == *r || lower.starts_with(&format!("{}\\", r.trim_end_matches('\\'))))
    })
}

fn root_drives(include_network: bool) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for letter in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        #[cfg(windows)]
        {
            let wide: Vec<u16> = root
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let kind =
                unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(wide.as_ptr()) };
            // DRIVE_REMOVABLE = 2, DRIVE_FIXED = 3, DRIVE_REMOTE = 4.
            let wanted = kind == 3 || kind == 2 || (include_network && kind == 4);
            if !wanted {
                continue;
            }
        }
        // Only include drives whose root can actually be opened.
        if std::fs::read_dir(&root).is_err() {
            continue;
        }
        roots.push(root);
    }
    roots
}

fn drive_label(path: &Path) -> String {
    path.to_string_lossy().trim_end_matches('\\').to_string()
}

fn pick_app_candidates(
    index: &AppIndex,
    words: &[String],
    query_norm: &str,
) -> Vec<(i32, AppEntry)> {
    let mut found: Vec<(i32, AppEntry)> = Vec::new();
    for entry in &index.entries {
        if entry.source.starts_with("noise") || blocked_how(entry.how.as_ref()) {
            continue;
        }
        let mut score = score_name(&entry.name, words, query_norm);
        if score.is_none() {
            // Also match the executable file name ("chrome" for "Google Chrome").
            let exe_name = match &entry.how {
                Some(LaunchHow::Exe(p)) => p.file_stem().map(|s| s.to_string_lossy().to_string()),
                _ => None,
            };
            if let Some(exe) = exe_name {
                score = score_name(&exe, words, query_norm).map(|s| s - 8);
            }
        }
        if let Some(s) = score {
            if s >= 45 {
                found.push((s, entry.clone()));
            }
        }
    }
    // Merge duplicates that point at the same executable or app id: keep the
    // best-scoring entry for each, preferring direct .exe targets.
    found.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| app_how_rank(&a.1.how).cmp(&app_how_rank(&b.1.how)))
            .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
    });
    let mut merged: Vec<(i32, AppEntry)> = Vec::new();
    let mut keys: HashSet<String> = HashSet::new();
    for (score, entry) in found {
        let key = match &entry.how {
            Some(LaunchHow::Exe(p)) => format!("exe:{}", p.to_string_lossy().to_lowercase()),
            Some(LaunchHow::AppId(id)) => format!("id:{}", id.to_lowercase()),
            Some(LaunchHow::Shortcut(p)) => format!("lnk:{}", p.to_string_lossy().to_lowercase()),
            None => format!("n:{}", entry.name_norm),
        };
        if !keys.insert(key) {
            continue;
        }
        let is_exe = matches!(entry.how, Some(LaunchHow::Exe(_)));
        // The same app often appears twice: once as a Start Menu shortcut with
        // a verified .exe target and once as a Windows app registration with the
        // same display name. Keep the verified .exe entry only.
        if !is_exe {
            if let Some(pos) = merged.iter().position(|(s, e)| {
                e.name_norm == entry.name_norm
                    && matches!(e.how, Some(LaunchHow::Exe(_)))
                    && (*s - score).abs() <= 15
            }) {
                if score > merged[pos].0 {
                    merged[pos].0 = score - 2;
                }
                continue;
            }
        } else if let Some(pos) = merged.iter().position(|(s, e)| {
            e.name_norm == entry.name_norm
                && !matches!(e.how, Some(LaunchHow::Exe(_)))
                && (*s - score).abs() <= 15
        }) {
            let old = merged.remove(pos);
            merged.push((old.0.max(score).saturating_sub(1), entry));
            continue;
        }
        merged.push((score, entry));
    }
    merged.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| app_how_rank(&a.1.how).cmp(&app_how_rank(&b.1.how)))
            .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
    });
    merged
}

fn app_how_rank(how: &Option<LaunchHow>) -> u8 {
    match how {
        Some(LaunchHow::Exe(_)) => 0,
        Some(LaunchHow::AppId(_)) => 1,
        Some(LaunchHow::Shortcut(_)) => 2,
        None => 3,
    }
}

fn describe_how(how: &LaunchHow) -> String {
    match how {
        LaunchHow::Exe(p) => p.to_string_lossy().to_string(),
        LaunchHow::Shortcut(p) => p.to_string_lossy().to_string(),
        LaunchHow::AppId(id) => format!("windows-app:{id}"),
    }
}

fn plan_for_entry(entry: &AppEntry) -> LaunchPlan {
    if let Some(how) = &entry.how {
        LaunchPlan::Installed {
            label: entry.name.clone(),
            how: how.clone(),
            where_: describe_how(how),
        }
    } else {
        LaunchPlan::NotFound(format!(
            "Sollstice found “{}” but it has no launchable target.",
            entry.name
        ))
    }
}

fn search_executables(
    name: &str,
    words: &[String],
    query_norm: &str,
) -> (Vec<(i32, PathBuf)>, Vec<String>, usize, bool) {
    let roots = root_drives(false);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut hits: Vec<(i32, PathBuf)> = Vec::new();
    let mut inaccessible = 0usize;
    let mut limited = false;
    let mut visited = 0usize;
    let data_dir = crate::system::sollstice_data_dir();
    let mut queue: std::collections::VecDeque<(PathBuf, usize)> = priority_search_dirs()
        .into_iter()
        .chain(roots.iter().cloned())
        .map(|r| (r, 0))
        .collect();
    let mut seen_dirs: HashSet<String> = queue
        .iter()
        .map(|(p, _)| short_path_key(&p.to_string_lossy()))
        .collect();
    seen_dirs.remove(&short_path_key(&data_dir.to_string_lossy()));
    while let Some((dir, depth)) = queue.pop_front() {
        if Instant::now() >= deadline || visited >= 350_000 || hits.len() >= 30 {
            limited = true;
            break;
        }
        if dir == data_dir {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            if depth > 0 {
                inaccessible += 1;
            }
            continue;
        };
        for entry in rd.flatten() {
            visited += 1;
            if visited % 2048 == 0 && (Instant::now() >= deadline || visited >= 350_000) {
                limited = true;
                break;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                if depth < WALK_MAX_DEPTH
                    && !is_skipped_dir(&path, &name.to_lowercase())
                    && seen_dirs.insert(short_path_key(&path.to_string_lossy()))
                {
                    queue.push_back((path, depth + 1));
                }
                continue;
            }
            if path
                .extension()
                .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                != Some(true)
            {
                continue;
            }
            if blocked_target_reason(&path).is_some() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_string();
            let lower = fname.to_lowercase();
            if [
                "unins", "setup", "install", "update", "crash", "reporter", "vcredist", "dxsetup",
            ]
            .iter()
            .any(|w| lower.contains(w))
            {
                continue;
            }
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let score = score_name(&stem, words, query_norm)
                .map(|s| s + 2)
                .or_else(|| score_name(&fname, words, query_norm));
            if let Some(s) = score {
                if s >= 45 {
                    hits.push((s, path));
                    if hits.len() >= 30 {
                        break;
                    }
                }
            }
        }
    }
    let _ = name;
    (
        hits,
        roots.iter().map(|r| drive_label(r)).collect(),
        inaccessible,
        limited,
    )
}

/// Folders searched first so the places people (and installed programs) keep
/// files are never starved by a large drive: home, Desktop, Downloads,
/// Documents, AppData, Program Files, ProgramData and the Start Menu.
fn priority_search_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for rel in [
        "Desktop",
        "Downloads",
        "Documents",
        "Pictures",
        "Videos",
        "Music",
        "AppData",
    ] {
        dirs.push(home.join(rel));
    }
    dirs.push(home.clone());
    for var in [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
        "LOCALAPPDATA",
        "APPDATA",
    ] {
        if let Some(v) = std::env::var_os(var) {
            dirs.push(PathBuf::from(v));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(&local).join("Programs"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(&roaming).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(pd) = std::env::var_os("ProgramData") {
        dirs.push(PathBuf::from(&pd).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    let mut seen: HashSet<String> = HashSet::new();
    dirs.retain(|p| p.is_dir() && seen.insert(short_path_key(&p.to_string_lossy())));
    dirs
}

fn is_skipped_dir(path: &Path, _query_lower: &str) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if matches!(
        name.as_str(),
        "$recycle.bin"
            | "system volume information"
            | "winsxs"
            | "config.msi"
            | "$winreagent"
            | "recovery"
    ) {
        return true;
    }
    for suffix in [
        "\\windows\\installer",
        "\\windows\\servicing",
        "\\windows\\csc",
        "\\windows\\softwaredistribution",
        "\\windows\\assembly",
        "\\windows\\microsoft.net",
        "\\windows\\system32\\driverstore",
        "\\programdata\\package cache",
    ] {
        if lower.ends_with(suffix) {
            return true;
        }
    }
    false
}

fn compute_launch_plan(raw: &str) -> LaunchPlan {
    let name = raw.trim().trim_matches('"');
    if name.is_empty() {
        return LaunchPlan::Blocked("No application name was provided.".into());
    }
    if name.len() > 260 || name.contains('\0') {
        return LaunchPlan::Blocked("That application name is not valid.".into());
    }
    let lower = name.to_lowercase();

    // Never start shells, script hosts or installers.
    if matches!(
        lower.as_str(),
        "cmd" | "cmd.exe" | "command" | "command.com"
    ) {
        return LaunchPlan::Blocked(
            "Sollstice does not launch command shells. Use a normal desktop app.".into(),
        );
    }
    // Refuse the Start Menu titles of shells, terminals and registry tools by
    // any name, not only the bare executable name.
    if lower.contains("powershell")
        || lower.contains("command prompt")
        || lower.contains("command.com")
        || lower.contains("windows terminal")
        || lower.contains("conhost")
        || lower.contains("git cmd")
        || lower == "terminal"
        || lower == "wt.exe"
        || lower == "wsl.exe"
    {
        return LaunchPlan::Blocked(
            "Sollstice does not launch command shells. Use a normal desktop app.".into(),
        );
    }
    if matches!(lower.as_str(), "registry editor" | "reg" | "reg.exe") {
        return LaunchPlan::Blocked(
            "Sollstice does not launch Registry tools. Use a normal desktop app.".into(),
        );
    }
    if matches!(
        lower.as_str(),
        "powershell"
            | "powershell.exe"
            | "pwsh"
            | "pwsh.exe"
            | "terminal"
            | "wt"
            | "wt.exe"
            | "bash"
            | "wsl"
            | "wsl.exe"
            | "regedit"
            | "regedit.exe"
            | "mshta"
            | "mshta.exe"
            | "wscript"
            | "cscript"
    ) {
        return LaunchPlan::Blocked(
            "Sollstice does not launch shells or terminals. Use a normal desktop app.".into(),
        );
    }
    // Scripts, installers and registry files are never launched as apps.
    for ext in [
        ".bat", ".cmd", ".ps1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".msi", ".reg", ".scr",
        ".jar", ".py", ".lnk", ".url",
    ] {
        if lower.ends_with(ext) {
            return LaunchPlan::Blocked(
                "Sollstice only launches programs (.exe), not scripts or installers.".into(),
            );
        }
    }
    // Built-in Windows apps: start them through the app shell so the real
    // Store app opens instead of a legacy stub.
    if let Some((label, aumid)) = builtin_store_app(&lower) {
        return LaunchPlan::Installed {
            label: label.to_string(),
            how: LaunchHow::AppId(aumid.to_string()),
            where_: "Windows app".into(),
        };
    }
    if lower == "explorer" || lower == "file explorer" || lower == "explorer.exe" {
        return LaunchPlan::Installed {
            label: "File Explorer".into(),
            how: LaunchHow::Exe(PathBuf::from("explorer.exe")),
            where_: "Windows Explorer".into(),
        };
    }

    let path_like = name.contains('\\') || name.contains('/') || name.contains(':');
    if path_like {
        let path = PathBuf::from(expand_env(name));
        if !path.is_absolute() || !path.is_file() {
            return LaunchPlan::Blocked(format!(
                "`{name}` is not an existing absolute program path."
            ));
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if ext != "exe" {
            return LaunchPlan::Blocked(
                "Sollstice only launches programs (.exe), not scripts or installers.".into(),
            );
        }
        if let Some(reason) = blocked_target_reason(&path) {
            return LaunchPlan::Blocked(reason.into());
        }
        let trusted_location = is_trusted_location(&path);
        return LaunchPlan::FoundFile {
            label: path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| name.to_string()),
            path,
            trusted_location,
        };
    }

    let words = query_words(name);
    let query_norm = normalize_name(name);
    let index = app_index(false);
    let candidates = pick_app_candidates(&index, &words, &query_norm);
    if let Some((_, best)) = candidates.first() {
        // The list is already ranked (score, direct .exe targets, shorter
        // names). Pick the closest match instead of asking the user to choose.
        return plan_for_entry(best);
    }

    // Nothing registered: look for matching executables on the drives. These
    // always need explicit confirmation because a file name alone does not
    // prove what the program is.
    let (mut hits, drives, inaccessible, limited) = search_executables(name, &words, &query_norm);
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.as_os_str().len().cmp(&b.1.as_os_str().len()))
    });
    if hits.is_empty() {
        return LaunchPlan::NotFound(format!(
            "Sollstice could not find an application named “{name}”. Searched installed applications, Start Menu shortcuts and files on {} ({} folder(s) could not be accessed{}). Try another name or use search_files to look for the program before asking the user for a path.",
            if drives.is_empty() { "the local drives".to_string() } else { drives.join(", ") },
            inaccessible,
            if limited { ", search limit reached" } else { "" }
        ));
    }
    // Take the closest hit (highest score, then shortest path).
    let path = hits[0].1.clone();
    let trusted_location = is_trusted_location(&path);
    LaunchPlan::FoundFile {
        label: path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| name.to_string()),
        path,
        trusted_location,
    }
}

/// Work out what `open_application` would do for `name`, without running it.
/// Results are cached briefly so the approval dialog and the launch itself
/// always refer to the same target.
pub fn launch_plan(name: &str) -> LaunchPlan {
    let key = name.trim().to_lowercase();
    {
        let guard = PLAN_CACHE
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some((at, items)) = &*guard {
            if at.elapsed() < LAUNCH_TTL {
                if let Some((_, plan)) = items.iter().find(|(k, _)| *k == key) {
                    return plan.clone();
                }
            }
        }
    }
    let plan = compute_launch_plan(name);
    let mut guard = PLAN_CACHE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let slot = match &mut *guard {
        Some((at, _)) if at.elapsed() < LAUNCH_TTL => guard.as_mut().map(|s| &mut s.1),
        _ => {
            *guard = Some((Instant::now(), Vec::new()));
            guard.as_mut().map(|s| &mut s.1)
        }
    };
    if let Some(items) = slot {
        items.retain(|(k, _)| *k != key);
        items.push((key, plan.clone()));
        if items.len() > 40 {
            let extra = items.len() - 40;
            items.drain(..extra);
        }
    }
    plan
}

fn spawn_executable(path: &Path) -> Result<(), String> {
    let mut cmd = Command::new(path);
    if let Some(parent) = path.parent() {
        cmd.current_dir(parent);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    }
    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "Could not launch `{}`: {e}",
            path.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        )
    })?;
    // Confirm the process really started: a program that exits at once with an
    // error did not launch. A zero exit usually means it handed off to an
    // already-running copy, which is fine.
    std::thread::sleep(Duration::from_millis(350));
    match child.try_wait() {
        Ok(Some(status)) if !status.success() => Err(format!(
            "`{}` started but exited at once ({status}).",
            path.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        )),
        _ => Ok(()),
    }
}

fn launch_how(how: &LaunchHow) -> Result<String, String> {
    match how {
        LaunchHow::Exe(path) => {
            if let Some(reason) = blocked_target_reason(path) {
                return Err(reason.to_string());
            }
            if path.components().count() == 1 {
                // Bare name such as "explorer.exe": let Windows resolve it from PATH.
                let mut cmd = Command::new(path);
                cmd.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0000_0008);
                }
                cmd.spawn()
                    .map_err(|e| format!("Could not launch `{}`: {e}", path.to_string_lossy()))?;
                Ok(String::new())
            } else {
                spawn_executable(path)?;
                Ok(format!(" ({})", path.to_string_lossy()))
            }
        }
        LaunchHow::Shortcut(lnk) => {
            if !lnk.is_file() {
                return Err(format!(
                    "The shortcut `{}` no longer exists.",
                    lnk.to_string_lossy()
                ));
            }
            if let Some(target) = resolve_lnk(lnk) {
                let ext = target
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !ext.is_empty()
                    && ["bat", "cmd", "ps1", "vbs", "js", "msi", "reg", "scr", "url"]
                        .contains(&ext.as_str())
                {
                    return Err(
                        "Sollstice only launches programs (.exe), not scripts or installers."
                            .into(),
                    );
                }
                if let Some(reason) = blocked_target_reason(&target) {
                    return Err(reason.to_string());
                }
            }
            open::that_detached(lnk).map_err(|e| format!("Could not open the shortcut: {e}"))?;
            Ok(format!(" ({})", lnk.to_string_lossy()))
        }
        LaunchHow::AppId(app_id) => {
            if blocked_app_id(app_id) {
                return Err(
                    "Sollstice does not launch command shells. Use a normal desktop app.".into(),
                );
            }
            let mut cmd = Command::new("explorer.exe");
            cmd.arg(format!("shell:AppsFolder\\{app_id}"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0000_0008);
            }
            cmd.spawn()
                .map_err(|e| format!("Could not launch the Windows app through Windows: {e}."))?;
            Ok(String::new())
        }
    }
}

/// Launch an application by name, registered identity or path. When several
/// applications match, the closest match is launched; a missing application is
/// still reported plainly.
pub fn launch_application(name: &str) -> Result<String, String> {
    match launch_plan(name) {
        LaunchPlan::Blocked(msg) => Err(msg),
        LaunchPlan::NotFound(msg) => Err(msg),
        LaunchPlan::Installed { label, how, .. } => {
            launch_how(&how)?;
            Ok(format!("Opened {label}."))
        }
        LaunchPlan::FoundFile { label, path, .. } => {
            let file = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| label.clone());
            spawn_executable(&path)?;
            Ok(format!("Opened {label} ({file}) from {}.", path.display()))
        }
    }
}

// ---------------------------------------------------------------------------
// File, folder and application search
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    All,
    Files,
    Folders,
    Apps,
}

impl SearchKind {
    pub fn parse(text: &str) -> Self {
        match text.trim().to_lowercase().as_str() {
            "file" | "files" => SearchKind::Files,
            "folder" | "folders" | "directory" | "directories" => SearchKind::Folders,
            "app" | "apps" | "application" | "applications" | "program" | "programs" => {
                SearchKind::Apps
            }
            _ => SearchKind::All,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SearchOptions {
    pub kind: SearchKind,
    /// Skip caches (the app index is refreshed too).
    pub refresh: bool,
    /// Skip the Windows Search index and walk the drives at once.
    pub deep: bool,
    /// Also scan mapped network drives.
    pub include_network: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            kind: SearchKind::All,
            refresh: false,
            deep: false,
            include_network: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub name: String,
    pub kind: &'static str, // "application", "file", "folder"
    pub path: String,
    pub detail: String,
    pub score: i32,
    pub is_app: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SearchOutcome {
    pub summary: String,
    pub output: String,
    pub hits: Vec<Hit>,
    pub searched: Vec<String>,
    pub inaccessible: usize,
    pub limited: bool,
    pub used_index: bool,
}

#[derive(Clone, Debug)]
struct DirEntryInfo {
    name: String,
    lower: String,
    is_dir: bool,
    is_reparse: bool,
}

type DirCacheEntry = (Instant, Option<SystemTime>, Vec<DirEntryInfo>);
type DirCache = OnceLock<Mutex<HashMap<PathBuf, DirCacheEntry>>>;
static DIR_CACHE: DirCache = OnceLock::new();
static RESULT_CACHE: OnceLock<Mutex<HashMap<String, (Instant, SearchOutcome)>>> = OnceLock::new();

fn list_dir_cached(dir: &Path, refresh: bool) -> Result<Vec<DirEntryInfo>, std::io::Error> {
    let mtime = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
    let cache = DIR_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if !refresh {
        let guard = cache.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, cached_mtime, entries)) = guard.get(dir) {
            if at.elapsed() < DIR_TTL && *cached_mtime == mtime {
                return Ok(entries.clone());
            }
        }
    }
    let mut entries: Vec<DirEntryInfo> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        let is_symlink = ft.is_symlink();
        let is_dir = ft.is_dir();
        let mut is_reparse = is_symlink;
        if is_dir && !is_symlink {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if let Ok(meta) = std::fs::symlink_metadata(&path) {
                    if meta.file_attributes() & 0x400 != 0 {
                        is_reparse = true; // junction or other reparse point
                    }
                }
            }
        }
        let name = entry.file_name().to_string_lossy().to_string();
        // Size is fetched only for matches: calling metadata() on every file
        // costs one system call per entry and slows a full-drive walk a lot.
        entries.push(DirEntryInfo {
            lower: name.to_lowercase(),
            name,
            is_dir,
            is_reparse,
        });
    }
    let mut guard = cache.lock().unwrap_or_else(|p| p.into_inner());
    if guard.len() > 80_000 {
        guard.clear();
    }
    guard.insert(dir.to_path_buf(), (Instant::now(), mtime, entries.clone()));
    Ok(entries)
}

fn resolve_scope(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim().trim_matches('"').trim_matches('\'');
    if raw.is_empty() || raw.eq_ignore_ascii_case("all") || raw == "*" {
        return None;
    }
    let home = home_dir();
    let lower = raw.to_lowercase();
    let aliases: [(&str, &str); 7] = [
        ("desktop", "Desktop"),
        ("downloads", "Downloads"),
        ("documents", "Documents"),
        ("pictures", "Pictures"),
        ("music", "Music"),
        ("videos", "Videos"),
        ("appdata", "AppData"),
    ];
    for (alias, folder) in aliases {
        if lower == alias || lower == format!("{alias} folder") {
            let p = home.join(folder);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    let expanded = expand_env(raw);
    let candidate = if expanded == "~" {
        home.clone()
    } else if let Some(rest) = expanded
        .strip_prefix("~/")
        .or_else(|| expanded.strip_prefix("~\\"))
    {
        home.join(rest)
    } else {
        PathBuf::from(&expanded)
    };
    let candidate = if candidate.is_absolute() {
        candidate
    } else {
        let under_home = home.join(&candidate);
        if under_home.exists() {
            under_home
        } else {
            return None;
        }
    };
    if candidate.is_dir() {
        Some(candidate)
    } else {
        None
    }
}

const WSEARCH_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
try {
  $q = $env:SOLLSTICE_WSEARCH_QUERY
  $conn = New-Object -ComObject ADODB.Connection
  $conn.Open("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';")
  $rs = $conn.Execute("SELECT TOP 80 System.ItemPathDisplay, System.ItemTypeText FROM SYSTEMINDEX WHERE System.FileName LIKE '%" + $q + "%'")
  while (-not $rs.EOF) {
    $p = [string]$rs.Fields.Item(0).Value
    $t = [string]$rs.Fields.Item(1).Value
    if ($p) { Write-Output ("{0}`t{1}" -f $p, $t) }
    $rs.MoveNext()
  }
  $rs.Close()
  $conn.Close()
} catch {
  Write-Output "ERROR`t$($_.Exception.Message)"
}
"#;

fn windows_search(query: &str) -> Option<Vec<(PathBuf, bool)>> {
    let safe: String = query
        .chars()
        .filter(|c| !matches!(c, '\'' | '%' | '[' | ']' | '\\' | '/' | '\r' | '\n' | '\t'))
        .collect();
    if safe.trim().chars().count() < 2 {
        return None;
    }
    let text = run_powershell(
        WSEARCH_SCRIPT,
        &[("SOLLSTICE_WSEARCH_QUERY", safe.as_str())],
        WSEARCH_TIMEOUT,
    )?;
    let mut results = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(2, '\t');
        let path = parts.next().unwrap_or("").trim();
        let kind = parts.next().unwrap_or("").trim();
        if path.eq_ignore_ascii_case("error") {
            return None;
        }
        if path.is_empty() {
            continue;
        }
        let is_dir =
            kind.eq_ignore_ascii_case("file folder") || kind.eq_ignore_ascii_case("folder");
        results.push((PathBuf::from(path), is_dir));
    }
    Some(results)
}

struct WalkResult {
    hits: Vec<Hit>,
    visited: usize,
    inaccessible: usize,
    inaccessible_examples: Vec<String>,
    limited: bool,
    folders: usize,
}

#[allow(clippy::too_many_arguments)]
fn walk_search(
    roots: &[PathBuf],
    words: &[String],
    query_norm: &str,
    kind: SearchKind,
    deadline: Instant,
    max_entries: usize,
    data_dir: &Path,
    refresh: bool,
) -> WalkResult {
    let mut result = WalkResult {
        hits: Vec::new(),
        visited: 0,
        inaccessible: 0,
        inaccessible_examples: Vec::new(),
        limited: false,
        folders: 0,
    };
    let data_key = short_path_key(&data_dir.to_string_lossy());
    let mut visited_dirs: HashSet<String> = HashSet::new();
    // Breadth-first: every folder near the top of the priority folders is
    // checked before the walk goes deep into any single large tree (such as a
    // package cache), so common places are never starved by a big drive.
    let mut queue: std::collections::VecDeque<(PathBuf, usize)> = std::collections::VecDeque::new();
    for root in roots {
        let key = short_path_key(&root.to_string_lossy());
        if visited_dirs.insert(key) {
            queue.push_back((root.clone(), 0));
        }
    }
    let want_files = matches!(kind, SearchKind::All | SearchKind::Files | SearchKind::Apps);
    let want_dirs = matches!(kind, SearchKind::All | SearchKind::Folders);
    let apps_only = kind == SearchKind::Apps;

    'walk: while let Some((dir, depth)) = queue.pop_front() {
        if Instant::now() >= deadline || result.visited >= max_entries {
            result.limited = true;
            break;
        }
        let dir_key = short_path_key(&dir.to_string_lossy());
        if dir_key == data_key || dir_key.starts_with(&format!("{data_key}\\")) {
            continue;
        }
        let entries = match list_dir_cached(&dir, refresh) {
            Ok(e) => e,
            Err(_) => {
                result.inaccessible += 1;
                if result.inaccessible_examples.len() < 4 {
                    result
                        .inaccessible_examples
                        .push(dir.to_string_lossy().to_string());
                }
                continue;
            }
        };
        result.folders += 1;
        let mut subdirs: Vec<PathBuf> = Vec::new();
        for info in entries {
            result.visited += 1;
            if result.visited % 4096 == 0
                && (Instant::now() >= deadline || result.visited >= max_entries)
            {
                result.limited = true;
                break 'walk;
            }
            let path = dir.join(&info.name);
            if info.is_dir {
                if info.is_reparse {
                    continue; // never follow junctions or symlinked folders
                }
                if depth < WALK_MAX_DEPTH && !is_skipped_dir(&path, "") {
                    subdirs.push(path.clone());
                }
                if want_dirs && !apps_only {
                    if let Some(score) = score_name(&info.name, words, query_norm) {
                        result.hits.push(Hit {
                            name: info.name.clone(),
                            kind: "folder",
                            path: path.to_string_lossy().to_string(),
                            detail: format!("Folder · {}", dir.to_string_lossy()),
                            score,
                            is_app: false,
                        });
                    }
                }
            } else if want_files {
                let is_exe = info.lower.ends_with(".exe");
                let is_lnk = info.lower.ends_with(".lnk");
                if apps_only && !(is_exe || is_lnk) {
                    continue;
                }
                if apps_only
                    && is_exe
                    && ([
                        "unins", "setup", "install", "update", "crash", "dxsetup", "vcredist",
                    ]
                    .iter()
                    .any(|w| info.lower.contains(w))
                        || blocked_target_reason(&path).is_some())
                {
                    continue;
                }
                if let Some(score) = score_name(&info.name, words, query_norm) {
                    let score = if apps_only && is_exe {
                        score + 2
                    } else {
                        score
                    };
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    let detail = if is_exe {
                        format!("Application file · {:.1} MB", size as f64 / 1_048_576.0)
                    } else {
                        format!("File · {}", human_size(size))
                    };
                    result.hits.push(Hit {
                        name: info.name.clone(),
                        kind: if apps_only {
                            "application file"
                        } else {
                            "file"
                        },
                        path: path.to_string_lossy().to_string(),
                        detail,
                        score,
                        is_app: apps_only && is_exe,
                    });
                }
            }
            if result.hits.len() >= MAX_MATCHES * 3 {
                result.limited = true;
                break 'walk;
            }
        }
        // Visit sibling folders in alphabetical order at the next level.
        subdirs.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        for sub in subdirs {
            let key = short_path_key(&sub.to_string_lossy());
            if visited_dirs.insert(key) {
                queue.push_back((sub, depth + 1));
            }
        }
    }
    result
}

fn human_size(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

fn dedupe_hits(hits: &mut Vec<Hit>) {
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.is_app.cmp(&a.is_app))
            .then_with(|| a.path.len().cmp(&b.path.len()))
            .then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    });
    let mut seen: HashSet<String> = HashSet::new();
    hits.retain(|h| {
        let key = short_path_key(&h.path);
        seen.insert(key)
    });
    if hits.len() > MAX_MATCHES {
        hits.truncate(MAX_MATCHES);
    }
}

/// Search files, folders and applications by name. With an empty `scope` this
/// covers installed applications, Start Menu shortcuts and every accessible
/// local drive. A folder path (or drive root, or a known folder name such as
/// `Downloads`) limits the search to that folder.
pub fn search(
    query: &str,
    scope: &str,
    options: SearchOptions,
    data_dir: &Path,
) -> Result<SearchOutcome, String> {
    let needle = query.trim();
    if needle.chars().count() < 2 {
        return Err("Give at least two characters to search for.".into());
    }
    if needle.chars().count() > 120 {
        return Err("That search text is too long (120 character limit).".into());
    }
    if needle.contains('\0') {
        return Err("That search text is not valid.".into());
    }
    let query_norm = normalize_name(needle);
    let words = query_words(needle);
    if words.is_empty() {
        return Err("Give at least two letters or digits to search for.".into());
    }
    let scoped = resolve_scope(scope);
    if !scope.trim().is_empty() && scoped.is_none() && !scope.trim().eq_ignore_ascii_case("all") {
        // Treat an unknown scope as no restriction only when it was empty;
        // a misspelt folder should be reported instead of silently widened.
        return Err(format!(
            "The search folder `{}` does not exist or cannot be opened. Leave the folder empty to search all drives and installed apps.",
            scope.trim()
        ));
    }

    let cache_key = format!(
        "{}|{}|{:?}|{}|{}",
        query_norm,
        scoped
            .as_ref()
            .map(|p| short_path_key(&p.to_string_lossy()))
            .unwrap_or_default(),
        options.kind,
        options.deep,
        options.include_network
    );
    if !options.refresh {
        let guard = RESULT_CACHE
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some((at, cached)) = guard.get(&cache_key) {
            if at.elapsed() < RESULT_TTL {
                return Ok(cached.clone());
            }
        }
    }

    let index = app_index(options.refresh);
    let mut hits: Vec<Hit> = Vec::new();
    let mut searched: Vec<String> = Vec::new();
    let mut inaccessible = 0usize;
    let mut inaccessible_examples: Vec<String> = Vec::new();
    let mut limited = false;
    let mut used_index = false;
    let mut notes: Vec<String> = Vec::new();

    let want_apps = matches!(options.kind, SearchKind::All | SearchKind::Apps) && scoped.is_none();
    if want_apps {
        searched.push(format!(
            "installed applications ({})",
            index
                .entries
                .iter()
                .filter(|e| !e.source.starts_with("noise"))
                .count()
        ));
        let candidates = pick_app_candidates(&index, &words, &query_norm);
        for (score, entry) in candidates.into_iter().take(20) {
            if let Some(how) = &entry.how {
                let path = match how {
                    LaunchHow::Exe(p) => p.to_string_lossy().to_string(),
                    LaunchHow::Shortcut(p) => format!("{} (shortcut)", p.to_string_lossy()),
                    LaunchHow::AppId(id) => format!("Windows app · {id}"),
                };
                hits.push(Hit {
                    name: entry.name.clone(),
                    kind: "application",
                    path,
                    detail: format!("Installed application · {}", entry.source),
                    score: score + 3,
                    is_app: true,
                });
            }
        }
    }

    // An application-only search that already matched a registered app does
    // not need a drive walk.
    let app_hits_found = hits.iter().any(|h| h.is_app);
    let want_files = matches!(
        options.kind,
        SearchKind::All | SearchKind::Files | SearchKind::Folders
    );
    if want_files || (options.kind == SearchKind::Apps && !app_hits_found) {
        let mut indexed_enough = false;
        if !options.deep && scoped.is_none() && needle.chars().count() >= 3 {
            if let Some(found) = windows_search(needle) {
                used_index = true;
                let mut added = 0usize;
                for (path, is_dir) in found {
                    if options.kind == SearchKind::Files && is_dir {
                        continue;
                    }
                    if options.kind == SearchKind::Folders && !is_dir {
                        continue;
                    }
                    if options.kind == SearchKind::Apps
                        && !(path
                            .extension()
                            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                            == Some(true))
                    {
                        continue;
                    }
                    let name = path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if name.is_empty() {
                        continue;
                    }
                    let Some(score) = score_name(&name, &words, &query_norm) else {
                        continue;
                    };
                    let is_exe = name.to_lowercase().ends_with(".exe");
                    hits.push(Hit {
                        name,
                        kind: if is_dir {
                            "folder"
                        } else if is_exe && options.kind == SearchKind::Apps {
                            "application file"
                        } else {
                            "file"
                        },
                        path: path.to_string_lossy().to_string(),
                        detail: "Found in the Windows Search index".into(),
                        score: score - 3,
                        is_app: is_exe && options.kind == SearchKind::Apps,
                    });
                    added += 1;
                }
                if added > 0 {
                    indexed_enough = true;
                }
            }
        }
        if used_index {
            searched.push("Windows Search index".into());
        }
        let drives = if scoped.is_none() {
            if options.include_network {
                notes.push("Mapped network drives were included and may be slow.".into());
            }
            root_drives(options.include_network)
        } else {
            Vec::new()
        };
        // Priority folders come first, then the drive roots, so Desktop,
        // Downloads, Documents, AppData and Program Files are always visited
        // before the rest of a large drive. The visited set stops the drive
        // walk from entering those folders a second time.
        let roots: Vec<PathBuf> = match &scoped {
            Some(dir) => vec![dir.clone()],
            None => {
                let mut r = priority_search_dirs();
                r.extend(drives.iter().cloned());
                if r.is_empty() {
                    r.push(home_dir());
                }
                r
            }
        };
        if !roots.is_empty() && (scoped.is_some() || !indexed_enough) {
            let walk_roots: Vec<String> = if let Some(dir) = &scoped {
                vec![dir.to_string_lossy().to_string()]
            } else {
                drives.iter().map(|r| drive_label(r)).collect()
            };
            let deadline = Instant::now() + WALK_TIME_LIMIT;
            let walk = walk_search(
                &roots,
                &words,
                &query_norm,
                options.kind,
                deadline,
                WALK_MAX_ENTRIES,
                data_dir,
                options.refresh,
            );
            let include_walk = !indexed_enough
                || scoped.is_some()
                || (indexed_enough && !walk.hits.is_empty() && !walk.limited);
            if include_walk {
                searched.push(format!("files in {}", walk_roots.join(", ")));
                hits.extend(walk.hits);
                inaccessible += walk.inaccessible;
                inaccessible_examples.extend(walk.inaccessible_examples);
                limited = limited || walk.limited;
                notes.push(format!(
                    "Checked {} folders and {} items.",
                    walk.folders, walk.visited
                ));
            }
        }
    }

    dedupe_hits(&mut hits);
    limited = limited || hits.len() >= MAX_MATCHES;

    let shown_query = if needle.chars().count() > 60 {
        format!("{}…", needle.chars().take(59).collect::<String>())
    } else {
        needle.to_string()
    };
    let searched_line = if searched.is_empty() {
        "the requested search scope".to_string()
    } else {
        searched.join(", ")
    };
    let mut output = format!(
        "Search: “{shown_query}”\nScope: {}\nWhere searched: {searched_line}\n",
        match (&scoped, options.kind) {
            (Some(p), _) => format!("folder {}", p.to_string_lossy()),
            (None, SearchKind::Apps) => "all installed applications and local drives".to_string(),
            (None, SearchKind::Folders) => "folders on all local drives".to_string(),
            (None, SearchKind::Files) =>
                "files on all local drives and the Windows Search index".to_string(),
            (None, SearchKind::All) =>
                "installed applications, Start Menu shortcuts and all local drives".to_string(),
        }
    );
    let summary = if hits.is_empty() {
        format!("No matches for “{shown_query}”")
    } else if hits.len() == 1 {
        format!("Found 1 match for “{shown_query}”: {}", hits[0].name)
    } else {
        format!("Found {} matches for “{shown_query}”", hits.len())
    };
    if hits.is_empty() {
        output.push_str("No matching files, folders or applications were found.\n");
    } else {
        output.push_str(&format!("Matches ({}):\n", hits.len()));
        for (i, hit) in hits.iter().enumerate() {
            output.push_str(&format!(
                "{}. [{}] {} — {}\n",
                i + 1,
                hit.kind,
                hit.path,
                hit.detail
            ));
        }
        if hits.len() == 1 {
            output.push_str("Exactly one match. Use this item's full path if you need to open, read or launch it.\n");
        } else {
            output.push_str("Multiple possible matches. Do not pick one silently: show the user the matching paths and ask which one they mean before launching or opening anything.\n");
        }
    }
    if inaccessible > 0 {
        let examples = if inaccessible_examples.is_empty() {
            String::new()
        } else {
            format!(" (for example: {})", inaccessible_examples.join("; "))
        };
        output.push_str(&format!(
            "Note: {inaccessible} folder(s) could not be accessed (permission denied or unavailable){examples}. The search continued everywhere else.\n"
        ));
    }
    if limited {
        let time_limited = Instant::now();
        let _ = time_limited;
        output.push_str("Note: a search limit (20 seconds, 600,000 items, depth 14 or 40 matches) was reached, so results may be incomplete. Pass a folder to narrow the search, or use a more specific name.\n");
    }
    if hits.is_empty() {
        output.push_str("Next step: tell the user plainly that nothing suitable was found. Say where the search took place. Offer a broader search (all drives are already included unless you passed a folder), a different spelling, or ask for the folder. Never pretend the item exists.\n");
    }
    for note in notes {
        output.push_str(&format!("({note})\n"));
    }

    let outcome = SearchOutcome {
        summary,
        output,
        hits,
        searched,
        inaccessible,
        limited,
        used_index,
    };
    let mut guard = RESULT_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if guard.len() > 60 {
        guard.clear();
    }
    guard.insert(cache_key, (Instant::now(), outcome.clone()));
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(q: &str) -> (Vec<String>, String) {
        (query_words(q), normalize_name(q))
    }

    #[test]
    fn scoring_prefers_exact_and_word_prefixes() {
        let (w, n) = words("acme launcher");
        let exact = score_name("ACME Launcher", &w, &n).unwrap();
        let prefix = score_name("ACME Launcher Pro", &w, &n).unwrap();
        let scattered = score_name("launcher_acme_old", &w, &n).unwrap();
        assert!(exact > prefix && prefix > scattered);
        assert!(score_name("Unrelated.txt", &w, &n).is_none());
        let (w, n) = words("rep");
        assert!(
            score_name("report.docx", &w, &n).unwrap()
                > score_name("my_report_backup.docx", &w, &n).unwrap()
        );
        let (w, n) = words("ACMELAUNCH");
        assert!(score_name("ACME Launcher.exe", &w, &n).is_some());
    }

    #[test]
    fn scoring_handles_case_extensions_and_folders() {
        let (w, n) = words("NOTEPAD");
        assert_eq!(score_name("notepad.exe", &w, &n), Some(86));
        let (w, n) = words(".rs");
        assert!(score_name("main.rs", &w, &n).is_some());
        assert_eq!(score_name("a", &w, &n), None);
    }

    #[test]
    fn lnk_parser_reads_local_base_path_and_suffix() {
        // Build a minimal shell link: header + LinkInfo with a local base path
        // "C:\\Program Files\\Demo" and common suffix "demo.exe".
        let mut data = vec![0u8; 0x4C];
        data[0..4].copy_from_slice(&0x4Cu32.to_le_bytes());
        let flags: u32 = 0x02; // HasLinkInfo
        data[20..24].copy_from_slice(&flags.to_le_bytes());
        let base = b"C:\\Program Files\\Demo\0";
        let suffix = b"demo.exe\0";
        let header_size: u32 = 0x1C;
        let base_off: u32 = header_size;
        let suffix_off: u32 = base_off + base.len() as u32;
        let li_size: u32 = header_size + base.len() as u32 + suffix.len() as u32;
        let mut li = Vec::new();
        li.extend_from_slice(&li_size.to_le_bytes());
        li.extend_from_slice(&header_size.to_le_bytes());
        li.extend_from_slice(&1u32.to_le_bytes()); // VolumeIDAndLocalBasePath
        li.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // VolumeIDOffset (unused)
        li.extend_from_slice(&base_off.to_le_bytes());
        li.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // network offset
        li.extend_from_slice(&suffix_off.to_le_bytes());
        li.extend_from_slice(base);
        li.extend_from_slice(suffix);
        data.extend_from_slice(&li);
        let path =
            std::env::temp_dir().join(format!("sollstice-lnk-test-{}.lnk", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let target = resolve_lnk(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            target,
            Some(PathBuf::from("C:\\Program Files\\Demo\\demo.exe"))
        );
    }

    #[test]
    fn launch_plan_blocks_shells_and_bad_names() {
        assert!(matches!(launch_plan("cmd"), LaunchPlan::Blocked(_)));
        assert!(matches!(
            launch_plan("powershell.exe"),
            LaunchPlan::Blocked(_)
        ));
        assert!(matches!(launch_plan(""), LaunchPlan::Blocked(_)));
        assert!(matches!(
            launch_plan("C:\\does\\not\\exist.exe"),
            LaunchPlan::Blocked(_)
        ));
        assert!(matches!(
            launch_plan("C:\\temp\\script.bat"),
            LaunchPlan::Blocked(_)
        ));
        assert!(matches!(
            launch_plan("notepad"),
            LaunchPlan::Installed { .. }
        ));
        assert!(matches!(
            launch_plan("Calculator"),
            LaunchPlan::Installed { .. }
        ));
    }

    #[test]
    fn trusted_locations_cover_program_files_only() {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
        assert!(is_trusted_location(Path::new(&format!(
            "{pf}\\Vendor\\app.exe"
        ))));
        let home = home_dir();
        assert!(!is_trusted_location(&home.join("Downloads\\setup.exe")));
        assert!(!is_trusted_location(&home.join("Desktop\\game.exe")));
    }

    #[test]
    #[ignore = "scans the real drives; run explicitly with --ignored"]
    fn live_whole_pc_search() {
        let data = crate::system::sollstice_data_dir();
        let apps = search(
            "notepad",
            "",
            SearchOptions {
                kind: SearchKind::Apps,
                ..Default::default()
            },
            &data,
        )
        .unwrap();
        println!(
            "APPS notepad: {}",
            apps.output.lines().take(7).collect::<Vec<_>>().join(" | ")
        );
        assert!(!apps.hits.is_empty());

        let dir = std::env::temp_dir().join("sollstice-live-search-a");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Sollstice Live Needle Report.txt"), "x").unwrap();
        let deep = SearchOptions {
            deep: true,
            ..Default::default()
        };
        let found = search("live needle report", "", deep, &data).unwrap();
        println!(
            "DEEP: {} | {}",
            found.summary,
            found
                .output
                .lines()
                .filter(|l| l.contains("Needle"))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        assert!(found.hits.iter().any(|h| h
            .path
            .to_lowercase()
            .ends_with("sollstice live needle report.txt")));

        let dir2 = std::env::temp_dir().join("sollstice-live-search-b");
        std::fs::create_dir_all(&dir2).unwrap();
        std::fs::write(dir2.join("Sollstice Live Needle Report.txt"), "y").unwrap();
        let multi = search(
            "live needle report",
            "",
            SearchOptions {
                refresh: true,
                ..deep
            },
            &data,
        )
        .unwrap();
        println!(
            "MULTI: {} | {}",
            multi.summary,
            multi
                .output
                .lines()
                .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
                .take(6)
                .collect::<Vec<_>>()
                .join(" | ")
        );
        assert!(multi.hits.len() >= 2);
        assert!(multi.output.contains("Multiple possible matches"));

        let none = search("zzqq no such item 98765", "", deep, &data).unwrap();
        println!(
            "NONE: {}",
            none.output.lines().take(5).collect::<Vec<_>>().join(" | ")
        );
        assert!(none.hits.is_empty());
        assert!(none
            .output
            .contains("No matching files, folders or applications were found"));
        assert!(none.output.contains("Where searched"));
        assert!(none.output.contains("Next step"));

        let scoped = search("live needle report", &dir.to_string_lossy(), deep, &data).unwrap();
        println!("SCOPED: {} | hits={}", scoped.summary, scoped.hits.len());
        assert!(scoped
            .hits
            .iter()
            .all(|h| h.path.to_lowercase().contains("sollstice-live-search-a")));

        println!("PLAN Everything: {:?}", launch_plan("Everything"));
        println!("PLAN Google Chrome: {:?}", launch_plan("Google Chrome"));
        println!("PLAN Visual Studio: {:?}", launch_plan("Visual Studio"));
        println!("PLAN missing: {:?}", launch_plan("zzqq no such app 31415"));
        // Start Menu titles of shells and registry tools must be refused even
        // though their shortcuts exist on this machine.
        println!("PLAN Command Prompt: {:?}", launch_plan("Command Prompt"));
        println!("PLAN Registry Editor: {:?}", launch_plan("Registry Editor"));
        assert!(matches!(
            launch_plan("Command Prompt"),
            LaunchPlan::Blocked(_)
        ));
        assert!(matches!(
            launch_plan("Registry Editor"),
            LaunchPlan::Blocked(_)
        ));
        assert!(matches!(
            launch_plan(r"C:\Windows\System32\cmd.exe"),
            LaunchPlan::Blocked(_)
        ));
        assert!(matches!(
            launch_plan("Everything"),
            LaunchPlan::Installed { .. }
        ));
        assert!(matches!(
            launch_plan("Google Chrome"),
            LaunchPlan::Installed { .. }
        ));

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn shells_shortcuts_and_traversal_are_never_trusted() {
        for name in [
            "cmd",
            "powershell",
            "Command Prompt",
            "Windows PowerShell (x86)",
            "Registry Editor",
            "Windows Terminal",
            "Git CMD",
            "mshta",
        ] {
            assert!(
                matches!(compute_launch_plan(name), LaunchPlan::Blocked(_)),
                "{name} must be blocked"
            );
        }
        assert!(blocked_target_reason(Path::new(r"C:\Windows\System32\cmd.exe")).is_some());
        assert!(
            blocked_target_reason(Path::new(r"C:\Program Files\PowerShell\7\pwsh.exe")).is_some()
        );
        assert!(blocked_target_reason(Path::new(
            r"C:\Program Files (x86)\Everything\Everything.exe"
        ))
        .is_none());
        assert!(blocked_app_id(
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"
        ));
        assert!(!blocked_app_id("Chrome"));
        assert!(matches!(
            compute_launch_plan(r"C:\Windows\System32\cmd.exe"),
            LaunchPlan::Blocked(_)
        ));

        // A path that only looks like it is inside Program Files is untrusted.
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        let temp = std::env::temp_dir().join("sollstice-sneaky-approval.exe");
        std::fs::write(&temp, b"MZ").unwrap();
        let temp_s = temp
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string();
        if temp_s.len() > 3
            && temp_s.as_bytes().get(1) == Some(&b':')
            && pf.len() > 3
            && temp_s[..2].eq_ignore_ascii_case(&pf[..2])
        {
            let fake = format!(r"{}\..\{}", pf.trim_end_matches('\\'), &temp_s[3..]);
            assert!(Path::new(&fake).is_file());
            assert!(!is_trusted_location(Path::new(&fake)));
            match compute_launch_plan(&fake) {
                LaunchPlan::FoundFile {
                    trusted_location, ..
                } => assert!(!trusted_location),
                other => panic!("unexpected plan: {other:?}"),
            }
        }
        let _ = std::fs::remove_file(&temp);
    }

    #[test]
    fn scope_aliases_resolve_to_user_folders() {
        let downloads = home_dir().join("Downloads");
        if downloads.is_dir() {
            assert_eq!(resolve_scope("downloads"), Some(downloads));
        }
        assert_eq!(resolve_scope("all"), None);
        assert_eq!(resolve_scope(""), None);
    }

    #[test]
    fn candidate_ranking_picks_the_verified_executable_first() {
        let exe = PathBuf::from(r"C:\Program Files\Discord\Discord.exe");
        let index = AppIndex {
            built: SystemTime::now(),
            entries: vec![
                AppEntry {
                    name: "Discord PTB".into(),
                    source: "start-menu".into(),
                    name_norm: normalize_name("Discord PTB"),
                    how: Some(LaunchHow::Shortcut(PathBuf::from(
                        r"C:\Start\Discord PTB.lnk",
                    ))),
                    extra: String::new(),
                },
                AppEntry {
                    name: "Discord".into(),
                    source: "registry".into(),
                    name_norm: normalize_name("Discord"),
                    how: Some(LaunchHow::Exe(exe.clone())),
                    extra: String::new(),
                },
                AppEntry {
                    name: "Discord".into(),
                    source: "installed".into(),
                    name_norm: normalize_name("Discord"),
                    how: Some(LaunchHow::AppId("Discord.App".into())),
                    extra: String::new(),
                },
            ],
            start_menu_count: 1,
            registered_count: 1,
            source_note: String::new(),
        };
        let words = query_words("discord");
        let norm = normalize_name("discord");
        let candidates = pick_app_candidates(&index, &words, &norm);
        assert!(
            candidates.len() >= 2,
            "both Discord variants remain candidates"
        );
        assert_eq!(candidates[0].1.name, "Discord");
        assert_eq!(candidates[0].1.how, Some(LaunchHow::Exe(exe)));
        // The launcher takes the first-ranked candidate directly instead of
        // returning an ambiguity that would make the AI ask the user.
        let plan = plan_for_entry(&candidates[0].1);
        assert!(matches!(plan, LaunchPlan::Installed { .. }));
    }
}

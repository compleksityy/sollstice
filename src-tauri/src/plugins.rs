//! Plugins and MCP integrations.
//!
//! A plugin is a folder with a `plugin.json` manifest and an entry command
//! (any language). Sollstice starts it as a separate process and speaks the Sollstice
//! Plugin Protocol (JSON-RPC 2.0, one JSON object per line over stdin/stdout):
//! `initialize`, `tools/list`, `tools/call`, `commands/list`, `commands/run`,
//! `settings/schema`, `settings/update` (notification) and `ping`.
//!
//! MCP servers (Model Context Protocol) are managed the same way but speak MCP
//! over stdio or Streamable HTTP (see `mcp.rs`).
//!
//! Security model:
//! - Plugins are never trusted on install: they start disabled and every
//!   requested permission must be approved before the process is started.
//! - Revoking a permission stops the process and withholds its tools.
//! - Every plugin/MCP tool call goes through the same Rust approval gate as
//!   built-in tools. A plugin tool can declare `"approval": "none"`, but the
//!   host forces approval when the tool name implies a change or an action.
//!   MCP tools always ask unless the user turns on "trust read-only tools" for
//!   that server and the server marks the tool `readOnlyHint: true`.
//! - Sollstice never sends API keys, chat history, memories or settings.json
//!   content to plugins or MCP servers. Desktop context is attached to plugin
//!   tool calls only when the plugin's `context.read` permission was approved.
//! - Plugins run as separate processes with the user's Windows rights. This
//!   isolates crashes and keeps them out of Sollstice's memory and database, but it
//!   is not an operating-system sandbox.

use crate::mcp;
use crate::models::ActionResult;
use crate::rpc::StdioClient;
use crate::settings::{McpServerConfig, PluginState, Settings};
use crate::tools;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const PLUGIN_PROTOCOL: u32 = 1;
const MAX_PROTOCOL_LINES: usize = 30;
const MAX_FIELDS: usize = 30;
const MAX_COMMANDS: usize = 20;
const MAX_INSTALL_FILES: usize = 300;
const MAX_INSTALL_BYTES: u64 = 20 * 1024 * 1024;
const MAX_TOOL_OUTPUT: usize = 12_000;

const EXAMPLE_PLUGIN_MANIFEST: &str = include_str!("../../examples/plugin-notes/plugin.json");
const EXAMPLE_PLUGIN_SCRIPT: &str = include_str!("../../examples/plugin-notes/plugin.mjs");
const EXAMPLE_MCP_SERVER: &str = include_str!("../../examples/mcp-word-tools/server.mjs");
pub const EXAMPLE_PLUGIN_ID: &str = "example-notes";
pub const EXAMPLE_MCP_ID: &str = "example-words";

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

/// Fixed permission vocabulary for plugin protocol 1. Sensitive permissions
/// describe capabilities that need explicit user approval and a clear warning.
const PERMISSION_META: [(&str, &str, &str, bool); 5] = [
    (
        "context.read",
        "Read desktop context",
        "The plugin receives the active app, the window title and open window titles with its tool calls when desktop context is turned on. Read-only.",
        false,
    ),
    (
        "network",
        "Use the internet",
        "The plugin may contact external services over the internet.",
        true,
    ),
    (
        "files",
        "Read and change files",
        "The plugin may read or change files that your Windows account can access.",
        true,
    ),
    (
        "system",
        "Run commands and control apps",
        "The plugin may start programs, run commands or control other applications.",
        true,
    ),
    (
        "clipboard",
        "Use the clipboard",
        "The plugin may read or replace clipboard text.",
        true,
    ),
];

pub fn is_known_permission(permission: &str) -> bool {
    PERMISSION_META
        .iter()
        .any(|(id, _, _, _)| *id == permission)
}

fn permission_meta(permission: &str) -> (&'static str, &'static str, &'static str, bool) {
    PERMISSION_META
        .iter()
        .find(|(id, _, _, _)| *id == permission)
        .copied()
        .unwrap_or((
            "unknown",
            "Unknown permission",
            "This permission is not known to this version of Sollstice.",
            true,
        ))
}

/// True when every permission the manifest asks for has been approved.
pub fn approved_all(requested: &[String], state: &PluginState) -> bool {
    requested
        .iter()
        .all(|p| state.approved_permissions.iter().any(|a| a == p))
}

/// Id rules shared by plugins and MCP servers: 2–20 lowercase characters.
pub fn valid_id(id: &str) -> bool {
    let count = id.chars().count();
    (2..=20).contains(&count)
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

// ---------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginEntry {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub protocol: u32,
    // `alias` keeps plugins written for the earlier brand valid: their
    // `min_sitem_version` field still fills this value.
    #[serde(default, alias = "min_sitem_version")]
    pub min_sollstice_version: String,
    pub entry: PluginEntry,
    #[serde(default)]
    pub permissions: Vec<String>,
}

fn version_tuple(version: &str) -> (u32, u32, u32) {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| {
        p.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn valid_version(version: &str) -> bool {
    let v = version.trim();
    !v.is_empty()
        && v.chars().count() <= 20
        && v.chars().all(|c| c.is_ascii_digit() || c == '.')
        && v.chars().any(|c| c.is_ascii_digit())
}

/// Check a manifest before it is installed or started.
pub fn validate_manifest(manifest: &PluginManifest) -> Result<(), String> {
    if !valid_id(&manifest.id) {
        return Err(
            "The plugin id must be 2 to 20 characters: lowercase letters, digits, '-' or '_'."
                .into(),
        );
    }
    let name = manifest.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("The plugin name must be 1 to 60 characters.".into());
    }
    if !valid_version(&manifest.version) {
        return Err("The plugin version must look like 1.0.0.".into());
    }
    if manifest.description.trim().is_empty() || manifest.description.chars().count() > 500 {
        return Err("The plugin description must be 1 to 500 characters.".into());
    }
    if manifest.author.chars().count() > 80 {
        return Err("The plugin author must be 80 characters or fewer.".into());
    }
    if manifest.protocol != PLUGIN_PROTOCOL {
        return Err(format!(
            "This plugin uses plugin protocol {}; this version of Sollstice supports protocol {PLUGIN_PROTOCOL}.",
            manifest.protocol
        ));
    }
    if !manifest.min_sollstice_version.trim().is_empty() {
        if !valid_version(&manifest.min_sollstice_version) {
            return Err("min_sollstice_version must look like 0.1.0.".into());
        }
        let needed = version_tuple(&manifest.min_sollstice_version);
        let current = version_tuple(env!("CARGO_PKG_VERSION"));
        if needed > current {
            return Err(format!(
                "This plugin needs Sollstice {} or newer. This is Sollstice {}.",
                manifest.min_sollstice_version.trim(),
                env!("CARGO_PKG_VERSION")
            ));
        }
    }
    let command = manifest.entry.command.trim();
    if command.is_empty() || command.chars().count() > 200 {
        return Err("entry.command must be 1 to 200 characters.".into());
    }
    if manifest.entry.args.len() > 20 {
        return Err("entry.args can have at most 20 items.".into());
    }
    if manifest.entry.args.iter().any(|a| a.chars().count() > 200) {
        return Err("Each entry argument can be at most 200 characters.".into());
    }
    let mut seen = HashSet::new();
    for permission in &manifest.permissions {
        if !is_known_permission(permission) {
            return Err(format!(
                "Unknown permission “{permission}”. Plugin protocol {PLUGIN_PROTOCOL} supports: context.read, network, files, system, clipboard."
            ));
        }
        if !seen.insert(permission.clone()) {
            return Err(format!("Permission “{permission}” is listed twice."));
        }
    }
    if manifest.permissions.len() > PERMISSION_META.len() {
        return Err("Too many permissions.".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Discovery types (wire format and UI)
// ---------------------------------------------------------------------------

fn default_approval() -> String {
    "always".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginToolDef {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub parameters: Value,
    #[serde(default = "default_approval")]
    pub approval: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginCommandDef {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingField {
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(rename = "type", default = "default_field_type")]
    pub kind: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub options: Vec<String>,
}

fn default_field_type() -> String {
    "string".into()
}

fn valid_tool_name(name: &str) -> bool {
    let count = name.chars().count();
    (1..=32).contains(&count)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn valid_command_id(id: &str) -> bool {
    let count = id.chars().count();
    (1..=40).contains(&count)
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn valid_field_key(key: &str) -> bool {
    let count = key.chars().count();
    (1..=40).contains(&count)
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn parse_tools(value: &Value) -> Vec<PluginToolDef> {
    let items = match value {
        Value::Array(items) => items,
        _ => match value.get("tools").and_then(Value::as_array) {
            Some(items) => items,
            None => return Vec::new(),
        },
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if out.len() >= MAX_PROTOCOL_LINES {
            break;
        }
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let name = name.trim();
        if !valid_tool_name(name) || !seen.insert(name.to_string()) {
            continue;
        }
        let description: String = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(300)
            .collect();
        let parameters = match item.get("parameters") {
            Some(p) if p.is_object() => p.clone(),
            _ => json!({ "type": "object", "properties": {} }),
        };
        let approval = match item.get("approval").and_then(Value::as_str) {
            Some("none") => "none".to_string(),
            _ => "always".to_string(),
        };
        out.push(PluginToolDef {
            name: name.to_string(),
            description: if description.is_empty() {
                format!("Tool “{name}”")
            } else {
                description
            },
            parameters,
            approval,
        });
    }
    out
}

fn parse_commands(value: &Value) -> Vec<PluginCommandDef> {
    let Some(items) = value.get("commands").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if out.len() >= MAX_COMMANDS {
            break;
        }
        let id = item.get("id").and_then(Value::as_str).unwrap_or("").trim();
        if !valid_command_id(id) || !seen.insert(id.to_string()) {
            continue;
        }
        let title: String = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(80)
            .collect();
        let description: String = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(200)
            .collect();
        out.push(PluginCommandDef {
            id: id.to_string(),
            title: if title.is_empty() {
                id.to_string()
            } else {
                title
            },
            description,
        });
    }
    out
}

fn parse_schema(value: &Value) -> Vec<SettingField> {
    let Some(items) = value.get("fields").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<SettingField> = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if out.len() >= MAX_FIELDS {
            break;
        }
        let key = item.get("key").and_then(Value::as_str).unwrap_or("").trim();
        if !valid_field_key(key) || !seen.insert(key.to_string()) {
            continue;
        }
        let kind = match item.get("type").and_then(Value::as_str).unwrap_or("string") {
            "boolean" => "boolean",
            "number" => "number",
            "select" => "select",
            _ => "string",
        };
        let options: Vec<String> = if kind == "select" {
            item.get("options")
                .and_then(Value::as_array)
                .map(|opts| {
                    opts.iter()
                        .filter_map(Value::as_str)
                        .map(|o| o.trim().chars().take(60).collect::<String>())
                        .filter(|o| !o.is_empty())
                        .take(20)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if kind == "select" && options.is_empty() {
            continue;
        }
        let label: String = item
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(60)
            .collect();
        let description: String = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(200)
            .collect();
        let default = match kind {
            "boolean" => json!(item
                .get("default")
                .and_then(Value::as_bool)
                .unwrap_or(false)),
            "number" => {
                let n = item
                    .get("default")
                    .and_then(Value::as_f64)
                    .filter(|n| n.is_finite())
                    .unwrap_or(0.0);
                json!(n)
            }
            "select" => {
                let wanted = item.get("default").and_then(Value::as_str).unwrap_or("");
                let chosen = if options.iter().any(|o| o == wanted) {
                    wanted.to_string()
                } else {
                    options[0].clone()
                };
                json!(chosen)
            }
            _ => {
                let text = item.get("default").and_then(Value::as_str).unwrap_or("");
                json!(text.chars().take(2000).collect::<String>())
            }
        };
        out.push(SettingField {
            key: key.to_string(),
            label: if label.is_empty() {
                key.to_string()
            } else {
                label
            },
            kind: kind.to_string(),
            description,
            default,
            options,
        });
    }
    out
}

/// Check a value typed by the user against a field from the plugin's schema.
pub fn validate_setting_value(field: &SettingField, value: &Value) -> Result<Value, String> {
    let label = if field.label.trim().is_empty() {
        &field.key
    } else {
        &field.label
    };
    match field.kind.as_str() {
        "boolean" => value
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| format!("“{label}” must be true or false.")),
        "number" => {
            let n = value
                .as_f64()
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("“{label}” must be a number."))?;
            Ok(json!(n))
        }
        "select" => {
            let text = value
                .as_str()
                .ok_or_else(|| format!("“{label}” must be one of the listed options."))?;
            if field.options.iter().any(|o| o == text) {
                Ok(json!(text))
            } else {
                Err(format!(
                    "“{label}” must be one of: {}.",
                    field.options.join(", ")
                ))
            }
        }
        _ => {
            let text = match value {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            };
            if text.chars().count() > 2000 {
                return Err(format!("“{label}” is too long (2000 character limit)."));
            }
            Ok(json!(text))
        }
    }
}

fn coerce_stored(field: &SettingField, value: &Value) -> Value {
    validate_setting_value(field, value).unwrap_or_else(|_| field.default.clone())
}

/// Defaults from the plugin schema with the user's saved values on top.
pub fn merged_settings(
    schema: &[SettingField],
    stored: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for field in schema {
        let value = stored
            .get(&field.key)
            .map(|v| coerce_stored(field, v))
            .unwrap_or_else(|| field.default.clone());
        out.insert(field.key.clone(), value);
    }
    out
}

// ---------------------------------------------------------------------------
// Tool approval policy
// ---------------------------------------------------------------------------

const SENSITIVE_TOOL_WORDS: [&str; 42] = [
    "add",
    "apply",
    "click",
    "clear",
    "clipboard",
    "command",
    "copy",
    "create",
    "delete",
    "disable",
    "download",
    "drop",
    "edit",
    "enable",
    "erase",
    "exec",
    "install",
    "kill",
    "launch",
    "move",
    "open",
    "paste",
    "post",
    "press",
    "put",
    "remove",
    "rename",
    "replace",
    "reset",
    "run",
    "save",
    "send",
    "set",
    "shell",
    "start",
    "stop",
    "type",
    "uninstall",
    "update",
    "upload",
    "write",
    "insert",
];

/// Split a tool name into lowercase words. Separators (`_`, `-`, `.`, spaces)
/// and camelCase boundaries start a new word, so `deleteFile`, `delete_file`
/// and `DELETE-FILE` all yield `delete` and `file`.
fn name_words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for (i, &ch) in chars.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        if ch.is_ascii_uppercase() && !current.is_empty() {
            let prev = chars[i - 1];
            let next_is_lower = chars
                .get(i + 1)
                .map(|n| n.is_ascii_lowercase())
                .unwrap_or(false);
            let boundary = prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_is_lower);
            if boundary {
                words.push(std::mem::take(&mut current));
            }
        }
        current.push(ch.to_ascii_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// True when a tool name contains a word that implies a change or an action.
fn tool_name_is_sensitive(name: &str) -> bool {
    name_words(name)
        .iter()
        .any(|w| SENSITIVE_TOOL_WORDS.contains(&w.as_str()))
}

/// The host never trusts a plugin's `"none"` declaration for a tool whose name
/// implies a change or an action. `"policy"` or anything else means always ask.
pub fn effective_plugin_approval(declared: &str, tool_name: &str) -> &'static str {
    if declared == "none" && !tool_name_is_sensitive(tool_name) {
        "none"
    } else {
        "always"
    }
}

/// A tool offered by a connected plugin or MCP server.
#[derive(Debug, Clone, Serialize)]
pub struct ExtTool {
    /// Namespaced, model-safe name: `plugin__<id>__<tool>` or `mcp__<id>__<tool>`.
    pub name: String,
    /// Name as the plugin or MCP server knows it.
    pub original_name: String,
    pub description: String,
    pub parameters: Value,
    /// Effective approval: `"always"` or `"none"`.
    pub approval: String,
    /// `"plugin"` or `"mcp"`.
    pub source: String,
    pub source_id: String,
    pub source_name: String,
}

/// Function definition offered to the model for an extension tool.
pub fn tool_definition_json(ext: &ExtTool) -> Value {
    let origin = if ext.source == "plugin" {
        "plugin"
    } else {
        "MCP server"
    };
    let mut parameters = ext.parameters.clone();
    if !parameters.is_object() {
        parameters = json!({ "type": "object", "properties": {} });
    }
    json!({
        "type": "function",
        "function": {
            "name": ext.name,
            "description": format!("{} (from {origin} “{}”).", ext.description, ext.source_name),
            "parameters": parameters
        }
    })
}

/// Approval dialog content for an extension tool call, or `None` when the
/// effective approval level is `"none"`.
pub fn extension_approval(ext: &ExtTool, args: &Value) -> Option<tools::ApprovalSpec> {
    if ext.approval != "always" {
        return None;
    }
    let origin = if ext.source == "plugin" {
        "plugin"
    } else {
        "MCP server"
    };
    let args_text = serde_json::to_string(args).unwrap_or_else(|_| "{}".into());
    Some(tools::ApprovalSpec {
        title: format!("Run {origin} tool “{}”", ext.original_name),
        summary: format!(
            "{origin} “{}” · {} · Arguments: {}",
            ext.source_name,
            preview_chars(&ext.description, 160),
            preview_chars(&args_text, 400)
        ),
        risk: if ext.source == "plugin" {
            format!(
                "“{}” is a plugin. Its code runs as a separate process with your Windows user rights and receives the arguments above exactly as shown.",
                ext.source_name
            )
        } else {
            format!(
                "“{}” is an MCP server. Sollstice sends the arguments above to that server and gives its answer to the AI model.",
                ext.source_name
            )
        },
    })
}

fn preview_chars(text: &str, max: usize) -> String {
    let clean = text.replace(['\n', '\r'], " ");
    let trimmed = clean.trim();
    let count = trimmed.chars().count();
    if count <= max {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max).collect();
        out.push('…');
        out
    }
}

// ---------------------------------------------------------------------------
// Files: installed plugins, install, uninstall, bundled examples
// ---------------------------------------------------------------------------

pub fn plugins_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("plugins")
}

fn parse_manifest_file(dir: &Path) -> Result<(PluginManifest, PathBuf), String> {
    let file = dir.join("plugin.json");
    let raw = std::fs::read_to_string(&file)
        .map_err(|_| "The folder has no readable plugin.json manifest.".to_string())?;
    if raw.len() > 64_000 {
        return Err("plugin.json is too large (64 KB limit).".into());
    }
    let manifest: PluginManifest =
        serde_json::from_str(&raw).map_err(|e| format!("plugin.json is not valid: {e}"))?;
    validate_manifest(&manifest)?;
    let folder = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if manifest.id != folder {
        return Err(format!(
            "plugin.json id “{}” does not match its folder name “{folder}”.",
            manifest.id
        ));
    }
    Ok((manifest, dir.to_path_buf()))
}

fn read_installed_manifest(data_dir: &Path, id: &str) -> Result<(PluginManifest, PathBuf), String> {
    if !valid_id(id) {
        return Err("Invalid plugin id.".into());
    }
    let dir = plugins_dir(data_dir).join(id);
    parse_manifest_file(&dir)
}

fn copy_dir_limited(
    src: &Path,
    dst: &Path,
    files: &mut usize,
    bytes: &mut u64,
) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("Could not create a plugin folder: {e}"))?;
    let entries =
        std::fs::read_dir(src).map_err(|e| format!("Could not read the plugin folder: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Could not read the plugin folder: {e}"))?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|e| format!("Could not inspect `{}`: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err("Symbolic links are not allowed in a plugin folder.".into());
        }
        let target = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_limited(&path, &target, files, bytes)?;
        } else if meta.is_file() {
            *files += 1;
            *bytes += meta.len();
            if *files > MAX_INSTALL_FILES {
                return Err(format!(
                    "The plugin folder has too many files (maximum {MAX_INSTALL_FILES})."
                ));
            }
            if *bytes > MAX_INSTALL_BYTES {
                return Err("The plugin folder is too large (maximum 20 MB).".into());
            }
            std::fs::copy(&path, &target)
                .map_err(|e| format!("Could not copy `{}`: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// Validate a plugin folder and copy it into `<data_dir>/plugins/<id>`.
/// The plugin starts disabled; the user must approve its permissions first.
pub fn install_plugin_from_dir(data_dir: &Path, source: &Path) -> Result<PluginManifest, String> {
    let source = source
        .canonicalize()
        .map_err(|_| "That plugin folder was not found.".to_string())?;
    if !source.is_dir() {
        return Err("Choose a folder that contains a plugin.json file.".into());
    }
    let raw = std::fs::read_to_string(source.join("plugin.json"))
        .map_err(|_| "That folder has no plugin.json manifest.".to_string())?;
    if raw.len() > 64_000 {
        return Err("plugin.json is too large (64 KB limit).".into());
    }
    let manifest: PluginManifest =
        serde_json::from_str(&raw).map_err(|e| format!("plugin.json is not valid: {e}"))?;
    validate_manifest(&manifest)?;

    let root = plugins_dir(data_dir);
    std::fs::create_dir_all(&root)
        .map_err(|e| format!("Could not create the plugins folder: {e}"))?;
    let dest = root.join(&manifest.id);
    if dest.exists() {
        return Err(format!(
            "A plugin with id “{}” is already installed. Remove it first to install it again.",
            manifest.id
        ));
    }
    let staging = root.join(format!(".installing-{}", manifest.id));
    let _ = std::fs::remove_dir_all(&staging);
    let mut files = 0usize;
    let mut bytes = 0u64;
    if let Err(e) = copy_dir_limited(&source, &staging, &mut files, &mut bytes) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&staging, &dest) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("Could not install the plugin: {e}"));
    }
    Ok(manifest)
}

/// Remove an installed plugin's folder. Callers must stop the process first.
pub fn uninstall_plugin_files(data_dir: &Path, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("Invalid plugin id.".into());
    }
    let root = plugins_dir(data_dir);
    let Ok(root_canon) = root.canonicalize() else {
        return Ok(());
    };
    let target = root.join(id);
    if target.exists() {
        let canon = target
            .canonicalize()
            .map_err(|e| format!("Could not open the plugin folder: {e}"))?;
        if canon == root_canon || !canon.starts_with(&root_canon) {
            return Err("Refusing to remove a folder outside the plugins folder.".into());
        }
        std::fs::remove_dir_all(&canon)
            .map_err(|e| format!("Could not remove the plugin folder: {e}"))?;
    }
    Ok(())
}

/// Write the bundled example plugin into the plugins folder. It stays disabled
/// until the user approves its permissions.
pub fn write_example_plugin(data_dir: &Path) -> Result<(), String> {
    let root = plugins_dir(data_dir);
    std::fs::create_dir_all(&root)
        .map_err(|e| format!("Could not create the plugins folder: {e}"))?;
    let dest = root.join(EXAMPLE_PLUGIN_ID);
    if dest.exists() {
        return Err(
            "The example plugin is already installed. Remove it first to install it again.".into(),
        );
    }
    let staging = root.join(format!(".example-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|e| format!("Could not prepare the example plugin: {e}"))?;
    let write = || -> Result<(), String> {
        std::fs::write(staging.join("plugin.json"), EXAMPLE_PLUGIN_MANIFEST)
            .map_err(|e| format!("Could not write plugin.json: {e}"))?;
        std::fs::write(staging.join("plugin.mjs"), EXAMPLE_PLUGIN_SCRIPT)
            .map_err(|e| format!("Could not write plugin.mjs: {e}"))?;
        Ok(())
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&staging, &dest) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("Could not install the example plugin: {e}"));
    }
    Ok(())
}

/// Write the bundled example MCP server script and return its path.
pub fn write_example_mcp_server(data_dir: &Path) -> Result<PathBuf, String> {
    let scripts = data_dir.join("mcp-servers");
    std::fs::create_dir_all(&scripts)
        .map_err(|e| format!("Could not create the MCP folder: {e}"))?;
    let file = scripts.join("example-words.mjs");
    std::fs::write(&file, EXAMPLE_MCP_SERVER)
        .map_err(|e| format!("Could not write the example MCP server: {e}"))?;
    Ok(file)
}

// ---------------------------------------------------------------------------
// Manager
// ---------------------------------------------------------------------------

struct ConnectedPlugin {
    manifest: PluginManifest,
    client: Arc<StdioClient>,
    tools: Vec<PluginToolDef>,
    commands: Vec<PluginCommandDef>,
    schema: Vec<SettingField>,
}

struct ConnectedMcp {
    connection: Arc<mcp::McpConnection>,
    tools: Vec<mcp::McpTool>,
}

#[derive(Default)]
struct ManagerInner {
    plugins: HashMap<String, ConnectedPlugin>,
    mcp: HashMap<String, ConnectedMcp>,
    plugin_errors: HashMap<String, String>,
    mcp_errors: HashMap<String, String>,
}

/// Owns the running plugin processes and MCP connections. One instance lives in
/// `AppState`. Connections are started only by [`PluginManager::sync`] (at app
/// start and from the Plugins page); nothing polls in the background.
pub struct PluginManager {
    data_dir: PathBuf,
    inner: Mutex<ManagerInner>,
    /// Serialises `sync` calls so a startup sync and a Plugins page refresh
    /// cannot start the same plugin or MCP server twice at the same time.
    sync_lock: tokio::sync::Mutex<()>,
}

fn discover_plugin_payload(manifest: &PluginManifest) -> String {
    format!("Plugin “{}”", manifest.name)
}

async fn discover_plugin(
    client: &StdioClient,
    manifest: &PluginManifest,
) -> Result<(Vec<PluginToolDef>, Vec<PluginCommandDef>, Vec<SettingField>), String> {
    let label = discover_plugin_payload(manifest);
    let tools_value = client
        .request("tools/list", json!({}), Duration::from_secs(10))
        .await
        .map_err(|e| format!("{label} did not list its tools: {e}"))?;
    let commands_value = client
        .request("commands/list", json!({}), Duration::from_secs(10))
        .await
        .map_err(|e| format!("{label} did not list its commands: {e}"))?;
    let schema_value = client
        .request("settings/schema", json!({}), Duration::from_secs(10))
        .await
        .map_err(|e| format!("{label} did not return its settings schema: {e}"))?;
    Ok((
        parse_tools(&tools_value),
        parse_commands(&commands_value),
        parse_schema(&schema_value),
    ))
}

/// Resolve a plugin's entry command. A command with a path separator or a
/// leading `.` is looked up inside the plugin folder and must stay inside it.
/// Both sides are canonicalized first, so Windows verbatim paths (`\\?\C:\…`)
/// and `..` segments compare correctly. A bare command name is returned as is
/// and looked up on PATH when the process starts.
fn resolve_entry_program(label: &str, command: &str, dir: &Path) -> Result<String, String> {
    if !(command.contains('/') || command.contains('\\') || command.starts_with('.')) {
        return Ok(command.to_string());
    }
    let dir_canon = dir
        .canonicalize()
        .map_err(|e| format!("{label}: the plugin folder is not accessible: {e}"))?;
    let candidate = dir_canon.join(command);
    let canon = candidate.canonicalize().map_err(|_| {
        format!("{label}: the entry program `{command}` was not found in the plugin folder.")
    })?;
    if !canon.starts_with(&dir_canon) {
        return Err(format!(
            "{label}: the entry program must stay inside the plugin folder."
        ));
    }
    Ok(canon.to_string_lossy().to_string())
}

async fn connect_plugin(
    manifest: &PluginManifest,
    dir: &Path,
    data_dir: &Path,
    stored: &BTreeMap<String, Value>,
) -> Result<ConnectedPlugin, String> {
    let label = format!("Plugin “{}”", manifest.name);
    let command = manifest.entry.command.trim();
    let dir_canon = dir
        .canonicalize()
        .map_err(|e| format!("{label}: the plugin folder is not accessible: {e}"))?;
    let program = resolve_entry_program(&label, command, &dir_canon)?;
    let plugin_data = data_dir.join("plugin-data").join(&manifest.id);
    std::fs::create_dir_all(&plugin_data)
        .map_err(|e| format!("Could not create the plugin data folder: {e}"))?;
    let data_value = plugin_data.to_string_lossy().to_string();
    let dir_value = dir_canon.to_string_lossy().to_string();
    // The SITEM_* names are kept alongside the new names so plugins written
    // for the earlier brand still find their data folder after the upgrade.
    let env = [
        ("SOLLSTICE_PLUGIN_DATA", data_value.clone()),
        ("SOLLSTICE_PLUGIN_DIR", dir_value.clone()),
        ("SITEM_PLUGIN_DATA", data_value),
        ("SITEM_PLUGIN_DIR", dir_value),
    ];
    let client = Arc::new(StdioClient::spawn(
        &label,
        &program,
        &manifest.entry.args,
        &dir_canon,
        &env,
    )?);
    let handshake = async {
        let init = client
            .request(
                "initialize",
                json!({
                    "protocol": PLUGIN_PROTOCOL,
                    "host": { "name": "Sollstice", "version": env!("CARGO_PKG_VERSION") },
                    "settings": stored
                }),
                Duration::from_secs(15),
            )
            .await
            .map_err(|e| format!("{label} did not start: {e}"))?;
        let protocol = init.get("protocol").and_then(Value::as_u64).unwrap_or(0);
        if protocol != PLUGIN_PROTOCOL as u64 {
            return Err(format!(
                "{label} speaks plugin protocol {protocol}, but Sollstice needs protocol {PLUGIN_PROTOCOL}."
            ));
        }
        let (tools, commands, schema) = discover_plugin(&client, manifest).await?;
        let merged = merged_settings(&schema, stored);
        client
            .notify("settings/update", json!({ "settings": merged }))
            .map_err(|e| format!("{label} stopped during setup: {e}"))?;
        Ok::<_, String>((tools, commands, schema))
    }
    .await;
    match handshake {
        Ok((tools, commands, schema)) => Ok(ConnectedPlugin {
            manifest: manifest.clone(),
            client,
            tools,
            commands,
            schema,
        }),
        Err(e) => {
            client.close();
            Err(e)
        }
    }
}

fn ext_fail(message: String) -> ActionResult {
    ActionResult {
        ok: false,
        summary: preview_chars(&message, 120),
        output: format!("Error: {message}"),
        denied: false,
    }
}

fn extension_result(ext: &ExtTool, text: String, is_error: bool) -> ActionResult {
    let first = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    if is_error {
        ActionResult {
            ok: false,
            summary: format!("{} failed: {}", ext.original_name, preview_chars(first, 80)),
            output: text,
            denied: false,
        }
    } else {
        ActionResult {
            ok: true,
            summary: if first.is_empty() {
                format!("{} completed", ext.original_name)
            } else {
                format!("{}: {}", ext.original_name, preview_chars(first, 90))
            },
            output: text,
            denied: false,
        }
    }
}

impl PluginManager {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            inner: Mutex::new(ManagerInner::default()),
            sync_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// Stop one MCP connection (used before reconnecting with new settings or
    /// a new token). The next `sync` starts it again when it is enabled.
    pub fn disconnect_mcp(&self, id: &str) {
        let server = {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            inner.mcp_errors.remove(id);
            inner.mcp.remove(id)
        };
        if let Some(server) = server {
            server.connection.close();
        }
    }

    /// Stop every plugin process and drop every MCP connection.
    pub fn close_all(&self) {
        let (plugins, mcp) = {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            (
                std::mem::take(&mut inner.plugins),
                std::mem::take(&mut inner.mcp),
            )
        };
        for (_, plugin) in plugins {
            plugin.client.close();
        }
        for (_, server) in mcp {
            server.connection.close();
        }
    }

    /// Connect enabled, approved plugins and enabled MCP servers; disconnect
    /// anything that is no longer eligible. With `refresh`, connected runtimes
    /// re-read their tool lists (and local processes stay running) before any
    /// failed connection is rebuilt. Never holds the lock across an await.
    pub async fn sync(&self, settings: &Settings, refresh: bool) {
        let _guard = self.sync_lock.lock().await;
        self.sync_plugins(settings, refresh).await;
        self.sync_mcp(settings, refresh).await;
    }

    async fn sync_plugins(&self, settings: &Settings, refresh: bool) {
        let root = plugins_dir(&self.data_dir);
        let mut installed: BTreeMap<String, (PluginManifest, PathBuf)> = BTreeMap::new();
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || !valid_id(&name) {
                    continue;
                }
                if let Ok((manifest, path)) = read_installed_manifest(&self.data_dir, &name) {
                    installed.insert(name, (manifest, path));
                }
            }
        }
        let eligible: Vec<(PluginManifest, PathBuf)> = installed
            .into_values()
            .filter(|(manifest, _)| {
                matches!(
                    settings.plugins.plugins.get(&manifest.id),
                    Some(state) if state.enabled && approved_all(&manifest.permissions, state)
                )
            })
            .collect();
        {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            let stale: Vec<String> = inner
                .plugins
                .keys()
                .filter(|id| !eligible.iter().any(|(manifest, _)| &manifest.id == *id))
                .cloned()
                .collect();
            for id in stale {
                if let Some(plugin) = inner.plugins.remove(&id) {
                    plugin.client.close();
                }
            }
            let wanted: HashSet<&String> =
                eligible.iter().map(|(manifest, _)| &manifest.id).collect();
            inner.plugin_errors.retain(|id, _| wanted.contains(id));
        }
        for (manifest, dir) in eligible {
            let existing = {
                let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                match inner.plugins.get(&manifest.id) {
                    // A process that exited is replaced even without `refresh`.
                    Some(plugin) if plugin.client.is_closed() => {
                        if let Some(dead) = inner.plugins.remove(&manifest.id) {
                            dead.client.close();
                        }
                        None
                    }
                    Some(plugin) => Some(plugin.client.clone()),
                    None => None,
                }
            };
            if let Some(client) = existing {
                if !refresh {
                    continue;
                }
                match discover_plugin(&client, &manifest).await {
                    Ok((tools, commands, schema)) => {
                        let stored = settings
                            .plugins
                            .plugins
                            .get(&manifest.id)
                            .map(|s| s.settings.clone())
                            .unwrap_or_default();
                        let merged = merged_settings(&schema, &stored);
                        let _ = client.notify("settings/update", json!({ "settings": merged }));
                        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(plugin) = inner.plugins.get_mut(&manifest.id) {
                            plugin.tools = tools;
                            plugin.commands = commands;
                            plugin.schema = schema;
                        }
                        inner.plugin_errors.remove(&manifest.id);
                        continue;
                    }
                    Err(e) => {
                        crate::logging::warn(
                            "plugin",
                            format!("Plugin {} did not answer a refresh: {e}", manifest.id),
                        );
                        client.close();
                        self.inner
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .plugins
                            .remove(&manifest.id);
                    }
                }
            }
            let stored = settings
                .plugins
                .plugins
                .get(&manifest.id)
                .map(|s| s.settings.clone())
                .unwrap_or_default();
            match connect_plugin(&manifest, &dir, &self.data_dir, &stored).await {
                Ok(connected) => {
                    crate::logging::info("plugin", format!("Plugin {} connected", manifest.id));
                    let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                    inner.plugins.insert(manifest.id.clone(), connected);
                    inner.plugin_errors.remove(&manifest.id);
                }
                Err(e) => {
                    crate::logging::error(
                        "plugin",
                        format!("Plugin {} failed to start", manifest.id),
                    );
                    crate::logging::with_detail("error", "plugin", "Plugin start error", &e);
                    self.inner
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .plugin_errors
                        .insert(manifest.id.clone(), e);
                }
            }
        }
    }

    async fn sync_mcp(&self, settings: &Settings, refresh: bool) {
        let eligible: Vec<&McpServerConfig> = settings
            .plugins
            .mcp_servers
            .iter()
            .filter(|c| c.enabled)
            .collect();
        {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            let stale: Vec<String> = inner
                .mcp
                .keys()
                .filter(|id| !eligible.iter().any(|c| &c.id == *id))
                .cloned()
                .collect();
            for id in stale {
                if let Some(server) = inner.mcp.remove(&id) {
                    server.connection.close();
                }
            }
            let wanted: HashSet<&String> = eligible.iter().map(|c| &c.id).collect();
            inner.mcp_errors.retain(|id, _| wanted.contains(id));
        }
        for config in eligible {
            let existing = {
                let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                match inner.mcp.get(&config.id) {
                    // A local server process that exited is replaced even
                    // without `refresh`.
                    Some(server) if !server.connection.is_alive() => {
                        if let Some(dead) = inner.mcp.remove(&config.id) {
                            dead.connection.close();
                        }
                        None
                    }
                    Some(server) => Some(server.connection.clone()),
                    None => None,
                }
            };
            if let Some(connection) = existing {
                if !refresh {
                    continue;
                }
                match connection.refresh_tools(&config.id).await {
                    Ok(tools) => {
                        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(server) = inner.mcp.get_mut(&config.id) {
                            server.tools = tools;
                        }
                        inner.mcp_errors.remove(&config.id);
                        continue;
                    }
                    Err(e) => {
                        crate::logging::warn(
                            "mcp",
                            format!("MCP server {} did not answer a refresh: {e}", config.id),
                        );
                        connection.close();
                        self.inner
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .mcp
                            .remove(&config.id);
                    }
                }
            }
            let token = crate::secrets::mcp_token(&config.id).ok().flatten();
            match mcp::connect(config, &self.data_dir, token).await {
                Ok(connection) => {
                    let tools = connection.tools.clone();
                    let tool_count = tools.len();
                    let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                    inner.mcp.insert(
                        config.id.clone(),
                        ConnectedMcp {
                            connection: Arc::new(connection),
                            tools,
                        },
                    );
                    crate::logging::info(
                        "mcp",
                        format!("MCP server {} connected ({} tools)", config.id, tool_count),
                    );
                    inner.mcp_errors.remove(&config.id);
                }
                Err(e) => {
                    crate::logging::error(
                        "mcp",
                        format!("MCP server {} failed to connect", config.id),
                    );
                    crate::logging::with_detail("error", "mcp", "MCP connection error", &e);
                    self.inner
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .mcp_errors
                        .insert(config.id.clone(), e);
                }
            }
        }
    }

    /// Tools currently offered to the model. Disabled tools, disconnected
    /// integrations and tools of plugins without full permission approval are
    /// left out.
    pub fn tools(&self, settings: &Settings) -> Vec<ExtTool> {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let mut out = Vec::new();
        for (id, plugin) in &inner.plugins {
            if plugin.client.is_closed() {
                continue;
            }
            let Some(state) = settings.plugins.plugins.get(id) else {
                continue;
            };
            if !state.enabled || !approved_all(&plugin.manifest.permissions, state) {
                continue;
            }
            // A cloud model must not receive desktop context when the user
            // turned cloud context sharing off. Plugins that may attach that
            // context are withheld until sharing is on (or the provider is
            // local). The agent applies the same rule to `context.read` data.
            if settings.ai.provider == "openai"
                && !settings.ai.cloud_share_context
                && state
                    .approved_permissions
                    .iter()
                    .any(|p| p == "context.read")
            {
                continue;
            }
            for tool in &plugin.tools {
                if state.disabled_tools.iter().any(|t| t == &tool.name) {
                    continue;
                }
                let approval = effective_plugin_approval(&tool.approval, &tool.name);
                out.push(ExtTool {
                    name: format!("plugin__{id}__{}", tool.name),
                    original_name: tool.name.clone(),
                    description: tool.description.clone(),
                    parameters: tool.parameters.clone(),
                    approval: approval.to_string(),
                    source: "plugin".into(),
                    source_id: id.clone(),
                    source_name: plugin.manifest.name.clone(),
                });
            }
        }
        for config in &settings.plugins.mcp_servers {
            if !config.enabled {
                continue;
            }
            let Some(server) = inner.mcp.get(&config.id) else {
                continue;
            };
            if !server.connection.is_alive() {
                continue;
            }
            for tool in &server.tools {
                if config.disabled_tools.iter().any(|t| t == &tool.name) {
                    continue;
                }
                let approval = if config.trust_read_only && tool.read_only {
                    "none"
                } else {
                    "always"
                };
                let source_name = if server.connection.server_name.trim().is_empty() {
                    config.name.clone()
                } else {
                    server.connection.server_name.clone()
                };
                out.push(ExtTool {
                    name: tool.full_name.clone(),
                    original_name: tool.name.clone(),
                    description: tool.description.clone(),
                    parameters: tool.parameters.clone(),
                    approval: approval.to_string(),
                    source: "mcp".into(),
                    source_id: config.id.clone(),
                    source_name,
                });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Run a connected plugin's custom command.
    pub async fn run_command(
        &self,
        plugin_id: &str,
        command_id: &str,
    ) -> Result<(String, bool), String> {
        let client = {
            let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            inner
                .plugins
                .get(plugin_id)
                .map(|p| p.client.clone())
                .ok_or_else(|| "That plugin is not connected. Enable it first.".to_string())?
        };
        let result = client
            .request(
                "commands/run",
                json!({ "id": command_id, "args": {} }),
                Duration::from_secs(30),
            )
            .await?;
        let ok = result.get("ok").and_then(Value::as_bool).unwrap_or(true);
        let raw = result
            .get("output")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let output: String = if raw.chars().count() > 10_000 {
            let cut: String = raw.chars().take(10_000).collect();
            format!("{cut}\n[Output truncated]")
        } else {
            raw.to_string()
        };
        Ok((
            if output.is_empty() {
                "(no output)".into()
            } else {
                output
            },
            ok,
        ))
    }

    /// Settings schema of a connected plugin (used to validate edits).
    pub fn plugin_schema(&self, plugin_id: &str) -> Option<Vec<SettingField>> {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner
            .plugins
            .get(plugin_id)
            .filter(|p| !p.client.is_closed())
            .map(|p| p.schema.clone())
    }

    /// Send the merged settings values to a connected plugin.
    pub fn notify_plugin_settings(
        &self,
        plugin_id: &str,
        merged: &BTreeMap<String, Value>,
    ) -> Result<(), String> {
        let client = {
            let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            inner
                .plugins
                .get(plugin_id)
                .map(|p| p.client.clone())
                .ok_or_else(|| "That plugin is not connected. Enable it first.".to_string())?
        };
        client.notify("settings/update", json!({ "settings": merged }))
    }

    /// Execute an extension tool call. Errors come back as a failed
    /// `ActionResult` so the model can read them and try another way.
    pub async fn call_extension(
        &self,
        ext: &ExtTool,
        args: &Value,
        desktop_context: Option<Value>,
    ) -> ActionResult {
        if ext.source == "plugin" {
            let found = {
                let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                inner.plugins.get(&ext.source_id).map(|p| {
                    (
                        p.client.clone(),
                        p.manifest
                            .permissions
                            .iter()
                            .any(|permission| permission == "context.read"),
                    )
                })
            };
            let Some((client, allow_context)) = found else {
                return ext_fail(format!(
                    "The plugin “{}” is not connected. Enable it on the Plugins page or press Refresh status.",
                    ext.source_name
                ));
            };
            let mut params = json!({ "name": ext.original_name, "arguments": args });
            if allow_context {
                if let Some(context) = desktop_context {
                    params["context"] = context;
                }
            }
            match client
                .request("tools/call", params, Duration::from_secs(60))
                .await
            {
                Ok(result) => {
                    let (text, is_error) = mcp::result_text(&result);
                    let text: String = if text.chars().count() > MAX_TOOL_OUTPUT {
                        let cut: String = text.chars().take(MAX_TOOL_OUTPUT).collect();
                        format!(
                            "{cut}\n[Output truncated: {} characters total.]",
                            text.chars().count()
                        )
                    } else {
                        text
                    };
                    extension_result(ext, text, is_error)
                }
                Err(e) => {
                    let message = format!(
                        "The plugin “{}” did not complete “{}”: {e}",
                        ext.source_name, ext.original_name
                    );
                    if client.is_closed() {
                        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                        inner.plugin_errors.insert(
                            ext.source_id.clone(),
                            format!("The plugin process exited: {e}"),
                        );
                        inner.plugins.remove(&ext.source_id);
                    }
                    ext_fail(message)
                }
            }
        } else {
            let connection = {
                let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                inner.mcp.get(&ext.source_id).map(|m| m.connection.clone())
            };
            let Some(connection) = connection else {
                return ext_fail(format!(
                    "The MCP server “{}” is not connected. Enable it on the Plugins page or press Refresh status.",
                    ext.source_name
                ));
            };
            match connection.call_tool(&ext.original_name, args).await {
                Ok((text, is_error)) => extension_result(ext, text, is_error),
                Err(e) => {
                    let message = format!(
                        "The MCP server “{}” did not complete “{}”: {e}",
                        ext.source_name, ext.original_name
                    );
                    if !connection.is_alive() {
                        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                        inner.mcp_errors.insert(
                            ext.source_id.clone(),
                            format!("The MCP server process exited: {e}"),
                        );
                        inner.mcp.remove(&ext.source_id);
                    }
                    ext_fail(message)
                }
            }
        }
    }

    /// Current state for the Plugins page: installed plugins from disk, their
    /// runtime status, discovered tools/commands/schema, and MCP servers.
    pub fn status(&self, settings: &Settings) -> PluginsStatus {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let mut plugins: Vec<PluginInfo> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let root = plugins_dir(&self.data_dir);
        let mut folders: Vec<String> = std::fs::read_dir(&root)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || !valid_id(&name) {
                    None
                } else {
                    Some(name)
                }
            })
            .collect();
        folders.sort();
        for id in folders {
            seen.insert(id.clone());
            let state = settings
                .plugins
                .plugins
                .get(&id)
                .cloned()
                .unwrap_or_default();
            let dir_path = root.join(&id).to_string_lossy().to_string();
            match read_installed_manifest(&self.data_dir, &id) {
                Ok((manifest, _)) => {
                    plugins.push(build_plugin_info(&inner, manifest, state, dir_path));
                }
                Err(e) => plugins.push(PluginInfo {
                    id: id.clone(),
                    name: id.clone(),
                    version: String::new(),
                    description: "This folder does not contain a usable plugin.".into(),
                    author: String::new(),
                    protocol: 0,
                    min_sollstice_version: String::new(),
                    permissions: Vec::new(),
                    enabled: state.enabled,
                    approved: false,
                    connected: false,
                    status: "error".into(),
                    error: Some(e),
                    path: dir_path,
                    tools: Vec::new(),
                    commands: Vec::new(),
                    settings_schema: Vec::new(),
                    settings_values: BTreeMap::new(),
                }),
            }
        }
        let mut orphan_ids: Vec<String> = settings
            .plugins
            .plugins
            .keys()
            .filter(|id| !seen.contains(*id))
            .cloned()
            .collect();
        orphan_ids.sort();
        for id in orphan_ids {
            plugins.push(PluginInfo {
                id: id.clone(),
                name: id.clone(),
                version: String::new(),
                description: "The plugin files are missing from the plugins folder.".into(),
                author: String::new(),
                protocol: 0,
                min_sollstice_version: String::new(),
                permissions: Vec::new(),
                enabled: false,
                approved: false,
                connected: false,
                status: "error".into(),
                error: Some(
                    "The plugin files are missing. Remove this entry or install the plugin again."
                        .into(),
                ),
                path: root.join(&id).to_string_lossy().to_string(),
                tools: Vec::new(),
                commands: Vec::new(),
                settings_schema: Vec::new(),
                settings_values: BTreeMap::new(),
            });
        }

        let mut mcp_servers: Vec<McpServerInfo> = Vec::new();
        for config in &settings.plugins.mcp_servers {
            let entry = inner.mcp.get(&config.id);
            let runtime = entry.filter(|server| server.connection.is_alive());
            let exited = entry.is_some() && runtime.is_none();
            let connected = runtime.is_some();
            let error = inner.mcp_errors.get(&config.id).cloned().or_else(|| {
                if exited {
                    Some(
                        "The MCP server process has exited. Press Refresh status to reconnect."
                            .into(),
                    )
                } else if config.enabled && !connected {
                    Some("Not connected. Press Refresh status to try again.".into())
                } else {
                    None
                }
            });
            let status = if error.is_some() {
                "error"
            } else if connected {
                "connected"
            } else {
                "disabled"
            };
            let tools: Vec<McpToolInfo> = runtime
                .map(|server| {
                    server
                        .tools
                        .iter()
                        .map(|tool| {
                            let disabled = config.disabled_tools.iter().any(|d| d == &tool.name);
                            McpToolInfo {
                                name: tool.name.clone(),
                                full_name: tool.full_name.clone(),
                                description: tool.description.clone(),
                                read_only: tool.read_only,
                                disabled_by_user: disabled,
                                approval: if config.trust_read_only && tool.read_only {
                                    "none"
                                } else {
                                    "always"
                                }
                                .into(),
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            let token_status = crate::secrets::mcp_token_status(&config.id);
            mcp_servers.push(McpServerInfo {
                id: config.id.clone(),
                name: config.name.clone(),
                transport: config.transport.clone(),
                command: config.command.clone(),
                args: config.args.clone(),
                url: config.url.clone(),
                enabled: config.enabled,
                auth_header: config.auth_header.clone(),
                has_token: token_status.configured,
                token_hint: token_status.hint,
                trust_read_only: config.trust_read_only,
                status: status.into(),
                connected,
                error,
                tools,
                protocol_version: runtime.map(|s| s.connection.protocol_version.clone()),
                server_name: runtime.map(|s| s.connection.server_name.clone()),
            });
        }

        let plugin_tools_available: usize = plugins
            .iter()
            .filter(|p| p.connected)
            .flat_map(|p| p.tools.iter())
            .filter(|t| t.available)
            .count();
        let mcp_tools_available: usize = mcp_servers
            .iter()
            .flat_map(|s| s.tools.iter())
            .filter(|t| !t.disabled_by_user)
            .count();
        PluginsStatus {
            plugins,
            mcp_servers,
            plugin_tools_available,
            mcp_tools_available,
        }
    }
}

fn build_plugin_info(
    inner: &ManagerInner,
    manifest: PluginManifest,
    state: PluginState,
    path: String,
) -> PluginInfo {
    let entry = inner.plugins.get(&manifest.id);
    let runtime = entry.filter(|plugin| !plugin.client.is_closed());
    let exited = entry.is_some() && runtime.is_none();
    let connected = runtime.is_some();
    let approved = approved_all(&manifest.permissions, &state);
    let mut error = inner.plugin_errors.get(&manifest.id).cloned();
    if error.is_none() && exited {
        error = Some("The plugin process has exited. Press Refresh status to reconnect.".into());
    }
    if error.is_none() && state.enabled && approved && !connected {
        error = Some("Not connected. Press Refresh status to try again.".into());
    }
    let status = if error.is_some() {
        "error"
    } else if connected {
        "connected"
    } else if state.enabled && !approved {
        "needs_approval"
    } else {
        "disabled"
    };
    let permissions: Vec<PermissionInfo> = manifest
        .permissions
        .iter()
        .map(|permission| {
            let (_, title, description, sensitive) = permission_meta(permission);
            PermissionInfo {
                id: permission.clone(),
                title: title.to_string(),
                description: description.to_string(),
                sensitive,
                approved: state.approved_permissions.iter().any(|a| a == permission),
            }
        })
        .collect();
    let active = state.enabled && approved && connected;
    let tools: Vec<PluginToolInfo> = runtime
        .map(|plugin| {
            plugin
                .tools
                .iter()
                .map(|tool| {
                    let disabled = state.disabled_tools.iter().any(|d| d == &tool.name);
                    let approval = effective_plugin_approval(&tool.approval, &tool.name);
                    PluginToolInfo {
                        full_name: format!("plugin__{}__{}", manifest.id, tool.name),
                        name: tool.name.clone(),
                        description: tool.description.clone(),
                        approval: approval.into(),
                        disabled_by_user: disabled,
                        available: active && !disabled,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let commands: Vec<PluginCommandInfo> = runtime
        .map(|plugin| {
            plugin
                .commands
                .iter()
                .map(|command| PluginCommandInfo {
                    id: command.id.clone(),
                    title: command.title.clone(),
                    description: command.description.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let schema = runtime
        .map(|plugin| plugin.schema.clone())
        .unwrap_or_default();
    let values = if runtime.is_some() {
        merged_settings(&schema, &state.settings)
    } else {
        state.settings.clone()
    };
    PluginInfo {
        id: manifest.id,
        name: manifest.name,
        version: manifest.version,
        description: manifest.description,
        author: manifest.author,
        protocol: manifest.protocol,
        min_sollstice_version: manifest.min_sollstice_version,
        permissions,
        enabled: state.enabled,
        approved,
        connected,
        status: status.into(),
        error,
        path,
        tools,
        commands,
        settings_schema: schema,
        settings_values: values,
    }
}

// ---------------------------------------------------------------------------
// Status types for the UI
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct PermissionInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    pub sensitive: bool,
    pub approved: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginToolInfo {
    pub name: String,
    pub full_name: String,
    pub description: String,
    pub approval: String,
    pub disabled_by_user: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginCommandInfo {
    pub id: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub protocol: u32,
    pub min_sollstice_version: String,
    pub permissions: Vec<PermissionInfo>,
    pub enabled: bool,
    pub approved: bool,
    pub connected: bool,
    /// `disabled`, `needs_approval`, `connected` or `error`.
    pub status: String,
    pub error: Option<String>,
    pub path: String,
    pub tools: Vec<PluginToolInfo>,
    pub commands: Vec<PluginCommandInfo>,
    pub settings_schema: Vec<SettingField>,
    pub settings_values: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpToolInfo {
    pub name: String,
    pub full_name: String,
    pub description: String,
    pub read_only: bool,
    pub disabled_by_user: bool,
    /// Effective approval: `always` or `none` (only when trusted read-only).
    pub approval: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpServerInfo {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub url: String,
    pub enabled: bool,
    pub auth_header: String,
    pub has_token: bool,
    pub token_hint: Option<String>,
    pub trust_read_only: bool,
    /// `disabled`, `connected` or `error`.
    pub status: String,
    pub connected: bool,
    pub error: Option<String>,
    pub tools: Vec<McpToolInfo>,
    pub protocol_version: Option<String>,
    pub server_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginsStatus {
    pub plugins: Vec<PluginInfo>,
    pub mcp_servers: Vec<McpServerInfo>,
    pub plugin_tools_available: usize,
    pub mcp_tools_available: usize,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sollstice-ext-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn example_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("examples")
    }

    fn write_manifest(dir: &Path, manifest: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("plugin.json"), manifest).unwrap();
    }

    #[test]
    fn legacy_manifest_version_field_is_still_accepted() {
        let json = r#"{
            "id": "old-plugin",
            "name": "Old plugin",
            "version": "1.0.0",
            "description": "Written for the earlier brand.",
            "protocol": 1,
            "min_sitem_version": "0.1.0",
            "entry": { "command": "node", "args": ["plugin.mjs"] }
        }"#;
        let manifest: PluginManifest = serde_json::from_str(json).unwrap();
        assert_eq!(manifest.min_sollstice_version, "0.1.0");
        assert!(validate_manifest(&manifest).is_ok());
        // The new field name works too and takes precedence when both appear.
        let json = json.replace("min_sitem_version", "min_sollstice_version");
        let manifest: PluginManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(manifest.min_sollstice_version, "0.1.0");
    }

    #[test]
    fn protocol_validation_accepts_and_rejects_manifests() {
        let bundled = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let raw =
            std::fs::read_to_string(bundled.join("examples/plugin-notes/plugin.json")).unwrap();
        let manifest: PluginManifest = serde_json::from_str(&raw).unwrap();
        validate_manifest(&manifest).unwrap();

        let mut bad = manifest.clone();
        bad.protocol = 2;
        assert!(validate_manifest(&bad).unwrap_err().contains("protocol 2"));

        let mut future = manifest.clone();
        future.min_sollstice_version = "9.0.0".into();
        assert!(validate_manifest(&future).unwrap_err().contains("9.0.0"));

        let mut unknown = manifest.clone();
        unknown.permissions.push("telepathy".into());
        assert!(validate_manifest(&unknown)
            .unwrap_err()
            .contains("telepathy"));

        let mut bad_id = manifest.clone();
        bad_id.id = "Bad ID!".into();
        assert!(validate_manifest(&bad_id).is_err());

        let mut no_entry = manifest;
        no_entry.entry.command = "  ".into();
        assert!(validate_manifest(&no_entry).is_err());
    }

    #[test]
    fn tool_approval_cannot_be_weakened_by_declaration() {
        assert_eq!(effective_plugin_approval("none", "list_notes"), "none");
        assert_eq!(effective_plugin_approval("always", "list_notes"), "always");
        assert_eq!(effective_plugin_approval("policy", "list_notes"), "always");
        for sensitive in [
            "add_note",
            "delete_file",
            "set_clipboard",
            "run_task",
            // camelCase and acronym spellings must be caught too.
            "deleteFile",
            "addNote",
            "setClipboard",
            "runCommand",
            "sendEmail",
            "openURL",
            "DELETE_FILE",
            "RunTask2",
        ] {
            assert_eq!(
                effective_plugin_approval("none", sensitive),
                "always",
                "{sensitive} must always ask"
            );
        }
        for harmless in ["listNotes", "wordCount", "notesSummary", "getHTTPStatus"] {
            assert_eq!(
                effective_plugin_approval("none", harmless),
                "none",
                "{harmless} is read-only"
            );
        }
    }

    #[test]
    fn entry_program_stays_inside_plugin_folder() {
        let base = std::env::temp_dir().join(format!(
            "sollstice-ext-entry-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let dir = base.join("plugin");
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin").join("prog.exe"), b"").unwrap();
        std::fs::write(base.join("outside.exe"), b"").unwrap();

        // Relative entry inside the folder resolves to a real path.
        let resolved = resolve_entry_program("Test", "./bin/prog.exe", &dir).unwrap();
        assert!(Path::new(&resolved).is_absolute());
        assert!(resolved.ends_with("prog.exe"));
        // Escaping the folder is refused, with or without Windows separators.
        assert!(resolve_entry_program("Test", "../outside.exe", &dir).is_err());
        assert!(resolve_entry_program("Test", "bin\\..\\..\\outside.exe", &dir).is_err());
        // A bare command name is left for PATH lookup.
        assert_eq!(resolve_entry_program("Test", "node", &dir).unwrap(), "node");
        // A missing file is reported as not found.
        assert!(resolve_entry_program("Test", "./bin/missing.exe", &dir).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn discovery_parsing_filters_bad_entries() {
        let tools = parse_tools(&json!({ "tools": [
            { "name": "good_tool", "description": "Fine", "parameters": { "type": "object" }, "approval": "none" },
            { "name": "bad name!", "description": "Dropped" },
            { "name": "good_tool", "description": "Duplicate" },
            { "name": "policy_tool", "approval": "policy" }
        ]}));
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].name, "good_tool");
        assert_eq!(tools[0].approval, "none");
        assert_eq!(tools[1].approval, "always");

        let fields = parse_schema(&json!({ "fields": [
            { "key": "tag", "label": "Tag", "type": "string", "default": "general" },
            { "key": "mode", "type": "select", "options": ["a", "b"], "default": "b" },
            { "key": "bad key", "type": "string" },
            { "key": "nothing", "type": "select", "options": [] },
            { "key": "on", "type": "boolean", "default": true }
        ]}));
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[1].kind, "select");
        assert_eq!(fields[1].default, json!("b"));
        assert_eq!(fields[2].default, json!(true));
    }

    #[test]
    fn settings_values_are_validated_and_merged() {
        let schema = parse_schema(&json!({ "fields": [
            { "key": "tag", "type": "string", "default": "general" },
            { "key": "limit", "type": "number", "default": 10 },
            { "key": "mode", "type": "select", "options": ["a", "b"], "default": "a" },
            { "key": "flag", "type": "boolean", "default": false }
        ]}));
        let mut stored = BTreeMap::new();
        stored.insert("limit".to_string(), json!(4));
        stored.insert("mode".to_string(), json!("nope"));
        stored.insert("unknown".to_string(), json!("ignored"));
        stored.insert("flag".to_string(), json!("not a bool"));
        let merged = merged_settings(&schema, &stored);
        assert_eq!(merged["limit"], json!(4.0));
        assert_eq!(merged["mode"], json!("a"), "invalid select falls back");
        assert_eq!(merged["flag"], json!(false));
        assert_eq!(merged["tag"], json!("general"));
        assert!(!merged.contains_key("unknown"));

        assert!(validate_setting_value(&schema[1], &json!("x")).is_err());
        assert!(validate_setting_value(&schema[2], &json!("c")).is_err());
        assert!(validate_setting_value(&schema[3], &json!(1)).is_err());
        assert_eq!(
            validate_setting_value(&schema[0], &json!("work")).unwrap(),
            json!("work")
        );
    }

    #[test]
    fn install_copies_example_manifest_and_rejects_duplicates() {
        let data = temp_dir("install");
        let source = example_dir().join("plugin-notes");
        let manifest = install_plugin_from_dir(&data, &source).unwrap();
        assert_eq!(manifest.id, EXAMPLE_PLUGIN_ID);
        assert!(plugins_dir(&data)
            .join(EXAMPLE_PLUGIN_ID)
            .join("plugin.mjs")
            .is_file());
        let again = install_plugin_from_dir(&data, &source).unwrap_err();
        assert!(again.contains("already installed"));

        // A broken plugin folder is kept visible with an error in status().
        write_manifest(&plugins_dir(&data).join("broken-one"), "{ not json");
        let status = PluginManager::new(data.clone()).status(&Settings::default());
        let broken = status
            .plugins
            .iter()
            .find(|p| p.id == "broken-one")
            .unwrap();
        assert_eq!(broken.status, "error");
        assert!(broken.error.is_some());

        uninstall_plugin_files(&data, EXAMPLE_PLUGIN_ID).unwrap();
        assert!(!plugins_dir(&data).join(EXAMPLE_PLUGIN_ID).exists());
        assert!(uninstall_plugin_files(&data, "../outside").is_err());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn bundled_examples_are_valid() {
        let manifest: PluginManifest = serde_json::from_str(EXAMPLE_PLUGIN_MANIFEST).unwrap();
        validate_manifest(&manifest).unwrap();
        assert_eq!(manifest.id, EXAMPLE_PLUGIN_ID);
        assert!(EXAMPLE_PLUGIN_SCRIPT.contains("tools/call"));
        assert!(EXAMPLE_MCP_SERVER.contains("2024-11-05"));
    }

    #[tokio::test]
    async fn example_plugin_connects_lists_tools_and_runs_commands_and_settings() {
        let data = temp_dir("plugin");
        write_example_plugin(&data).unwrap();
        let mut settings = Settings::default();
        // Without approval the plugin must stay stopped and offer no tools.
        settings.plugins.plugins.insert(
            EXAMPLE_PLUGIN_ID.into(),
            PluginState {
                enabled: true,
                ..Default::default()
            },
        );
        let manager = PluginManager::new(data.clone());
        manager.sync(&settings, false).await;
        let status = manager.status(&settings);
        let plugin = &status.plugins[0];
        assert_eq!(plugin.status, "needs_approval", "{plugin:?}");
        assert!(!plugin.connected);
        assert!(manager.tools(&settings).is_empty());

        // Approve every requested permission and connect.
        settings.plugins.plugins.insert(
            EXAMPLE_PLUGIN_ID.into(),
            PluginState {
                enabled: true,
                approved_permissions: vec!["files".into(), "context.read".into()],
                settings: BTreeMap::from([("max_list".to_string(), json!(1))]),
                disabled_tools: vec![],
            },
        );
        manager.sync(&settings, false).await;
        let status = manager.status(&settings);
        let plugin = &status.plugins[0];
        assert_eq!(plugin.status, "connected", "{plugin:?}");
        assert!(plugin.connected && plugin.approved);
        let names: Vec<&str> = plugin.tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["list_notes", "add_note", "clear_notes"]);
        assert_eq!(plugin.tools[0].approval, "none");
        assert_eq!(plugin.tools[1].approval, "always");
        assert_eq!(plugin.commands.len(), 2);
        assert_eq!(plugin.settings_schema.len(), 3);
        assert_eq!(plugin.settings_values["max_list"].as_f64(), Some(1.0));
        assert_eq!(plugin.settings_values["default_tag"], json!("general"));

        let tools = manager.tools(&settings);
        let list_tool = tools
            .iter()
            .find(|t| t.original_name == "list_notes")
            .unwrap();
        assert_eq!(list_tool.name, "plugin__example-notes__list_notes");
        assert_eq!(list_tool.approval, "none");
        let add_tool = tools
            .iter()
            .find(|t| t.original_name == "add_note")
            .unwrap();
        assert_eq!(add_tool.approval, "always");
        let def = tool_definition_json(add_tool);
        assert_eq!(def["function"]["name"], "plugin__example-notes__add_note");

        let approval = extension_approval(add_tool, &json!({"text": "secret note"}));
        assert!(approval.is_some());
        let approval = approval.unwrap();
        assert!(approval.summary.contains("secret note"));
        assert!(extension_approval(list_tool, &json!({})).is_none());

        let context = Some(json!({ "active_app": "Code.exe", "active_title": "main.rs" }));
        let r = manager
            .call_extension(list_tool, &json!({}), context.clone())
            .await;
        assert!(r.ok, "{}", r.output);
        assert!(r.output.contains("No notes saved yet."));

        let r = manager
            .call_extension(add_tool, &json!({"text": "Buy milk"}), context.clone())
            .await;
        assert!(r.ok, "{}", r.output);
        assert!(r.output.contains("Saved note"));
        let r = manager
            .call_extension(
                add_tool,
                &json!({"text": "Second note", "tag": "work"}),
                context,
            )
            .await;
        assert!(r.ok, "{}", r.output);

        // max_list = 1 came through the plugin settings: only the newest shows.
        let r = manager.call_extension(list_tool, &json!({}), None).await;
        assert!(r.ok, "{}", r.output);
        assert!(r.output.contains("1 note(s)"), "{}", r.output);
        assert!(r.output.contains("Second note"));
        assert!(!r.output.contains("Buy milk"));

        // Updating settings at runtime changes the result.
        let schema = manager.plugin_schema(EXAMPLE_PLUGIN_ID).unwrap();
        let merged = merged_settings(
            &schema,
            &BTreeMap::from([("max_list".to_string(), json!(5))]),
        );
        manager
            .notify_plugin_settings(EXAMPLE_PLUGIN_ID, &merged)
            .unwrap();
        let r = manager.call_extension(list_tool, &json!({}), None).await;
        assert!(r.ok, "{}", r.output);
        assert!(r.output.contains("2 note(s)"), "{}", r.output);

        let r = manager
            .call_extension(add_tool, &json!({"text": "   "}), None)
            .await;
        assert!(!r.ok, "empty note must fail: {}", r.output);

        let (output, ok) = manager
            .run_command(EXAMPLE_PLUGIN_ID, "notes-summary")
            .await
            .unwrap();
        assert!(ok);
        assert!(output.contains("2 note(s) saved"), "{output}");

        // Disabling a tool removes it from the tool list.
        if let Some(state) = settings.plugins.plugins.get_mut(EXAMPLE_PLUGIN_ID) {
            state.disabled_tools = vec!["list_notes".into()];
        }
        let tools = manager.tools(&settings);
        assert!(!tools.iter().any(|t| t.original_name == "list_notes"));
        let status = manager.status(&settings);
        assert!(
            status.plugins[0]
                .tools
                .iter()
                .find(|t| t.name == "list_notes")
                .unwrap()
                .disabled_by_user
        );

        // Refresh keeps the process and re-discovers.
        manager.sync(&settings, true).await;
        assert_eq!(manager.status(&settings).plugins[0].status, "connected");

        // Revoking a permission stops the plugin immediately.
        if let Some(state) = settings.plugins.plugins.get_mut(EXAMPLE_PLUGIN_ID) {
            state.approved_permissions = vec!["files".into()];
        }
        manager.sync(&settings, false).await;
        let status = manager.status(&settings);
        assert_eq!(status.plugins[0].status, "needs_approval");
        assert!(!status.plugins[0].connected);
        assert!(manager.tools(&settings).is_empty());

        manager.close_all();
        let _ = std::fs::remove_dir_all(&data);
    }

    #[tokio::test]
    async fn example_mcp_server_connects_and_runs_tools() {
        let data = temp_dir("mcp");
        let script = example_dir().join("mcp-word-tools").join("server.mjs");
        let mut settings = Settings::default();
        settings.plugins.mcp_servers.push(McpServerConfig {
            id: EXAMPLE_MCP_ID.into(),
            name: "Example Words".into(),
            transport: "stdio".into(),
            command: "node".into(),
            args: vec![script.to_string_lossy().to_string()],
            enabled: true,
            ..Default::default()
        });
        let manager = PluginManager::new(data.clone());
        manager.sync(&settings, false).await;
        let status = manager.status(&settings);
        let server = &status.mcp_servers[0];
        assert_eq!(server.status, "connected", "{server:?}");
        assert!(server.connected);
        assert_eq!(server.protocol_version.as_deref(), Some("2024-11-05"));
        assert_eq!(
            server.server_name.as_deref(),
            Some("sollstice-example-words")
        );
        let names: Vec<&str> = server.tools.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"word_count"));
        assert!(names.contains(&"extract_keywords"));
        assert!(names.contains(&"write_report"));

        // Without trust_read_only, every MCP tool asks for approval.
        let tools = manager.tools(&settings);
        let word_count = tools
            .iter()
            .find(|t| t.original_name == "word_count")
            .unwrap();
        assert_eq!(word_count.name, "mcp__example-words__word_count");
        assert_eq!(word_count.approval, "always");

        let r = manager
            .call_extension(
                word_count,
                &json!({"text": "one two three four five"}),
                None,
            )
            .await;
        assert!(r.ok, "{}", r.output);
        assert!(r.output.contains("5 words"), "{}", r.output);

        let keywords = tools
            .iter()
            .find(|t| t.original_name == "extract_keywords")
            .unwrap();
        let r = manager
            .call_extension(
                keywords,
                &json!({"text": "apple pear apple plum apple pear", "limit": 2}),
                None,
            )
            .await;
        assert!(r.ok, "{}", r.output);
        assert!(r.output.starts_with("apple: 3"), "{}", r.output);

        let write_report = tools
            .iter()
            .find(|t| t.original_name == "write_report")
            .unwrap();
        let r = manager
            .call_extension(
                write_report,
                &json!({"title": "Test Report", "text": "Body text"}),
                None,
            )
            .await;
        assert!(r.ok, "{}", r.output);
        assert!(r.output.contains("test-report.md"), "{}", r.output);
        let report_path = data.join("mcp").join(EXAMPLE_MCP_ID).join("test-report.md");
        assert!(
            report_path.is_file(),
            "report file is written in the server folder"
        );

        // Trusting read-only tools skips approval only for readOnlyHint tools.
        settings.plugins.mcp_servers[0].trust_read_only = true;
        let tools = manager.tools(&settings);
        assert_eq!(
            tools
                .iter()
                .find(|t| t.original_name == "word_count")
                .unwrap()
                .approval,
            "none"
        );
        assert_eq!(
            tools
                .iter()
                .find(|t| t.original_name == "write_report")
                .unwrap()
                .approval,
            "always"
        );

        // Disabling one tool removes only that tool.
        settings.plugins.mcp_servers[0].disabled_tools = vec!["extract_keywords".into()];
        let tools = manager.tools(&settings);
        assert!(!tools.iter().any(|t| t.original_name == "extract_keywords"));
        assert!(tools.iter().any(|t| t.original_name == "word_count"));
        let status = manager.status(&settings);
        assert!(
            status.mcp_servers[0]
                .tools
                .iter()
                .find(|t| t.name == "extract_keywords")
                .unwrap()
                .disabled_by_user
        );

        // Refresh re-reads tools on the same connection.
        manager.sync(&settings, true).await;
        assert_eq!(manager.status(&settings).mcp_servers[0].status, "connected");

        // A bad command reports an error and offers no tools.
        settings.plugins.mcp_servers[0].enabled = false;
        settings.plugins.mcp_servers.push(McpServerConfig {
            id: "broken-mcp".into(),
            name: "Broken".into(),
            transport: "stdio".into(),
            command: "sollstice-command-that-does-not-exist".into(),
            enabled: true,
            ..Default::default()
        });
        manager.sync(&settings, false).await;
        let status = manager.status(&settings);
        let broken = status
            .mcp_servers
            .iter()
            .find(|s| s.id == "broken-mcp")
            .unwrap();
        assert_eq!(broken.status, "error");
        assert!(broken.error.as_deref().unwrap_or("").contains("not found"));
        let words = status
            .mcp_servers
            .iter()
            .find(|s| s.id == EXAMPLE_MCP_ID)
            .unwrap();
        assert_eq!(words.status, "disabled");
        assert!(!words.connected);
        assert!(!manager.tools(&settings).iter().any(|t| t.source == "mcp"));

        manager.close_all();
        let _ = std::fs::remove_dir_all(&data);
    }
}

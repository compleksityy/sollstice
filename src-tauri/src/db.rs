//! Local SQLite storage for conversations, memories, settings-adjacent data and
//! the desktop action log. Everything stays on this machine.

use crate::models::{ActionRecord, Conversation, DataStats, Memory, Message, ToolCall};
use crate::settings::Settings;
use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

const DEFAULT_TITLE: &str = "New conversation";
const ERROR_LOG_LIMIT: i64 = 200;

/// One recorded application error, shown on the Diagnostics page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorEntry {
    pub id: String,
    pub kind: String,
    pub message: String,
    pub created_at: String,
}

/// How often an application was in the foreground (names only, local).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsage {
    pub app: String,
    pub count: u32,
    pub last_seen: String,
}

pub struct Database {
    conn: Mutex<Connection>,
    fts_enabled: bool,
    path: Option<PathBuf>,
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Make a short, readable conversation title from the first user message.
pub fn make_title(content: &str) -> String {
    let cleaned = content
        .replace(['\n', '\r', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        return DEFAULT_TITLE.to_string();
    }
    let mut title: String = cleaned.chars().take(48).collect();
    if cleaned.chars().count() > 48 {
        title = title.trim_end().to_string();
        title.push('…');
    }
    title
}

fn fts_query(query: &str) -> Option<String> {
    let tokens: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(8)
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

fn like_pattern(query: &str) -> String {
    let escaped = query
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Could not create data folder: {e}"))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("Could not open database: {e}"))?;
        let db = Self::from_conn(conn, Some(path.to_path_buf()))?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        Self::from_conn(conn, None)
    }

    fn from_conn(conn: Connection, path: Option<PathBuf>) -> Result<Self, String> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS conversations (
               id TEXT PRIMARY KEY,
               title TEXT NOT NULL,
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS messages (
               id TEXT PRIMARY KEY,
               conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
               role TEXT NOT NULL,
               content TEXT NOT NULL DEFAULT '',
               images TEXT NOT NULL DEFAULT '[]',
               tool_calls TEXT NOT NULL DEFAULT '[]',
               tool_name TEXT,
               meta TEXT NOT NULL DEFAULT '{}',
               created_at TEXT NOT NULL,
               seq INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS idx_messages_conversation
               ON messages(conversation_id, seq);
             CREATE TABLE IF NOT EXISTS memories (
               id TEXT PRIMARY KEY,
               content TEXT NOT NULL,
               category TEXT NOT NULL DEFAULT 'fact',
               source TEXT NOT NULL DEFAULT 'user',
               pinned INTEGER NOT NULL DEFAULT 0,
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS actions (
               id TEXT PRIMARY KEY,
               kind TEXT NOT NULL,
               summary TEXT NOT NULL,
               approved INTEGER NOT NULL DEFAULT 0,
               source TEXT NOT NULL DEFAULT 'agent',
               created_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS error_log (
               id TEXT PRIMARY KEY,
               kind TEXT NOT NULL,
               message TEXT NOT NULL,
               created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_error_log_created ON error_log(created_at);
             CREATE TABLE IF NOT EXISTS app_usage (
               app TEXT PRIMARY KEY,
               count INTEGER NOT NULL DEFAULT 0,
               last_seen TEXT NOT NULL
             );",
        )
        .map_err(|e| format!("Could not prepare database: {e}"))?;

        // FTS5 is optional: search falls back to LIKE if the build lacks it.
        let fts_enabled = conn
            .execute_batch(
                "CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
                   content, category, content='memories', content_rowid='rowid'
                 );
                 CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN
                   INSERT INTO memories_fts(rowid, content, category)
                   VALUES (new.rowid, new.content, new.category);
                 END;
                 CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN
                   INSERT INTO memories_fts(memories_fts, rowid, content, category)
                   VALUES ('delete', old.rowid, old.content, old.category);
                 END;
                 CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE ON memories BEGIN
                   INSERT INTO memories_fts(memories_fts, rowid, content, category)
                   VALUES ('delete', old.rowid, old.content, old.category);
                   INSERT INTO memories_fts(rowid, content, category)
                   VALUES (new.rowid, new.content, new.category);
                 END;",
            )
            .is_ok();

        Ok(Self {
            conn: Mutex::new(conn),
            fts_enabled,
            path,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        match self.conn.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    // ------------------------------------------------------------------
    // Conversations
    // ------------------------------------------------------------------

    pub fn create_conversation(&self, title: Option<&str>) -> Result<Conversation, String> {
        let id = new_id();
        let ts = now();
        let title = title
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .unwrap_or(DEFAULT_TITLE);
        let conn = self.lock();
        conn.execute(
            "INSERT INTO conversations (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, title, ts, ts],
        )
        .map_err(|e| e.to_string())?;
        Ok(Conversation {
            id,
            title: title.to_string(),
            created_at: ts.clone(),
            updated_at: ts,
            message_count: 0,
            preview: String::new(),
        })
    }

    pub fn list_conversations(&self) -> Result<Vec<Conversation>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.title, c.created_at, c.updated_at,
                        (SELECT COUNT(*) FROM messages m WHERE m.conversation_id = c.id),
                        COALESCE((SELECT substr(m.content, 1, 160) FROM messages m
                                  WHERE m.conversation_id = c.id AND m.content <> ''
                                  ORDER BY m.seq DESC LIMIT 1), '')
                 FROM conversations c
                 ORDER BY c.updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Conversation {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    created_at: row.get(2)?,
                    updated_at: row.get(3)?,
                    message_count: row.get(4)?,
                    preview: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn get_conversation(&self, id: &str) -> Result<Option<Conversation>, String> {
        let conn = self.lock();
        conn.query_row(
            "SELECT c.id, c.title, c.created_at, c.updated_at,
                    (SELECT COUNT(*) FROM messages m WHERE m.conversation_id = c.id),
                    COALESCE((SELECT substr(m.content, 1, 160) FROM messages m
                              WHERE m.conversation_id = c.id AND m.content <> ''
                              ORDER BY m.seq DESC LIMIT 1), '')
             FROM conversations c WHERE c.id = ?1",
            params![id],
            |row| {
                Ok(Conversation {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    created_at: row.get(2)?,
                    updated_at: row.get(3)?,
                    message_count: row.get(4)?,
                    preview: row.get(5)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn rename_conversation(&self, id: &str, title: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("A conversation title cannot be empty.".into());
        }
        let title: String = title.chars().take(80).collect();
        let conn = self.lock();
        let changed = conn
            .execute(
                "UPDATE conversations SET title = ?1, updated_at = ?2 WHERE id = ?3",
                params![title, now(), id],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Conversation not found.".into());
        }
        Ok(())
    }

    pub fn delete_conversation(&self, id: &str) -> Result<(), String> {
        let conn = self.lock();
        conn.execute("DELETE FROM conversations WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Delete every conversation and its messages. Saved memories, actions,
    /// app usage, errors and settings stay.
    pub fn delete_all_conversations(&self) -> Result<(), String> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM messages", [])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM conversations", [])
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn search_conversations(&self, query: &str) -> Result<Vec<Conversation>, String> {
        let q = query.trim();
        if q.is_empty() {
            return self.list_conversations();
        }
        let pattern = like_pattern(q);
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT c.id, c.title, c.created_at, c.updated_at,
                        (SELECT COUNT(*) FROM messages m2 WHERE m2.conversation_id = c.id),
                        COALESCE((SELECT substr(m3.content, 1, 160) FROM messages m3
                                  WHERE m3.conversation_id = c.id AND m3.content <> ''
                                  ORDER BY m3.seq DESC LIMIT 1), '')
                 FROM conversations c
                 LEFT JOIN messages m ON m.conversation_id = c.id
                 WHERE c.title LIKE ?1 ESCAPE '\\' OR m.content LIKE ?1 ESCAPE '\\'
                 ORDER BY c.updated_at DESC
                 LIMIT 60",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![pattern], |row| {
                Ok(Conversation {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    created_at: row.get(2)?,
                    updated_at: row.get(3)?,
                    message_count: row.get(4)?,
                    preview: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    // ------------------------------------------------------------------
    // Messages
    // ------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn add_message(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
        images: &[String],
        tool_calls: &[ToolCall],
        tool_name: Option<&str>,
        meta: &serde_json::Value,
    ) -> Result<Message, String> {
        let id = new_id();
        let ts = now();
        let images_json = serde_json::to_string(images).map_err(|e| e.to_string())?;
        let calls_json = serde_json::to_string(tool_calls).map_err(|e| e.to_string())?;
        let meta_json = serde_json::to_string(meta).map_err(|e| e.to_string())?;
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let exists: Option<String> = tx
            .query_row(
                "SELECT title FROM conversations WHERE id = ?1",
                params![conversation_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(existing_title) = exists else {
            return Err("Conversation not found.".into());
        };
        let next_seq: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE conversation_id = ?1",
                params![conversation_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO messages (id, conversation_id, role, content, images, tool_calls, tool_name, meta, created_at, seq)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                conversation_id,
                role,
                content,
                images_json,
                calls_json,
                tool_name,
                meta_json,
                ts,
                next_seq
            ],
        )
        .map_err(|e| e.to_string())?;
        if role == "user" && existing_title == DEFAULT_TITLE {
            let title = make_title(content);
            tx.execute(
                "UPDATE conversations SET title = ?1, updated_at = ?2 WHERE id = ?3",
                params![title, ts, conversation_id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            tx.execute(
                "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
                params![ts, conversation_id],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(Message {
            id,
            conversation_id: conversation_id.to_string(),
            role: role.to_string(),
            content: content.to_string(),
            images: images.to_vec(),
            tool_calls: tool_calls.to_vec(),
            tool_name: tool_name.map(|s| s.to_string()),
            meta: meta.clone(),
            created_at: ts,
        })
    }

    pub fn get_messages(&self, conversation_id: &str) -> Result<Vec<Message>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, conversation_id, role, content, images, tool_calls, tool_name, meta, created_at
                 FROM messages WHERE conversation_id = ?1 ORDER BY seq ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![conversation_id], |row| {
                let images_json: String = row.get(4)?;
                let calls_json: String = row.get(5)?;
                let meta_json: String = row.get(7)?;
                Ok(Message {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    role: row.get(2)?,
                    content: row.get(3)?,
                    images: serde_json::from_str(&images_json).unwrap_or_default(),
                    tool_calls: serde_json::from_str(&calls_json).unwrap_or_default(),
                    tool_name: row.get(6)?,
                    meta: serde_json::from_str(&meta_json).unwrap_or(serde_json::Value::Null),
                    created_at: row.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Delete one message and every message saved after it in a conversation.
    /// Used by "edit and resend" and "regenerate" (mobile and tests): the old
    /// turn is removed before the new run writes its replacement.
    pub fn delete_message_and_after(
        &self,
        conversation_id: &str,
        message_id: &str,
    ) -> Result<usize, String> {
        let conn = self.lock();
        let seq: Option<i64> = conn
            .query_row(
                "SELECT seq FROM messages WHERE id = ?1 AND conversation_id = ?2",
                params![message_id, conversation_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(seq) = seq else {
            return Err("Message not found in this conversation.".into());
        };
        let removed = conn
            .execute(
                "DELETE FROM messages WHERE conversation_id = ?1 AND seq >= ?2",
                params![conversation_id, seq],
            )
            .map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![now(), conversation_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(removed)
    }

    // ------------------------------------------------------------------
    // Memories
    // ------------------------------------------------------------------

    pub fn add_memory(
        &self,
        content: &str,
        category: &str,
        source: &str,
    ) -> Result<Memory, String> {
        let content = content.trim();
        if content.is_empty() {
            return Err("A memory cannot be empty.".into());
        }
        let content: String = content.chars().take(4000).collect();
        let category = normalise_category(category);
        let source = if source.trim().is_empty() {
            "user"
        } else {
            source.trim()
        };
        let id = new_id();
        let ts = now();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO memories (id, content, category, source, pinned, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)",
            params![id, content, category, source, ts],
        )
        .map_err(|e| e.to_string())?;
        Ok(Memory {
            id,
            content,
            category,
            source: source.to_string(),
            pinned: false,
            created_at: ts.clone(),
            updated_at: ts,
        })
    }

    /// Insert a memory unless an equivalent one already exists. Near-duplicates
    /// (same words after normalisation, or word overlap of 80% or more) refresh
    /// the existing memory instead. Returns `(memory, created)`.
    pub fn upsert_memory(
        &self,
        content: &str,
        category: &str,
        source: &str,
    ) -> Result<(Memory, bool), String> {
        let cleaned = content.trim();
        if cleaned.is_empty() {
            return Err("A memory cannot be empty.".into());
        }
        let cleaned: String = cleaned.chars().take(4000).collect();
        let existing = self.list_memories(None, None)?;
        if let Some(found) = existing
            .iter()
            .find(|m| crate::memory::is_duplicate(&m.content, &cleaned))
        {
            let ts = now();
            // Keep the longer wording (new details) unless the memory was pinned
            // or written by the user directly.
            let replacement = if cleaned.chars().count() > found.content.chars().count()
                && !found.pinned
                && found.source != "user"
            {
                Some(cleaned.clone())
            } else {
                None
            };
            let conn = self.lock();
            if let Some(new_content) = &replacement {
                conn.execute(
                    "UPDATE memories SET content = ?1, updated_at = ?2 WHERE id = ?3",
                    params![new_content, ts, found.id],
                )
                .map_err(|e| e.to_string())?;
            } else {
                conn.execute(
                    "UPDATE memories SET updated_at = ?1 WHERE id = ?2",
                    params![ts, found.id],
                )
                .map_err(|e| e.to_string())?;
            }
            let mut merged = found.clone();
            merged.updated_at = ts;
            if let Some(new_content) = replacement {
                merged.content = new_content;
            }
            return Ok((merged, false));
        }
        let created = self.add_memory(&cleaned, category, source)?;
        Ok((created, true))
    }

    pub fn update_memory(
        &self,
        id: &str,
        content: Option<&str>,
        category: Option<&str>,
        pinned: Option<bool>,
    ) -> Result<Memory, String> {
        let current = self
            .get_memory(id)?
            .ok_or_else(|| "Memory not found.".to_string())?;
        let new_content = match content {
            Some(c) => {
                let c = c.trim();
                if c.is_empty() {
                    return Err("A memory cannot be empty.".into());
                }
                c.chars().take(4000).collect::<String>()
            }
            None => current.content.clone(),
        };
        let new_category = category
            .map(normalise_category)
            .unwrap_or_else(|| current.category.clone());
        let new_pinned = pinned.unwrap_or(current.pinned);
        let ts = now();
        let conn = self.lock();
        conn.execute(
            "UPDATE memories SET content = ?1, category = ?2, pinned = ?3, updated_at = ?4 WHERE id = ?5",
            params![new_content, new_category, new_pinned as i64, ts, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(Memory {
            content: new_content,
            category: new_category,
            pinned: new_pinned,
            updated_at: ts,
            ..current
        })
    }

    pub fn delete_memory(&self, id: &str) -> Result<(), String> {
        let conn = self.lock();
        conn.execute("DELETE FROM memories WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_memory(&self, id: &str) -> Result<Option<Memory>, String> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, content, category, source, pinned, created_at, updated_at
             FROM memories WHERE id = ?1",
            params![id],
            map_memory,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn list_memories(
        &self,
        query: Option<&str>,
        category: Option<&str>,
    ) -> Result<Vec<Memory>, String> {
        let query = query.map(str::trim).filter(|q| !q.is_empty());
        let category = category
            .map(str::trim)
            .filter(|c| !c.is_empty() && *c != "all");
        let conn = self.lock();

        let mut memories: Vec<Memory> = if let Some(q) = query {
            let mut results = Vec::new();
            let mut used_fts = false;
            if self.fts_enabled {
                if let Some(fq) = fts_query(q) {
                    if let Ok(mut stmt) = conn.prepare(
                        "SELECT m.id, m.content, m.category, m.source, m.pinned, m.created_at, m.updated_at
                         FROM memories m JOIN memories_fts ON memories_fts.rowid = m.rowid
                         WHERE memories_fts MATCH ?1
                         ORDER BY m.pinned DESC, bm25(memories_fts) LIMIT 200",
                    ) {
                        if let Ok(rows) = stmt.query_map(params![fq], map_memory) {
                            if let Ok(collected) = rows.collect::<Result<Vec<_>, _>>() {
                                results = collected;
                                used_fts = true;
                            }
                        }
                    }
                }
            }
            if !used_fts {
                let pattern = like_pattern(q);
                let mut stmt = conn
                    .prepare(
                        "SELECT id, content, category, source, pinned, created_at, updated_at
                         FROM memories WHERE content LIKE ?1 ESCAPE '\\' OR category LIKE ?1 ESCAPE '\\'
                         ORDER BY pinned DESC, updated_at DESC LIMIT 200",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![pattern], map_memory)
                    .map_err(|e| e.to_string())?;
                results = rows
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?;
            }
            results
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, content, category, source, pinned, created_at, updated_at
                     FROM memories ORDER BY pinned DESC, updated_at DESC LIMIT 500",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt.query_map([], map_memory).map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        };

        if let Some(cat) = category {
            memories.retain(|m| m.category.eq_ignore_ascii_case(cat));
        }
        Ok(memories)
    }

    /// Pick memories for the model context. Relevance scoring (word overlap with
    /// the request, category weight, pinning and recency) ranks every memory;
    /// the best `limit` win. See `memory::score_memory`.
    pub fn memories_for_context(&self, query: &str, limit: usize) -> Vec<Memory> {
        if limit == 0 {
            return Vec::new();
        }
        let all = match self.list_memories(None, None) {
            Ok(memories) => memories,
            Err(_) => return Vec::new(),
        };
        crate::memory::select_for_context(all, query, limit, Utc::now())
    }

    // ------------------------------------------------------------------
    // Actions
    // ------------------------------------------------------------------

    pub fn log_action(
        &self,
        kind: &str,
        summary: &str,
        approved: bool,
        source: &str,
    ) -> Result<ActionRecord, String> {
        let id = new_id();
        let ts = now();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO actions (id, kind, summary, approved, source, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, kind, summary, approved as i64, source, ts],
        )
        .map_err(|e| e.to_string())?;
        Ok(ActionRecord {
            id,
            kind: kind.to_string(),
            summary: summary.to_string(),
            approved,
            source: source.to_string(),
            created_at: ts,
        })
    }

    pub fn list_actions(&self, limit: usize) -> Result<Vec<ActionRecord>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, summary, approved, source, created_at
                 FROM actions ORDER BY created_at DESC, rowid DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(ActionRecord {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    summary: row.get(2)?,
                    approved: row.get::<_, i64>(3)? != 0,
                    source: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    // ------------------------------------------------------------------
    // Diagnostics: application errors and application usage
    // ------------------------------------------------------------------

    /// Record an application error for the Diagnostics page. Keeps the newest
    /// 200 entries so the log stays small.
    pub fn log_error(&self, kind: &str, message: &str) -> Result<(), String> {
        let message: String = message.trim().chars().take(600).collect();
        if message.is_empty() {
            return Ok(());
        }
        let kind: String = if kind.trim().is_empty() {
            "app".into()
        } else {
            kind.trim().chars().take(40).collect()
        };
        let conn = self.lock();
        conn.execute(
            "INSERT INTO error_log (id, kind, message, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![new_id(), kind, message, now()],
        )
        .map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "DELETE FROM error_log WHERE id NOT IN (
               SELECT id FROM error_log ORDER BY created_at DESC, rowid DESC LIMIT ?1
             )",
            params![ERROR_LOG_LIMIT],
        );
        Ok(())
    }

    pub fn recent_errors(&self, limit: usize) -> Result<Vec<ErrorEntry>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, message, created_at FROM error_log
                 ORDER BY created_at DESC, rowid DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 200) as i64], |row| {
                Ok(ErrorEntry {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    message: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Remember that an application was in the foreground. Only the process
    /// name is stored, never window titles.
    pub fn touch_app(&self, app: &str) -> Result<(), String> {
        let app: String = app.trim().chars().take(80).collect();
        if app.is_empty() {
            return Ok(());
        }
        let lower = app.to_lowercase();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO app_usage (app, count, last_seen) VALUES (?1, 1, ?2)
             ON CONFLICT(app) DO UPDATE SET count = count + 1, last_seen = ?2",
            params![lower, now()],
        )
        .map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "DELETE FROM app_usage WHERE app NOT IN (
               SELECT app FROM app_usage ORDER BY count DESC, last_seen DESC LIMIT 100
             )",
            [],
        );
        Ok(())
    }

    pub fn top_apps(&self, limit: usize) -> Result<Vec<AppUsage>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT app, count, last_seen FROM app_usage
                 ORDER BY count DESC, last_seen DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 100) as i64], |row| {
                Ok(AppUsage {
                    app: row.get(0)?,
                    count: row.get::<_, i64>(1)?.max(0) as u32,
                    last_seen: row.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    // ------------------------------------------------------------------
    // Stats, export, clearing
    // ------------------------------------------------------------------

    pub fn stats(&self, data_dir: &Path) -> DataStats {
        let conn = self.lock();
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap_or(0)
        };
        let database_bytes = self
            .path
            .as_ref()
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        DataStats {
            conversations: count("conversations"),
            messages: count("messages"),
            memories: count("memories"),
            actions: count("actions"),
            database_bytes,
            data_dir: data_dir.to_string_lossy().to_string(),
        }
    }

    pub fn export_json(&self, settings: &Settings) -> Result<serde_json::Value, String> {
        let conversations = self.list_conversations()?;
        let mut threads = Vec::new();
        for c in conversations {
            let messages = self.get_messages(&c.id)?;
            let messages: Vec<serde_json::Value> = messages
                .into_iter()
                .map(|m| {
                    let mut v = serde_json::to_value(&m).unwrap_or_default();
                    // Never export stored image pixels.
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert("images".into(), serde_json::Value::Array(vec![]));
                    }
                    v
                })
                .collect();
            threads.push(serde_json::json!({ "conversation": c, "messages": messages }));
        }
        Ok(serde_json::json!({
            "exported_at": now(),
            "app": "Sollstice",
            "version": env!("CARGO_PKG_VERSION"),
            "settings": settings.redacted(),
            "conversations": threads,
            "memories": self.list_memories(None, None)?,
        }))
    }

    /// Delete conversations, messages, memories and actions. Settings stay.
    pub fn clear_all(&self) -> Result<(), String> {
        let conn = self.lock();
        conn.execute_batch(
            "DELETE FROM messages;
             DELETE FROM conversations;
             DELETE FROM memories;
             DELETE FROM actions;
             DELETE FROM error_log;
             DELETE FROM app_usage;",
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn normalise_category(category: &str) -> String {
    let c = category.trim().to_lowercase();
    match c.as_str() {
        "fact" | "preference" | "project" | "contact" | "instruction" | "note" => c,
        _ => "fact".to_string(),
    }
}

fn map_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: row.get(0)?,
        content: row.get(1)?,
        category: row.get(2)?,
        source: row.get(3)?,
        pinned: row.get::<_, i64>(4)? != 0,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_lifecycle_and_title() {
        let db = Database::open_in_memory().unwrap();
        let c = db.create_conversation(None).unwrap();
        assert_eq!(c.title, "New conversation");
        let m = db
            .add_message(
                &c.id,
                "user",
                "  How do I fix this Excel formula?  ",
                &[],
                &[],
                None,
                &serde_json::json!({}),
            )
            .unwrap();
        assert_eq!(m.role, "user");
        let listed = db.list_conversations().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "How do I fix this Excel formula?");
        assert_eq!(listed[0].message_count, 1);

        db.rename_conversation(&c.id, "Excel help").unwrap();
        assert_eq!(
            db.get_conversation(&c.id).unwrap().unwrap().title,
            "Excel help"
        );
        db.add_message(
            &c.id,
            "assistant",
            "Use XLOOKUP.",
            &[],
            &[],
            None,
            &serde_json::json!({}),
        )
        .unwrap();
        let msgs = db.get_messages(&c.id).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[1].content, "Use XLOOKUP.");

        db.delete_conversation(&c.id).unwrap();
        assert!(db.get_messages(&c.id).unwrap().is_empty());
    }

    #[test]
    fn delete_all_conversations_keeps_other_data() {
        let db = Database::open_in_memory().unwrap();
        let a = db.create_conversation(None).unwrap();
        let b = db.create_conversation(Some("Second")).unwrap();
        for c in [&a, &b] {
            db.add_message(
                &c.id,
                "user",
                "hello",
                &[],
                &[],
                None,
                &serde_json::json!({}),
            )
            .unwrap();
        }
        db.add_memory("Remember this", "fact", "user").unwrap();
        db.log_action("click", "Clicked", true, "agent").unwrap();

        db.delete_all_conversations().unwrap();
        assert!(db.list_conversations().unwrap().is_empty());
        assert!(db.get_messages(&a.id).unwrap().is_empty());
        assert!(db.get_messages(&b.id).unwrap().is_empty());
        assert_eq!(db.list_memories(None, None).unwrap().len(), 1);
        assert_eq!(db.list_actions(10).unwrap().len(), 1);
    }

    #[test]
    fn long_titles_are_truncated() {
        let long = "word ".repeat(40);
        let title = make_title(&long);
        assert!(title.chars().count() <= 49);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn memory_crud_and_search() {
        let db = Database::open_in_memory().unwrap();
        let a = db
            .add_memory(
                "I prefer concise answers with short code samples",
                "preference",
                "user",
            )
            .unwrap();
        let b = db
            .add_memory("Project Atlas uses Rust and Tauri", "project", "user")
            .unwrap();
        db.add_memory("My favourite editor is Neovim", "preference", "user")
            .unwrap();

        assert_eq!(db.list_memories(None, None).unwrap().len(), 3);
        let found = db.list_memories(Some("Atlas"), None).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, b.id);
        let found = db.list_memories(Some("concise code"), None).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, a.id);
        assert!(db
            .list_memories(Some("Atlas"), Some("preference"))
            .unwrap()
            .is_empty());
        assert_eq!(db.list_memories(None, Some("preference")).unwrap().len(), 2);

        // Search must tolerate punctuation and wildcard characters.
        let _ = db
            .list_memories(Some("100% \"quoted\" foo_bar?"), None)
            .unwrap();

        let pinned = db.update_memory(&a.id, None, None, Some(true)).unwrap();
        assert!(pinned.pinned);
        db.update_memory(&a.id, Some("I prefer short answers"), None, None)
            .unwrap();
        assert!(db.list_memories(Some("short"), None).unwrap().len() == 1);
        assert!(db.list_memories(Some("concise"), None).unwrap().is_empty());

        db.delete_memory(&a.id).unwrap();
        assert!(db.get_memory(&a.id).unwrap().is_none());
    }

    #[test]
    fn context_picks_pinned_and_relevant() {
        let db = Database::open_in_memory().unwrap();
        let pinned = db
            .add_memory("Always answer in metric units", "preference", "user")
            .unwrap();
        db.update_memory(&pinned.id, None, None, Some(true))
            .unwrap();
        db.add_memory("The deployment runs on port 8080", "project", "user")
            .unwrap();
        for i in 0..10 {
            db.add_memory(&format!("Filler memory number {i}"), "note", "user")
                .unwrap();
        }
        let ctx = db.memories_for_context("Which port does the deployment use?", 6);
        assert!(ctx.iter().any(|m| m.id == pinned.id));
        assert!(ctx.iter().any(|m| m.content.contains("8080")));
        assert!(ctx.len() <= 6);
    }

    #[test]
    fn action_log_export_and_clear() {
        let db = Database::open_in_memory().unwrap();
        let c = db.create_conversation(None).unwrap();
        db.add_message(
            &c.id,
            "user",
            "Hello",
            &["secret-image".into()],
            &[],
            None,
            &serde_json::json!({}),
        )
        .unwrap();
        db.add_memory("Remember this", "fact", "agent").unwrap();
        db.log_action("click", "Clicked at 10, 20", true, "agent")
            .unwrap();
        assert_eq!(db.list_actions(10).unwrap().len(), 1);

        let settings = Settings::default();
        let export = db.export_json(&settings).unwrap();
        let text = serde_json::to_string(&export).unwrap();
        // Speech API keys live in Windows Credential Manager, never in settings
        // or exports.
        assert!(!text.contains("api_key"));
        assert!(!text.contains("secret-image"));
        assert!(text.contains("Remember this"));

        db.clear_all().unwrap();
        let stats = db.stats(Path::new("."));
        assert_eq!(stats.conversations, 0);
        assert_eq!(stats.memories, 0);
        assert_eq!(stats.actions, 0);
    }

    #[test]
    fn upsert_memory_dedupes_and_prefers_detail() {
        let db = Database::open_in_memory().unwrap();
        let (m, created) = db
            .upsert_memory("The user prefers Rust examples", "preference", "auto")
            .unwrap();
        assert!(created);
        let (same, created) = db
            .upsert_memory("the user prefers rust examples!", "preference", "user")
            .unwrap();
        assert!(!created);
        assert_eq!(same.id, m.id);
        assert_eq!(db.list_memories(None, None).unwrap().len(), 1);
        // A longer auto/agent wording replaces an unpinned auto memory.
        let (longer, created) = db
            .upsert_memory(
                "The user really prefers Rust examples",
                "preference",
                "auto",
            )
            .unwrap();
        assert!(
            !created,
            "a close rewording merges into the existing memory"
        );
        assert_eq!(longer.id, m.id);
        assert!(longer.content.contains("really prefers"));
        // A clearly different fact is stored as a new memory.
        let (other, created) = db
            .upsert_memory(
                "The user prefers Rust examples with short explanations and no boilerplate",
                "preference",
                "auto",
            )
            .unwrap();
        assert!(created);
        assert_ne!(other.id, m.id);
        // User-written memories are never overwritten by an upsert.
        let (user_mem, created) = db
            .upsert_memory("The user lives in Berlin", "fact", "user")
            .unwrap();
        assert!(created);
        let (_, created) = db
            .upsert_memory("The user lives in Berlin", "fact", "auto")
            .unwrap();
        assert!(!created);
        assert_eq!(db.get_memory(&user_mem.id).unwrap().unwrap().source, "user");
    }

    #[test]
    fn error_log_and_app_usage_stay_bounded() {
        let db = Database::open_in_memory().unwrap();
        for i in 0..210 {
            db.log_error("tool", &format!("failure {i}")).unwrap();
        }
        let errors = db.recent_errors(500).unwrap();
        assert_eq!(errors.len(), 200, "the log keeps the newest 200 entries");
        assert!(errors[0].message.contains("209"));
        db.touch_app("Code.exe").unwrap();
        db.touch_app("code.exe").unwrap();
        db.touch_app("msedge.exe").unwrap();
        let top = db.top_apps(10).unwrap();
        assert_eq!(top[0].app, "code.exe");
        assert_eq!(top[0].count, 2);
        assert_eq!(top[1].app, "msedge.exe");
        db.clear_all().unwrap();
        assert!(db.recent_errors(10).unwrap().is_empty());
        assert!(db.top_apps(10).unwrap().is_empty());
    }

    #[test]
    fn instruction_category_is_kept() {
        let db = Database::open_in_memory().unwrap();
        let m = db
            .add_memory("Always answer in British English", "instruction", "user")
            .unwrap();
        assert_eq!(m.category, "instruction");
        let m = db
            .add_memory("unknown category", "something-else", "user")
            .unwrap();
        assert_eq!(m.category, "fact");
    }
}

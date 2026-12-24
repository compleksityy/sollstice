//! Shared application state managed by Tauri.

use crate::db::Database;
use crate::models::ModelInfo;
use crate::plugins::PluginManager;
use crate::settings::Settings;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

pub struct RunHandle {
    pub cancel: Arc<AtomicBool>,
    #[allow(dead_code)]
    pub conversation_id: String,
}

pub struct PendingApproval {
    pub run_id: String,
    pub sender: oneshot::Sender<bool>,
}

/// Handle to the active Gemini speech stream so an interruption can stop the
/// network stream and playback immediately.
pub struct TtsHandle {
    pub id: String,
    pub cancel: Arc<AtomicBool>,
}

pub struct AppState {
    pub db: Database,
    pub settings: Mutex<Settings>,
    pub http: reqwest::Client,
    pub data_dir: PathBuf,
    pub runs: Mutex<HashMap<String, RunHandle>>,
    pub approvals: Mutex<HashMap<String, PendingApproval>>,
    pub tts: Mutex<Option<TtsHandle>>,
    /// Last speech output failure reported by the interface or backend, shown
    /// in Diagnostics. Cleared on the next successful spoken utterance.
    pub last_tts_error: Mutex<Option<String>>,
    /// Running plugin processes and MCP connections.
    pub plugins: PluginManager,
    /// Local Whisper speech-to-text engine (warm server + model installer).
    pub stt_engine: crate::stt_engine::SttEngine,
    /// Model capability cache (`/api/show` results) so a multi-step run does
    /// not ask Ollama about the same model on every turn.
    model_cache: Mutex<HashMap<String, (ModelInfo, Instant)>>,
    /// Fingerprint and text of the latest automatic screen observation. In
    /// memory only; never written to disk.
    pub observation: crate::observation::ObservationMemory,
    /// Mobile Access server, paired devices and live stream state.
    pub mobile: Arc<crate::mobile::MobileRuntime>,
    /// Conversation epoch. Sends capture this value, then hold the lock while
    /// they check it, store the user message and register their run. Delete
    /// all chats (and clear all data) hold the same lock while they cancel
    /// runs, bump the epoch and clear the tables, so a send that started
    /// before the delete cannot recreate a conversation afterwards.
    /// Lock order: chat_epoch → runs → approvals.
    pub chat_epoch: Mutex<u64>,
}

impl AppState {
    pub fn new(db: Database, settings: Settings, data_dir: PathBuf, http: reqwest::Client) -> Self {
        let plugins = PluginManager::new(data_dir.clone());
        Self {
            db,
            settings: Mutex::new(settings),
            http,
            data_dir: data_dir.clone(),
            mobile: Arc::new(crate::mobile::MobileRuntime::new(data_dir)),
            plugins,
            stt_engine: crate::stt_engine::SttEngine::new(),
            runs: Mutex::new(HashMap::new()),
            approvals: Mutex::new(HashMap::new()),
            tts: Mutex::new(None),
            last_tts_error: Mutex::new(None),
            model_cache: Mutex::new(HashMap::new()),
            observation: crate::observation::ObservationMemory::new(),
            chat_epoch: Mutex::new(0),
        }
    }

    /// Ask Ollama about a model, reusing a two-minute-old answer when possible.
    pub async fn model_info(&self, url: &str, model: &str) -> Result<ModelInfo, String> {
        let key = format!("{url}|{model}");
        {
            let guard = self.model_cache.lock().unwrap_or_else(|p| p.into_inner());
            if let Some((info, at)) = guard.get(&key) {
                if at.elapsed() < Duration::from_secs(120) {
                    return Ok(info.clone());
                }
            }
        }
        let info = crate::ollama::show_model(&self.http, url, model).await?;
        self.model_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, (info.clone(), Instant::now()));
        Ok(info)
    }

    /// Cancel any running Gemini speech stream.
    pub fn cancel_tts(&self) {
        let mut guard = self.tts.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(handle) = guard.take() {
            handle.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Sanitise, save and install new settings. Returns the saved copy.
    pub fn persist_settings(&self, mut new_settings: Settings) -> Result<Settings, String> {
        new_settings.sanitize();
        new_settings.save(&self.data_dir)?;
        *self.settings.lock().unwrap_or_else(|p| p.into_inner()) = new_settings.clone();
        Ok(new_settings)
    }

    /// Ask a run to stop and deny any approvals it is waiting on.
    pub fn cancel_run(&self, run_id: &str) -> bool {
        let found = match self
            .runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(run_id)
        {
            Some(run) => {
                run.cancel.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        };
        let mut approvals = self.approvals.lock().unwrap_or_else(|p| p.into_inner());
        let keys: Vec<String> = approvals
            .iter()
            .filter(|(_, a)| a.run_id == run_id)
            .map(|(k, _)| k.clone())
            .collect();
        for key in keys {
            if let Some(pending) = approvals.remove(&key) {
                let _ = pending.sender.send(false);
            }
        }
        found
    }

    pub fn cancel_all_runs(&self) {
        let ids: Vec<String> = self
            .runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .keys()
            .cloned()
            .collect();
        for id in ids {
            self.cancel_run(&id);
        }
    }

    /// Stop every child process before the app exits. Safe to call from a
    /// synchronous exit path: the warm speech server is signalled without
    /// waiting for its async task.
    pub fn shutdown_blocking(&self) {
        self.mobile.stop_blocking();
        self.plugins.close_all();
        self.stt_engine.kill_now();
    }

    /// Remember the latest speech output failure for Diagnostics.
    pub fn set_tts_error(&self, message: Option<String>) {
        *self
            .last_tts_error
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = message;
    }

    pub fn tts_error(&self) -> Option<String> {
        self.last_tts_error
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Remove a finished run. A poisoned lock never panics the caller: the
    /// run table only holds cancel flags, so the data is still usable.
    pub fn remove_run(&self, run_id: &str) {
        self.runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(run_id);
    }

    /// Register a pending approval for a run.
    pub fn add_approval(&self, request_id: String, pending: PendingApproval) {
        self.approvals
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(request_id, pending);
    }

    /// Take a pending approval (for example after it timed out or was
    /// cancelled). Returns `None` when another path already resolved it.
    pub fn take_approval(&self, request_id: &str) -> Option<PendingApproval> {
        self.approvals
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(request_id)
    }
}

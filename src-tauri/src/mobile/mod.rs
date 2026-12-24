//! Mobile Access: device pairing, hashed device tokens, the private API used
//! by the Sollstice iPhone companion app and the live screen stream state.
//!
//! The desktop stays the source of truth. Chat runs, the agent, approvals,
//! Ollama, conversation storage and Windows input all go through the same
//! code the desktop UI uses. This module only adds a private, authenticated
//! remote interface in front of them.

pub mod remote;
pub mod server;

use crate::logging;
use crate::settings::{MobileSettings, Settings};
use crate::state::AppState;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicUsize;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Listener, Manager};
use tokio::sync::{broadcast, oneshot};
use uuid::Uuid;

/// How long a pairing code and its QR code stay valid.
pub const PAIRING_TTL_SECS: u64 = 120;
/// A paired device that has not been used for this many days must pair again.
pub const SESSION_EXPIRE_DAYS: i64 = 30;
const MAX_PAIRING_ATTEMPTS: u32 = 10;
const MAX_ACTIVITY: usize = 60;
const EVENT_CHANNEL_CAPACITY: usize = 512;

/// Events the desktop and the agent emit that an authenticated mobile client
/// may receive. Nothing else leaves the desktop over the event socket.
const FORWARDED_EVENTS: [&str; 13] = [
    "chat:turn_start",
    "chat:thinking",
    "chat:delta",
    "chat:tool_start",
    "chat:tool_result",
    "chat:approval",
    "chat:approval_resolved",
    "chat:done",
    "chat:notice",
    "chat:turn_saved",
    "task:update",
    "memory:auto_saved",
    "computer:action",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DeviceRecord {
    id: String,
    name: String,
    platform: String,
    created_at: String,
    last_seen: String,
    /// SHA-256 of the bearer token. The token itself is never written to disk.
    token_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredDevices {
    #[serde(default)]
    devices: Vec<DeviceRecord>,
}

/// Public view of one paired device. It never includes the token or its hash.
#[derive(Debug, Clone, Serialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub created_at: String,
    pub last_seen: String,
    pub connected: bool,
    pub expired: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MobileActivity {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub message: String,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TailscaleInfo {
    /// True when a Tailscale address (100.64.0.0/10 or an IPv6 tailnet IP) is present.
    pub detected: bool,
    pub ip: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenStreamInfo {
    pub id: String,
    pub device_id: String,
    pub device_name: String,
    /// `None` means "the display with the active window".
    pub monitor: Option<usize>,
    pub quality: u8,
    pub max_width: u32,
    pub fps: u32,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MobileStatus {
    pub enabled: bool,
    pub running: bool,
    pub bind_mode: String,
    pub bind_addr_setting: String,
    pub port: u16,
    /// Actual listening address, for example `100.64.0.12:48321`.
    pub address: Option<String>,
    pub last_error: Option<String>,
    pub started_at: Option<String>,
    pub tailscale: TailscaleInfo,
    pub devices: Vec<DeviceInfo>,
    pub activity: Vec<MobileActivity>,
    pub pairing_active: bool,
    pub pairing_expires_in_secs: u64,
    pub screen_streams: Vec<ScreenStreamInfo>,
    pub connected_clients: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct PairingInfo {
    pub code: String,
    /// `sollstice://pair?host=…&port=…&code=…&v=1` — the QR code content.
    pub uri: String,
    pub qr_svg: String,
    pub host: String,
    pub port: u16,
    pub expires_at: String,
    pub expires_in_secs: u64,
    pub server_name: String,
}

#[derive(Debug, Clone)]
struct PairingSession {
    info: PairingInfo,
    expires_at_unix: i64,
    attempts: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PairResult {
    pub device_id: String,
    pub token: String,
    pub device_name: String,
    pub desktop_name: String,
}

struct Inner {
    devices: Vec<DeviceRecord>,
    pairing: Option<PairingSession>,
    activity: VecDeque<MobileActivity>,
    running: bool,
    bind: Option<SocketAddr>,
    stop: Option<oneshot::Sender<()>>,
    started_at: Option<String>,
    last_error: Option<String>,
}

/// Shared Mobile Access state. Lives in `AppState` for the whole app lifetime.
pub struct MobileRuntime {
    data_dir: PathBuf,
    inner: Mutex<Inner>,
    /// Agent events forwarded to authenticated mobile clients.
    pub(crate) events: broadcast::Sender<Value>,
    /// Closing live sockets: a device id on revoke, `*` for every socket.
    pub(crate) kick: broadcast::Sender<String>,
    /// Server shutdown signal for socket tasks.
    pub(crate) shutdown: broadcast::Sender<()>,
    /// Live event/screen sockets per device id.
    pub(crate) connections: Mutex<HashMap<String, usize>>,
    /// Active screen streams (in memory only, never stored).
    pub(crate) screen_streams: Mutex<HashMap<String, ScreenStreamInfo>>,
    /// AI runs started from mobile: run id → device id. Used so a device can
    /// only cancel or approve its own runs and a revoke stops them.
    pub(crate) run_owners: Mutex<HashMap<String, String>>,
    /// Number of screen frames sent since start, for diagnostics/tests.
    pub(crate) frames_sent: AtomicUsize,
}

impl MobileRuntime {
    pub fn new(data_dir: PathBuf) -> Self {
        let devices = load_devices(&data_dir);
        let (events, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        let (kick, _) = broadcast::channel(32);
        let (shutdown, _) = broadcast::channel(8);
        Self {
            data_dir,
            inner: Mutex::new(Inner {
                devices,
                pairing: None,
                activity: VecDeque::new(),
                running: false,
                bind: None,
                stop: None,
                started_at: None,
                last_error: None,
            }),
            events,
            kick,
            shutdown,
            connections: Mutex::new(HashMap::new()),
            screen_streams: Mutex::new(HashMap::new()),
            run_owners: Mutex::new(HashMap::new()),
            frames_sent: AtomicUsize::new(0),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn save_devices(&self) -> Result<(), String> {
        let stored = StoredDevices {
            devices: self.lock().devices.clone(),
        };
        save_devices(&self.data_dir, &stored)
    }

    pub(crate) fn record_activity(
        &self,
        device_id: Option<&str>,
        device_name: Option<&str>,
        kind: &str,
        message: &str,
    ) {
        let entry = MobileActivity {
            id: Uuid::new_v4().to_string(),
            at: now_iso(),
            kind: kind.to_string(),
            message: message.to_string(),
            device_id: device_id.map(str::to_string),
            device_name: device_name.map(str::to_string),
        };
        {
            let mut inner = self.lock();
            inner.activity.push_front(entry);
            inner.activity.truncate(MAX_ACTIVITY);
        }
        if kind == "error" {
            logging::warn("mobile", message);
        } else {
            logging::info("mobile", message);
        }
    }

    pub fn status(&self, settings: &Settings) -> MobileStatus {
        let tailscale = tailscale_info(false);
        let (running, bind, last_error, started_at, pairing_left, activity) = {
            let inner = self.lock();
            let pairing_left = inner
                .pairing
                .as_ref()
                .map(|p| (p.expires_at_unix - now_unix()).max(0) as u64)
                .unwrap_or(0);
            (
                inner.running,
                inner.bind,
                inner.last_error.clone(),
                inner.started_at.clone(),
                pairing_left,
                inner.activity.iter().cloned().collect::<Vec<_>>(),
            )
        };
        let devices = {
            let inner = self.lock();
            let conns = self.connections.lock().unwrap_or_else(|p| p.into_inner());
            inner
                .devices
                .iter()
                .map(|d| DeviceInfo {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    platform: d.platform.clone(),
                    created_at: d.created_at.clone(),
                    last_seen: d.last_seen.clone(),
                    connected: conns.get(&d.id).copied().unwrap_or(0) > 0,
                    expired: is_expired(&d.last_seen),
                })
                .collect()
        };
        let screen_streams = self
            .screen_streams
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .values()
            .cloned()
            .collect();
        let connected_clients = self
            .connections
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .values()
            .sum();
        MobileStatus {
            enabled: settings.mobile.enabled,
            running,
            bind_mode: settings.mobile.bind_mode.clone(),
            bind_addr_setting: settings.mobile.bind_addr.clone(),
            port: settings.mobile.port,
            address: bind.map(|a| a.to_string()),
            last_error,
            started_at,
            tailscale,
            devices,
            activity,
            pairing_active: pairing_left > 0,
            pairing_expires_in_secs: pairing_left,
            screen_streams,
            connected_clients,
        }
    }

    // ------------------------------------------------------------------
    // Pairing, authentication and revocation
    // ------------------------------------------------------------------

    fn store_pairing(&self, info: PairingInfo) -> Result<(), (u16, String)> {
        let mut inner = self.lock();
        if !inner.running {
            return Err((
                409,
                "Mobile Access is not running. Turn it on and save settings first.".into(),
            ));
        }
        let expires_at_unix = now_unix() + info.expires_in_secs as i64;
        inner.pairing = Some(PairingSession {
            info,
            expires_at_unix,
            attempts: 0,
        });
        Ok(())
    }

    /// Complete pairing with a one-time code. The code is consumed on success
    /// and after too many wrong attempts.
    pub(crate) fn pair_device(
        &self,
        code: &str,
        name: &str,
        platform: &str,
    ) -> Result<PairResult, (u16, String)> {
        let code = code.trim();
        let mut inner = self.lock();
        let Some(session) = inner.pairing.as_mut() else {
            return Err((
                400,
                "This pairing code has expired or was already used. Generate a new QR code on the PC."
                    .into(),
            ));
        };
        if now_unix() > session.expires_at_unix {
            inner.pairing = None;
            return Err((
                400,
                "This pairing code has expired. Generate a new QR code on the PC.".into(),
            ));
        }
        if session.attempts >= MAX_PAIRING_ATTEMPTS {
            inner.pairing = None;
            return Err((
                429,
                "Too many incorrect pairing attempts. Generate a new QR code on the PC.".into(),
            ));
        }
        if !constant_time_eq(session.info.code.as_bytes(), code.as_bytes()) {
            session.attempts += 1;
            let exhausted = session.attempts >= MAX_PAIRING_ATTEMPTS;
            if exhausted {
                inner.pairing = None;
            }
            drop(inner);
            logging::warn("mobile", "Rejected an incorrect pairing code");
            return Err(if exhausted {
                (
                    429,
                    "Too many incorrect pairing attempts. Generate a new QR code on the PC.".into(),
                )
            } else {
                (
                    401,
                    "That pairing code is not correct. Scan the QR code on the PC again.".into(),
                )
            });
        }
        // Single use: consume the code before creating the device.
        inner.pairing = None;
        let device_name = clean_device_name(name);
        let platform = clean_platform(platform);
        let id = Uuid::new_v4().to_string();
        let token = random_token();
        let token_hash = hash_token(&token);
        let now = now_iso();
        let device = DeviceRecord {
            id: id.clone(),
            name: device_name.clone(),
            platform,
            created_at: now.clone(),
            last_seen: now,
            token_hash,
        };
        inner.devices.push(device);
        drop(inner);
        if let Err(e) = self.save_devices() {
            logging::warn("mobile", format!("Could not save paired devices: {e}"));
        }
        self.record_activity(
            Some(&id),
            Some(&device_name),
            "pair",
            &format!("Paired new device: {device_name}"),
        );
        logging::info("mobile", format!("New device paired: {device_name}"));
        Ok(PairResult {
            device_id: id,
            token,
            device_name,
            desktop_name: computer_name(),
        })
    }

    /// Check a bearer token. Revoked devices and expired sessions are refused.
    pub(crate) fn authenticate(&self, token: &str) -> Result<DeviceRecord, (u16, String)> {
        if token.len() < 20 || token.len() > 160 {
            return Err((
                401,
                "Invalid device token. Pair this iPhone again from Sollstice Desktop.".into(),
            ));
        }
        let hash = hash_token(token);
        let mut inner = self.lock();
        let Some(idx) = inner
            .devices
            .iter()
            .position(|d| constant_time_eq(d.token_hash.as_bytes(), hash.as_bytes()))
        else {
            return Err((
                401,
                "This device is not paired or was revoked. Pair it again from Sollstice Desktop → Settings → Mobile Access."
                    .into(),
            ));
        };
        if is_expired(&inner.devices[idx].last_seen) {
            let expired = inner.devices.remove(idx);
            drop(inner);
            let _ = self.save_devices();
            self.record_activity(
                Some(&expired.id),
                Some(&expired.name),
                "session",
                &format!(
                    "Session expired for {} after {SESSION_EXPIRE_DAYS} days; pairing removed",
                    expired.name
                ),
            );
            return Err((
                401,
                "This device session expired. Pair this iPhone again from Sollstice Desktop."
                    .into(),
            ));
        }
        // Write the activity file at most every 30 seconds per use, not on
        // every screen frame or pointer move.
        let stale = chrono::DateTime::parse_from_rfc3339(&inner.devices[idx].last_seen)
            .map(|dt| {
                chrono::Utc::now()
                    .signed_duration_since(dt.with_timezone(&chrono::Utc))
                    .num_seconds()
                    > 30
            })
            .unwrap_or(true);
        if stale {
            inner.devices[idx].last_seen = now_iso();
        }
        let device = inner.devices[idx].clone();
        drop(inner);
        if stale {
            let _ = self.save_devices();
        }
        Ok(device)
    }

    fn remove_device(&self, device_id: &str) -> Result<DeviceRecord, String> {
        let removed = {
            let mut inner = self.lock();
            let idx = inner
                .devices
                .iter()
                .position(|d| d.id == device_id)
                .ok_or_else(|| "This device is no longer paired.".to_string())?;
            inner.devices.remove(idx)
        };
        self.save_devices()?;
        Ok(removed)
    }

    // ------------------------------------------------------------------
    // Live connections, screen streams and run ownership
    // ------------------------------------------------------------------

    pub(crate) fn connection_opened(&self, app: &AppHandle, device: &DeviceRecord) {
        let count = {
            let mut conns = self.connections.lock().unwrap_or_else(|p| p.into_inner());
            let entry = conns.entry(device.id.clone()).or_insert(0);
            *entry += 1;
            *entry
        };
        if count == 1 {
            self.record_activity(
                Some(&device.id),
                Some(&device.name),
                "connected",
                &format!("{} connected", device.name),
            );
        }
        let _ = app.emit("mobile:updated", json!({"reason": "connection"}));
    }

    pub(crate) fn connection_closed(&self, app: &AppHandle, device: &DeviceRecord) {
        let count = {
            let mut conns = self.connections.lock().unwrap_or_else(|p| p.into_inner());
            match conns.get_mut(&device.id) {
                Some(entry) if *entry > 1 => {
                    *entry -= 1;
                    *entry
                }
                Some(_) => {
                    conns.remove(&device.id);
                    0
                }
                None => 0,
            }
        };
        if count == 0 {
            self.record_activity(
                Some(&device.id),
                Some(&device.name),
                "disconnected",
                &format!("{} disconnected", device.name),
            );
        }
        let _ = app.emit("mobile:updated", json!({"reason": "connection"}));
    }

    pub(crate) fn screen_stream_start(&self, app: &AppHandle, info: ScreenStreamInfo) {
        self.screen_streams
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(info.id.clone(), info.clone());
        let target = match info.monitor {
            Some(index) => format!("monitor {}", index + 1),
            None => "the active display".to_string(),
        };
        self.record_activity(
            Some(&info.device_id),
            Some(&info.device_name),
            "screen",
            &format!(
                "{} started viewing {} ({} fps, quality {})",
                info.device_name, target, info.fps, info.quality
            ),
        );
        let _ = app.emit("mobile:updated", json!({"reason": "screen"}));
    }

    pub(crate) fn screen_stream_stop(&self, app: &AppHandle, id: &str) -> Option<ScreenStreamInfo> {
        let removed = self
            .screen_streams
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
        if let Some(info) = &removed {
            self.record_activity(
                Some(&info.device_id),
                Some(&info.device_name),
                "screen",
                &format!("{} stopped viewing the screen", info.device_name),
            );
            let _ = app.emit("mobile:updated", json!({"reason": "screen"}));
        }
        removed
    }

    pub(crate) fn track_run(&self, run_id: &str, device_id: &str) {
        self.run_owners
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(run_id.to_string(), device_id.to_string());
    }

    pub(crate) fn untrack_run(&self, run_id: &str) {
        self.run_owners
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(run_id);
    }

    pub(crate) fn run_owner(&self, run_id: &str) -> Option<String> {
        self.run_owners
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(run_id)
            .cloned()
    }

    pub(crate) fn broadcast_event(&self, event: &str, payload: Value) {
        let msg = json!({"event": event, "payload": payload, "at": now_iso()});
        let _ = self.events.send(msg);
    }

    pub(crate) fn take_pairing(&self) -> bool {
        self.lock().pairing.take().is_some()
    }

    pub(crate) fn running(&self) -> bool {
        self.lock().running
    }

    pub(crate) fn mark_stopped(&self, error: Option<String>) {
        let mut inner = self.lock();
        if inner.running {
            inner.running = false;
            inner.bind = None;
            inner.stop = None;
            if let Some(message) = error {
                inner.last_error = Some(message);
            }
        }
    }

    fn stop_inner(&self) -> bool {
        let (was_running, stop) = {
            let mut inner = self.lock();
            let was = inner.running;
            inner.running = false;
            inner.bind = None;
            inner.pairing = None;
            (was, inner.stop.take())
        };
        let _ = self.kick.send("*".to_string());
        let _ = self.shutdown.send(());
        if let Some(tx) = stop {
            let _ = tx.send(());
        }
        self.screen_streams
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        was_running
    }

    /// Stop the listener synchronously (app exit path). No events are emitted.
    pub fn stop_blocking(&self) {
        self.stop_inner();
    }
}

// ---------------------------------------------------------------------------
// Server lifecycle and Tauri glue
// ---------------------------------------------------------------------------

fn emit_updated(app: &AppHandle, reason: &str) {
    let _ = app.emit("mobile:updated", json!({"reason": reason, "at": now_iso()}));
}

/// Start the private API on the configured Tailscale (or local/private) address.
pub fn start_server(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let runtime = state.mobile.clone();
    let settings = state.settings();
    let was_running = runtime.stop_inner();
    if was_running {
        // Give the old listener a moment to release the port on a rebind.
        std::thread::sleep(Duration::from_millis(90));
    }
    let started: Result<(SocketAddr, oneshot::Sender<()>), String> = (|| {
        let ip = resolve_bind(&settings.mobile)?;
        let addr = SocketAddr::new(ip, settings.mobile.port);
        let listener = std::net::TcpListener::bind(addr).map_err(|e| {
            format!(
                "Could not listen on {addr}: {e}. Is port {} already in use?",
                settings.mobile.port
            )
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Could not prepare the Mobile Access listener: {e}"))?;
        let (stop_tx, stop_rx) = oneshot::channel();
        let ctx = server::MobileCtx {
            app: app.clone(),
            runtime: runtime.clone(),
        };
        let router = server::router(ctx);
        let rt = runtime.clone();
        let app_task = app.clone();
        tauri::async_runtime::spawn(async move {
            let served = async {
                let listener = tokio::net::TcpListener::from_std(listener)
                    .map_err(|e| format!("Mobile Access listener failed: {e}"))?;
                axum::serve(listener, router.into_make_service())
                    .with_graceful_shutdown(async {
                        let _ = stop_rx.await;
                    })
                    .await
                    .map_err(|e| format!("Mobile Access server stopped: {e}"))
            };
            if let Err(e) = served.await {
                rt.mark_stopped(Some(e.clone()));
                logging::error("mobile", e);
                emit_updated(&app_task, "server_stopped");
            }
        });
        Ok((addr, stop_tx))
    })();

    match started {
        Ok((addr, stop_tx)) => {
            {
                let mut inner = runtime.lock();
                inner.running = true;
                inner.bind = Some(addr);
                inner.stop = Some(stop_tx);
                inner.started_at = Some(now_iso());
                inner.last_error = None;
            }
            runtime.record_activity(
                None,
                None,
                "server",
                &format!("Mobile Access listening on {addr}"),
            );
            emit_updated(app, "started");
            Ok(())
        }
        Err(e) => {
            {
                let mut inner = runtime.lock();
                inner.running = false;
                inner.bind = None;
                inner.stop = None;
                inner.last_error = Some(e.clone());
            }
            logging::warn("mobile", format!("Mobile Access did not start: {e}"));
            emit_updated(app, "start_failed");
            Err(e)
        }
    }
}

fn stop_server(app: &AppHandle, reason: &str) -> bool {
    let state = app.state::<AppState>();
    let runtime = state.mobile.clone();
    let was_running = runtime.stop_inner();
    if was_running {
        runtime.record_activity(
            None,
            None,
            "server",
            &format!("Mobile Access stopped ({reason})"),
        );
        emit_updated(app, "stopped");
    }
    was_running
}

/// Apply Mobile Access settings after they are saved. Starts, stops or
/// rebinds the listener only when the mobile settings actually changed.
pub fn apply_settings(app: &AppHandle, old: &MobileSettings, new: &MobileSettings) {
    let same = old.enabled == new.enabled
        && old.port == new.port
        && old.bind_mode == new.bind_mode
        && old.bind_addr.trim() == new.bind_addr.trim();
    if same && new.enabled {
        return;
    }
    if !new.enabled {
        stop_server(app, "turned off");
        return;
    }
    let state = app.state::<AppState>();
    if state.mobile.running() && same {
        return;
    }
    if let Err(e) = start_server(app) {
        logging::warn("mobile", format!("Mobile Access could not start: {e}"));
    }
}

/// Register event forwarding and start the listener when it is enabled.
pub fn init(app: &AppHandle) {
    let state = app.state::<AppState>();
    let runtime = state.mobile.clone();
    for name in FORWARDED_EVENTS {
        let rt = runtime.clone();
        app.listen(name, move |event| {
            let payload = serde_json::from_str::<Value>(event.payload())
                .unwrap_or_else(|_| Value::String(event.payload().to_string()));
            if name == "chat:done" {
                if let Some(run_id) = payload.get("run_id").and_then(Value::as_str) {
                    rt.untrack_run(run_id);
                }
                let conversation_id = payload
                    .get("conversation_id")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Some(id) = conversation_id {
                    rt.broadcast_event("conversations:changed", json!({"conversation_id": id}));
                }
            }
            rt.broadcast_event(name, payload);
        });
    }
    // Tell connected phones when the desktop starts a turn or saves a turn so
    // they can refresh the shared conversation history.
    let rt = runtime.clone();
    app.listen("chat:turn_saved", move |event| {
        let payload = serde_json::from_str::<Value>(event.payload()).unwrap_or(Value::Null);
        rt.broadcast_event("conversations:changed", payload);
    });
    let settings = state.settings();
    if settings.mobile.enabled {
        if let Err(e) = start_server(app) {
            logging::warn(
                "mobile",
                format!("Mobile Access is enabled but did not start: {e}"),
            );
        }
    } else {
        logging::info("mobile", "Mobile Access is off");
    }
}

/// Cancel every active AI run when the user takes manual control on the phone,
/// so the agent and the user never send mouse/keyboard input at the same time.
pub(crate) fn manual_override(app: &AppHandle, device: &DeviceRecord) -> usize {
    let state = app.state::<AppState>();
    let runtime = state.mobile.clone();
    let active: Vec<String> = state
        .runs
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .keys()
        .cloned()
        .collect();
    if active.is_empty() {
        return 0;
    }
    state.cancel_all_runs();
    for run_id in &active {
        runtime.untrack_run(run_id);
    }
    runtime.record_activity(
        Some(&device.id),
        Some(&device.name),
        "control",
        &format!(
            "{} took manual control; stopped {} running AI task(s)",
            device.name,
            active.len()
        ),
    );
    runtime.broadcast_event(
        "mobile:manual_control",
        json!({"by": device.name, "cancelled_runs": active.len()}),
    );
    active.len()
}

fn cancel_runs_for_device(app: &AppHandle, device_id: &str) {
    let state = app.state::<AppState>();
    let runtime = state.mobile.clone();
    let run_ids: Vec<String> = runtime
        .run_owners
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(_, owner)| owner.as_str() == device_id)
        .map(|(run_id, _)| run_id.clone())
        .collect();
    for run_id in run_ids {
        state.cancel_run(&run_id);
        runtime.untrack_run(&run_id);
    }
}

#[tauri::command]
pub fn mobile_status(app: AppHandle) -> MobileStatus {
    let state = app.state::<AppState>();
    state.mobile.status(&state.settings())
}

#[tauri::command]
pub fn mobile_pairing_begin(app: AppHandle) -> Result<PairingInfo, String> {
    let state = app.state::<AppState>();
    let settings = state.settings();
    if !settings.mobile.enabled {
        return Err(
            "Mobile Access is turned off. Turn it on and save settings before pairing.".into(),
        );
    }
    let runtime = state.mobile.clone();
    if !runtime.running() {
        start_server(&app)?;
    }
    let addr = runtime
        .lock()
        .bind
        .ok_or_else(|| "Mobile Access is not listening yet. Try again in a moment.".to_string())?;
    let info = new_pairing_info(&addr.ip().to_string(), addr.port(), &computer_name())?;
    runtime.store_pairing(info.clone()).map_err(|(_, m)| m)?;
    runtime.record_activity(
        None,
        None,
        "pairing",
        &format!(
            "Pairing code created for {} (expires in {} seconds)",
            addr, PAIRING_TTL_SECS
        ),
    );
    emit_updated(&app, "pairing");
    Ok(info)
}

#[tauri::command]
pub fn mobile_pairing_cancel(app: AppHandle) -> MobileStatus {
    let state = app.state::<AppState>();
    let runtime = state.mobile.clone();
    if runtime.take_pairing() {
        runtime.record_activity(None, None, "pairing", "Pairing code cancelled");
        emit_updated(&app, "pairing");
    }
    runtime.status(&state.settings())
}

#[tauri::command]
pub fn mobile_device_revoke(app: AppHandle, device_id: String) -> Result<MobileStatus, String> {
    let state = app.state::<AppState>();
    let runtime = state.mobile.clone();
    let removed = runtime.remove_device(&device_id)?;
    let _ = runtime.kick.send(removed.id.clone());
    cancel_runs_for_device(&app, &removed.id);
    runtime.record_activity(
        Some(&removed.id),
        Some(&removed.name),
        "revoke",
        &format!("Revoked {} — its access ends immediately", removed.name),
    );
    emit_updated(&app, "revoked");
    Ok(runtime.status(&state.settings()))
}

#[tauri::command]
pub fn mobile_disconnect_all(app: AppHandle) -> Result<MobileStatus, String> {
    let state = app.state::<AppState>();
    let runtime = state.mobile.clone();
    let _ = runtime.kick.send("*".to_string());
    runtime.record_activity(
        None,
        None,
        "disconnect",
        "Disconnected all mobile connections (paired devices can reconnect until revoked)",
    );
    emit_updated(&app, "disconnected");
    Ok(runtime.status(&state.settings()))
}

// ---------------------------------------------------------------------------
// Pairing helpers, binding and Tailscale detection
// ---------------------------------------------------------------------------

pub(crate) fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Windows PC".to_string())
}

fn clean_device_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(60)
        .collect();
    if cleaned.is_empty() {
        "iPhone".to_string()
    } else {
        cleaned
    }
}

fn clean_platform(platform: &str) -> String {
    let cleaned: String = platform
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(20)
        .collect();
    if cleaned.is_empty() {
        "ios".to_string()
    } else {
        cleaned
    }
}

fn new_pairing_info(host: &str, port: u16, server_name: &str) -> Result<PairingInfo, String> {
    let code = random_code();
    let uri = format!("sollstice://pair?host={host}&port={port}&code={code}&v=1");
    let qr = qrcode::QrCode::with_error_correction_level(uri.as_bytes(), qrcode::EcLevel::M)
        .map_err(|e| format!("Could not build the pairing QR code: {e}"))?;
    let qr_svg = qr
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(260, 260)
        .quiet_zone(true)
        .build();
    let expires_at_unix = now_unix() + PAIRING_TTL_SECS as i64;
    Ok(PairingInfo {
        code,
        uri,
        qr_svg,
        host: host.to_string(),
        port,
        expires_at: unix_to_iso(expires_at_unix),
        expires_in_secs: PAIRING_TTL_SECS,
        server_name: server_name.to_string(),
    })
}

fn random_code() -> String {
    let bytes = *Uuid::new_v4().as_bytes();
    let mut value: u32 = 0;
    for b in &bytes[..8] {
        value = value.wrapping_mul(10).wrapping_add((b % 10) as u32);
    }
    format!("{value:08}")
}

fn random_token() -> String {
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(a.as_bytes());
    bytes[16..].copy_from_slice(b.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

pub(crate) fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn unix_to_iso(ts: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_else(now_iso)
}

fn is_expired(last_seen: &str) -> bool {
    match chrono::DateTime::parse_from_rfc3339(last_seen) {
        Ok(dt) => {
            chrono::Utc::now()
                .signed_duration_since(dt.with_timezone(&chrono::Utc))
                .num_days()
                >= SESSION_EXPIRE_DAYS
        }
        Err(_) => true,
    }
}

fn device_file(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("mobile.json")
}

fn load_devices(data_dir: &std::path::Path) -> Vec<DeviceRecord> {
    let path = device_file(data_dir);
    match std::fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<StoredDevices>(&raw) {
            Ok(stored) => stored.devices,
            Err(e) => {
                logging::warn(
                    "mobile",
                    format!("mobile.json is invalid; no paired devices were loaded: {e}"),
                );
                Vec::new()
            }
        },
        Err(_) => Vec::new(),
    }
}

fn save_devices(data_dir: &std::path::Path, stored: &StoredDevices) -> Result<(), String> {
    std::fs::create_dir_all(data_dir)
        .map_err(|e| format!("Could not create the app data folder: {e}"))?;
    let path = device_file(data_dir);
    let tmp = data_dir.join("mobile.json.tmp");
    let json = serde_json::to_vec_pretty(stored).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| format!("Could not write mobile.json: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Could not save mobile.json: {e}"))
}

fn is_tailscale_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 100 && (64..=127).contains(&o[1])
}

/// Only loopback, RFC1918, link-local, CGNAT/Tailscale and IPv6 ULA/link-local
/// addresses may be used. A public address is always refused.
pub(crate) fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || is_tailscale_v4(v4)
        }
        IpAddr::V6(v6) => {
            let seg = v6.segments();
            v6.is_loopback() || (seg[0] & 0xfe00) == 0xfc00 || (seg[0] & 0xffc0) == 0xfe80
        }
    }
}

fn run_capture(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let program = program.to_string();
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    std::thread::spawn(move || {
        let mut cmd = Command::new(&program);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let output = cmd.output();
        let result = match output {
            Ok(out) if out.status.success() => {
                Some(String::from_utf8_lossy(&out.stdout).to_string())
            }
            _ => None,
        };
        let _ = tx.send(result);
    });
    rx.recv_timeout(timeout).ok().flatten()
}

fn probe_tailscale() -> TailscaleInfo {
    let cli_paths = [
        r"C:\Program Files\Tailscale\tailscale.exe",
        r"C:\Program Files (x86)\Tailscale\tailscale.exe",
    ];
    let mut installed = cli_paths.iter().any(|p| std::path::Path::new(p).exists());
    let mut candidates: Vec<&str> = vec!["tailscale"];
    candidates.extend(cli_paths);
    for program in candidates {
        if let Some(out) = run_capture(program, &["ip", "-4"], Duration::from_secs(3)) {
            installed = true;
            for line in out.lines() {
                if let Ok(ip) = line.trim().parse::<IpAddr>() {
                    if !ip.is_loopback() {
                        return TailscaleInfo {
                            detected: true,
                            ip: Some(ip.to_string()),
                            note: "Tailscale address found. The iPhone must be signed in to the same tailnet."
                                .to_string(),
                        };
                    }
                }
            }
        }
    }
    // Fallback: a Tailscale adapter address in 100.64.0.0/10 without the CLI.
    if let Some(out) = run_capture(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue | Where-Object { $_.IPAddress -like '100.*' } | Select-Object -First 1 -ExpandProperty IPAddress)",
        ],
        Duration::from_secs(4),
    ) {
        for line in out.lines() {
            if let Ok(ip) = line.trim().parse::<Ipv4Addr>() {
                if is_tailscale_v4(ip) {
                    return TailscaleInfo {
                        detected: true,
                        ip: Some(ip.to_string()),
                        note: "Tailscale adapter address found (100.64.0.0/10). The iPhone must be signed in to the same tailnet."
                            .to_string(),
                    };
                }
            }
        }
    }
    if installed {
        TailscaleInfo {
            detected: false,
            ip: None,
            note: "Tailscale is installed but has no address yet. Open Tailscale on the PC, sign in and connect, then start Mobile Access again."
                .to_string(),
        }
    } else {
        TailscaleInfo {
            detected: false,
            ip: None,
            note: "Tailscale is not installed on this PC. Install Tailscale on the PC and the iPhone, sign in to the same tailnet, then start Mobile Access again. For a local-only test, choose Localhost or Custom."
                .to_string(),
        }
    }
}

fn tailscale_info(fresh: bool) -> TailscaleInfo {
    static CACHE: OnceLock<Mutex<Option<(Instant, TailscaleInfo)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if !fresh {
        let guard = cache.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, info)) = guard.as_ref() {
            if at.elapsed() < Duration::from_secs(8) {
                return info.clone();
            }
        }
    }
    let info = probe_tailscale();
    *cache.lock().unwrap_or_else(|p| p.into_inner()) = Some((Instant::now(), info.clone()));
    info
}

pub(crate) fn resolve_bind(settings: &MobileSettings) -> Result<IpAddr, String> {
    match settings.bind_mode.as_str() {
        "localhost" => Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)),
        "custom" => {
            let raw = settings.bind_addr.trim();
            if raw.is_empty() {
                return Err(
                    "Enter a private IP address for Mobile Access (for example 100.x.x.x or 192.168.x.x)."
                        .into(),
                );
            }
            let ip: IpAddr = raw
                .parse()
                .map_err(|_| format!("`{raw}` is not a valid IP address."))?;
            if !is_private_ip(ip) {
                return Err(
                    "Mobile Access refuses public IP addresses. Use the Tailscale address (100.64.0.0/10) or a private LAN address."
                        .into(),
                );
            }
            Ok(ip)
        }
        _ => {
            let info = tailscale_info(true);
            if let Some(ip) = info.ip.as_deref().and_then(|s| s.parse::<IpAddr>().ok()) {
                if is_private_ip(ip) {
                    return Ok(ip);
                }
            }
            Err(info.note)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sollstice-mobile-{tag}-{}-{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn tokens_are_hashed_and_compared_safely() {
        let token = random_token();
        assert!(token.len() >= 40);
        let hash = hash_token(&token);
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(hash, hash_token("another-token-value-1234567890"));
        assert!(constant_time_eq(b"same", b"same"));
        assert!(!constant_time_eq(b"same", b"samf"));
        assert!(!constant_time_eq(b"short", b"longer"));
        let code = random_code();
        assert_eq!(code.len(), 8);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn pairing_qr_contains_the_expected_uri() {
        let info = new_pairing_info("100.64.0.12", 48321, "Dane-PC").unwrap();
        assert_eq!(
            info.uri,
            format!(
                "sollstice://pair?host=100.64.0.12&port=48321&code={}&v=1",
                info.code
            )
        );
        assert!(info.qr_svg.contains("<svg"));
        assert_eq!(info.expires_in_secs, PAIRING_TTL_SECS);
        assert_eq!(info.server_name, "Dane-PC");
    }

    #[test]
    fn pairing_is_single_use_and_revocation_is_immediate() {
        let dir = temp_dir("pair");
        let rt = MobileRuntime::new(dir.clone());
        rt.lock().running = true;
        let info = new_pairing_info("100.64.0.5", 48321, "Test PC").unwrap();
        let code = info.code.clone();
        rt.store_pairing(info).unwrap();

        let wrong = if code == "00000000" {
            "11111111"
        } else {
            "00000000"
        };
        assert_eq!(rt.pair_device(wrong, "iPhone", "ios").unwrap_err().0, 401);

        let paired = rt.pair_device(&code, "  Dane's iPhone  ", "ios").unwrap();
        assert_eq!(paired.device_name, "Dane's iPhone");
        assert_eq!(paired.desktop_name, computer_name());
        assert!(rt.pair_device(&code, "Second", "ios").is_err());
        assert!(rt.pair_device(&code, "Third", "ios").is_err());

        let stored = std::fs::read_to_string(dir.join("mobile.json")).unwrap();
        assert!(stored.contains("token_hash"));
        assert!(
            !stored.contains(&paired.token),
            "plaintext token must never be written to disk"
        );

        let device = rt.authenticate(&paired.token).unwrap();
        assert_eq!(device.id, paired.device_id);
        assert!(rt
            .authenticate("not-a-real-token-but-long-enough-123456")
            .is_err());
        assert!(rt.authenticate(&paired.token[..10]).is_err());

        // A new runtime loads the device from disk, so pairing survives restart.
        let reloaded = MobileRuntime::new(dir.clone());
        assert!(reloaded.authenticate(&paired.token).is_ok());

        let removed = reloaded.remove_device(&device.id).unwrap();
        assert_eq!(removed.id, device.id);
        assert!(
            reloaded.authenticate(&paired.token).is_err(),
            "a revoked device must lose access immediately"
        );
        rt.stop_blocking();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pairing_codes_expire_after_too_many_attempts_or_time() {
        let dir = temp_dir("expire");
        let rt = MobileRuntime::new(dir.clone());
        rt.lock().running = true;
        let info = new_pairing_info("127.0.0.1", 48321, "Test PC").unwrap();
        let code = info.code.clone();
        rt.store_pairing(info).unwrap();
        rt.lock().pairing.as_mut().unwrap().expires_at_unix = now_unix() - 1;
        let err = rt.pair_device(&code, "iPhone", "ios").unwrap_err();
        assert_eq!(err.0, 400);
        assert!(rt.lock().pairing.is_none());

        let info = new_pairing_info("127.0.0.1", 48321, "Test PC").unwrap();
        let wrong = if info.code == "00000000" {
            "11111111"
        } else {
            "00000000"
        };
        rt.store_pairing(info).unwrap();
        for _ in 0..MAX_PAIRING_ATTEMPTS {
            let _ = rt.pair_device(wrong, "iPhone", "ios");
        }
        assert!(rt.lock().pairing.is_none());
        let err = rt.pair_device(wrong, "iPhone", "ios").unwrap_err();
        assert_eq!(err.0, 400);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn inactive_sessions_expire_after_thirty_days() {
        let dir = temp_dir("session");
        let rt = MobileRuntime::new(dir.clone());
        rt.lock().running = true;
        let info = new_pairing_info("127.0.0.1", 48320, "Test PC").unwrap();
        let code = info.code.clone();
        rt.store_pairing(info).unwrap();
        let paired = rt.pair_device(&code, "iPhone", "ios").unwrap();
        {
            let mut inner = rt.lock();
            inner.devices[0].last_seen = "2020-01-01T00:00:00Z".to_string();
        }
        let status = rt.status(&Settings::default());
        assert!(status.devices[0].expired);
        let err = rt.authenticate(&paired.token).unwrap_err();
        assert_eq!(err.0, 401);
        assert!(err.1.contains("expired"));
        assert!(rt.lock().devices.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_private_addresses_are_allowed_for_custom_binding() {
        for good in [
            "100.64.0.12",
            "100.100.10.2",
            "192.168.0.20",
            "10.1.2.3",
            "172.20.0.5",
            "127.0.0.1",
            "fd7a:115c:a1e0::1",
            "::1",
        ] {
            let ip: IpAddr = good.parse().unwrap();
            assert!(is_private_ip(ip), "{good} should be allowed");
        }
        for bad in ["8.8.8.8", "1.1.1.1", "203.0.113.9", "2001:4860:4860::8888"] {
            let ip: IpAddr = bad.parse().unwrap();
            assert!(!is_private_ip(ip), "{bad} must be refused");
        }
        let mut m = MobileSettings {
            enabled: true,
            port: 48321,
            bind_mode: "custom".into(),
            bind_addr: "8.8.8.8".into(),
        };
        assert!(resolve_bind(&m).is_err());
        m.bind_addr = "127.0.0.1".into();
        assert_eq!(resolve_bind(&m).unwrap(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        m.bind_mode = "localhost".into();
        assert_eq!(resolve_bind(&m).unwrap(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    }

    #[test]
    fn device_names_and_platforms_are_cleaned() {
        assert_eq!(clean_device_name("   "), "iPhone");
        assert_eq!(clean_device_name("Dane's iPhone\n"), "Dane's iPhone");
        assert_eq!(clean_device_name(&"x".repeat(100)).chars().count(), 60);
        assert_eq!(clean_platform("iOS 18"), "ios18");
        assert_eq!(clean_platform(""), "ios");
    }

    #[test]
    fn session_expiry_is_thirty_days() {
        let fresh = now_iso();
        assert!(!is_expired(&fresh));
        let old = unix_to_iso(now_unix() - (SESSION_EXPIRE_DAYS + 1) * 86_400);
        assert!(is_expired(&old));
        assert!(is_expired("not a date"));
    }
}

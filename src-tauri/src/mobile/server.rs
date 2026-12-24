//! Private HTTP + WebSocket API for Sollstice Mobile.
//!
//! Everything except `/api/ping` and `/api/pair` needs a paired device token
//! (`Authorization: Bearer <token>`). The listener only binds to a Tailscale,
//! loopback or private address chosen in Settings → Mobile Access.

use super::{DeviceRecord, MobileRuntime, ScreenStreamInfo};
use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, RawQuery, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::broadcast::error::RecvError;
use uuid::Uuid;

const MAX_BODY_CHARS: usize = 60_000;
const MAX_SCREEN_FPS: u32 = 20;
const MAX_SCREEN_WIDTH: u32 = 2560;

#[derive(Clone)]
pub struct MobileCtx {
    pub app: AppHandle,
    pub runtime: Arc<MobileRuntime>,
}

#[derive(Debug, Clone)]
struct AuthDevice(DeviceRecord);

/// JSON error response: `{ "error": "…" }` with an HTTP status.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            message: message.into(),
        }
    }

    fn bad(message: impl Into<String>) -> Self {
        Self::new(400, message)
    }

    fn internal(message: impl Into<String>) -> Self {
        Self::new(500, message)
    }
}

impl From<(u16, String)> for ApiError {
    fn from((status, message): (u16, String)) -> Self {
        ApiError::new(status, message)
    }
}

impl From<String> for ApiError {
    fn from(message: String) -> Self {
        ApiError::internal(message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({"error": self.message}))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

pub fn router(ctx: MobileCtx) -> Router {
    let protected = Router::new()
        .route("/api/status", get(api_status))
        .route("/api/models", get(api_models))
        .route("/api/model", post(api_set_model))
        .route(
            "/api/conversations",
            get(api_conversations).post(api_create_conversation),
        )
        .route(
            "/api/conversations/{id}",
            axum::routing::patch(api_rename_conversation).delete(api_delete_conversation),
        )
        .route("/api/conversations/{id}/messages", get(api_messages))
        .route("/api/chat", post(api_chat))
        .route("/api/chat/regenerate", post(api_regenerate))
        .route("/api/chat/edit", post(api_edit))
        .route("/api/chat/{run_id}/cancel", post(api_cancel))
        .route("/api/approvals/{request_id}", post(api_approval))
        .route("/api/activity", get(api_activity))
        .route("/api/monitors", get(api_monitors))
        .route("/api/remote/state", get(api_remote_state))
        .route("/api/remote/input", post(api_remote_input))
        .route("/api/remote/window", post(api_remote_window))
        .route("/api/remote/launch", post(api_remote_launch))
        .route_layer(middleware::from_fn_with_state(ctx.clone(), require_device));
    Router::new()
        .route("/api/ping", get(api_ping))
        .route("/api/pair", post(api_pair))
        .route("/api/events", get(ws_events))
        .route("/api/screen", get(ws_screen))
        .merge(protected)
        .with_state(ctx)
}

// ---------------------------------------------------------------------------
// Authentication helpers
// ---------------------------------------------------------------------------

fn token_from(headers: &HeaderMap, query: Option<&str>) -> Option<String> {
    if let Some(value) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        let trimmed = value.trim();
        if trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("bearer ") {
            let token = trimmed[7..].trim();
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }
    if let Some(value) = headers
        .get("x-sollstice-token")
        .and_then(|v| v.to_str().ok())
    {
        let token = value.trim();
        if !token.is_empty() {
            return Some(token.to_string());
        }
    }
    query_param(query, "token").filter(|t| !t.is_empty())
}

fn query_param(query: Option<&str>, key: &str) -> Option<String> {
    query?.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            Some(v.to_string())
        } else {
            None
        }
    })
}

/// Parse a raw query string into a small map. Used by WebSocket routes and
/// activity so no extractor can silently drop the one-time token.
fn parse_query(raw: Option<&str>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(raw) = raw {
        for pair in raw.split('&') {
            if let Some((key, value)) = pair.split_once('=') {
                if !key.is_empty() {
                    out.insert(key.to_string(), value.to_string());
                }
            }
        }
    }
    out
}

fn authenticate_token(ctx: &MobileCtx, token: Option<&str>) -> Result<DeviceRecord, ApiError> {
    let Some(token) = token else {
        return Err(ApiError::new(
            401,
            "Missing device token. Pair this iPhone from Sollstice Desktop → Settings → Mobile Access.",
        ));
    };
    ctx.runtime.authenticate(token).map_err(ApiError::from)
}

async fn require_device(
    State(ctx): State<MobileCtx>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = token_from(req.headers(), req.uri().query());
    let device = authenticate_token(&ctx, token.as_deref())?;
    req.extensions_mut().insert(AuthDevice(device));
    Ok(next.run(req).await)
}

// ---------------------------------------------------------------------------
// Public routes
// ---------------------------------------------------------------------------

async fn api_ping() -> Json<Value> {
    Json(json!({
        "ok": true,
        "app": "Sollstice Desktop",
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": 1,
        "requires_auth": true
    }))
}

#[derive(Deserialize)]
struct PairRequest {
    code: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    platform: Option<String>,
}

async fn api_pair(State(ctx): State<MobileCtx>, Json(body): Json<PairRequest>) -> ApiResult<Value> {
    let name = body.name.unwrap_or_default();
    let platform = body.platform.unwrap_or_default();
    let paired = ctx
        .runtime
        .pair_device(&body.code, &name, &platform)
        .map_err(ApiError::from)?;
    let _ = ctx.app.emit("mobile:updated", json!({"reason": "paired"}));
    ctx.runtime
        .broadcast_event("mobile:paired", json!({"device_id": paired.device_id}));
    Ok(Json(json!({
        "ok": true,
        "device_id": paired.device_id,
        "token": paired.token,
        "device_name": paired.device_name,
        "desktop_name": paired.desktop_name
    })))
}

// ---------------------------------------------------------------------------
// Status, models and settings exposed to the phone
// ---------------------------------------------------------------------------

async fn api_status(
    State(ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let settings = state.settings();
    let status = ctx.runtime.status(&settings);
    Ok(Json(json!({
        "desktop": {
            "name": super::computer_name(),
            "app": "Sollstice Desktop",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": 1,
            "platform": std::env::consts::OS
        },
        "server": {
            "running": status.running,
            "address": status.address,
            "bind_mode": status.bind_mode,
            "screen_streams": status.screen_streams.len()
        },
        "ai": {
            "provider": settings.ai.provider,
            "model": settings.ai.model,
            "ollama_url": settings.ai.ollama_url,
            "streaming": settings.ai.stream,
            "tools_enabled": settings.ai.tool_calling,
            "max_steps": settings.ai.max_steps
        },
        "permissions": {
            "screen_capture": settings.privacy.allow_screen_capture,
            "confirm_clicks": settings.privacy.confirm_clicks,
            "confirm_typing": settings.privacy.confirm_typing,
            "confirm_launch": settings.privacy.confirm_launch,
            "confirm_files": settings.privacy.confirm_files,
            "auto_allow_permissions": settings.privacy.auto_allow_permissions
        },
        "history_sync": true,
        "device": {
            "id": _device.0.id,
            "name": _device.0.name,
            "session_expire_days": super::SESSION_EXPIRE_DAYS
        }
    })))
}

async fn api_models(
    State(ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let settings = state.settings();
    let ollama = crate::ollama::status(&state.http, &settings.ai.ollama_url).await;
    let selected = settings.ai.model.clone();
    Ok(Json(json!({
        "ollama": ollama,
        "selected": selected,
        "provider": settings.ai.provider
    })))
}

async fn api_set_model(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let model: String = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .chars()
        .take(120)
        .collect();
    if model.is_empty() {
        return Err(ApiError::bad("Choose a model to use."));
    }
    let mut settings = state.settings();
    if settings.ai.provider != "ollama" {
        return Err(ApiError::new(
            409,
            "The PC is set to the cloud provider. Switch Sollstice Desktop to Ollama to pick a local model from the phone.",
        ));
    }
    let status = crate::ollama::status(&state.http, &settings.ai.ollama_url).await;
    if !status.connected {
        return Err(ApiError::new(
            503,
            format!(
                "Ollama is not reachable on the PC right now. {}",
                status.error.unwrap_or_default()
            ),
        ));
    }
    if !status.models.iter().any(|m| m.name == model) {
        return Err(ApiError::new(
            404,
            format!("`{model}` is not installed in Ollama on the PC."),
        ));
    }
    settings.ai.model = model.clone();
    let saved = state
        .persist_settings(settings)
        .map_err(ApiError::internal)?;
    let _ = ctx.app.emit("settings:updated", &saved);
    if let Ok(record) = state.db.log_action(
        "model_switch",
        &format!(
            "Switched the chat model to {model} from iPhone ({})",
            device.0.name
        ),
        true,
        "mobile",
    ) {
        let _ = ctx.app.emit("computer:action", record);
    }
    crate::logging::info(
        "mobile",
        format!("{} selected model {model}", device.0.name),
    );
    Ok(Json(json!({
        "ok": true,
        "selected": saved.ai.model,
        "model": model
    })))
}

// ---------------------------------------------------------------------------
// Conversations and chat (shared with the desktop database and agent)
// ---------------------------------------------------------------------------

fn conversation_busy(state: &AppState, conversation_id: &str) -> bool {
    state
        .runs
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .values()
        .any(|run| run.conversation_id == conversation_id)
}

async fn api_conversations(
    State(ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let conversations = state.db.list_conversations()?;
    Ok(Json(json!({"conversations": conversations})))
}

async fn api_create_conversation(
    State(ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let title = body
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| t.chars().take(80).collect::<String>());
    let conversation = state
        .db
        .create_conversation(title.as_deref())
        .map_err(ApiError::bad)?;
    ctx.runtime.broadcast_event(
        "conversations:changed",
        json!({"conversation_id": conversation.id}),
    );
    Ok(Json(json!({"conversation": conversation})))
}

async fn api_rename_conversation(
    State(ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let title = body.get("title").and_then(Value::as_str).unwrap_or("");
    state
        .db
        .rename_conversation(&id, title)
        .map_err(ApiError::bad)?;
    let conversation = state
        .db
        .get_conversation(&id)
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::new(404, "This conversation no longer exists."))?;
    ctx.runtime
        .broadcast_event("conversations:changed", json!({"conversation_id": id}));
    Ok(Json(json!({"conversation": conversation})))
}

async fn api_delete_conversation(
    State(ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    if state
        .db
        .get_conversation(&id)
        .map_err(ApiError::internal)?
        .is_none()
    {
        return Err(ApiError::new(404, "This conversation no longer exists."));
    }
    if conversation_busy(&state, &id) {
        return Err(ApiError::new(
            409,
            "A reply is still running in this conversation. Stop it before deleting the chat.",
        ));
    }
    state
        .db
        .delete_conversation(&id)
        .map_err(ApiError::internal)?;
    ctx.runtime.broadcast_event(
        "conversations:changed",
        json!({"conversation_id": id, "deleted": true}),
    );
    Ok(Json(json!({"ok": true})))
}

async fn api_messages(
    State(ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let conversation = state
        .db
        .get_conversation(&id)
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::new(404, "This conversation no longer exists."))?;
    let messages = state.db.get_messages(&id).map_err(ApiError::internal)?;
    Ok(Json(json!({
        "conversation": conversation,
        "messages": messages
    })))
}

#[derive(Deserialize)]
struct ChatRequest {
    #[serde(default)]
    conversation_id: Option<String>,
    content: String,
    #[serde(default)]
    use_tools: Option<bool>,
    #[serde(default)]
    use_screen: bool,
}

async fn api_chat(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Json(body): Json<ChatRequest>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let content = body.content.trim().to_string();
    if content.is_empty() {
        return Err(ApiError::bad("Write a message to send to Sollstice."));
    }
    if content.chars().count() > MAX_BODY_CHARS {
        return Err(ApiError::bad(
            "That message is too long (limit 60,000 characters).",
        ));
    }
    let conversation_id = body
        .conversation_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(id) = &conversation_id {
        if state
            .db
            .get_conversation(id)
            .map_err(ApiError::internal)?
            .is_none()
        {
            return Err(ApiError::new(
                404,
                "This conversation no longer exists. Start a new chat.",
            ));
        }
        if conversation_busy(&state, id) {
            return Err(ApiError::new(
                409,
                "A reply is already running in this conversation. Stop it or wait for it to finish.",
            ));
        }
    }
    if body.use_screen && !state.settings().privacy.allow_screen_capture {
        return Err(ApiError::new(
            403,
            "Screen access is turned off on the PC. Enable it in Sollstice Desktop → Settings → Privacy.",
        ));
    }
    let window = ctx.app.get_webview_window("main");
    let use_tools = body.use_tools.unwrap_or(true);
    let response = crate::commands::send_chat_inner(
        &ctx.app,
        window.as_ref(),
        state.inner(),
        conversation_id,
        content,
        Vec::new(),
        body.use_screen,
        use_tools,
        None,
    )
    .await
    .map_err(ApiError::bad)?;
    ctx.runtime.track_run(&response.run_id, &device.0.id);
    crate::logging::info(
        "mobile",
        format!(
            "{} sent a message in conversation {} (tools={use_tools}, screen={})",
            device.0.name, response.conversation_id, body.use_screen
        ),
    );
    Ok(Json(json!(response)))
}

async fn api_regenerate(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let conversation_id = body
        .get("conversation_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if conversation_id.is_empty() {
        return Err(ApiError::bad("Choose a conversation."));
    }
    let use_tools = body
        .get("use_tools")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if state
        .db
        .get_conversation(&conversation_id)
        .map_err(ApiError::internal)?
        .is_none()
    {
        return Err(ApiError::new(404, "This conversation no longer exists."));
    }
    if conversation_busy(&state, &conversation_id) {
        return Err(ApiError::new(
            409,
            "A reply is already running in this conversation. Stop it or wait for it to finish.",
        ));
    }
    let messages = state
        .db
        .get_messages(&conversation_id)
        .map_err(ApiError::internal)?;
    let Some(last_user) = messages.iter().rev().find(|m| m.role == "user") else {
        return Err(ApiError::bad("There is no message to regenerate."));
    };
    let content = last_user.content.clone();
    let message_id = last_user.id.clone();
    if content.trim().is_empty() {
        return Err(ApiError::bad(
            "This message has no text to send again. Edit it on the PC.",
        ));
    }
    state
        .db
        .delete_message_and_after(&conversation_id, &message_id)
        .map_err(ApiError::internal)?;
    let window = ctx.app.get_webview_window("main");
    let response = crate::commands::send_chat_inner(
        &ctx.app,
        window.as_ref(),
        state.inner(),
        Some(conversation_id.clone()),
        content,
        Vec::new(),
        false,
        use_tools,
        None,
    )
    .await
    .map_err(ApiError::bad)?;
    ctx.runtime.track_run(&response.run_id, &device.0.id);
    crate::logging::info(
        "mobile",
        format!(
            "{} regenerated the last reply in conversation {conversation_id}",
            device.0.name
        ),
    );
    Ok(Json(json!(response)))
}

async fn api_edit(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let conversation_id = body
        .get("conversation_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let message_id = body
        .get("message_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let content = body
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if conversation_id.is_empty() || message_id.is_empty() {
        return Err(ApiError::bad("Choose a message to edit."));
    }
    if content.is_empty() {
        return Err(ApiError::bad("The edited message cannot be empty."));
    }
    if content.chars().count() > MAX_BODY_CHARS {
        return Err(ApiError::bad(
            "That message is too long (limit 60,000 characters).",
        ));
    }
    let use_tools = body
        .get("use_tools")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if state
        .db
        .get_conversation(&conversation_id)
        .map_err(ApiError::internal)?
        .is_none()
    {
        return Err(ApiError::new(404, "This conversation no longer exists."));
    }
    if conversation_busy(&state, &conversation_id) {
        return Err(ApiError::new(
            409,
            "A reply is already running in this conversation. Stop it or wait for it to finish.",
        ));
    }
    let messages = state
        .db
        .get_messages(&conversation_id)
        .map_err(ApiError::internal)?;
    let Some(message) = messages.iter().find(|m| m.id == message_id) else {
        return Err(ApiError::new(404, "This message no longer exists."));
    };
    if message.role != "user" {
        return Err(ApiError::bad("Only your own messages can be edited."));
    }
    if !message.images.is_empty() {
        return Err(ApiError::bad(
            "This message has images attached. Edit it on the PC so the attachments stay intact.",
        ));
    }
    state
        .db
        .delete_message_and_after(&conversation_id, &message_id)
        .map_err(ApiError::internal)?;
    let window = ctx.app.get_webview_window("main");
    let response = crate::commands::send_chat_inner(
        &ctx.app,
        window.as_ref(),
        state.inner(),
        Some(conversation_id.clone()),
        content,
        Vec::new(),
        false,
        use_tools,
        None,
    )
    .await
    .map_err(ApiError::bad)?;
    ctx.runtime.track_run(&response.run_id, &device.0.id);
    crate::logging::info(
        "mobile",
        format!(
            "{} edited a message and started a new reply in conversation {conversation_id}",
            device.0.name
        ),
    );
    Ok(Json(json!(response)))
}

async fn api_cancel(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Path(run_id): Path<String>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    if let Some(owner) = ctx.runtime.run_owner(&run_id) {
        if owner != device.0.id {
            return Err(ApiError::new(
                404,
                "This reply is not running on this device.",
            ));
        }
    }
    if state.cancel_run(&run_id) {
        crate::logging::info(
            "mobile",
            format!("{} stopped a running reply ({run_id})", device.0.name),
        );
        Ok(Json(json!({"ok": true})))
    } else {
        Err(ApiError::new(404, "This reply is no longer running."))
    }
}

async fn api_approval(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Path(request_id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let approved = body
        .get("approved")
        .and_then(Value::as_bool)
        .ok_or_else(|| ApiError::bad("Send `approved: true` or `approved: false`."))?;
    let run_id = {
        let approvals = state.approvals.lock().unwrap_or_else(|p| p.into_inner());
        approvals
            .get(&request_id)
            .map(|pending| pending.run_id.clone())
    }
    .ok_or_else(|| ApiError::new(404, "This approval request is no longer active."))?;
    if let Some(owner) = ctx.runtime.run_owner(&run_id) {
        if owner != device.0.id {
            return Err(ApiError::new(
                403,
                "This approval belongs to a task started on another device.",
            ));
        }
    }
    let pending = state
        .take_approval(&request_id)
        .ok_or_else(|| ApiError::new(404, "This approval request is no longer active."))?;
    pending
        .sender
        .send(approved)
        .map_err(|_| ApiError::new(409, "Sollstice stopped waiting for this approval."))?;
    ctx.runtime.record_activity(
        Some(&device.0.id),
        Some(&device.0.name),
        "approval",
        &format!(
            "{} {} a pending action from iPhone",
            device.0.name,
            if approved { "approved" } else { "denied" }
        ),
    );
    Ok(Json(json!({"ok": true, "approved": approved})))
}

async fn api_activity(
    State(ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
    RawQuery(raw_query): RawQuery,
) -> ApiResult<Value> {
    let state = ctx.app.state::<AppState>();
    let query = parse_query(raw_query.as_deref());
    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(40)
        .clamp(1, 100);
    let actions = state.db.list_actions(limit).map_err(ApiError::internal)?;
    let active_runs: Vec<Value> = state
        .runs
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|(run_id, handle)| {
            json!({
                "run_id": run_id,
                "conversation_id": handle.conversation_id,
                "started_here": ctx.runtime.run_owner(run_id).is_some()
            })
        })
        .collect();
    Ok(Json(json!({
        "actions": actions,
        "active_runs": active_runs
    })))
}

// ---------------------------------------------------------------------------
// Remote desktop control endpoints (manual input)
// ---------------------------------------------------------------------------

async fn api_monitors(
    State(_ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
) -> ApiResult<Value> {
    let monitors = tokio::task::spawn_blocking(crate::system::list_monitors)
        .await
        .map_err(|e| ApiError::internal(format!("Monitor list task failed: {e}")))?;
    Ok(Json(json!({"monitors": monitors})))
}

async fn api_remote_state(
    State(_ctx): State<MobileCtx>,
    Extension(_device): Extension<AuthDevice>,
) -> ApiResult<Value> {
    let state = tokio::task::spawn_blocking(|| {
        let monitors = crate::system::list_monitors();
        let mut windows = crate::system::list_open_windows();
        windows.truncate(60);
        let active = crate::system::active_window();
        let cursor = crate::system::cursor_position();
        let (screen_width, screen_height) = crate::system::screen_size();
        (
            monitors,
            windows,
            active,
            cursor,
            screen_width,
            screen_height,
        )
    })
    .await
    .map_err(|e| ApiError::internal(format!("Desktop state task failed: {e}")))?;
    let (monitors, windows, active, cursor, screen_width, screen_height) = state;
    Ok(Json(json!({
        "monitors": monitors,
        "windows": windows,
        "active_window": active,
        "cursor": cursor,
        "screen": {"width": screen_width, "height": screen_height}
    })))
}

async fn log_manual_action(
    ctx: &MobileCtx,
    outcome: &super::remote::Outcome,
    device: &DeviceRecord,
) {
    let Some(kind) = outcome.log_kind else {
        return;
    };
    let state = ctx.app.state::<AppState>();
    let summary = outcome
        .log_summary
        .clone()
        .unwrap_or_else(|| outcome.summary.clone());
    if let Ok(record) = state.db.log_action(kind, &summary, true, "mobile") {
        let _ = ctx.app.emit("computer:action", record);
    }
    let _ = device;
}

async fn api_remote_input(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let outcome = super::remote::input(&body).await.map_err(ApiError::bad)?;
    let cancelled_runs = if outcome.override_ai {
        super::manual_override(&ctx.app, &device.0)
    } else {
        0
    };
    log_manual_action(&ctx, &outcome, &device.0).await;
    Ok(Json(json!({
        "ok": true,
        "summary": outcome.summary,
        "cancelled_runs": cancelled_runs
    })))
}

async fn api_remote_window(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let outcome = super::remote::window(&body).await.map_err(ApiError::bad)?;
    let cancelled_runs = if outcome.override_ai {
        super::manual_override(&ctx.app, &device.0)
    } else {
        0
    };
    log_manual_action(&ctx, &outcome, &device.0).await;
    Ok(Json(json!({
        "ok": true,
        "summary": outcome.summary,
        "cancelled_runs": cancelled_runs
    })))
}

async fn api_remote_launch(
    State(ctx): State<MobileCtx>,
    Extension(device): Extension<AuthDevice>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let name = body.get("name").and_then(Value::as_str).unwrap_or("");
    let outcome = super::remote::launch(name).await.map_err(ApiError::bad)?;
    let cancelled_runs = if outcome.override_ai {
        super::manual_override(&ctx.app, &device.0)
    } else {
        0
    };
    log_manual_action(&ctx, &outcome, &device.0).await;
    Ok(Json(json!({
        "ok": true,
        "summary": outcome.summary,
        "cancelled_runs": cancelled_runs
    })))
}

// ---------------------------------------------------------------------------
// Event WebSocket
// ---------------------------------------------------------------------------

fn ws_authenticate(
    ctx: &MobileCtx,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
) -> Result<DeviceRecord, ApiError> {
    let token =
        token_from(headers, None).or_else(|| query.get("token").cloned().filter(|t| !t.is_empty()));
    authenticate_token(ctx, token.as_deref())
}

async fn ws_events(
    State(ctx): State<MobileCtx>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    let query = parse_query(raw_query.as_deref());
    let device = match ws_authenticate(&ctx, &headers, &query) {
        Ok(device) => device,
        Err(e) => return e.into_response(),
    };
    ws.on_upgrade(move |socket| events_socket(ctx, device, socket))
}

async fn events_socket(ctx: MobileCtx, device: DeviceRecord, socket: WebSocket) {
    let runtime = ctx.runtime.clone();
    let mut events_rx = runtime.events.subscribe();
    let mut kick_rx = runtime.kick.subscribe();
    let mut shutdown_rx = runtime.shutdown.subscribe();
    runtime.connection_opened(&ctx.app, &device);
    let (mut sink, mut stream) = socket.split();
    let hello = json!({
        "event": "mobile:hello",
        "payload": {
            "device_id": device.id,
            "desktop": super::computer_name(),
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": 1,
            "session_expire_days": super::SESSION_EXPIRE_DAYS
        },
        "at": super::now_iso()
    });
    if sink
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        runtime.connection_closed(&ctx.app, &device);
        return;
    }
    let mut keepalive = tokio::time::interval(Duration::from_secs(25));
    keepalive.tick().await;
    loop {
        tokio::select! {
            event = events_rx.recv() => match event {
                Ok(message) => {
                    if sink.send(Message::Text(message.to_string().into())).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    let note = json!({
                        "event": "mobile:resync",
                        "payload": {"reason": "events_lagged"},
                        "at": super::now_iso()
                    });
                    if sink.send(Message::Text(note.to_string().into())).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
            kick = kick_rx.recv() => {
                match kick {
                    Ok(target) if target == "*" || target == device.id => {
                        let note = json!({
                            "event": "mobile:disconnected",
                            "payload": {"reason": "disconnected_or_revoked"},
                            "at": super::now_iso()
                        });
                        let _ = sink.send(Message::Text(note.to_string().into())).await;
                        break;
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
            _ = shutdown_rx.recv() => break,
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    let trimmed = text.as_str().trim();
                    if trimmed == "ping" || trimmed.contains("\"ping\"") {
                        let pong = json!({
                            "event": "mobile:pong",
                            "payload": {"ts": super::now_unix()},
                            "at": super::now_iso()
                        });
                        if sink.send(Message::Text(pong.to_string().into())).await.is_err() {
                            break;
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(_)) => break,
            },
            _ = keepalive.tick() => {
                let beat = json!({
                    "event": "mobile:keepalive",
                    "payload": {"ts": super::now_unix()},
                    "at": super::now_iso()
                });
                if sink.send(Message::Text(beat.to_string().into())).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = sink.close().await;
    runtime.connection_closed(&ctx.app, &device);
}

// ---------------------------------------------------------------------------
// Screen streaming WebSocket (JPEG frames, in memory only)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct ScreenConfig {
    monitor: Option<usize>,
    quality: u8,
    max_width: u32,
    fps: u32,
}

impl Default for ScreenConfig {
    fn default() -> Self {
        Self {
            monitor: None,
            quality: 70,
            max_width: 1280,
            fps: 12,
        }
    }
}

enum ScreenCommand {
    Start(ScreenConfig),
    Config(ScreenConfig),
    Stop,
}

fn parse_screen_command(value: &Value) -> Result<ScreenCommand, String> {
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "done" => Ok(ScreenCommand::Stop),
        _ => {
            let config = parse_screen_config(value)?;
            if kind == "stop" {
                Ok(ScreenCommand::Stop)
            } else if kind == "config" || kind == "update" {
                Ok(ScreenCommand::Config(config))
            } else if kind == "start" {
                Ok(ScreenCommand::Start(config))
            } else {
                Err("Unknown screen command. Use start, config or stop.".into())
            }
        }
    }
}

fn parse_screen_config(value: &Value) -> Result<ScreenConfig, String> {
    let monitor = match value.get("monitor") {
        None | Some(Value::Null) => None,
        Some(Value::Number(n)) => {
            let index = n
                .as_u64()
                .ok_or("`monitor` must be a monitor index or null for the active display.")?;
            if index > 15 {
                return Err("`monitor` index is out of range.".into());
            }
            Some(index as usize)
        }
        Some(Value::String(s)) if s.trim().is_empty() || s.eq_ignore_ascii_case("active") => None,
        Some(Value::String(s)) => {
            let index = s
                .trim()
                .parse::<usize>()
                .map_err(|_| "`monitor` must be a monitor index or null for the active display.")?;
            if index > 15 {
                return Err("`monitor` index is out of range.".into());
            }
            Some(index)
        }
        _ => return Err("`monitor` must be a monitor index or null.".into()),
    };
    let quality = value
        .get("quality")
        .and_then(Value::as_u64)
        .unwrap_or(70)
        .clamp(20, 95) as u8;
    let max_width = value
        .get("max_width")
        .or_else(|| value.get("width"))
        .and_then(Value::as_u64)
        .unwrap_or(1280)
        .clamp(480, MAX_SCREEN_WIDTH as u64) as u32;
    let fps = value
        .get("fps")
        .and_then(Value::as_u64)
        .unwrap_or(12)
        .clamp(1, MAX_SCREEN_FPS as u64) as u32;
    Ok(ScreenConfig {
        monitor,
        quality,
        max_width,
        fps,
    })
}

struct EncodedFrame {
    jpeg: Vec<u8>,
    meta: Value,
}

fn encode_frame(config: ScreenConfig) -> Result<EncodedFrame, String> {
    let raw = crate::system::capture_monitor_raw(config.monitor)?;
    let (desktop_width, desktop_height) = (raw.width.max(1), raw.height.max(1));
    let source = raw.image;
    let image = if source.width() > config.max_width && source.width() > 0 {
        let target_width = config.max_width.max(64);
        let target_height =
            ((source.height() as u64 * target_width as u64) / source.width() as u64).max(1) as u32;
        image::imageops::resize(
            &source,
            target_width,
            target_height,
            image::imageops::FilterType::Triangle,
        )
    } else {
        source
    };
    let (frame_width, frame_height) = (image.width(), image.height());
    let rgb = image::DynamicImage::ImageRgba8(image).to_rgb8();
    let mut jpeg = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, config.quality);
    encoder
        .encode(
            rgb.as_raw(),
            frame_width,
            frame_height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| format!("JPEG encoding failed: {e}"))?;
    let meta = json!({
        "type": "frame",
        "monitor_name": raw.monitor_name,
        "monitor_x": raw.x,
        "monitor_y": raw.y,
        "origin_x": raw.x,
        "origin_y": raw.y,
        "desktop_width": desktop_width,
        "desktop_height": desktop_height,
        "frame_width": frame_width,
        "frame_height": frame_height,
        "scale_factor": raw.scale_factor,
        "quality": config.quality,
        "fps": config.fps,
        "ts": super::now_unix()
    });
    Ok(EncodedFrame { jpeg, meta })
}

async fn capture_frame(config: ScreenConfig) -> Result<EncodedFrame, String> {
    tokio::task::spawn_blocking(move || encode_frame(config))
        .await
        .map_err(|e| format!("Screen capture task failed: {e}"))?
}

async fn ws_screen(
    State(ctx): State<MobileCtx>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    let query = parse_query(raw_query.as_deref());
    let device = match ws_authenticate(&ctx, &headers, &query) {
        Ok(device) => device,
        Err(e) => return e.into_response(),
    };
    ws.on_upgrade(move |socket| screen_socket(ctx, device, socket))
}

async fn send_screen_error(
    sink: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    message: &str,
) -> bool {
    let payload = json!({"type": "error", "message": message});
    sink.send(Message::Text(payload.to_string().into()))
        .await
        .is_ok()
}

async fn screen_socket(ctx: MobileCtx, device: DeviceRecord, socket: WebSocket) {
    let runtime = ctx.runtime.clone();
    let mut kick_rx = runtime.kick.subscribe();
    let mut shutdown_rx = runtime.shutdown.subscribe();
    runtime.connection_opened(&ctx.app, &device);
    let (mut sink, mut stream) = socket.split();
    let ready = json!({
        "type": "ready",
        "protocol": 1,
        "max_fps": MAX_SCREEN_FPS,
        "max_width": MAX_SCREEN_WIDTH
    });
    if sink
        .send(Message::Text(ready.to_string().into()))
        .await
        .is_err()
    {
        runtime.connection_closed(&ctx.app, &device);
        return;
    }

    let mut streaming = false;
    let mut config = ScreenConfig::default();
    let mut next_frame = tokio::time::Instant::now();
    let mut seq: u64 = 0;
    let mut stream_info: Option<ScreenStreamInfo> = None;
    let mut last_blocked: Option<String> = None;
    let mut last_error: Option<String> = None;

    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(next_frame), if streaming => {
                let state = ctx.app.state::<AppState>();
                let settings = state.settings();
                if !settings.privacy.allow_screen_capture {
                    if !send_screen_error(&mut sink, "Screen access is turned off on the PC. Enable it in Sollstice Desktop → Settings → Privacy.").await {
                        break;
                    }
                    streaming = false;
                    if let Some(info) = stream_info.take() {
                        runtime.screen_stream_stop(&ctx.app, &info.id);
                    }
                    continue;
                }
                // Never capture Windows security screens (UAC, lock screen, sign-in).
                let active = tokio::task::spawn_blocking(crate::system::active_window)
                    .await
                    .unwrap_or_default();
                if let Some(reason) = crate::observation::sensitive_screen(&active) {
                    let reason = reason.to_string();
                    if last_blocked.as_deref() != Some(reason.as_str()) {
                        let payload = json!({"type": "blocked", "reason": reason});
                        if sink.send(Message::Text(payload.to_string().into())).await.is_err() {
                            break;
                        }
                        last_blocked = Some(reason);
                    }
                    next_frame = tokio::time::Instant::now() + Duration::from_millis(400);
                    continue;
                }
                last_blocked = None;

                // If the phone changed the requested monitor or quality, keep
                // the stream record in step with the frame metadata.
                match capture_frame(config).await {
                    Ok(frame) => {
                        seq += 1;
                        let mut meta = frame.meta;
                        meta["seq"] = json!(seq);
                        let meta_text = meta.to_string();
                        if sink.send(Message::Text(meta_text.clone().into())).await.is_err() {
                            break;
                        }
                        if sink.send(Message::Binary(frame.jpeg.into())).await.is_err() {
                            break;
                        }
                        runtime.frames_sent.fetch_add(1, Ordering::Relaxed);
                        last_error = None;
                    }
                    Err(e) => {
                        if last_error.as_deref() != Some(e.as_str()) {
                            if !send_screen_error(&mut sink, &e).await {
                                break;
                            }
                            last_error = Some(e);
                        }
                    }
                }
                let interval_ms = (1000 / config.fps.max(1) as u64).max(20);
                next_frame = tokio::time::Instant::now() + Duration::from_millis(interval_ms);
            }
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    let parsed: Result<Value, _> = serde_json::from_str(text.as_str());
                    let Ok(value) = parsed else {
                        if !send_screen_error(&mut sink, "Screen commands must be JSON.").await {
                            break;
                        }
                        continue;
                    };
                    match parse_screen_command(&value) {
                        Ok(ScreenCommand::Start(new_config)) => {
                            if let Some(info) = stream_info.take() {
                                runtime.screen_stream_stop(&ctx.app, &info.id);
                            }
                            config = new_config;
                            streaming = true;
                            next_frame = tokio::time::Instant::now();
                            last_error = None;
                            last_blocked = None;
                            let info = ScreenStreamInfo {
                                id: Uuid::new_v4().to_string(),
                                device_id: device.id.clone(),
                                device_name: device.name.clone(),
                                monitor: config.monitor,
                                quality: config.quality,
                                max_width: config.max_width,
                                fps: config.fps,
                                started_at: super::now_iso(),
                            };
                            runtime.screen_stream_start(&ctx.app, info.clone());
                            stream_info = Some(info);
                            // Echo the effective settings so the phone can show them.
                            let effective = json!({
                                "type": "started",
                                "monitor": config.monitor,
                                "quality": config.quality,
                                "max_width": config.max_width,
                                "fps": config.fps
                            });
                            if sink.send(Message::Text(effective.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        Ok(ScreenCommand::Config(new_config)) => {
                            config = new_config;
                            let old = stream_info.as_mut();
                            if let Some(info) = old {
                                info.monitor = config.monitor;
                                info.quality = config.quality;
                                info.max_width = config.max_width;
                                info.fps = config.fps;
                                let id = info.id.clone();
                                runtime.screen_streams
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .insert(id, info.clone());
                            }
                            let effective = json!({
                                "type": "config",
                                "monitor": config.monitor,
                                "quality": config.quality,
                                "max_width": config.max_width,
                                "fps": config.fps
                            });
                            if sink.send(Message::Text(effective.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        Ok(ScreenCommand::Stop) => {
                            streaming = false;
                            if let Some(info) = stream_info.take() {
                                runtime.screen_stream_stop(&ctx.app, &info.id);
                            }
                            if sink.send(Message::Text(json!({"type": "stopped"}).to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        Err(message) => {
                            if !send_screen_error(&mut sink, &message).await {
                                break;
                            }
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(_)) => break,
            },
            kick = kick_rx.recv() => {
                match kick {
                    Ok(target) if target == "*" || target == device.id => break,
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
            _ = shutdown_rx.recv() => break,
        }
    }
    if let Some(info) = stream_info.take() {
        runtime.screen_stream_stop(&ctx.app, &info.id);
    }
    let _ = sink.close().await;
    runtime.connection_closed(&ctx.app, &device);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_read_from_headers_and_query() {
        let mut headers = HeaderMap::new();
        assert!(token_from(&headers, None).is_none());
        headers.insert("authorization", "Bearer abc.def-123".parse().unwrap());
        assert_eq!(token_from(&headers, None).as_deref(), Some("abc.def-123"));
        headers.insert("authorization", "bearer lowercase-token".parse().unwrap());
        assert_eq!(
            token_from(&headers, None).as_deref(),
            Some("lowercase-token")
        );
        headers.clear();
        headers.insert("authorization", "Basic nope".parse().unwrap());
        assert!(token_from(&headers, None).is_none());
        assert_eq!(
            token_from(&headers, Some("foo=1&token=query-token&x=2")).as_deref(),
            Some("query-token")
        );
    }

    #[test]
    fn screen_commands_are_bounded() {
        let parsed = parse_screen_config(&json!({
            "type": "start", "monitor": 1, "quality": 500, "max_width": 99999, "fps": 240
        }))
        .unwrap();
        assert_eq!(parsed.monitor, Some(1));
        assert_eq!(parsed.quality, 95);
        assert_eq!(parsed.max_width, MAX_SCREEN_WIDTH);
        assert_eq!(parsed.fps, MAX_SCREEN_FPS);

        let parsed =
            parse_screen_config(&json!({"quality": 1, "max_width": 10, "fps": 0})).unwrap();
        assert_eq!(parsed.monitor, None);
        assert_eq!(parsed.quality, 20);
        assert_eq!(parsed.max_width, 480);
        assert_eq!(parsed.fps, 1);

        let active = parse_screen_config(&json!({"monitor": null})).unwrap();
        assert_eq!(active.monitor, None);
        let named = parse_screen_config(&json!({"monitor": "active"})).unwrap();
        assert_eq!(named.monitor, None);
        assert!(parse_screen_config(&json!({"monitor": 99})).is_err());
        assert!(parse_screen_config(&json!({"monitor": "left"})).is_err());

        assert!(matches!(
            parse_screen_command(&json!({"type": "start"})),
            Ok(ScreenCommand::Start(_))
        ));
        assert!(matches!(
            parse_screen_command(&json!({"type": "stop"})),
            Ok(ScreenCommand::Stop)
        ));
        assert!(matches!(
            parse_screen_command(&json!({"type": "config", "fps": 5})),
            Ok(ScreenCommand::Config(_))
        ));
        assert!(parse_screen_command(&json!({"type": "exec"})).is_err());
        assert!(parse_screen_command(&json!({})).is_err());
    }
}

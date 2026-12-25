use crate::config::normalize_display_path;
use crate::engine::scheduler::VeloceEngine;
use crate::error::{VeloceError, VeloceResult};
use crate::mcp::handle_mcp_request;
use crate::naming::{classify_directory, filename_from_url, is_opaque_filename};
use crate::types::{
    BatchCreateRequest, CreateTaskRequest, ExtensionHandoffRequest, ExtensionHandoffResponse,
    HandoffResolution, HashAlgorithm, PendingHandoffPayload, TaskStatus,
};
use axum::extract::{Path as AxumPath, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt as _;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

const PORT_SCAN_SPAN: u16 = 10;
const HANDOFF_CONFIRM_TIMEOUT: Duration = Duration::from_secs(300);
const DEFAULT_COOLDOWN_SECONDS: u64 = 300;

pub type HandoffNotifier = Arc<dyn Fn(PendingHandoffPayload) + Send + Sync>;
pub type OpenNotifier = Arc<dyn Fn(String) + Send + Sync>;

struct PendingHandoffEntry {
    tx: oneshot::Sender<HandoffResolution>,
}

pub struct LocalApiServer {
    bound_port: u16,
    shutdown: CancellationToken,
    pending_handoffs: Arc<Mutex<HashMap<String, PendingHandoffEntry>>>,
}

impl LocalApiServer {
    pub fn bound_port(&self) -> u16 {
        self.bound_port
    }

    pub fn shutdown(&self) {
        self.shutdown.cancel();
    }

    pub fn resolve_handoff(&self, resolution: HandoffResolution) -> VeloceResult<()> {
        let entry = self
            .pending_handoffs
            .lock()
            .map_err(|_| VeloceError::Internal("Handoff lock poisoned".into()))?
            .remove(&resolution.handoff_id);

        let Some(entry) = entry else {
            return Err(VeloceError::TaskNotFound(format!(
                "Pending handoff '{}' not found or expired",
                resolution.handoff_id
            )));
        };

        entry.tx.send(resolution).map_err(|_| {
            VeloceError::TaskNotFound("Pending handoff expired or disconnected".into())
        })?;
        Ok(())
    }
}

#[derive(Clone)]
struct ApiState {
    engine: Arc<VeloceEngine>,
    bound_port: u16,
    handoff_notifier: Option<HandoffNotifier>,
    open_notifier: Option<OpenNotifier>,
    pending_handoffs: Arc<Mutex<HashMap<String, PendingHandoffEntry>>>,
}

/// Bind strictly to `127.0.0.1`, auto-drifting across `base_port..base_port + 10` if occupied.
pub async fn start_local_server(
    engine: Arc<VeloceEngine>,
    handoff_notifier: Option<HandoffNotifier>,
) -> VeloceResult<Arc<LocalApiServer>> {
    start_local_server_with_open(engine, handoff_notifier, None).await
}

pub async fn start_local_server_with_open(
    engine: Arc<VeloceEngine>,
    handoff_notifier: Option<HandoffNotifier>,
    open_notifier: Option<OpenNotifier>,
) -> VeloceResult<Arc<LocalApiServer>> {
    let base_port = engine.preferences().api.port;
    let mut listener_opt = None;
    let mut chosen_port = base_port;

    for offset in 0..PORT_SCAN_SPAN {
        let port = base_port.saturating_add(offset);
        match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(l) => {
                chosen_port = l.local_addr().map(|a| a.port()).unwrap_or(port);
                listener_opt = Some(l);
                break;
            }
            Err(_) => continue,
        }
    }

    let listener = listener_opt.ok_or_else(|| {
        VeloceError::Internal(format!(
            "Failed to bind local API server in port range {base_port}..{}",
            base_port.saturating_add(PORT_SCAN_SPAN)
        ))
    })?;

    engine.set_api_bound_port(Some(chosen_port));
    let shutdown = CancellationToken::new();
    let pending_handoffs = Arc::new(Mutex::new(HashMap::new()));

    let state = ApiState {
        engine: Arc::clone(&engine),
        bound_port: chosen_port,
        handoff_notifier,
        open_notifier,
        pending_handoffs: Arc::clone(&pending_handoffs),
    };

    let protected = Router::new()
        .route("/api/v1/resolve", post(resolve_url_handler))
        .route("/api/v1/open", post(open_target_handler))
        .route("/api/v1/tasks", get(list_tasks_handler).post(create_task_handler))
        .route("/api/v1/tasks/batch", post(batch_create_handler))
        .route("/api/v1/tasks/{id}", get(get_task_handler))
        .route("/api/v1/tasks/{id}", delete(delete_task_handler))
        .route("/api/v1/tasks/{id}/pause", post(pause_task_handler))
        .route("/api/v1/tasks/{id}/resume", post(resume_task_handler))
        .route("/api/v1/tasks/{id}/retry", post(retry_task_handler))
        .route("/api/v1/tasks/{id}/rename", post(rename_task_handler))
        .route("/api/v1/tasks/{id}/verify", post(verify_task_handler))
        .route("/api/v1/events", get(events_sse_handler))
        .route("/api/v1/extension/handoff", post(extension_handoff_handler))
        .route("/mcp", post(mcp_http_handler))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth_and_origin_guard));

    let app = Router::new()
        .route("/api/v1/health", get(health_handler))
        .route("/api/v1/extension/pair", get(extension_pair_handler).post(extension_pair_handler))
        .merge(protected)
        .layer(middleware::from_fn(cors_layer))
        .with_state(state);

    let shutdown_c = shutdown.clone();
    let engine_c = Arc::clone(&engine);
    tokio::spawn(async move {
        let res = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                shutdown_c.cancelled().await;
            })
            .await;
        if let Err(err) = res {
            warn!(error = %err, "Local API server stopped with error");
        }
        engine_c.set_api_bound_port(None);
    });

    info!(port = chosen_port, "Local API & MCP server listening on 127.0.0.1");

    Ok(Arc::new(LocalApiServer {
        bound_port: chosen_port,
        shutdown,
        pending_handoffs,
    }))
}

fn is_allowed_origin(origin: &str) -> bool {
    let lower = origin.trim().to_ascii_lowercase();
    lower.starts_with("chrome-extension://")
        || lower.starts_with("moz-extension://")
        || lower.starts_with("edge-extension://")
        || lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("tauri://")
        || lower.starts_with("http://tauri.localhost")
}

async fn cors_layer(req: Request, next: Next) -> Response {
    let origin_opt = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);

    if req.method() == Method::OPTIONS {
        if let Some(ref origin) = origin_opt {
            if !is_allowed_origin(origin) {
                return StatusCode::FORBIDDEN.into_response();
            }
        }
        let mut resp = StatusCode::NO_CONTENT.into_response();
        attach_cors_headers(resp.headers_mut(), origin_opt.as_deref());
        return resp;
    }

    let mut resp = next.run(req).await;
    attach_cors_headers(resp.headers_mut(), origin_opt.as_deref());
    resp
}

fn attach_cors_headers(headers: &mut HeaderMap, origin: Option<&str>) {
    if let Some(o) = origin.filter(|v| is_allowed_origin(v)) {
        if let Ok(hv) = HeaderValue::from_str(o) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
        }
    }
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Authorization, X-Veloce-Token, X-Veloce-Extension"),
    );
    // Required by Chromium Private Network Access (PNA) for extension fetches to 127.0.0.1
    headers.insert(
        header::HeaderName::from_static("access-control-allow-private-network"),
        HeaderValue::from_static("true"),
    );
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() || ab.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn extract_token(headers: &HeaderMap) -> Option<String> {
    if let Some(val) = headers.get("x-veloce-token").and_then(|v| v.to_str().ok()) {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

async fn auth_and_origin_guard(
    State(state): State<ApiState>,
    req: Request,
    next: Next,
) -> Response {
    if let Some(origin) = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if !is_allowed_origin(origin) {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "Origin not allowed" })),
            )
                .into_response();
        }
    }

    let expected = state.engine.preferences().api.token;
    let provided = extract_token(req.headers()).unwrap_or_default();
    if !constant_time_eq(&provided, &expected) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Invalid or missing API token" })),
        )
            .into_response();
    }

    let is_ext_header = req
        .headers()
        .get("x-veloce-extension")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == "1");
    let is_ext_origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase())
        .is_some_and(|lower| {
            lower.starts_with("chrome-extension://")
                || lower.starts_with("edge-extension://")
                || lower.starts_with("moz-extension://")
        });
    if is_ext_header || is_ext_origin {
        state.engine.mark_extension_seen();
    }

    next.run(req).await
}

async fn extension_pair_handler(State(state): State<ApiState>, headers: HeaderMap) -> Response {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let is_ext_origin = origin.starts_with("chrome-extension://")
        || origin.starts_with("edge-extension://")
        || origin.starts_with("moz-extension://");
    let has_ext_header = headers
        .get("x-veloce-extension")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == "1");
    // Some Chromium MV3 builds omit Origin on loopback GET requests covered by host_permissions;
    // allow those when the non-simple X-Veloce-Extension header is present and no web Origin is sent.
    let allowed_no_origin = origin.is_empty() && has_ext_header;
    if !is_ext_origin && !allowed_no_origin {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "Extension origin required for automatic pairing" })),
        )
            .into_response();
    }
    state.engine.mark_extension_seen();
    let prefs = state.engine.preferences();
    Json(json!({
        "ok": true,
        "name": "Veloce",
        "port": state.bound_port,
        "token": prefs.api.token,
        "confirmDownloads": prefs.api.extension_confirm_downloads,
        "interceptedBrowsers": prefs.intercepted_browsers,
    }))
    .into_response()
}

async fn health_handler(State(state): State<ApiState>, headers: HeaderMap) -> Json<Value> {
    let is_ext_header = headers
        .get("x-veloce-extension")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == "1");
    let is_ext_origin = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase())
        .is_some_and(|lower| {
            lower.starts_with("chrome-extension://")
                || lower.starts_with("edge-extension://")
                || lower.starts_with("moz-extension://")
        });
    if is_ext_header || is_ext_origin {
        state.engine.mark_extension_seen();
    }
    Json(json!({
        "ok": true,
        "name": "Veloce",
        "version": env!("CARGO_PKG_VERSION"),
        "port": state.bound_port,
    }))
}

#[derive(Deserialize)]
struct OpenBody {
    target: String,
}

async fn open_target_handler(
    State(state): State<ApiState>,
    Json(body): Json<OpenBody>,
) -> Response {
    let target = body.target.trim().to_string();
    if target.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "Empty target".to_string());
    }
    if let Some(ref notifier) = state.open_notifier {
        notifier(target);
        return (StatusCode::OK, Json(json!({ "ok": true }))).into_response();
    }
    (StatusCode::ACCEPTED, Json(json!({ "ok": true, "queued": false }))).into_response()
}

#[derive(Deserialize)]
struct ResolveBody {
    url: String,
    headers: Option<HashMap<String, String>>,
    referer: Option<String>,
}

async fn resolve_url_handler(
    State(state): State<ApiState>,
    Json(body): Json<ResolveBody>,
) -> Response {
    match state
        .engine
        .resolve_input(&body.url, body.headers.as_ref(), body.referer.as_deref())
        .await
    {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

#[derive(Deserialize)]
struct ListQuery {
    status: Option<String>,
}

async fn list_tasks_handler(
    State(state): State<ApiState>,
    Query(query): Query<ListQuery>,
) -> Response {
    match state.engine.get_snapshot() {
        Ok(mut snap) => {
            if let Some(ref st) = query.status {
                let target = TaskStatus::from_db(st);
                snap.tasks.retain(|t| t.record.status == target);
            }
            (StatusCode::OK, Json(snap)).into_response()
        }
        Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    }
}

async fn get_task_handler(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.engine.get_task_view(&id) {
        Ok(view) => (StatusCode::OK, Json(view)).into_response(),
        Err(VeloceError::TaskNotFound(msg)) => api_error(StatusCode::NOT_FOUND, msg),
        Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    }
}

async fn create_task_handler(
    State(state): State<ApiState>,
    Json(req): Json<CreateTaskRequest>,
) -> Response {
    match state.engine.create_task(req) {
        Ok(task) => (StatusCode::CREATED, Json(task)).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

async fn batch_create_handler(
    State(state): State<ApiState>,
    Json(req): Json<BatchCreateRequest>,
) -> Response {
    match state.engine.create_batch_tasks(req) {
        Ok(tasks) => (StatusCode::CREATED, Json(json!({ "tasks": tasks }))).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

async fn pause_task_handler(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.engine.pause_task(&id) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(VeloceError::TaskNotFound(msg)) => api_error(StatusCode::NOT_FOUND, msg),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

async fn resume_task_handler(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.engine.resume_task(&id) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(VeloceError::TaskNotFound(msg)) => api_error(StatusCode::NOT_FOUND, msg),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

async fn retry_task_handler(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.engine.retry_task(&id) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(VeloceError::TaskNotFound(msg)) => api_error(StatusCode::NOT_FOUND, msg),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RenameBody {
    filename: String,
}

async fn rename_task_handler(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<RenameBody>,
) -> Response {
    match state.engine.rename_completed_task(&id, &body.filename) {
        Ok(task) => (StatusCode::OK, Json(task)).into_response(),
        Err(VeloceError::TaskNotFound(msg)) => api_error(StatusCode::NOT_FOUND, msg),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VerifyBody {
    algorithm: Option<HashAlgorithm>,
    expected: Option<String>,
}

async fn verify_task_handler(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<VerifyBody>,
) -> Response {
    let algo = body.algorithm.unwrap_or(HashAlgorithm::Sha256);
    match state.engine.verify_task_hash(&id, algo, body.expected).await {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(VeloceError::TaskNotFound(msg)) => api_error(StatusCode::NOT_FOUND, msg),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteQuery {
    delete_files: Option<bool>,
}

async fn delete_task_handler(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<DeleteQuery>,
) -> Response {
    match state.engine.delete_task(&id, query.delete_files.unwrap_or(false)) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(VeloceError::TaskNotFound(msg)) => api_error(StatusCode::NOT_FOUND, msg),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

async fn events_sse_handler(
    State(state): State<ApiState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let initial = state
        .engine
        .get_snapshot()
        .ok()
        .and_then(|s| serde_json::to_string(&s).ok())
        .map(|data| Ok(Event::default().event("snapshot").data(data)));

    let rx = state.engine.subscribe();
    let live = BroadcastStream::new(rx).filter_map(|msg| {
        let snap = msg.ok()?;
        let data = serde_json::to_string(&snap).ok()?;
        Some(Ok(Event::default().event("snapshot").data(data)))
    });

    let combined = stream::iter(initial).chain(live);
    Sse::new(combined).keep_alive(KeepAlive::default())
}

fn detect_browser_id(user_agent: Option<&str>) -> Option<&'static str> {
    let ua = user_agent?.to_ascii_lowercase();
    if ua.contains("edg/") || ua.contains("edga/") || ua.contains("edgios/") {
        Some("edge")
    } else if ua.contains("opr/") || ua.contains("opera/") {
        Some("opera")
    } else if ua.contains("vivaldi") {
        Some("vivaldi")
    } else if ua.contains("brave") {
        Some("brave")
    } else if ua.contains("arc/") {
        Some("arc")
    } else if ua.contains("firefox/") {
        Some("firefox")
    } else if ua.contains("chrome/") || ua.contains("chromium/") {
        Some("chrome")
    } else {
        None
    }
}

async fn extension_handoff_handler(
    State(state): State<ApiState>,
    Json(req): Json<ExtensionHandoffRequest>,
) -> Response {
    state.engine.mark_extension_seen();
    let prefs = state.engine.preferences();
    if req.force_confirm != Some(true) && !prefs.intercepted_browsers.is_empty() {
        if let Some(browser) = detect_browser_id(req.user_agent.as_deref()) {
            let allowed = prefs
                .intercepted_browsers
                .iter()
                .any(|b| b.eq_ignore_ascii_case(browser));
            if !allowed {
                return (
                    StatusCode::OK,
                    Json(ExtensionHandoffResponse {
                        action: "returned_to_browser".to_string(),
                        task_id: None,
                        cooldown_seconds: Some(0),
                    }),
                )
                    .into_response();
            }
        }
    }
    let need_confirm = req.force_confirm.unwrap_or(true) && state.handoff_notifier.is_some();

    let mut headers = HashMap::new();
    if let Some(ref cookie) = req.cookie.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        headers.insert("Cookie".to_string(), cookie.to_string());
    }
    if let Some(ref ua) = req.user_agent.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        headers.insert("User-Agent".to_string(), ua.to_string());
    }

    let mut normalized_hint = req
        .filename_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !is_opaque_filename(s))
        .map(ToString::to_string)
        .or_else(|| filename_from_url(&req.url).filter(|s| !is_opaque_filename(s)));

    let mut resolved_file_size = req.file_size.filter(|&sz| sz > 0);
    let mut resolved_mime_type = req
        .mime_type
        .as_deref()
        .map(|s| s.split(';').next().unwrap_or(s).trim())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    // For URLs whose path/query only carry an opaque ID (e.g. itch.io R2 `/game/830896/19069465`),
    // run a quick Range 0-0 probe with the forwarded headers before displaying the handoff panel
    // so Content-Disposition filename, size, and MIME type are populated immediately.
    if need_confirm
        && (normalized_hint.is_none()
            || resolved_file_size.is_none()
            || resolved_mime_type.is_none())
    {
        let probe_headers = if headers.is_empty() {
            None
        } else {
            Some(&headers)
        };
        if let Ok(Ok(probe)) = tokio::time::timeout(
            Duration::from_millis(2500),
            state
                .engine
                .probe_url(&req.url, probe_headers, req.referer.as_deref()),
        )
        .await
        {
            if normalized_hint.is_none() && !probe.filename.trim().is_empty() {
                if !is_opaque_filename(&probe.filename) || probe.filename.contains('.') {
                    normalized_hint = Some(probe.filename);
                }
            }
            if resolved_file_size.is_none() {
                resolved_file_size = probe.total_bytes.filter(|&sz| sz > 0);
            }
            if resolved_mime_type.is_none() {
                resolved_mime_type = probe
                    .content_type
                    .as_deref()
                    .map(|s| s.split(';').next().unwrap_or(s).trim())
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
            }
        }
    }

    if !need_confirm {
        let create_req = CreateTaskRequest {
            url: req.url,
            filename: None,
            browser_filename_hint: normalized_hint,
            save_dir: None,
            max_connections: None,
            speed_limit_bps: None,
            headers: if headers.is_empty() { None } else { Some(headers) },
            referer: req.referer,
            auto_categorize: None,
            start_immediately: Some(true),
            protocol: None,
            media_options: None,
            bt_options: None,
        };
        return match state.engine.create_task(create_req) {
            Ok(task) => (
                StatusCode::CREATED,
                Json(ExtensionHandoffResponse {
                    action: "accepted".to_string(),
                    task_id: Some(task.id),
                    cooldown_seconds: None,
                }),
            )
                .into_response(),
            Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
        };
    }

    let rules = state.engine.list_category_rules().unwrap_or_default();
    let name_for_cat = normalized_hint.as_deref().unwrap_or("download");
    let suggested_dir = if prefs.auto_categorize {
        let (path, _) =
            classify_directory(name_for_cat, Path::new(&prefs.default_download_dir), &rules);
        normalize_display_path(&path)
    } else {
        prefs.default_download_dir.clone()
    };

    let handoff_id = Uuid::now_v7().to_string();
    let payload = PendingHandoffPayload {
        handoff_id: handoff_id.clone(),
        url: req.url.clone(),
        filename_hint: normalized_hint.clone(),
        referer: req.referer.clone(),
        page_url: req.page_url.clone(),
        file_size: resolved_file_size,
        mime_type: resolved_mime_type,
        suggested_dir,
        default_connections: prefs.default_connections,
    };

    let handoff_url = req.url.clone();
    let handoff_hint = normalized_hint;
    let handoff_referer = req.referer.clone();

    struct PendingHandoffGuard {
        map: Arc<Mutex<HashMap<String, PendingHandoffEntry>>>,
        id: String,
    }
    impl Drop for PendingHandoffGuard {
        fn drop(&mut self) {
            if let Ok(mut g) = self.map.lock() {
                g.remove(&self.id);
            }
        }
    }

    let (tx, rx) = oneshot::channel::<HandoffResolution>();
    let entry = PendingHandoffEntry { tx };
    if let Ok(mut g) = state.pending_handoffs.lock() {
        g.insert(handoff_id.clone(), entry);
    }
    let guard = PendingHandoffGuard {
        map: Arc::clone(&state.pending_handoffs),
        id: handoff_id.clone(),
    };

    if let Some(ref notifier) = state.handoff_notifier {
        notifier(payload);
    }

    let decision = tokio::time::timeout(HANDOFF_CONFIRM_TIMEOUT, rx).await;
    drop(guard);

    let cooldown_secs = if prefs.api.extension_cancel_cooldown {
        DEFAULT_COOLDOWN_SECONDS
    } else {
        0
    };

    match decision {
        Ok(Ok(res)) if res.action == "accept" => {
            let create_req = CreateTaskRequest {
                url: handoff_url,
                filename: res.filename,
                browser_filename_hint: handoff_hint,
                save_dir: res.save_dir,
                max_connections: res.max_connections,
                speed_limit_bps: None,
                headers: if headers.is_empty() { None } else { Some(headers) },
                referer: handoff_referer,
                auto_categorize: Some(false),
                start_immediately: Some(true),
                protocol: None,
                media_options: None,
                bt_options: None,
            };
            match state.engine.create_task(create_req) {
                Ok(task) => (
                    StatusCode::OK,
                    Json(ExtensionHandoffResponse {
                        action: "accepted".to_string(),
                        task_id: Some(task.id),
                        cooldown_seconds: None,
                    }),
                )
                    .into_response(),
                Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
            }
        }
        Ok(Ok(res)) if res.action == "return_to_browser" => (
            StatusCode::OK,
            Json(ExtensionHandoffResponse {
                action: "returned_to_browser".to_string(),
                task_id: None,
                cooldown_seconds: Some(cooldown_secs),
            }),
        )
            .into_response(),
        Ok(Ok(res)) if res.action == "cancel" => (
            StatusCode::OK,
            Json(ExtensionHandoffResponse {
                action: "cancelled".to_string(),
                task_id: None,
                cooldown_seconds: Some(cooldown_secs),
            }),
        )
            .into_response(),
        _ => (
            StatusCode::OK,
            Json(ExtensionHandoffResponse {
                action: "cancelled".to_string(),
                task_id: None,
                cooldown_seconds: Some(0),
            }),
        )
            .into_response(),
    }
}

async fn mcp_http_handler(State(state): State<ApiState>, Json(body): Json<Value>) -> Response {
    match handle_mcp_request(&state.engine, body).await {
        Some(reply) => (StatusCode::OK, Json(reply)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

fn api_error(status: StatusCode, message: String) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

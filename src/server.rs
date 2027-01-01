//! HTTP layer: embedded web assets and the JSON API.
//!
//! The Vue 3 + Ant Design Vue bundle built into `web/dist` is compiled into the
//! binary with `include_str!`; at runtime the executable does not read any
//! HTML/CSS/JS from disk.

use axum::{
    body::{Body, Bytes},
    extract::{rejection::JsonRejection, DefaultBodyLimit, Path, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::model::{
    DataTypeMappingDef, DatabaseDetail, DictDef, DomainDef, ProjectInfo, ProjectSummary, Property,
    TypeSupportDef, ViewDef, ENGINE_DEFINITIONS,
};
use crate::settings;
use crate::store::{
    DataTypeEdit, DatabaseEditError, DatabaseInfoUpdate, DictEdit, DictItemEdit, DomainEdit,
    FieldEdit, IndexEdit, ProjectEditError, ProjectStore, ProjectView, RelationEdit,
    TableDetailsEdit, TableEditError, ViewEdit, ViewFieldEdit, MAX_DATABASE_NAME_CHARS,
    MAX_DB_NAME_CHARS, MAX_DRIVER_CHARS, MAX_FIELD_COMMENT_CHARS, MAX_FIELD_DEFAULT_CHARS,
    MAX_FIELD_KEY_CHARS, MAX_FIELD_LENGTH_CHARS, MAX_FIELD_NAME_CHARS, MAX_FIELD_TYPE_CHARS,
    MAX_FILENAME_CHARS, MAX_GROUP_NAME_CHARS, MAX_HOST_CHARS, MAX_PROJECT_DESCRIPTION_CHARS,
    MAX_PROJECT_NAME_CHARS, MAX_RELATION_DIAGRAM_CHARS, MAX_RELATION_LABEL_CHARS,
    MAX_TABLE_KEY_CHARS, MAX_TABLE_NAME_CHARS,
};
use crate::sync::{self, ApplyRequest, ConflictSelection, SettingsUpdate};

pub const INDEX_HTML: &str = include_str!("../web/dist/index.html");
pub const STYLES_CSS: &str = include_str!("../web/dist/assets/app.css");
pub const APP_JS: &str = include_str!("../web/dist/assets/app.js");
pub const FAVICON_ICO: &[u8] = include_bytes!("../packaging/icons/windows/app.ico");

/// Maximum accepted JSON payload for one imported project.
pub const MAX_UPLOAD_BYTES: usize = 32 * 1024 * 1024;

/// Information needed to relaunch the executable on a different port.
#[derive(Clone)]
pub struct RuntimeInfo {
    pub port: u16,
    pub host: IpAddr,
    pub executable: PathBuf,
    pub store_dir: PathBuf,
    pub no_open: bool,
}

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<ProjectStore>,
    sync_lock: Arc<Mutex<()>>,
    /// Notified by `POST /api/shutdown` or a port restart; consumed by the
    /// graceful shutdown future in `main.rs`.
    shutdown: Arc<tokio::sync::Notify>,
    runtime: Option<RuntimeInfo>,
}

impl AppState {
    pub fn new(store: ProjectStore) -> Self {
        Self {
            store: Arc::new(store),
            sync_lock: Arc::new(Mutex::new(())),
            shutdown: Arc::new(tokio::sync::Notify::new()),
            runtime: None,
        }
    }

    pub fn with_runtime(store: ProjectStore, runtime: RuntimeInfo) -> Self {
        Self {
            runtime: Some(runtime),
            ..Self::new(store)
        }
    }

    pub fn shutdown_notifier(&self) -> Arc<tokio::sync::Notify> {
        self.shutdown.clone()
    }

    fn lock_sync(&self) -> std::sync::MutexGuard<'_, ()> {
        self.sync_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Runs a synchronous sync task on Tokio's blocking pool while holding the
/// process-wide sync lock.  Git subprocesses are blocking calls, so running
/// them directly inside an async handler would stall a runtime worker.
async fn run_locked_sync<T, F>(state: &AppState, task: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> T + Send + 'static,
{
    let state = state.clone();
    tokio::task::spawn_blocking(move || {
        let _guard = state.lock_sync();
        task(&state)
    })
    .await
    .map_err(|err| format!("同步任务执行中断：{err}"))
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/favicon.ico", get(favicon))
        .route("/assets/app.css", get(styles))
        .route("/assets/app.js", get(script))
        .route("/api/health", get(health))
        .route("/api/meta", get(meta))
        .route("/api/shutdown", post(shutdown))
        .route("/api/settings/port", axum::routing::put(update_port))
        .route("/api/projects", get(list_projects).post(create_project))
        .route("/api/projects/import", post(import_project))
        .route(
            "/api/projects/{id}",
            get(get_project)
                .patch(update_project)
                .delete(delete_project),
        )
        .route("/api/projects/{id}/export", get(export_project))
        .route("/api/projects/{id}/databases", post(create_database))
        .route(
            "/api/projects/{id}/databases/{db_id}",
            axum::routing::patch(update_database).delete(delete_database),
        )
        .route(
            "/api/projects/{id}/databases/{db_id}/info",
            axum::routing::patch(update_database_info),
        )
        .route("/api/projects/{id}/groups", post(create_group))
        .route(
            "/api/projects/{id}/groups/{group_id}",
            axum::routing::patch(rename_group),
        )
        .route("/api/projects/{id}/tables", post(create_table))
        .route(
            "/api/projects/{id}/tables/{table_key}",
            axum::routing::patch(update_table).delete(delete_table),
        )
        .route(
            "/api/projects/{id}/tables/{table_key}/fields",
            post(create_field),
        )
        .route(
            "/api/projects/{id}/tables/{table_key}/fields/{field_key}",
            axum::routing::patch(update_field).delete(delete_field),
        )
        .route("/api/projects/{id}/relations", post(create_relation))
        .route(
            "/api/projects/{id}/relations/{relation_id}",
            axum::routing::patch(update_relation).delete(delete_relation),
        )
        .route(
            "/api/projects/{id}/tables/{table_key}/indexes",
            post(create_index),
        )
        .route(
            "/api/projects/{id}/tables/{table_key}/indexes/{index_key}",
            axum::routing::patch(update_index).delete(delete_index),
        )
        .route("/api/projects/{id}/dicts", post(create_dict))
        .route(
            "/api/projects/{id}/dicts/{dict_id}",
            axum::routing::patch(update_dict).delete(delete_dict),
        )
        .route("/api/projects/{id}/domains", post(create_domain))
        .route(
            "/api/projects/{id}/domains/{domain_id}",
            axum::routing::patch(update_domain).delete(delete_domain),
        )
        .route("/api/projects/{id}/data-types", post(create_data_type))
        .route(
            "/api/projects/{id}/data-types/{type_id}",
            axum::routing::patch(update_data_type).delete(delete_data_type),
        )
        .route("/api/projects/{id}/views", post(create_view))
        .route(
            "/api/projects/{id}/views/{view_id}",
            axum::routing::patch(update_view).delete(delete_view),
        )
        .route("/api/projects/{id}/conflict/compare", get(compare_conflict))
        .route(
            "/api/projects/{id}/conflict/resolve",
            post(resolve_conflict),
        )
        .route("/api/sync/status", get(sync_status))
        .route("/api/sync/compare", post(sync_compare))
        .route("/api/sync/apply", post(sync_apply))
        .route(
            "/api/sync/settings",
            get(get_sync_settings).put(update_sync_settings),
        )
        .layer(middleware::from_fn(origin_guard))
        .layer(middleware::from_fn(security_headers))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .fallback(fallback)
        .with_state(state)
}

/// Reject cross-origin browser writes.  Non-browser clients that do not send
/// an `Origin` header are still allowed; when the header is present it must
/// match the request's `Host` (same-origin).
async fn origin_guard(request: Request, next: Next) -> Response {
    let is_read = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if !is_read {
        if let Some(origin) = request.headers().get(header::ORIGIN) {
            let origin = origin.to_str().unwrap_or("");
            let host = request
                .headers()
                .get(header::HOST)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("");
            if !same_origin(origin, host) {
                return json_error(
                    StatusCode::FORBIDDEN,
                    "拒绝跨站请求：Origin 与当前服务地址不一致。",
                );
            }
        }
    }
    next.run(request).await
}

const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src 'self' https://api.github.com http://127.0.0.1:* http://localhost:*; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";
/// GitHub repository used for update checks (`/releases/latest`).
const UPDATE_REPOSITORY: &str = "joshinn/dbmaner";

async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

fn same_origin(origin: &str, host: &str) -> bool {
    let Some(authority) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = authority.trim_end_matches('/');
    !host.trim().is_empty() && authority.eq_ignore_ascii_case(host.trim())
}

fn is_json_content_type(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| {
            value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
        .unwrap_or(false)
}

fn asset_response(body: &'static str, content_type: &'static str) -> Response {
    let mut response = Response::new(Body::from(body));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

fn html_response() -> Response {
    asset_response(INDEX_HTML, "text/html; charset=utf-8")
}

fn json_no_store<T: Serialize>(value: T) -> Response {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        Json(value),
    )
        .into_response()
}

fn json_error(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "error": message.into() })),
    )
        .into_response()
}

async fn index() -> Response {
    html_response()
}

async fn favicon() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("image/x-icon"),
        )],
        FAVICON_ICO,
    )
        .into_response()
}

async fn styles() -> Response {
    asset_response(STYLES_CSS, "text/css; charset=utf-8")
}

async fn script() -> Response {
    asset_response(APP_JS, "text/javascript; charset=utf-8")
}

async fn meta(State(state): State<AppState>) -> Response {
    let engines: Vec<Value> = ENGINE_DEFINITIONS
        .iter()
        .map(|definition| {
            json!({
                "key": definition.key,
                "label": definition.label,
                "supportKey": definition.support_key,
                "defaultDriver": definition.default_driver,
            })
        })
        .collect();
    json_no_store(json!({
        "version": env!("DBMANER_VERSION"),
        "repository": UPDATE_REPOSITORY,
        "port": state.runtime.as_ref().map(|runtime| runtime.port),
        "engines": engines,
        "limits": {
            "filename": MAX_FILENAME_CHARS,
            "projectName": MAX_PROJECT_NAME_CHARS,
            "projectDescription": MAX_PROJECT_DESCRIPTION_CHARS,
            "databaseName": MAX_DATABASE_NAME_CHARS,
            "tableKey": MAX_TABLE_KEY_CHARS,
            "tableName": MAX_TABLE_NAME_CHARS,
            "groupName": MAX_GROUP_NAME_CHARS,
            "fieldKey": MAX_FIELD_KEY_CHARS,
            "fieldName": MAX_FIELD_NAME_CHARS,
            "fieldType": MAX_FIELD_TYPE_CHARS,
            "fieldLength": MAX_FIELD_LENGTH_CHARS,
            "fieldComment": MAX_FIELD_COMMENT_CHARS,
            "fieldDefault": MAX_FIELD_DEFAULT_CHARS,
            "relationLabel": MAX_RELATION_LABEL_CHARS,
            "relationDiagram": MAX_RELATION_DIAGRAM_CHARS,
            "host": MAX_HOST_CHARS,
            "database": MAX_DB_NAME_CHARS,
            "driver": MAX_DRIVER_CHARS,
        }
    }))
}

/// Ask the running server process to shut down gracefully.  The response is
/// sent first; the server stops accepting connections and exits once in-flight
/// requests finish.
async fn shutdown(State(state): State<AppState>) -> Response {
    state.shutdown.notify_one();
    json_no_store(json!({ "shuttingDown": true }))
}

#[derive(Deserialize)]
struct PortUpdate {
    port: u16,
}

/// Persist a new listening port and relaunch the executable on that port.
async fn update_port(
    State(state): State<AppState>,
    payload: Result<Json<PortUpdate>, JsonRejection>,
) -> Response {
    let payload = match payload {
        Ok(Json(payload)) => payload,
        Err(_) => return json_error(StatusCode::BAD_REQUEST, "请提供有效的端口号（1-65535）。"),
    };
    if payload.port == 0 {
        return json_error(StatusCode::BAD_REQUEST, "端口号需在 1-65535 之间。");
    }
    let Some(runtime) = state.runtime.clone() else {
        return json_error(StatusCode::SERVICE_UNAVAILABLE, "当前环境不支持重启服务。");
    };
    if payload.port == runtime.port {
        return json_no_store(json!({ "port": runtime.port, "restarting": false }));
    }
    if let Err(err) = TcpListener::bind(SocketAddr::new(runtime.host, payload.port)) {
        return json_error(
            StatusCode::CONFLICT,
            format!("端口 {} 已被占用或无法监听：{err}", payload.port),
        );
    }
    if let Err(err) = settings::save_port(&runtime.store_dir, payload.port) {
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, err);
    }
    // The replacement process has to acquire the store's single-instance lock
    // itself, so release it first and take it back if the replacement fails.
    state.store.release_lock();
    let mut child = match spawn_restart(&runtime, payload.port) {
        Ok(child) => child,
        Err(err) => {
            restore_after_failed_restart(&state, &runtime);
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("无法启动新端口的服务进程：{err}"),
            );
        }
    };
    if let Err(message) = wait_for_new_process(&runtime, payload.port, &mut child).await {
        let _ = child.kill();
        let _ = child.wait();
        restore_after_failed_restart(&state, &runtime);
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, message);
    }
    state.shutdown.notify_one();
    println!("  端口已修改为 {}，正在重启 dbManer…", payload.port);
    json_no_store(json!({ "port": payload.port, "restarting": true }))
}

/// Reverts the saved port and re-acquires the store lock after a failed
/// restart so the current process keeps running as the single instance.
fn restore_after_failed_restart(state: &AppState, runtime: &RuntimeInfo) {
    let _ = settings::save_port(&runtime.store_dir, runtime.port);
    if let Err(err) = state.store.reacquire_lock() {
        eprintln!("警告：端口切换失败后无法重新获取单实例锁：{err}");
    }
}

/// Waits until the replacement process accepts connections on the target port
/// or exits.  Bounds the wait so a stuck child never blocks the response.
async fn wait_for_new_process(
    runtime: &RuntimeInfo,
    port: u16,
    child: &mut Child,
) -> Result<(), String> {
    let connect_host = if runtime.host.is_unspecified() {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        runtime.host
    };
    let addr = SocketAddr::new(connect_host, port);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "新服务进程提前退出（{status}），端口已恢复为 {}。",
                runtime.port
            ));
        }
        let connected = tokio::time::timeout(
            Duration::from_millis(300),
            tokio::net::TcpStream::connect(addr),
        )
        .await
        .is_ok_and(|result| result.is_ok());
        if connected {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(format!(
                "新服务未能在端口 {port} 上就绪，端口已恢复为 {}。",
                runtime.port
            ));
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

fn spawn_restart(runtime: &RuntimeInfo, port: u16) -> std::io::Result<Child> {
    let mut command = Command::new(&runtime.executable);
    command
        .arg("--store")
        .arg(&runtime.store_dir)
        .arg("--host")
        .arg(runtime.host.to_string())
        .arg("--port")
        .arg(port.to_string());
    if runtime.no_open {
        command.arg("--no-open");
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: survive parent exit.
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()
}

async fn health(State(state): State<AppState>) -> Response {
    json_no_store(json!({
        "status": "ok",
        "projects": state.store.count(),
    }))
}

async fn list_projects(State(state): State<AppState>) -> Response {
    let conflicts = sync::conflict_map(state.store.dir());
    let projects: Vec<Value> = state
        .store
        .list_summaries()
        .into_iter()
        .map(|summary| {
            let mut value = serde_json::to_value(summary).unwrap_or_else(|_| json!({}));
            if let Some(object) = value.as_object_mut() {
                let conflict =
                    conflicts.get(object.get("id").and_then(Value::as_str).unwrap_or(""));
                object.insert(
                    "syncState".to_string(),
                    json!(if conflict.is_some() {
                        "conflict"
                    } else {
                        "synced"
                    }),
                );
                if let Some(meta) = conflict {
                    object.insert("syncConflict".to_string(), json!(meta));
                }
            }
            value
        })
        .collect();
    json_no_store(json!({ "projects": projects }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectResponse<'a> {
    project: &'a ProjectInfo,
    databases: Vec<&'a DatabaseDetail>,
    dictionaries: &'a [DictDef],
    domains: &'a [DomainDef],
    data_types: &'a [DataTypeMappingDef],
    views: &'a [ViewDef],
    type_supports: &'a [TypeSupportDef],
}

async fn get_project(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.get(&id) {
        Some(view) => {
            let databases = view.model.databases.iter().map(|db| &db.detail).collect();
            let payload = ProjectResponse {
                project: &view.model.project,
                databases,
                dictionaries: &view.model.dictionaries,
                domains: &view.model.domains,
                data_types: &view.model.data_types,
                views: &view.model.views,
                type_supports: &view.model.type_supports,
            };
            let conflict = sync::conflict_map(state.store.dir()).remove(&id);
            let mut value = serde_json::to_value(payload).unwrap_or_else(|_| json!({}));
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "syncState".to_string(),
                    json!(if conflict.is_some() {
                        "conflict"
                    } else {
                        "synced"
                    }),
                );
                if let Some(meta) = conflict {
                    object.insert("syncConflict".to_string(), json!(meta));
                }
            }
            json_no_store(value)
        }
        None => json_error(
            StatusCode::NOT_FOUND,
            format!("未找到项目「{id}」，它可能已被移除。"),
        ),
    }
}

async fn export_project(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.export_project(&id) {
        Ok(Some(body)) => {
            let mut response = Response::new(Body::from(body));
            let headers = response.headers_mut();
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            );
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            headers.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            response
        }
        Ok(None) => json_error(
            StatusCode::NOT_FOUND,
            format!("未找到项目「{id}」，它可能已被移除。"),
        ),
        Err(message) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("导出失败：{message}"),
        ),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct CreateProjectRequest {
    name: String,
    description: Option<String>,
    describe: Option<String>,
}

async fn create_project(
    State(state): State<AppState>,
    payload: Result<Json<CreateProjectRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let description = payload.description.or(payload.describe).unwrap_or_default();
    match state.store.create_project(&payload.name, &description) {
        Ok(view) => {
            json_no_store_with_status(StatusCode::CREATED, json!({ "project": view.summary() }))
        }
        Err(error) => project_error_response(error),
    }
}

fn project_error_response(error: ProjectEditError) -> Response {
    let message = error.message();
    match error {
        ProjectEditError::Invalid(_) => json_error(StatusCode::BAD_REQUEST, message),
        ProjectEditError::Storage(_) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

fn json_no_store_with_status(status: StatusCode, value: Value) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        Json(value),
    )
        .into_response()
}

#[derive(Debug, Default, Deserialize)]
struct ImportQuery {
    #[serde(default)]
    filename: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResponse {
    created: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    project: ProjectSummary,
}

async fn import_project(
    State(state): State<AppState>,
    Query(query): Query<ImportQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_json_content_type(&headers) {
        return json_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "导入接口只接受 Content-Type: application/json。",
        );
    }
    let filename = query
        .filename
        .unwrap_or_else(|| "未命名项目.json".to_string());
    if body.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "文件内容为空，无法导入。");
    }
    let source = match std::str::from_utf8(&body) {
        Ok(source) => source,
        Err(_) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                "文件不是有效的 UTF-8 文本，无法解析为 JSON。",
            );
        }
    };

    match state.store.import_str(&filename, source) {
        Ok(outcome) => {
            let created = outcome.created();
            let project = outcome.view().summary();
            let message = if created {
                None
            } else {
                Some(format!(
                    "文件内容与已导入项目「{}」相同，已跳过。",
                    project.name
                ))
            };
            let status = if created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            };
            (
                status,
                [(header::CACHE_CONTROL, "no-store")],
                Json(ImportResponse {
                    created,
                    message,
                    project,
                }),
            )
                .into_response()
        }
        Err(error) => project_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProjectRequest {
    #[serde(default)]
    name: String,
    /// Optional: when omitted the current description is kept.  An empty
    /// string clears the description.
    #[serde(default)]
    description: Option<String>,
}

async fn update_project(
    State(state): State<AppState>,
    Path(id): Path<String>,
    payload: Result<Json<UpdateProjectRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };

    match state
        .store
        .update_details(&id, &payload.name, payload.description.as_deref())
    {
        Ok(Some(view)) => json_no_store(json!({ "project": view.summary() })),
        Ok(None) => json_error(StatusCode::NOT_FOUND, format!("未找到项目「{id}」。")),
        Err(error) => project_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
struct DatabaseNameRequest {
    #[serde(default)]
    name: String,
}

fn project_payload_response(view: &ProjectView, status: StatusCode) -> Response {
    let databases = view.model.databases.iter().map(|db| &db.detail).collect();
    let payload = ProjectResponse {
        project: &view.model.project,
        databases,
        dictionaries: &view.model.dictionaries,
        domains: &view.model.domains,
        data_types: &view.model.data_types,
        views: &view.model.views,
        type_supports: &view.model.type_supports,
    };
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        Json(payload),
    )
        .into_response()
}

fn database_error_response(error: DatabaseEditError) -> Response {
    let message = error.message();
    match error {
        DatabaseEditError::ProjectNotFound | DatabaseEditError::DatabaseNotFound => {
            json_error(StatusCode::NOT_FOUND, message)
        }
        DatabaseEditError::Invalid(_) => json_error(StatusCode::BAD_REQUEST, message),
        DatabaseEditError::Storage(_) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

async fn create_database(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    payload: Result<Json<DatabaseInfoRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let port = match parse_port_update(payload.port.as_ref()) {
        Ok(port) => port,
        Err(message) => return json_error(StatusCode::BAD_REQUEST, message),
    };
    let update = DatabaseInfoUpdate {
        name: payload.name,
        engine_key: payload.engine_key,
        host: payload.host,
        port,
        database: payload.database,
        driver: payload.driver,
    };
    match state.store.add_database_with_info(&project_id, &update) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => database_error_response(error),
    }
}

async fn update_database(
    State(state): State<AppState>,
    Path((project_id, database_id)): Path<(String, String)>,
    payload: Result<Json<DatabaseNameRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    match state
        .store
        .update_database(&project_id, &database_id, &payload.name)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => database_error_response(error),
    }
}

async fn delete_database(
    State(state): State<AppState>,
    Path((project_id, database_id)): Path<(String, String)>,
) -> Response {
    match state.store.remove_database(&project_id, &database_id) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => database_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DatabaseInfoRequest {
    name: String,
    engine_key: Option<String>,
    host: Option<String>,
    port: Option<Value>,
    database: Option<String>,
    driver: Option<String>,
}

fn parse_port_update(value: Option<&Value>) -> Result<Option<Option<u16>>, String> {
    let invalid = || "端口必须是 1-65535 之间的整数，或留空。".to_string();
    match value {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() {
                return Ok(Some(None));
            }
            let port: u16 = text.parse().map_err(|_| invalid())?;
            if port == 0 {
                return Err(invalid());
            }
            Ok(Some(Some(port)))
        }
        Some(Value::Number(number)) => {
            let port = number.as_u64().ok_or_else(invalid)?;
            if !(1..=65535).contains(&port) {
                return Err(invalid());
            }
            Ok(Some(Some(port as u16)))
        }
        Some(_) => Err(invalid()),
    }
}

async fn update_database_info(
    State(state): State<AppState>,
    Path((project_id, database_id)): Path<(String, String)>,
    payload: Result<Json<DatabaseInfoRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let port = match parse_port_update(payload.port.as_ref()) {
        Ok(port) => port,
        Err(message) => return json_error(StatusCode::BAD_REQUEST, message),
    };
    let update = DatabaseInfoUpdate {
        name: payload.name,
        engine_key: payload.engine_key,
        host: payload.host,
        port,
        database: payload.database,
        driver: payload.driver,
    };
    match state
        .store
        .update_database_info(&project_id, &database_id, &update)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => database_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PropertyRequest {
    key: String,
    value: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct CreateTableRequest {
    key: String,
    name: String,
    group_id: String,
    comment: Option<String>,
    properties: Option<Vec<PropertyRequest>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct FieldRequest {
    key: String,
    name: String,
    comment: String,
    data_type: String,
    length: String,
    scale: String,
    primary_key: bool,
    not_null: bool,
    auto_increment: bool,
    default_value: String,
    domain_key: Option<String>,
    dict_key: Option<String>,
}

impl From<FieldRequest> for FieldEdit {
    fn from(request: FieldRequest) -> Self {
        Self {
            key: request.key,
            name: request.name,
            comment: request.comment,
            data_type: request.data_type,
            length: request.length,
            scale: request.scale,
            primary_key: request.primary_key,
            not_null: request.not_null,
            auto_increment: request.auto_increment,
            default_value: request.default_value,
            domain_key: request.domain_key,
            dict_key: request.dict_key,
        }
    }
}

fn table_error_response(error: TableEditError) -> Response {
    let message = error.message();
    match error {
        TableEditError::ProjectNotFound
        | TableEditError::TableNotFound
        | TableEditError::FieldNotFound
        | TableEditError::RelationNotFound
        | TableEditError::GroupNotFound
        | TableEditError::IndexNotFound
        | TableEditError::DictNotFound
        | TableEditError::DomainNotFound
        | TableEditError::DataTypeNotFound
        | TableEditError::ViewNotFound => json_error(StatusCode::NOT_FOUND, message),
        TableEditError::Invalid(_) => json_error(StatusCode::BAD_REQUEST, message),
        TableEditError::Storage(_) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

#[derive(Debug, Default, Deserialize)]
struct CreateGroupRequest {
    #[serde(default)]
    name: String,
}

async fn create_group(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    payload: Result<Json<CreateGroupRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    match state.store.add_group(&project_id, &payload.name) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn rename_group(
    State(state): State<AppState>,
    Path((project_id, group_id)): Path<(String, String)>,
    payload: Result<Json<CreateGroupRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    match state
        .store
        .rename_group(&project_id, &group_id, &payload.name)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

fn table_details_edit(payload: CreateTableRequest) -> TableDetailsEdit {
    TableDetailsEdit {
        key: payload.key,
        name: payload.name,
        group_id: payload.group_id,
        comment: payload.comment,
        properties: payload.properties.map(|items| {
            items
                .into_iter()
                .map(|item| Property {
                    key: item.key,
                    value: item.value,
                })
                .collect()
        }),
    }
}

async fn create_table(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    payload: Result<Json<CreateTableRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    match state
        .store
        .add_table_with_details(&project_id, &table_details_edit(payload))
    {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn update_table(
    State(state): State<AppState>,
    Path((project_id, table_key)): Path<(String, String)>,
    payload: Result<Json<CreateTableRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    match state
        .store
        .update_table_details(&project_id, &table_key, &table_details_edit(payload))
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn delete_table(
    State(state): State<AppState>,
    Path((project_id, table_key)): Path<(String, String)>,
) -> Response {
    match state.store.remove_table(&project_id, &table_key) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn create_field(
    State(state): State<AppState>,
    Path((project_id, table_key)): Path<(String, String)>,
    payload: Result<Json<FieldRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let update = FieldEdit::from(payload);
    match state.store.add_field(&project_id, &table_key, &update) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn update_field(
    State(state): State<AppState>,
    Path((project_id, table_key, field_key)): Path<(String, String, String)>,
    payload: Result<Json<FieldRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let update = FieldEdit::from(payload);
    match state
        .store
        .update_field(&project_id, &table_key, &field_key, &update)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn delete_field(
    State(state): State<AppState>,
    Path((project_id, table_key, field_key)): Path<(String, String, String)>,
) -> Response {
    match state
        .store
        .remove_field(&project_id, &table_key, &field_key)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RelationRequest {
    relation: String,
    diagram: String,
    source_table: String,
    source_field: String,
    target_table: String,
    target_field: String,
}

impl From<RelationRequest> for RelationEdit {
    fn from(request: RelationRequest) -> Self {
        Self {
            relation: request.relation,
            diagram: request.diagram,
            source_table: request.source_table,
            source_field: request.source_field,
            target_table: request.target_table,
            target_field: request.target_field,
        }
    }
}

async fn create_relation(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    payload: Result<Json<RelationRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let update = RelationEdit::from(payload);
    match state.store.add_relation(&project_id, &update) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn update_relation(
    State(state): State<AppState>,
    Path((project_id, relation_id)): Path<(String, String)>,
    payload: Result<Json<RelationRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let update = RelationEdit::from(payload);
    match state
        .store
        .update_relation(&project_id, &relation_id, &update)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn delete_relation(
    State(state): State<AppState>,
    Path((project_id, relation_id)): Path<(String, String)>,
) -> Response {
    match state.store.remove_relation(&project_id, &relation_id) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct IndexFieldRequest {
    key: String,
    order: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct IndexRequest {
    key: String,
    caption: String,
    unique: bool,
    comment: String,
    fields: Vec<IndexFieldRequest>,
}

impl From<IndexRequest> for IndexEdit {
    fn from(request: IndexRequest) -> Self {
        Self {
            key: request.key,
            caption: request.caption,
            unique: request.unique,
            comment: request.comment,
            fields: request
                .fields
                .into_iter()
                .map(|field| crate::model::IndexField {
                    key: field.key,
                    order: field.order,
                })
                .collect(),
        }
    }
}

async fn create_index(
    State(state): State<AppState>,
    Path((project_id, table_key)): Path<(String, String)>,
    payload: Result<Json<IndexRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = IndexEdit::from(payload);
    match state.store.add_index(&project_id, &table_key, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn update_index(
    State(state): State<AppState>,
    Path((project_id, table_key, index_key)): Path<(String, String, String)>,
    payload: Result<Json<IndexRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = IndexEdit::from(payload);
    match state
        .store
        .update_index(&project_id, &table_key, &index_key, &edit)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn delete_index(
    State(state): State<AppState>,
    Path((project_id, table_key, index_key)): Path<(String, String, String)>,
) -> Response {
    match state
        .store
        .remove_index(&project_id, &table_key, &index_key)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DictItemRequest {
    id: String,
    def_key: String,
    def_name: String,
    parent_key: String,
    sort: String,
    intro: String,
    #[serde(default = "default_enabled")]
    enabled: bool,
    attr1: String,
    attr2: String,
    attr3: String,
}

impl Default for DictItemRequest {
    fn default() -> Self {
        Self {
            id: String::new(),
            def_key: String::new(),
            def_name: String::new(),
            parent_key: String::new(),
            sort: String::new(),
            intro: String::new(),
            enabled: true,
            attr1: String::new(),
            attr2: String::new(),
            attr3: String::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DictRequest {
    def_key: String,
    def_name: String,
    intro: String,
    items: Vec<DictItemRequest>,
}

impl From<DictRequest> for DictEdit {
    fn from(request: DictRequest) -> Self {
        Self {
            def_key: request.def_key,
            def_name: request.def_name,
            intro: request.intro,
            items: request
                .items
                .into_iter()
                .map(|item| DictItemEdit {
                    id: item.id,
                    def_key: item.def_key,
                    def_name: item.def_name,
                    parent_key: item.parent_key,
                    sort: item.sort,
                    intro: item.intro,
                    enabled: item.enabled,
                    attr1: item.attr1,
                    attr2: item.attr2,
                    attr3: item.attr3,
                })
                .collect(),
        }
    }
}

async fn create_dict(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    payload: Result<Json<DictRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = DictEdit::from(payload);
    match state.store.add_dict(&project_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn update_dict(
    State(state): State<AppState>,
    Path((project_id, dict_id)): Path<(String, String)>,
    payload: Result<Json<DictRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = DictEdit::from(payload);
    match state.store.update_dict(&project_id, &dict_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn delete_dict(
    State(state): State<AppState>,
    Path((project_id, dict_id)): Path<(String, String)>,
) -> Response {
    match state.store.remove_dict(&project_id, &dict_id) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DomainRequest {
    def_key: String,
    def_name: String,
    apply_for: String,
    len: String,
    scale: String,
}

impl From<DomainRequest> for DomainEdit {
    fn from(request: DomainRequest) -> Self {
        Self {
            def_key: request.def_key,
            def_name: request.def_name,
            apply_for: request.apply_for,
            len: request.len,
            scale: request.scale,
        }
    }
}

async fn create_domain(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    payload: Result<Json<DomainRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = DomainEdit::from(payload);
    match state.store.add_domain(&project_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn update_domain(
    State(state): State<AppState>,
    Path((project_id, domain_id)): Path<(String, String)>,
    payload: Result<Json<DomainRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = DomainEdit::from(payload);
    match state.store.update_domain(&project_id, &domain_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn delete_domain(
    State(state): State<AppState>,
    Path((project_id, domain_id)): Path<(String, String)>,
) -> Response {
    match state.store.remove_domain(&project_id, &domain_id) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DataTypeRequest {
    def_key: String,
    def_name: String,
    types: std::collections::BTreeMap<String, String>,
}

impl From<DataTypeRequest> for DataTypeEdit {
    fn from(request: DataTypeRequest) -> Self {
        Self {
            def_key: request.def_key,
            def_name: request.def_name,
            types: request.types,
        }
    }
}

async fn create_data_type(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    payload: Result<Json<DataTypeRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = DataTypeEdit::from(payload);
    match state.store.add_data_type(&project_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn update_data_type(
    State(state): State<AppState>,
    Path((project_id, type_id)): Path<(String, String)>,
    payload: Result<Json<DataTypeRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = DataTypeEdit::from(payload);
    match state.store.update_data_type(&project_id, &type_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn delete_data_type(
    State(state): State<AppState>,
    Path((project_id, type_id)): Path<(String, String)>,
) -> Response {
    match state.store.remove_data_type(&project_id, &type_id) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ViewFieldRequest {
    def_key: String,
    def_name: String,
    comment: String,
    ref_entity: String,
    ref_entity_field: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ViewRequest {
    def_key: String,
    def_name: String,
    comment: String,
    fields: Vec<ViewFieldRequest>,
}

impl From<ViewRequest> for ViewEdit {
    fn from(request: ViewRequest) -> Self {
        Self {
            def_key: request.def_key,
            def_name: request.def_name,
            comment: request.comment,
            fields: request
                .fields
                .into_iter()
                .map(|field| ViewFieldEdit {
                    def_key: field.def_key,
                    def_name: field.def_name,
                    comment: field.comment,
                    ref_entity: field.ref_entity,
                    ref_entity_field: field.ref_entity_field,
                })
                .collect(),
        }
    }
}

async fn create_view(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    payload: Result<Json<ViewRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = ViewEdit::from(payload);
    match state.store.add_view(&project_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

async fn update_view(
    State(state): State<AppState>,
    Path((project_id, view_id)): Path<(String, String)>,
    payload: Result<Json<ViewRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let edit = ViewEdit::from(payload);
    match state.store.update_view(&project_id, &view_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn delete_view(
    State(state): State<AppState>,
    Path((project_id, view_id)): Path<(String, String)>,
) -> Response {
    match state.store.remove_view(&project_id, &view_id) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

async fn sync_status(State(state): State<AppState>) -> Response {
    match run_locked_sync(&state, |state| sync::status(&state.store)).await {
        Ok(result) => json_no_store(result),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

async fn sync_compare(State(state): State<AppState>) -> Response {
    match run_locked_sync(&state, |state| sync::compare(&state.store)).await {
        Ok(Ok(result)) => json_no_store(result),
        Ok(Err(message)) => json_error(StatusCode::BAD_REQUEST, message),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

async fn sync_apply(
    State(state): State<AppState>,
    payload: Result<Json<ApplyRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    match run_locked_sync(&state, move |state| sync::apply(&state.store, &payload)).await {
        Ok(Ok(result)) => json_no_store(result),
        Ok(Err(message)) => json_error(StatusCode::BAD_REQUEST, message),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

async fn get_sync_settings(State(state): State<AppState>) -> Response {
    json_no_store(sync::read_config(state.store.dir()))
}

async fn update_sync_settings(
    State(state): State<AppState>,
    payload: Result<Json<SettingsUpdate>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    match run_locked_sync(&state, move |state| {
        sync::update_settings(&state.store, payload)
    })
    .await
    {
        Ok(Ok(config)) => json_no_store(config),
        Ok(Err(message)) => json_error(StatusCode::BAD_REQUEST, message),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

async fn compare_conflict(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let result = {
        let id = id.clone();
        run_locked_sync(&state, move |state| {
            sync::compare_conflict(&state.store, &id)
        })
        .await
    };
    match result {
        Ok(Ok(result)) => json_no_store(result),
        Ok(Err(message)) => json_error(StatusCode::BAD_REQUEST, message),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ResolveConflictRequest {
    choice: String,
    selections: Vec<ConflictSelection>,
}

async fn resolve_conflict(
    State(state): State<AppState>,
    Path(id): Path<String>,
    payload: Result<Json<ResolveConflictRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(payload)) = payload else {
        return json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。");
    };
    let choice = payload.choice.trim().to_string();
    let selections = payload.selections;
    let result = {
        let id = id.clone();
        run_locked_sync(&state, move |state| {
            sync::resolve_conflict(&state.store, &id, &choice, &selections)
        })
        .await
    };
    match result {
        Ok(Ok(())) => json_no_store(json!({ "resolved": true, "id": id })),
        Ok(Err(message)) => json_error(StatusCode::BAD_REQUEST, message),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

async fn delete_project(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.remove(&id) {
        Ok(true) => json_no_store(json!({ "deleted": true, "id": id })),
        Ok(false) => json_error(StatusCode::NOT_FOUND, format!("未找到项目「{id}」。")),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

/// Serves the embedded single-page app for client-side routes such as
/// `/projects/<id>/databases/<db>/tables/<table>`; API and asset paths get
/// proper errors.
async fn fallback(method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") {
        return if method == Method::GET {
            json_error(StatusCode::NOT_FOUND, "接口不存在")
        } else {
            json_error(StatusCode::METHOD_NOT_ALLOWED, "请求方法不被支持")
        };
    }
    if path.starts_with("/assets/") {
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    }
    if method == Method::GET || method == Method::HEAD {
        html_response()
    } else {
        (StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed").into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_must_match_host() {
        assert!(same_origin("http://127.0.0.1:3860", "127.0.0.1:3860"));
        assert!(same_origin("http://localhost:3860", "LOCALHOST:3860"));
        assert!(!same_origin("http://evil.example", "127.0.0.1:3860"));
        assert!(!same_origin("null", "127.0.0.1:3860"));
        assert!(!same_origin("http://127.0.0.1:3860", ""));
        assert!(!same_origin("file:///tmp/x", "127.0.0.1:3860"));
        assert!(!same_origin(
            "http://127.0.0.1:3860.evil.example",
            "127.0.0.1:3860"
        ));
    }

    #[test]
    fn security_policy_blocks_framing_and_external_scripts() {
        assert!(CONTENT_SECURITY_POLICY.contains("frame-ancestors 'none'"));
        assert!(CONTENT_SECURITY_POLICY.contains("script-src 'self'"));
        assert!(CONTENT_SECURITY_POLICY.contains("connect-src 'self' https://api.github.com"));
        assert!(!CONTENT_SECURITY_POLICY.contains("script-src 'self' 'unsafe-inline'"));
    }

    #[test]
    fn import_requires_json_content_type() {
        let mut headers = HeaderMap::new();
        assert!(!is_json_content_type(&headers));
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
        assert!(!is_json_content_type(&headers));
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json; charset=utf-8"),
        );
        assert!(is_json_content_type(&headers));
    }

    use http_body_util::BodyExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tower::ServiceExt;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn test_app(label: &str) -> (Router, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "dbmaner-server-{label}-{}-{}",
            std::process::id(),
            TEST_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = ProjectStore::open(&dir).unwrap();
        (router(AppState::new(store)), dir)
    }

    async fn send(app: &Router, request: Request<Body>) -> Response {
        app.clone().oneshot(request).await.unwrap()
    }

    async fn json_body(response: Response) -> Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn shutdown_endpoint_notifies_and_returns_json() {
        let dir = std::env::temp_dir().join(format!(
            "dbmaner-server-shutdown-{}-{}",
            std::process::id(),
            TEST_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = ProjectStore::open(&dir).unwrap();
        let state = AppState::new(store);
        let notifier = state.shutdown_notifier();
        let app = router(state);

        let response = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/api/shutdown")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = json_body(response).await;
        assert_eq!(body["shuttingDown"], true);
        tokio::time::timeout(std::time::Duration::from_secs(1), notifier.notified())
            .await
            .expect("shutdown notifier should be triggered");
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn port_endpoint_validates_port_requires_runtime() {
        let dir = std::env::temp_dir().join(format!(
            "dbmaner-server-port-{}-{}",
            std::process::id(),
            TEST_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = ProjectStore::open(&dir).unwrap();
        let app = router(AppState::new(store));

        let invalid = send(
            &app,
            Request::builder()
                .method(Method::PUT)
                .uri("/api/settings/port")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"port":0}"#))
                .unwrap(),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);

        let no_runtime = send(
            &app,
            Request::builder()
                .method(Method::PUT)
                .uri("/api/settings/port")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"port":4123}"#))
                .unwrap(),
        )
        .await;
        assert_eq!(no_runtime.status(), StatusCode::SERVICE_UNAVAILABLE);
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn serves_home_meta_and_security_headers() {
        let (app, dir) = test_app("home");
        let response = send(
            &app,
            Request::builder().uri("/").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let headers = response.headers();
        assert!(headers
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("text/html"));
        assert!(headers.contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(headers.get(header::REFERRER_POLICY).unwrap(), "no-referrer");

        let meta = send(
            &app,
            Request::builder()
                .uri("/api/meta")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(meta.status(), StatusCode::OK);
        let meta_json = json_body(meta).await;
        assert!(meta_json["engines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|engine| engine["key"] == "generic" && engine["label"] == "逻辑模型"));
        assert_eq!(meta_json["limits"]["projectName"], 80);
        assert_eq!(meta_json["repository"], "joshinn/dbmaner");
        assert!(meta_json.get("port").is_some());
        assert!(!meta_json["version"].as_str().unwrap_or("").is_empty());

        let favicon = send(
            &app,
            Request::builder()
                .uri("/favicon.ico")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(favicon.status(), StatusCode::OK);
        assert_eq!(
            favicon.headers().get(header::CONTENT_TYPE).unwrap(),
            "image/x-icon"
        );
        let icon_bytes = axum::body::to_bytes(favicon.into_body(), 1024 * 1024)
            .await
            .unwrap();
        assert_eq!(&icon_bytes[..4], b"\x00\x00\x01\x00");
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn project_api_lifecycle_and_error_statuses() {
        let (app, dir) = test_app("lifecycle");
        let create = send(
            &app,
            Request::builder()
                .method("POST")
                .uri("/api/projects")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::HOST, "127.0.0.1:3860")
                .body(Body::from(r#"{"name":"接口项目","description":"描述"}"#))
                .unwrap(),
        )
        .await;
        assert_eq!(create.status(), StatusCode::CREATED);
        let created = json_body(create).await;
        let id = created["project"]["id"].as_str().unwrap().to_string();

        let list = send(
            &app,
            Request::builder()
                .uri("/api/projects")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(list.status(), StatusCode::OK);
        assert_eq!(
            json_body(list).await["projects"].as_array().unwrap().len(),
            1
        );

        // Validation errors stay 400.
        let invalid = send(
            &app,
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/projects/{id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"name":"   "}"#))
                .unwrap(),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);

        let remove = send(
            &app,
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/projects/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(remove.status(), StatusCode::OK);

        let missing = send(
            &app,
            Request::builder()
                .uri(format!("/api/projects/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn import_checks_content_type_and_origin() {
        let (app, dir) = test_app("import");
        let payload = r#"{"name":"导入项目","describe":"","dbConn":[],"dbConns":[],"entities":[],"viewGroups":[]}"#;

        let wrong_type = send(
            &app,
            Request::builder()
                .method("POST")
                .uri("/api/projects/import?filename=demo.json")
                .header(header::CONTENT_TYPE, "text/plain")
                .body(Body::from(payload))
                .unwrap(),
        )
        .await;
        assert_eq!(wrong_type.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

        let cross_origin = send(
            &app,
            Request::builder()
                .method("POST")
                .uri("/api/projects/import?filename=demo.json")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::HOST, "127.0.0.1:3860")
                .header(header::ORIGIN, "http://evil.example")
                .body(Body::from(payload))
                .unwrap(),
        )
        .await;
        assert_eq!(cross_origin.status(), StatusCode::FORBIDDEN);

        let ok = send(
            &app,
            Request::builder()
                .method("POST")
                .uri("/api/projects/import?filename=demo.json")
                .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                .header(header::HOST, "127.0.0.1:3860")
                .header(header::ORIGIN, "http://127.0.0.1:3860")
                .body(Body::from(payload))
                .unwrap(),
        )
        .await;
        assert_eq!(ok.status(), StatusCode::CREATED);
        let json = json_body(ok).await;
        assert_eq!(json["created"], true);
        assert_eq!(json["project"]["name"], "导入项目");
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn create_table_keeps_comment_and_properties() {
        let (app, dir) = test_app("create-table-details");
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdma.json");
        let payload = std::fs::read_to_string(fixture).unwrap();
        let imported = send(
            &app,
            Request::builder()
                .method("POST")
                .uri("/api/projects/import?filename=sample.json")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(payload))
                .unwrap(),
        )
        .await;
        assert_eq!(imported.status(), StatusCode::CREATED);
        let imported = json_body(imported).await;
        let id = imported["project"]["id"].as_str().unwrap().to_string();

        let create = send(
            &app,
            Request::builder()
                .method("POST")
                .uri(format!("/api/projects/{id}/tables"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"key":"audit_log","name":"审计日志","groupId":"sl","comment":"操作审计","properties":[{"key":"engine","value":"InnoDB"}]}"#,
                ))
                .unwrap(),
        )
        .await;
        assert_eq!(create.status(), StatusCode::CREATED);
        let created = json_body(create).await;
        let table = created["databases"][0]["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|group| group["tables"].as_array().unwrap())
            .find(|table| table["key"] == "audit_log")
            .expect("created table should be present in the response");
        assert_eq!(table["comment"], "操作审计");
        assert_eq!(table["properties"][0]["key"], "engine");
        assert_eq!(table["properties"][0]["value"], "InnoDB");
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn failed_port_restart_restores_port_and_store_lock() {
        let dir = std::env::temp_dir().join(format!(
            "dbmaner-server-restart-{}-{}",
            std::process::id(),
            TEST_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        settings::save_port(&dir, 3860).unwrap();
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let new_port = probe.local_addr().unwrap().port();
        drop(probe);

        let store = ProjectStore::open(&dir).unwrap();
        let state = AppState::with_runtime(
            store,
            RuntimeInfo {
                port: 3860,
                host: IpAddr::V4(Ipv4Addr::LOCALHOST),
                executable: dir.join("missing-dbmaner-binary"),
                store_dir: dir.clone(),
                no_open: true,
            },
        );
        let app = router(state);
        let response = send(
            &app,
            Request::builder()
                .method(Method::PUT)
                .uri("/api/settings/port")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(r#"{{"port":{new_port}}}"#)))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = json_body(response).await;
        assert!(body["error"]
            .as_str()
            .unwrap_or("")
            .contains("无法启动新端口"));
        assert_eq!(settings::load_settings(&dir).port, Some(3860));
        assert!(
            ProjectStore::open(&dir).is_err(),
            "store lock must be re-acquired after a failed restart"
        );
        drop(app);
        assert!(ProjectStore::open(&dir).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

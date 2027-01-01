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
        .route("/api/projects/{id}/history", get(project_history))
        .route(
            "/api/projects/{id}/databases/{db_id}/history",
            get(database_history),
        )
        .route(
            "/api/projects/{id}/databases/{db_id}/tables/{table_key}/history",
            get(table_history),
        )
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

/// JSON body extractor that maps every malformed payload to the API's
/// uniform 400 response instead of repeating the check in each handler.
struct JsonBody<T>(T);

impl<S, T> axum::extract::FromRequest<S> for JsonBody<T>
where
    T: serde::de::DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(_) => Err(json_error(StatusCode::BAD_REQUEST, "请求内容格式不正确。")),
        }
    }
}

mod api;

use api::*;

#[cfg(test)]
mod tests;

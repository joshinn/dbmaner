//! HTTP layer: embedded web assets and the JSON API.
//!
//! The frontend below is compiled into the binary with `include_str!`; at
//! runtime the executable does not read any HTML/CSS/JS from disk.

use axum::{
    body::{Body, Bytes},
    extract::{rejection::JsonRejection, DefaultBodyLimit, Path, Query, State},
    http::{header, HeaderValue, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

use crate::model::{DatabaseDetail, ProjectInfo, ProjectSummary};
use crate::store::ProjectStore;

pub const INDEX_HTML: &str = include_str!("../web/index.html");
pub const STYLES_CSS: &str = include_str!("../web/styles.css");
pub const APP_JS: &str = include_str!("../web/app.js");

/// Maximum accepted JSON payload for one imported project.
pub const MAX_UPLOAD_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<ProjectStore>,
}

impl AppState {
    pub fn new(store: ProjectStore) -> Self {
        Self {
            store: Arc::new(store),
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/favicon.ico", get(favicon))
        .route("/assets/styles.css", get(styles))
        .route("/assets/app.js", get(script))
        .route("/api/health", get(health))
        .route("/api/projects", get(list_projects))
        .route("/api/projects/import", post(import_project))
        .route(
            "/api/projects/{id}",
            get(get_project)
                .patch(update_project)
                .delete(delete_project),
        )
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .fallback(fallback)
        .with_state(state)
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
    StatusCode::NO_CONTENT.into_response()
}

async fn styles() -> Response {
    asset_response(STYLES_CSS, "text/css; charset=utf-8")
}

async fn script() -> Response {
    asset_response(APP_JS, "text/javascript; charset=utf-8")
}

async fn health(State(state): State<AppState>) -> Response {
    json_no_store(json!({
        "status": "ok",
        "projects": state.store.count(),
    }))
}

#[derive(Serialize)]
struct ProjectsResponse {
    projects: Vec<ProjectSummary>,
}

async fn list_projects(State(state): State<AppState>) -> Response {
    json_no_store(ProjectsResponse {
        projects: state.store.list_summaries(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectResponse<'a> {
    project: &'a ProjectInfo,
    databases: Vec<&'a DatabaseDetail>,
}

async fn get_project(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.get(&id) {
        Some(view) => {
            let databases = view.model.databases.iter().map(|db| &db.detail).collect();
            json_no_store(ProjectResponse {
                project: &view.model.project,
                databases,
            })
        }
        None => json_error(
            StatusCode::NOT_FOUND,
            format!("未找到项目「{id}」，它可能已被移除。"),
        ),
    }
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
    body: Bytes,
) -> Response {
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
        Err(message) => json_error(StatusCode::BAD_REQUEST, message),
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
        Err(message) => json_error(StatusCode::BAD_REQUEST, message),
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

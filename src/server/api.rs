//! JSON API handlers: project, schema editing, port restart and sync endpoints.

use super::*;

pub(super) async fn index() -> Response {
    html_response()
}

pub(super) async fn favicon() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("image/x-icon"),
        )],
        FAVICON_ICO,
    )
        .into_response()
}

pub(super) async fn styles() -> Response {
    asset_response(STYLES_CSS, "text/css; charset=utf-8")
}

pub(super) async fn script() -> Response {
    asset_response(APP_JS, "text/javascript; charset=utf-8")
}

pub(super) async fn meta(State(state): State<AppState>) -> Response {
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
pub(super) async fn shutdown(State(state): State<AppState>) -> Response {
    state.shutdown.notify_one();
    json_no_store(json!({ "shuttingDown": true }))
}

#[derive(Deserialize)]
pub(super) struct PortUpdate {
    port: u16,
}

/// Persist a new listening port and relaunch the executable on that port.
pub(super) async fn update_port(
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
pub(super) fn restore_after_failed_restart(state: &AppState, runtime: &RuntimeInfo) {
    let _ = settings::save_port(&runtime.store_dir, runtime.port);
    if let Err(err) = state.store.reacquire_lock() {
        eprintln!("警告：端口切换失败后无法重新获取单实例锁：{err}");
    }
}

/// Waits until the replacement process accepts connections on the target port
/// or exits.  Bounds the wait so a stuck child never blocks the response.
pub(super) async fn wait_for_new_process(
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

pub(super) fn spawn_restart(runtime: &RuntimeInfo, port: u16) -> std::io::Result<Child> {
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

pub(super) async fn health(State(state): State<AppState>) -> Response {
    json_no_store(json!({
        "status": "ok",
        "projects": state.store.count(),
    }))
}

pub(super) async fn list_projects(State(state): State<AppState>) -> Response {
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
pub(super) struct ProjectResponse<'a> {
    project: &'a ProjectInfo,
    databases: Vec<&'a DatabaseDetail>,
    dictionaries: &'a [DictDef],
    domains: &'a [DomainDef],
    data_types: &'a [DataTypeMappingDef],
    views: &'a [ViewDef],
    type_supports: &'a [TypeSupportDef],
}

pub(super) async fn get_project(State(state): State<AppState>, Path(id): Path<String>) -> Response {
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

pub(super) async fn export_project(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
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
pub(super) struct CreateProjectRequest {
    name: String,
    description: Option<String>,
    describe: Option<String>,
}

pub(super) async fn create_project(
    State(state): State<AppState>,
    JsonBody(payload): JsonBody<CreateProjectRequest>,
) -> Response {
    let description = payload.description.or(payload.describe).unwrap_or_default();
    match state.store.create_project(&payload.name, &description) {
        Ok(view) => {
            json_no_store_with_status(StatusCode::CREATED, json!({ "project": view.summary() }))
        }
        Err(error) => project_error_response(error),
    }
}

pub(super) fn project_error_response(error: ProjectEditError) -> Response {
    let message = error.message();
    match error {
        ProjectEditError::Invalid(_) => json_error(StatusCode::BAD_REQUEST, message),
        ProjectEditError::Storage(_) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) fn json_no_store_with_status(status: StatusCode, value: Value) -> Response {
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
pub(super) struct ImportQuery {
    #[serde(default)]
    filename: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ImportResponse {
    created: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    project: ProjectSummary,
}

pub(super) async fn import_project(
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
pub(super) struct UpdateProjectRequest {
    #[serde(default)]
    name: String,
    /// Optional: when omitted the current description is kept.  An empty
    /// string clears the description.
    #[serde(default)]
    description: Option<String>,
}

pub(super) async fn update_project(
    State(state): State<AppState>,
    Path(id): Path<String>,
    JsonBody(payload): JsonBody<UpdateProjectRequest>,
) -> Response {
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
pub(super) struct DatabaseNameRequest {
    #[serde(default)]
    name: String,
}

pub(super) fn project_payload_response(view: &ProjectView, status: StatusCode) -> Response {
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

pub(super) fn database_error_response(error: DatabaseEditError) -> Response {
    let message = error.message();
    match error {
        DatabaseEditError::ProjectNotFound | DatabaseEditError::DatabaseNotFound => {
            json_error(StatusCode::NOT_FOUND, message)
        }
        DatabaseEditError::Invalid(_) => json_error(StatusCode::BAD_REQUEST, message),
        DatabaseEditError::Storage(_) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) async fn create_database(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    JsonBody(payload): JsonBody<DatabaseInfoRequest>,
) -> Response {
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

pub(super) async fn update_database(
    State(state): State<AppState>,
    Path((project_id, database_id)): Path<(String, String)>,
    JsonBody(payload): JsonBody<DatabaseNameRequest>,
) -> Response {
    match state
        .store
        .update_database(&project_id, &database_id, &payload.name)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => database_error_response(error),
    }
}

pub(super) async fn delete_database(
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
pub(super) struct DatabaseInfoRequest {
    name: String,
    engine_key: Option<String>,
    host: Option<String>,
    port: Option<Value>,
    database: Option<String>,
    driver: Option<String>,
}

pub(super) fn parse_port_update(value: Option<&Value>) -> Result<Option<Option<u16>>, String> {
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

pub(super) async fn update_database_info(
    State(state): State<AppState>,
    Path((project_id, database_id)): Path<(String, String)>,
    JsonBody(payload): JsonBody<DatabaseInfoRequest>,
) -> Response {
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
pub(super) struct PropertyRequest {
    key: String,
    value: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct CreateTableRequest {
    key: String,
    name: String,
    group_id: String,
    comment: Option<String>,
    properties: Option<Vec<PropertyRequest>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct FieldRequest {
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

pub(super) fn table_error_response(error: TableEditError) -> Response {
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
pub(super) struct CreateGroupRequest {
    #[serde(default)]
    name: String,
}

pub(super) async fn create_group(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    JsonBody(payload): JsonBody<CreateGroupRequest>,
) -> Response {
    match state.store.add_group(&project_id, &payload.name) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn rename_group(
    State(state): State<AppState>,
    Path((project_id, group_id)): Path<(String, String)>,
    JsonBody(payload): JsonBody<CreateGroupRequest>,
) -> Response {
    match state
        .store
        .rename_group(&project_id, &group_id, &payload.name)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) fn table_details_edit(payload: CreateTableRequest) -> TableDetailsEdit {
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

pub(super) async fn create_table(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    JsonBody(payload): JsonBody<CreateTableRequest>,
) -> Response {
    match state
        .store
        .add_table_with_details(&project_id, &table_details_edit(payload))
    {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn update_table(
    State(state): State<AppState>,
    Path((project_id, table_key)): Path<(String, String)>,
    JsonBody(payload): JsonBody<CreateTableRequest>,
) -> Response {
    match state
        .store
        .update_table_details(&project_id, &table_key, &table_details_edit(payload))
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn delete_table(
    State(state): State<AppState>,
    Path((project_id, table_key)): Path<(String, String)>,
) -> Response {
    match state.store.remove_table(&project_id, &table_key) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn create_field(
    State(state): State<AppState>,
    Path((project_id, table_key)): Path<(String, String)>,
    JsonBody(payload): JsonBody<FieldRequest>,
) -> Response {
    let update = FieldEdit::from(payload);
    match state.store.add_field(&project_id, &table_key, &update) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn update_field(
    State(state): State<AppState>,
    Path((project_id, table_key, field_key)): Path<(String, String, String)>,
    JsonBody(payload): JsonBody<FieldRequest>,
) -> Response {
    let update = FieldEdit::from(payload);
    match state
        .store
        .update_field(&project_id, &table_key, &field_key, &update)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn delete_field(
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
pub(super) struct RelationRequest {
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

pub(super) async fn create_relation(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    JsonBody(payload): JsonBody<RelationRequest>,
) -> Response {
    let update = RelationEdit::from(payload);
    match state.store.add_relation(&project_id, &update) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn update_relation(
    State(state): State<AppState>,
    Path((project_id, relation_id)): Path<(String, String)>,
    JsonBody(payload): JsonBody<RelationRequest>,
) -> Response {
    let update = RelationEdit::from(payload);
    match state
        .store
        .update_relation(&project_id, &relation_id, &update)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn delete_relation(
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
pub(super) struct IndexFieldRequest {
    key: String,
    order: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct IndexRequest {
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

pub(super) async fn create_index(
    State(state): State<AppState>,
    Path((project_id, table_key)): Path<(String, String)>,
    JsonBody(payload): JsonBody<IndexRequest>,
) -> Response {
    let edit = IndexEdit::from(payload);
    match state.store.add_index(&project_id, &table_key, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn update_index(
    State(state): State<AppState>,
    Path((project_id, table_key, index_key)): Path<(String, String, String)>,
    JsonBody(payload): JsonBody<IndexRequest>,
) -> Response {
    let edit = IndexEdit::from(payload);
    match state
        .store
        .update_index(&project_id, &table_key, &index_key, &edit)
    {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn delete_index(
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

pub(super) fn default_enabled() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct DictItemRequest {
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
pub(super) struct DictRequest {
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

pub(super) async fn create_dict(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    JsonBody(payload): JsonBody<DictRequest>,
) -> Response {
    let edit = DictEdit::from(payload);
    match state.store.add_dict(&project_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn update_dict(
    State(state): State<AppState>,
    Path((project_id, dict_id)): Path<(String, String)>,
    JsonBody(payload): JsonBody<DictRequest>,
) -> Response {
    let edit = DictEdit::from(payload);
    match state.store.update_dict(&project_id, &dict_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn delete_dict(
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
pub(super) struct DomainRequest {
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

pub(super) async fn create_domain(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    JsonBody(payload): JsonBody<DomainRequest>,
) -> Response {
    let edit = DomainEdit::from(payload);
    match state.store.add_domain(&project_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn update_domain(
    State(state): State<AppState>,
    Path((project_id, domain_id)): Path<(String, String)>,
    JsonBody(payload): JsonBody<DomainRequest>,
) -> Response {
    let edit = DomainEdit::from(payload);
    match state.store.update_domain(&project_id, &domain_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn delete_domain(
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
pub(super) struct DataTypeRequest {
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

pub(super) async fn create_data_type(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    JsonBody(payload): JsonBody<DataTypeRequest>,
) -> Response {
    let edit = DataTypeEdit::from(payload);
    match state.store.add_data_type(&project_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn update_data_type(
    State(state): State<AppState>,
    Path((project_id, type_id)): Path<(String, String)>,
    JsonBody(payload): JsonBody<DataTypeRequest>,
) -> Response {
    let edit = DataTypeEdit::from(payload);
    match state.store.update_data_type(&project_id, &type_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn delete_data_type(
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
pub(super) struct ViewFieldRequest {
    def_key: String,
    def_name: String,
    comment: String,
    ref_entity: String,
    ref_entity_field: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct ViewRequest {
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

pub(super) async fn create_view(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    JsonBody(payload): JsonBody<ViewRequest>,
) -> Response {
    let edit = ViewEdit::from(payload);
    match state.store.add_view(&project_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::CREATED),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn update_view(
    State(state): State<AppState>,
    Path((project_id, view_id)): Path<(String, String)>,
    JsonBody(payload): JsonBody<ViewRequest>,
) -> Response {
    let edit = ViewEdit::from(payload);
    match state.store.update_view(&project_id, &view_id, &edit) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

pub(super) async fn delete_view(
    State(state): State<AppState>,
    Path((project_id, view_id)): Path<(String, String)>,
) -> Response {
    match state.store.remove_view(&project_id, &view_id) {
        Ok(view) => project_payload_response(&view, StatusCode::OK),
        Err(error) => table_error_response(error),
    }
}

/// Maps a sync failure to its HTTP status: validation problems are 400,
/// Git/filesystem failures are 500 so the UI can suggest retrying.
pub(super) fn sync_error_response(error: sync::SyncError) -> Response {
    match error {
        sync::SyncError::Invalid(message) => json_error(StatusCode::BAD_REQUEST, message),
        sync::SyncError::Internal(message) => {
            json_error(StatusCode::INTERNAL_SERVER_ERROR, message)
        }
    }
}

pub(super) async fn sync_status(State(state): State<AppState>) -> Response {
    match run_locked_sync(&state, |state| sync::status(&state.store)).await {
        Ok(result) => json_no_store(result),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) async fn sync_compare(State(state): State<AppState>) -> Response {
    match run_locked_sync(&state, |state| sync::compare(&state.store)).await {
        Ok(Ok(result)) => json_no_store(result),
        Ok(Err(error)) => sync_error_response(error),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) async fn sync_apply(
    State(state): State<AppState>,
    JsonBody(payload): JsonBody<ApplyRequest>,
) -> Response {
    match run_locked_sync(&state, move |state| sync::apply(&state.store, &payload)).await {
        Ok(Ok(result)) => json_no_store(result),
        Ok(Err(error)) => sync_error_response(error),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) async fn get_sync_settings(State(state): State<AppState>) -> Response {
    json_no_store(sync::read_config(state.store.dir()))
}

pub(super) async fn update_sync_settings(
    State(state): State<AppState>,
    JsonBody(payload): JsonBody<SettingsUpdate>,
) -> Response {
    match run_locked_sync(&state, move |state| {
        sync::update_settings(&state.store, payload)
    })
    .await
    {
        Ok(Ok(config)) => json_no_store(config),
        Ok(Err(error)) => sync_error_response(error),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) async fn compare_conflict(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    let result = {
        let id = id.clone();
        run_locked_sync(&state, move |state| {
            sync::compare_conflict(&state.store, &id)
        })
        .await
    };
    match result {
        Ok(Ok(result)) => json_no_store(result),
        Ok(Err(error)) => sync_error_response(error),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct ResolveConflictRequest {
    choice: String,
    selections: Vec<ConflictSelection>,
}

pub(super) async fn resolve_conflict(
    State(state): State<AppState>,
    Path(id): Path<String>,
    JsonBody(payload): JsonBody<ResolveConflictRequest>,
) -> Response {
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
        Ok(Err(error)) => sync_error_response(error),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct HistoryQuery {
    cache_only: bool,
    /// Bypass the server-side fetch TTL (manual refresh button).
    force: bool,
}

pub(super) async fn project_history(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<HistoryQuery>,
) -> Response {
    let cache_only = query.cache_only;
    let force = query.force;
    let result = {
        let id = id.clone();
        run_locked_sync(&state, move |state| {
            sync::project_history(&state.store, &id, cache_only, force)
        })
        .await
    };
    match result {
        Ok(Ok(entries)) => json_no_store(entries),
        Ok(Err(error)) => sync_error_response(error),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) async fn database_history(
    State(state): State<AppState>,
    Path((id, db_id)): Path<(String, String)>,
    Query(query): Query<HistoryQuery>,
) -> Response {
    let cache_only = query.cache_only;
    let force = query.force;
    let result = {
        run_locked_sync(&state, move |state| {
            sync::database_history(&state.store, &id, &db_id, cache_only, force)
        })
        .await
    };
    match result {
        Ok(Ok(entries)) => json_no_store(entries),
        Ok(Err(error)) => sync_error_response(error),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) async fn table_history(
    State(state): State<AppState>,
    Path((id, db_id, table_key)): Path<(String, String, String)>,
    Query(query): Query<HistoryQuery>,
) -> Response {
    let cache_only = query.cache_only;
    let force = query.force;
    let result = {
        run_locked_sync(&state, move |state| {
            sync::table_history(&state.store, &id, &db_id, &table_key, cache_only, force)
        })
        .await
    };
    match result {
        Ok(Ok(entries)) => json_no_store(entries),
        Ok(Err(error)) => sync_error_response(error),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

pub(super) async fn delete_project(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    match state.store.remove(&id) {
        Ok(true) => json_no_store(json!({ "deleted": true, "id": id })),
        Ok(false) => json_error(StatusCode::NOT_FOUND, format!("未找到项目「{id}」。")),
        Err(message) => json_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

/// Serves the embedded single-page app for client-side routes such as
/// `/projects/<id>/databases/<db>/tables/<table>`; API and asset paths get
/// proper errors.
pub(super) async fn fallback(method: Method, uri: Uri) -> Response {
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

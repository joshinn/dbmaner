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
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdma.json");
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

#[tokio::test]
async fn sync_errors_distinguish_validation_from_runtime_failures() {
    let (app, dir) = test_app("sync-errors");

    let malformed = send(
        &app,
        Request::builder()
            .method("PUT")
            .uri("/api/sync/settings")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{"))
            .unwrap(),
    )
    .await;
    assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
    assert!(json_body(malformed).await["error"]
        .as_str()
        .unwrap_or("")
        .contains("请求内容格式不正确"));

    let invalid_repo = send(
        &app,
        Request::builder()
            .method("PUT")
            .uri("/api/sync/settings")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"target":"global","repo":"-uhttp://evil"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(invalid_repo.status(), StatusCode::BAD_REQUEST);

    let missing = dir.join("no-such-repo");
    let config = sync::SyncConfig {
        global_repo: missing.to_string_lossy().into_owned(),
        ..Default::default()
    };
    sync::write_config(&dir, &config).unwrap();
    let compare = send(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/sync/compare")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(compare.status(), StatusCode::INTERNAL_SERVER_ERROR);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn history_endpoints_require_repo_and_return_entries() {
    let (app, dir) = test_app("history");

    let missing = send(
        &app,
        Request::builder()
            .uri("/api/projects/p1/history")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
    assert!(json_body(missing).await["error"]
        .as_str()
        .unwrap_or("")
        .contains("Git 仓库"));

    let remote = dir.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    let status = Command::new("git")
        .current_dir(&remote)
        .args(["init", "--bare", "--quiet"])
        .status()
        .expect("git should be installed for history tests");
    assert!(status.success());
    let config = sync::SyncConfig {
        global_repo: remote.to_string_lossy().into_owned(),
        ..Default::default()
    };
    sync::write_config(&dir, &config).unwrap();

    let cold = send(
        &app,
        Request::builder()
            .uri("/api/projects/p1/history?cacheOnly=true")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(cold.status(), StatusCode::OK);
    let cold_body = json_body(cold).await;
    assert_eq!(cold_body["cacheAvailable"], false);
    assert_eq!(cold_body["entries"].as_array().unwrap().len(), 0);
    assert!(cold_body["fetchedAt"].is_null());

    for uri in [
        "/api/projects/p1/history",
        "/api/projects/p1/databases/db1/history",
        "/api/projects/p1/databases/db1/tables/t1/history",
    ] {
        let response = send(
            &app,
            Request::builder().uri(uri).body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "unexpected status for {uri}"
        );
        let body = json_body(response).await;
        assert_eq!(body["entries"].as_array().unwrap().len(), 0);
        assert_eq!(body["cacheAvailable"], true);
        assert!(body["fetchedAt"].is_number());
        assert_eq!(body["refreshFailed"], false);
        assert_eq!(body["limit"], 60);
    }

    let cached = send(
        &app,
        Request::builder()
            .uri("/api/projects/p1/history?cacheOnly=true")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(cached.status(), StatusCode::OK);
    let cached_body = json_body(cached).await;
    assert_eq!(cached_body["cacheAvailable"], true);
    assert_eq!(cached_body["entries"].as_array().unwrap().len(), 0);

    let forced = send(
        &app,
        Request::builder()
            .uri("/api/projects/p1/history?force=true")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(forced.status(), StatusCode::OK);
    let forced_body = json_body(forced).await;
    assert_eq!(forced_body["cacheAvailable"], true);
    assert!(forced_body["fetchedAt"].is_number());
    assert_eq!(forced_body["refreshFailed"], false);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

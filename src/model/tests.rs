use super::*;
use std::path::PathBuf;

fn sample_source() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdma.json");
    std::fs::read_to_string(&path).expect("sample fixture should exist")
}

fn database<'a>(model: &'a ModelData, id: &str) -> &'a DatabaseRecord {
    model
        .databases
        .iter()
        .find(|db| db.summary.id == id)
        .expect("database should exist")
}

#[test]
fn parses_sample_model_counts() {
    let model = build_model(&sample_source(), "model.pdma.json").unwrap();
    assert_eq!(model.project.name, "智能巡检121");
    assert_eq!(model.project.version, "4.6.3");
    assert_eq!(model.project.table_count, 56);
    assert_eq!(model.project.field_count, 750);
    assert_eq!(model.project.group_count, 2);
    assert_eq!(model.project.index_count, 19);
    assert_eq!(model.project.relation_count, 4);
    assert_eq!(model.databases.len(), 2);
}

#[test]
fn builds_both_database_connections() {
    let model = build_model(&sample_source(), "model.pdma.json").unwrap();
    let hpms = database(&model, "B91EFCA5-201B-4719-B1BC-8F31036F404D");
    assert_eq!(hpms.summary.name, "hpms");
    assert_eq!(hpms.summary.engine, "MySQL");
    assert_eq!(hpms.summary.engine_key, "mysql");
    assert_eq!(hpms.summary.host, "127.0.0.1");
    assert_eq!(hpms.summary.port, Some(3308));
    assert_eq!(hpms.summary.database, "hpms");
    assert_eq!(hpms.summary.table_count, 56);
    assert_eq!(hpms.summary.group_count, 2);
    assert_eq!(hpms.detail.groups[0].name, "水利");
    assert_eq!(hpms.detail.groups[0].table_count, 21);
    assert_eq!(hpms.detail.groups[1].name, "水利水电");
    assert_eq!(hpms.detail.groups[1].table_count, 35);

    let gbase = database(&model, "145440C2-9050-46D1-9B05-467800B66E06");
    assert_eq!(gbase.summary.name, "hpms_gbase");
    assert_eq!(gbase.summary.engine, "GBase 8s");
    assert_eq!(gbase.summary.engine_key, "gbase");
    assert_eq!(gbase.summary.host, "196.167.30.175");
    assert_eq!(gbase.summary.port, Some(9088));
    assert_eq!(gbase.summary.table_count, 56);
}

#[test]
fn resolves_domain_types_per_engine() {
    let model = build_model(&sample_source(), "model.pdma.json").unwrap();
    let hpms = database(&model, "B91EFCA5-201B-4719-B1BC-8F31036F404D");
    let gbase = database(&model, "145440C2-9050-46D1-9B05-467800B66E06");

    let hpms_line = hpms
        .detail
        .groups
        .iter()
        .flat_map(|g| g.tables.iter())
        .find(|t| t.key == "inspection_line")
        .unwrap();
    let gbase_line = gbase
        .detail
        .groups
        .iter()
        .flat_map(|g| g.tables.iter())
        .find(|t| t.key == "inspection_line")
        .unwrap();

    let hpms_created = hpms_line
        .fields
        .iter()
        .find(|f| f.key == "CREATED_TIME")
        .unwrap();
    let gbase_created = gbase_line
        .fields
        .iter()
        .find(|f| f.key == "CREATED_TIME")
        .unwrap();
    assert_eq!(hpms_created.type_origin, "domain");
    assert_eq!(hpms_created.display_type, "DATETIME");
    assert_eq!(gbase_created.display_type, "DATE");
    assert_eq!(hpms_created.domain_key, "DateTime");

    let hpms_by = hpms_line
        .fields
        .iter()
        .find(|f| f.key == "CREATED_BY")
        .unwrap();
    assert_eq!(hpms_by.display_type, "VARCHAR(32)");
}

#[test]
fn parses_jdbc_urls() {
    let mysql =
        parse_jdbc_url("jdbc:mysql://127.0.0.1:3308/hpms?characterEncoding=UTF-8&useSSL=false");
    assert_eq!(mysql.host, "127.0.0.1");
    assert_eq!(mysql.port, Some(3308));
    assert_eq!(mysql.database, "hpms");

    let gbase = parse_jdbc_url(
        "jdbc:gbasedbt-sqli://196.167.30.175:9088/hpms:GBASEDBTSERVER=gbase01;SQLMODE=Oracle;",
    );
    assert_eq!(gbase.host, "196.167.30.175");
    assert_eq!(gbase.port, Some(9088));
    assert_eq!(gbase.database, "hpms");
}

#[test]
fn resolves_relations_from_diagrams() {
    let model = build_model(&sample_source(), "model.pdma.json").unwrap();
    let db = &model.databases[0].detail;
    assert_eq!(db.relations.len(), 4);
    assert!(db.relations.iter().any(|r| {
        r.source_table == "inspection_area"
            && r.source_field == "ID"
            && r.target_table == "inspection_area_version"
            && r.target_field == "AREA_ID"
            && r.relation == "1:n"
    }));
    assert!(db.relations.iter().any(|r| {
        r.source_table == "inspection_item"
            && r.target_table == "inspection_item_version"
            && r.target_field == "ITEM_ID"
    }));
}

#[test]
fn builds_project_summary_with_identity() {
    let mut model = build_model(&sample_source(), "巡检模型.json").unwrap();
    model.assign_identity("p-test", 1_700_000_000_000);
    let summary = model.summary();
    assert_eq!(summary.id, "p-test");
    assert_eq!(summary.source_file, "巡检模型.json");
    assert_eq!(summary.imported_at, 1_700_000_000_000);
    assert_eq!(summary.database_count, 2);
    assert_eq!(summary.table_count, 56);
    assert_eq!(summary.databases.len(), 2);
    assert_eq!(summary.databases[0].name, "hpms");
    assert_eq!(summary.databases[1].engine, "GBase 8s");
}

#[test]
fn serialized_payload_never_contains_credentials() {
    let model = build_model(&sample_source(), "model.pdma.json").unwrap();
    let mut serialized = String::new();
    for database in &model.databases {
        serialized.push_str(&serde_json::to_string(&database.summary).unwrap());
        serialized.push_str(&serde_json::to_string(&database.detail).unwrap());
    }
    for secret in [
        "GBase8s.123",
        "password",
        "username",
        "jdbc:mysql://",
        "jdbc:gbasedbt-sqli://",
    ] {
        assert!(
            !serialized.contains(secret),
            "serialized payload must not contain {secret}"
        );
    }
}

#[test]
fn accepts_utf8_bom_prefix() {
    let source = format!("\u{feff}{}", sample_source());
    let model = build_model(&source, "bom.json").unwrap();
    assert_eq!(model.project.name, "智能巡检121");
    assert_eq!(model.databases.len(), 2);
}

#[test]
fn rejects_non_object_json_roots() {
    for source in ["[]", "\"text\"", "42", "null"] {
        let error = build_model(source, "bad.json").unwrap_err();
        assert!(
            error.contains("根节点必须是一个对象"),
            "unexpected error for {source}: {error}"
        );
    }
}

#[test]
fn tolerates_null_sections_and_fields() {
    let minimal = r#"{
        "name": "demo",
        "profile": null,
        "entities": [{"id": "e1", "defKey": "t", "fields": null, "indexes": null}],
        "viewGroups": null,
        "diagrams": null,
        "domains": null,
        "dataTypeMapping": null
    }"#;
    let model = build_model(minimal, "demo.json").unwrap();
    assert_eq!(model.databases[0].detail.groups[0].tables[0].field_count, 0);
}

#[test]
fn handles_model_without_connections() {
    let minimal = r#"{
        "name": "demo",
        "entities": [{"id": "e1", "defKey": "users", "defName": "用户", "fields": [
            {"id": "f1", "defKey": "ID", "type": "INT", "primaryKey": true}
        ]}]
    }"#;
    let model = build_model(minimal, "demo.json").unwrap();
    assert_eq!(model.databases.len(), 1);
    assert_eq!(model.databases[0].summary.id, "default");
    assert_eq!(model.databases[0].detail.groups.len(), 1);
    assert_eq!(model.databases[0].detail.groups[0].tables[0].key, "users");
}

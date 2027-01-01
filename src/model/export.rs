//! Export path: merge overrides back into the original model JSON shape.

use super::*;
use serde_json::{json, Map};

/// Build a downloadable model document in the same JSON shape as the
/// originally imported file, with all dbManer edits merged in.  JDBC credentials
/// are intentionally stripped from exported connection properties.
pub fn export_model_json(
    source: &str,
    project_name: &str,
    project_description: &str,
    database_specs: &[DatabaseSpec],
    schema_overrides: &SchemaOverrides,
    data_overrides: &ProjectDataOverrides,
) -> Result<String, String> {
    let mut root: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))
        .map_err(|err| format!("JSON 格式不正确：{err}"))?;
    let Some(root_obj) = root.as_object_mut() else {
        return Err("JSON 根节点必须是一个对象（包含项目与数据表的模型文件）。".to_string());
    };
    root_obj.insert(
        "name".to_string(),
        Value::String(project_name.trim().to_string()),
    );
    root_obj.insert(
        "describe".to_string(),
        Value::String(project_description.trim().to_string()),
    );
    apply_database_overrides(root_obj, database_specs)?;
    apply_schema_overrides(root_obj, schema_overrides);
    apply_project_data_overrides(root_obj, data_overrides);
    strip_sensitive_fields(&mut root);
    serde_json::to_string_pretty(&root).map_err(|err| err.to_string())
}

/// Strip credential-like fields from an imported model before it is stored on
/// disk.  Imported JSON files can carry JDBC usernames / passwords in
/// `dbConn` or third-party extra fields; those must never reach the local
/// model file (which may later be shared through Git).
pub fn sanitize_model_json(source: &str) -> Result<String, String> {
    let mut root: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))
        .map_err(|err| format!("JSON 格式不正确：{err}"))?;
    if !root.is_object() {
        return Err("JSON 根节点必须是一个对象（包含项目与数据表的模型文件）。".to_string());
    }
    strip_sensitive_fields(&mut root);
    let mut text = serde_json::to_string_pretty(&root).map_err(|err| err.to_string())?;
    text.push('\n');
    Ok(text)
}

/// Remove credential-like fields anywhere in an exported document.  Known
/// connection properties are already rebuilt from scratch, but third-party
/// models can carry credentials in unknown extra fields; those must never be
/// downloaded by the browser.
fn strip_sensitive_fields(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !is_sensitive_key(key));
            for child in map.values_mut() {
                strip_sensitive_fields(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                strip_sensitive_fields(item);
            }
        }
        _ => {}
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    matches!(
        normalized.as_str(),
        "password"
            | "passwd"
            | "pwd"
            | "passcode"
            | "secret"
            | "token"
            | "accesstoken"
            | "apikey"
            | "accesskey"
            | "secretkey"
            | "privatekey"
            | "credential"
            | "credentials"
            | "authorization"
            | "user"
            | "username"
    )
}

fn value_str<'a>(map: &'a Map<String, Value>, key: &str) -> &'a str {
    map.get(key).and_then(Value::as_str).unwrap_or("")
}

fn ensure_array_mut<'a>(map: &'a mut Map<String, Value>, key: &str) -> &'a mut Vec<Value> {
    if !map.get(key).is_some_and(Value::is_array) {
        map.insert(key.to_string(), Value::Array(Vec::new()));
    }
    map.get_mut(key)
        .and_then(Value::as_array_mut)
        .expect("array field was just ensured")
}

fn database_support_key(spec: &DatabaseSpec) -> String {
    if let Some(definition) = engine_definition(&spec.engine_key) {
        return definition.support_key.to_string();
    }
    // Legacy/unknown engines: keep the historical "ibm db2" alias working,
    // otherwise fall back to the model label or engine key.
    if spec.engine_key.trim().eq_ignore_ascii_case("ibm db2") {
        return "DB2".to_string();
    }
    let label = spec.engine.trim();
    if !label.is_empty() {
        label.to_string()
    } else {
        spec.engine_key.trim().to_string()
    }
}

fn ensure_type_support_id(root: &mut Map<String, Value>, support_key: &str) -> String {
    let key = support_key.trim();
    if !root.get("profile").is_some_and(Value::is_object) {
        root.insert("profile".to_string(), Value::Object(Map::new()));
    }
    let Some(profile) = root.get_mut("profile").and_then(Value::as_object_mut) else {
        return String::new();
    };
    let supports = ensure_array_mut(profile, "dataTypeSupports");
    for entry in supports.iter() {
        if let Some(obj) = entry.as_object() {
            if value_str(obj, "defKey").trim().eq_ignore_ascii_case(key)
                && !value_str(obj, "id").trim().is_empty()
            {
                return value_str(obj, "id").trim().to_string();
            }
        }
    }

    let used_ids: HashSet<String> = supports
        .iter()
        .filter_map(Value::as_object)
        .map(|obj| value_str(obj, "id").trim().to_string())
        .filter(|id| !id.is_empty())
        .collect();
    let slug: String = key
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    let base = format!(
        "dbManer-type-{}",
        if slug.is_empty() {
            "custom".to_string()
        } else {
            slug
        }
    );
    let mut new_id = base.clone();
    let mut suffix = 2;
    while used_ids.contains(&new_id) {
        new_id = format!("{base}-{suffix}");
        suffix += 1;
    }

    if let Some(entry) = supports
        .iter_mut()
        .filter_map(Value::as_object_mut)
        .find(|obj| {
            value_str(obj, "defKey").trim().eq_ignore_ascii_case(key)
                && value_str(obj, "id").trim().is_empty()
        })
    {
        entry.insert("id".to_string(), Value::String(new_id.clone()));
    } else {
        supports.push(json!({ "defKey": key, "id": new_id }));
    }
    new_id
}

fn build_database_url(spec: &DatabaseSpec) -> String {
    if spec.engine_key.trim().eq_ignore_ascii_case("generic")
        && spec.host.trim().is_empty()
        && spec.database.trim().is_empty()
    {
        return String::new();
    }
    let host = spec.host.trim();
    let database = spec.database.trim();
    if host.is_empty() && database.is_empty() {
        return String::new();
    }
    let key = spec.engine_key.trim().to_ascii_lowercase();
    let scheme = if key.is_empty() {
        "db".to_string()
    } else {
        key
    };
    let authority = match spec.port {
        Some(port) if !host.is_empty() => format!("{host}:{port}"),
        Some(port) => format!(":{port}"),
        None => host.to_string(),
    };
    format!("jdbc:{scheme}://{authority}/{database}")
}

fn apply_database_overrides(
    root: &mut Map<String, Value>,
    specs: &[DatabaseSpec],
) -> Result<(), String> {
    if specs.is_empty() {
        root.insert("dbConn".to_string(), Value::Array(Vec::new()));
        root.insert("dbConns".to_string(), Value::Array(Vec::new()));
        return Ok(());
    }

    let use_db_conns = root
        .get("dbConns")
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty())
        && !root
            .get("dbConn")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty());
    let primary = if use_db_conns { "dbConns" } else { "dbConn" };
    let secondary = if use_db_conns { "dbConn" } else { "dbConns" };

    let mut entries = Vec::with_capacity(specs.len());
    for spec in specs {
        let support_key = database_support_key(spec);
        let type_id = ensure_type_support_id(root, &support_key);
        let mut properties = Map::new();
        if !spec.driver.trim().is_empty() {
            properties.insert(
                "driver_class_name".to_string(),
                Value::String(spec.driver.trim().to_string()),
            );
        }
        let url = build_database_url(spec);
        if !url.is_empty() {
            properties.insert("url".to_string(), Value::String(url));
        }
        let mut entry = Map::new();
        entry.insert("defKey".to_string(), Value::String(spec.id.clone()));
        entry.insert("defName".to_string(), Value::String(spec.name.clone()));
        entry.insert("type".to_string(), Value::String(type_id));
        entry.insert("properties".to_string(), Value::Object(properties));
        entries.push(Value::Object(entry));
    }
    root.insert(primary.to_string(), Value::Array(entries));
    if root.contains_key(secondary) {
        root.insert(secondary.to_string(), Value::Array(Vec::new()));
    }
    Ok(())
}

fn raw_entity_key(entity: &Map<String, Value>, index: usize) -> String {
    let def_key = value_str(entity, "defKey").trim();
    if !def_key.is_empty() {
        return def_key.to_string();
    }
    let id = value_str(entity, "id").trim();
    if !id.is_empty() {
        return id.to_string();
    }
    format!("table_{}", index + 1)
}

fn export_added_field(field: &AddedFieldSpec) -> Value {
    let mut map = Map::new();
    map.insert("id".to_string(), Value::String(field.id.clone()));
    map.insert("defKey".to_string(), Value::String(field.key.clone()));
    map.insert("defName".to_string(), Value::String(field.name.clone()));
    map.insert("comment".to_string(), Value::String(field.comment.clone()));
    map.insert("domain".to_string(), Value::String(field.domain.clone()));
    map.insert("type".to_string(), Value::String(field.data_type.clone()));
    map.insert("len".to_string(), Value::String(field.length.clone()));
    map.insert("scale".to_string(), Value::String(field.scale.clone()));
    map.insert("primaryKey".to_string(), Value::Bool(field.primary_key));
    map.insert("notNull".to_string(), Value::Bool(field.not_null));
    map.insert(
        "autoIncrement".to_string(),
        Value::Bool(field.auto_increment),
    );
    map.insert(
        "defaultValue".to_string(),
        Value::String(field.default_value.clone()),
    );
    map.insert("hideInGraph".to_string(), Value::Bool(false));
    map.insert("refDict".to_string(), Value::String(field.dict.clone()));
    map.insert("extProps".to_string(), Value::Object(Map::new()));
    Value::Object(map)
}

fn apply_field_override_to_value(field: &mut Map<String, Value>, spec: &FieldOverrideSpec) {
    let key = spec.key.trim();
    if !key.is_empty() {
        field.insert("defKey".to_string(), Value::String(key.to_string()));
    }
    field.insert(
        "defName".to_string(),
        Value::String(spec.name.trim().to_string()),
    );
    field.insert(
        "comment".to_string(),
        Value::String(spec.comment.trim().to_string()),
    );
    field.insert("primaryKey".to_string(), Value::Bool(spec.primary_key));
    field.insert("notNull".to_string(), Value::Bool(spec.not_null));
    field.insert(
        "autoIncrement".to_string(),
        Value::Bool(spec.auto_increment),
    );
    field.insert(
        "defaultValue".to_string(),
        Value::String(spec.default_value.trim().to_string()),
    );
    if let Some(data_type) = &spec.data_type {
        field.insert(
            "type".to_string(),
            Value::String(data_type.trim().to_string()),
        );
    }
    if let Some(length) = &spec.length {
        field.insert("len".to_string(), Value::String(length.trim().to_string()));
    }
    if let Some(scale) = &spec.scale {
        field.insert("scale".to_string(), Value::String(scale.trim().to_string()));
    }
    if let Some(domain) = &spec.domain {
        field.insert(
            "domain".to_string(),
            Value::String(domain.trim().to_string()),
        );
        // 绑定数据域且未指定显式类型时，清空原始显式类型，保证导入后仍按
        // 数据域在当前数据库方言下的映射解析（与运行期的域优先语义一致）。
        if !domain.trim().is_empty() && spec.data_type.is_none() {
            field.insert("type".to_string(), Value::String(String::new()));
        }
    }
    if let Some(dict) = &spec.dict {
        field.insert(
            "refDict".to_string(),
            Value::String(dict.trim().to_string()),
        );
    }
}

fn export_added_table(spec: &AddedTableSpec) -> Value {
    let fields: Vec<Value> = spec
        .fields
        .iter()
        .filter(|field| !field.key.trim().is_empty())
        .map(export_added_field)
        .collect();
    let mut map = Map::new();
    map.insert("id".to_string(), Value::String(spec.id.clone()));
    map.insert(
        "defKey".to_string(),
        Value::String(spec.key.trim().to_string()),
    );
    map.insert(
        "defName".to_string(),
        Value::String(spec.name.trim().to_string()),
    );
    map.insert(
        "comment".to_string(),
        Value::String(spec.comment.trim().to_string()),
    );
    map.insert("properties".to_string(), Value::Object(Map::new()));
    map.insert("env".to_string(), Value::Object(Map::new()));
    map.insert("fields".to_string(), Value::Array(fields));
    let field_ids: HashMap<String, String> = spec
        .fields
        .iter()
        .filter(|field| !field.key.trim().is_empty() && !field.id.trim().is_empty())
        .map(|field| (field.key.trim().to_string(), field.id.trim().to_string()))
        .collect();
    let indexes: Vec<Value> = spec
        .indexes
        .iter()
        .filter(|index| !index.key.trim().is_empty())
        .filter_map(|index| export_index_value(index, &field_ids))
        .collect();
    map.insert("indexes".to_string(), Value::Array(indexes));
    map.insert("correlations".to_string(), Value::Array(Vec::new()));
    map.insert("notes".to_string(), Value::Object(Map::new()));
    Value::Object(map)
}

fn apply_table_override_to_entity(entity: &mut Map<String, Value>, spec: &TableOverrideSpec) {
    if let Some(key) = spec
        .key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        entity.insert("defKey".to_string(), Value::String(key.to_string()));
    }
    if let Some(name) = spec.name.as_deref() {
        entity.insert(
            "defName".to_string(),
            Value::String(name.trim().to_string()),
        );
    }
    if let Some(comment) = spec.comment.as_deref() {
        entity.insert(
            "comment".to_string(),
            Value::String(comment.trim().to_string()),
        );
    }
    if let Some(properties) = spec.properties.as_ref() {
        let mut map = Map::new();
        for item in properties {
            if !item.key.trim().is_empty() {
                map.insert(
                    item.key.trim().to_string(),
                    Value::String(item.value.clone()),
                );
            }
        }
        entity.insert("properties".to_string(), Value::Object(map));
    }

    let fields = ensure_array_mut(entity, "fields");
    fields.retain(|value| {
        value
            .as_object()
            .map(|obj| !field_is_deleted(Some(spec), value_str(obj, "defKey").trim()))
            .unwrap_or(true)
    });
    for field in fields.iter_mut() {
        let Some(field_obj) = field.as_object() else {
            continue;
        };
        let raw_field_key = value_str(field_obj, "defKey").trim().to_string();
        if let Some(field_spec) = field_override_for(Some(spec), &raw_field_key) {
            if let Some(field_obj) = field.as_object_mut() {
                apply_field_override_to_value(field_obj, field_spec);
            }
        }
    }
    for added in &spec.added_fields {
        if !added.key.trim().is_empty() {
            fields.push(export_added_field(added));
        }
    }

    // Indexes: hide deleted raw indexes, apply overrides and append custom ones.
    let field_ids: HashMap<String, String> = fields
        .iter()
        .filter_map(Value::as_object)
        .filter_map(|obj| {
            let key = value_str(obj, "defKey").trim();
            let id = value_str(obj, "id").trim();
            if key.is_empty() || id.is_empty() {
                None
            } else {
                Some((key.to_string(), id.to_string()))
            }
        })
        .collect();
    let deleted_indexes: HashSet<String> = spec
        .deleted_indexes
        .iter()
        .map(|key| key.trim().to_lowercase())
        .filter(|key| !key.is_empty())
        .collect();
    let mut raw_indexes: Vec<Value> = entity
        .get("indexes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    raw_indexes.retain(|value| {
        value
            .as_object()
            .map(|obj| !deleted_indexes.contains(&value_str(obj, "defKey").trim().to_lowercase()))
            .unwrap_or(true)
    });
    for index_value in raw_indexes.iter_mut() {
        let Some(obj) = index_value.as_object() else {
            continue;
        };
        let original_key = value_str(obj, "defKey").trim().to_string();
        if let Some(replacement) = spec
            .index_overrides
            .iter()
            .find(|item| item.original_key.trim().eq_ignore_ascii_case(&original_key))
        {
            let index = Index {
                key: replacement.key.clone(),
                caption: replacement.caption.clone(),
                unique: replacement.unique,
                comment: replacement.comment.clone(),
                fields: replacement.fields.clone(),
            };
            *index_value =
                export_index_value(&index, &field_ids).unwrap_or_else(|| index_value.clone());
        }
    }
    let mut all_indexes = raw_indexes;
    for added in &spec.added_indexes {
        if !added.key.trim().is_empty() {
            all_indexes.push(export_index_value(added, &field_ids).unwrap_or(Value::Null));
        }
    }
    all_indexes.retain(|value| !value.is_null());
    entity.insert("indexes".to_string(), Value::Array(all_indexes));
}

fn export_index_value(index: &Index, field_ids: &HashMap<String, String>) -> Option<Value> {
    let key = index.key.trim();
    if key.is_empty() {
        return None;
    }
    let fields: Vec<Value> = index
        .fields
        .iter()
        .filter(|field| !field.key.trim().is_empty())
        .map(|field| {
            let field_key = field.key.trim();
            let field_id = field_ids
                .get(field_key)
                .cloned()
                .unwrap_or_else(|| field_key.to_string());
            json!({
                "fieldDefKey": field_id,
                "ascOrDesc": if field.order.trim().eq_ignore_ascii_case("D") { "D" } else { "A" },
                "id": format!("dbManer-index-field-{}-{}", key, field_key),
            })
        })
        .collect();
    Some(json!({
        "defKey": key,
        "defName": index.caption.trim(),
        "unique": index.unique,
        "comment": index.comment.trim(),
        "fields": fields,
        "id": format!("dbManer-index-{}", key),
    }))
}

fn compute_raw_group_maps(
    root: &Map<String, Value>,
) -> (HashMap<String, usize>, HashMap<String, String>) {
    let entity_ids: HashSet<String> = root
        .get("entities")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_object)
                .map(|obj| value_str(obj, "id").trim().to_string())
                .filter(|id| !id.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut used_group_ids = HashSet::new();
    let mut assigned_entities = HashSet::new();
    let mut raw_group_by_id = HashMap::new();
    let mut original_entity_group = HashMap::new();
    if let Some(groups) = root.get("viewGroups").and_then(Value::as_array) {
        for (index, group) in groups.iter().enumerate() {
            let Some(obj) = group.as_object() else {
                continue;
            };
            let mut newly_assigned = Vec::new();
            if let Some(refs) = obj.get("refEntities").and_then(Value::as_array) {
                for ref_value in refs {
                    let Some(id) = ref_value
                        .as_str()
                        .map(str::trim)
                        .filter(|id| !id.is_empty())
                    else {
                        continue;
                    };
                    if entity_ids.contains(id) && assigned_entities.insert(id.to_string()) {
                        newly_assigned.push(id.to_string());
                    }
                }
            }
            let id = unique_id(
                value_str(obj, "defKey"),
                || format!("group-{}", index + 1),
                &mut used_group_ids,
            );
            raw_group_by_id.insert(id.clone(), index);
            for entity_id in newly_assigned {
                original_entity_group.insert(entity_id, id.clone());
            }
        }
    }
    (raw_group_by_id, original_entity_group)
}

fn apply_group_moves(
    root: &mut Map<String, Value>,
    raw_group_by_id: &HashMap<String, usize>,
    moves: &[(String, String)],
) {
    if moves.is_empty() {
        return;
    }
    let moving_ids: HashSet<&str> = moves
        .iter()
        .map(|(entity_id, _)| entity_id.as_str())
        .collect();
    if let Some(groups) = root.get_mut("viewGroups").and_then(Value::as_array_mut) {
        for group in groups.iter_mut() {
            let Some(obj) = group.as_object_mut() else {
                continue;
            };
            if let Some(refs) = obj.get_mut("refEntities").and_then(Value::as_array_mut) {
                refs.retain(|value| {
                    value
                        .as_str()
                        .map(str::trim)
                        .map_or(true, |id| !moving_ids.contains(id))
                });
            }
        }
    }
    for (entity_id, target_group) in moves {
        let Some(&index) = raw_group_by_id.get(target_group) else {
            continue;
        };
        let Some(groups) = root.get_mut("viewGroups").and_then(Value::as_array_mut) else {
            continue;
        };
        if let Some(group) = groups.get_mut(index).and_then(Value::as_object_mut) {
            let refs = ensure_array_mut(group, "refEntities");
            refs.push(Value::String(entity_id.clone()));
        }
    }
}

fn apply_schema_overrides(root: &mut Map<String, Value>, overrides: &SchemaOverrides) {
    let (mut raw_group_by_id, original_entity_group) = compute_raw_group_maps(root);
    for added in &overrides.added_groups {
        let id = added.id.trim();
        let name = added.name.trim();
        if id.is_empty() || name.is_empty() || raw_group_by_id.contains_key(id) {
            continue;
        }
        let groups = ensure_array_mut(root, "viewGroups");
        let index = groups.len();
        groups.push(json!({
            "defKey": id,
            "defName": name,
            "refEntities": [],
            "refViews": [],
            "refDiagrams": [],
            "refDicts": [],
            "id": id,
        }));
        raw_group_by_id.insert(id.to_string(), index);
    }
    for spec in &overrides.group_overrides {
        let id = spec.id.trim();
        let name = spec.name.trim();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let Some(&index) = raw_group_by_id.get(id) else {
            continue;
        };
        if let Some(group) = ensure_array_mut(root, "viewGroups")
            .get_mut(index)
            .and_then(Value::as_object_mut)
        {
            group.insert("defName".to_string(), Value::String(name.to_string()));
        }
    }
    let overrides_by_original: HashMap<String, &TableOverrideSpec> = overrides
        .table_overrides
        .iter()
        .filter(|spec| !spec.original_key.trim().is_empty())
        .map(|spec| (spec.original_key.trim().to_string(), spec))
        .collect();
    let deleted_keys: HashSet<String> = overrides
        .deleted_tables
        .iter()
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty())
        .collect();

    let entries = std::mem::take(ensure_array_mut(root, "entities"));
    let mut retained = Vec::with_capacity(entries.len());
    let mut moves: Vec<(String, String)> = Vec::new();
    for (index, mut entity_value) in entries.into_iter().enumerate() {
        let Some(entity_obj) = entity_value.as_object() else {
            retained.push(entity_value);
            continue;
        };
        let key = raw_entity_key(entity_obj, index);
        if deleted_keys.contains(&key) {
            continue;
        }
        let Some(spec) = overrides_by_original.get(&key).copied() else {
            retained.push(entity_value);
            continue;
        };
        let entity_id = value_str(entity_obj, "id").trim().to_string();
        if let Some(entity_obj) = entity_value.as_object_mut() {
            apply_table_override_to_entity(entity_obj, spec);
        }
        if !entity_id.is_empty() {
            if let Some(group_id) = spec
                .group_id
                .as_deref()
                .map(str::trim)
                .filter(|group_id| !group_id.is_empty())
            {
                if original_entity_group.get(&entity_id).map(String::as_str) != Some(group_id) {
                    moves.push((entity_id, group_id.to_string()));
                }
            }
        }
        retained.push(entity_value);
    }

    for added in &overrides.added_tables {
        if added.key.trim().is_empty() {
            continue;
        }
        retained.push(export_added_table(added));
        let group_id = added.group_id.trim();
        if !added.id.trim().is_empty()
            && !group_id.is_empty()
            && raw_group_by_id.contains_key(group_id)
        {
            moves.push((added.id.trim().to_string(), group_id.to_string()));
        }
    }
    *ensure_array_mut(root, "entities") = retained;
    apply_group_moves(root, &raw_group_by_id, &moves);
    apply_relation_overrides_export(root, overrides);
}

fn apply_project_data_overrides(root: &mut Map<String, Value>, data: &ProjectDataOverrides) {
    if let Some(dicts) = &data.dicts {
        let items: Vec<Value> = dicts
            .iter()
            .map(|dict| {
                let items: Vec<Value> = dict
                    .items
                    .iter()
                    .map(|item| {
                        json!({
                            "id": item.id,
                            "defKey": item.def_key,
                            "defName": item.def_name,
                            "sort": item.sort,
                            "parentKey": item.parent_key,
                            "intro": item.intro,
                            "enabled": item.enabled,
                            "attr1": item.attr1,
                            "attr2": item.attr2,
                            "attr3": item.attr3,
                        })
                    })
                    .collect();
                json!({
                    "id": dict.id,
                    "defKey": dict.def_key,
                    "defName": dict.def_name,
                    "sort": "",
                    "intro": dict.intro,
                    "items": items,
                })
            })
            .collect();
        root.insert("dicts".to_string(), Value::Array(items));
    }
    if let Some(domains) = &data.domains {
        let items: Vec<Value> = domains
            .iter()
            .map(|domain| {
                json!({
                    "id": domain.id,
                    "defKey": domain.def_key,
                    "defName": domain.def_name,
                    "applyFor": domain.apply_for,
                    "len": domain.len,
                    "scale": domain.scale,
                    "uiHint": "",
                })
            })
            .collect();
        root.insert("domains".to_string(), Value::Array(items));
    }
    if let Some(mappings) = &data.data_types {
        if !root.get("dataTypeMapping").is_some_and(Value::is_object) {
            root.insert("dataTypeMapping".to_string(), json!({ "mappings": [] }));
        }
        if let Some(mapping_obj) = root
            .get_mut("dataTypeMapping")
            .and_then(Value::as_object_mut)
        {
            let items: Vec<Value> = mappings
                .iter()
                .map(|mapping| {
                    let mut obj = Map::new();
                    obj.insert("id".to_string(), Value::String(mapping.id.clone()));
                    obj.insert("defKey".to_string(), Value::String(mapping.def_key.clone()));
                    obj.insert(
                        "defName".to_string(),
                        Value::String(mapping.def_name.clone()),
                    );
                    for (support_id, value) in &mapping.engine_types {
                        obj.insert(support_id.clone(), Value::String(value.clone()));
                    }
                    Value::Object(obj)
                })
                .collect();
            mapping_obj.insert("mappings".to_string(), Value::Array(items));
        }
    }
    if let Some(views) = &data.views {
        let (table_ids, field_ids) = collect_export_table_identities(root);
        let items: Vec<Value> = views
            .iter()
            .map(|view| {
                let fields: Vec<Value> = view
                    .fields
                    .iter()
                    .map(|field| {
                        let table_key = field.ref_entity.trim().to_string();
                        let field_key = field.ref_entity_field.trim().to_string();
                        let ref_entity = table_ids
                            .get(&table_key)
                            .cloned()
                            .unwrap_or_else(|| table_key.clone());
                        let ref_entity_field = field_ids
                            .get(&(table_key.clone(), field_key.clone()))
                            .cloned()
                            .unwrap_or_else(|| field_key.clone());
                        json!({
                            "id": field.id,
                            "defKey": field.def_key,
                            "defName": field.def_name,
                            "comment": field.comment,
                            "type": field.data_type,
                            "len": field.length,
                            "scale": field.scale,
                            "primaryKey": field.primary_key,
                            "notNull": field.not_null,
                            "autoIncrement": field.auto_increment,
                            "defaultValue": field.default_value,
                            "refEntity": ref_entity,
                            "refEntityField": ref_entity_field,
                            "refDict": "",
                            "domain": "",
                            "hideInGraph": false,
                        })
                    })
                    .collect();
                json!({
                    "id": view.id,
                    "defKey": view.def_key,
                    "defName": view.def_name,
                    "comment": view.comment,
                    "properties": {},
                    "headers": [],
                    "fields": fields,
                })
            })
            .collect();
        root.insert("views".to_string(), Value::Array(items));
    }
}

fn collect_export_table_identities(
    root: &mut Map<String, Value>,
) -> (HashMap<String, String>, HashMap<(String, String), String>) {
    let entities = ensure_array_mut(root, "entities");
    let mut used_entity_ids: HashSet<String> = entities
        .iter()
        .filter_map(Value::as_object)
        .map(|obj| value_str(obj, "id").trim().to_string())
        .filter(|id| !id.is_empty())
        .collect();
    let mut table_entities = HashMap::new();
    let mut field_entities = HashMap::new();
    for (index, entity) in entities.iter_mut().enumerate() {
        let Some(obj) = entity.as_object_mut() else {
            continue;
        };
        let mut entity_id = value_str(obj, "id").trim().to_string();
        if entity_id.is_empty() {
            let base = format!("dbManer-entity-{}", index + 1);
            let mut candidate = base.clone();
            let mut suffix = 2;
            while used_entity_ids.contains(&candidate) {
                candidate = format!("{base}-{suffix}");
                suffix += 1;
            }
            entity_id = candidate.clone();
            used_entity_ids.insert(entity_id.clone());
            obj.insert("id".to_string(), Value::String(entity_id.clone()));
        }
        let raw_key = value_str(obj, "defKey").trim().to_string();
        let table_key = if raw_key.is_empty() {
            entity_id.clone()
        } else {
            raw_key
        };
        table_entities.insert(table_key.clone(), entity_id);
        let fields = ensure_array_mut(obj, "fields");
        for (field_index, field) in fields.iter_mut().enumerate() {
            let Some(field_obj) = field.as_object_mut() else {
                continue;
            };
            let field_key = value_str(field_obj, "defKey").trim().to_string();
            let mut field_id = value_str(field_obj, "id").trim().to_string();
            if field_id.is_empty() {
                field_id = format!("dbManer-field-{}-{}", index + 1, field_index + 1);
                field_obj.insert("id".to_string(), Value::String(field_id.clone()));
            }
            field_entities.insert((table_key.clone(), field_key), field_id);
        }
    }
    (table_entities, field_entities)
}

fn ensure_export_diagram(root: &mut Map<String, Value>, name: &str) -> usize {
    let target_name = name.trim();
    let diagrams = ensure_array_mut(root, "diagrams");
    if target_name.is_empty() && !diagrams.is_empty() {
        return 0;
    }
    let lookup = default_diagram_name(name);
    let lookup = lookup.as_str();
    if let Some(index) = diagrams.iter().position(|diagram| {
        diagram.as_object().is_some_and(|obj| {
            value_str(obj, "defName").trim() == lookup || value_str(obj, "defKey").trim() == lookup
        })
    }) {
        return index;
    }
    let index = diagrams.len();
    let def_key = if target_name.is_empty() {
        "dbManer-diagrams".to_string()
    } else {
        format!("dbManer-diagram-{}", index + 1)
    };
    diagrams.push(json!({
        "defKey": def_key,
        "defName": lookup,
        "relationType": "",
        "canvasData": { "cells": [] },
        "id": format!("dbManer-diagram-id-{}", index + 1),
        "comment": "",
    }));
    index
}

fn ensure_export_table_cell(cells: &mut Vec<Value>, entity_id: &str) -> String {
    if let Some(existing) = cells
        .iter()
        .filter_map(Value::as_object)
        .find(|obj| {
            value_str(obj, "shape") == "table" && value_str(obj, "originKey").trim() == entity_id
        })
        .map(|obj| value_str(obj, "id").trim().to_string())
        .filter(|id| !id.is_empty())
    {
        return existing;
    }
    let existing_ids: HashSet<String> = cells
        .iter()
        .filter_map(Value::as_object)
        .map(|obj| value_str(obj, "id").trim().to_string())
        .filter(|id| !id.is_empty())
        .collect();
    let base = format!("dbManer-table-{entity_id}");
    let mut candidate = base.clone();
    let mut suffix = 2;
    while existing_ids.contains(&candidate) {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }
    cells.push(json!({
        "id": candidate,
        "shape": "table",
        "originKey": entity_id,
    }));
    candidate
}

fn apply_relation_overrides_export(root: &mut Map<String, Value>, overrides: &SchemaOverrides) {
    if overrides.deleted_relations.is_empty() && overrides.relation_overrides.is_empty() {
        return;
    }
    let (table_entities, field_entities) = collect_export_table_identities(root);
    let deleted_relations: HashSet<&str> = overrides
        .deleted_relations
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .collect();
    let override_ids: HashSet<&str> = overrides
        .relation_overrides
        .iter()
        .map(|spec| spec.id.trim())
        .filter(|id| !id.is_empty())
        .collect();
    if let Some(diagrams) = root.get_mut("diagrams").and_then(Value::as_array_mut) {
        for diagram in diagrams.iter_mut() {
            let Some(canvas) = diagram.get_mut("canvasData").and_then(Value::as_object_mut) else {
                continue;
            };
            let Some(cells) = canvas.get_mut("cells").and_then(Value::as_array_mut) else {
                continue;
            };
            cells.retain(|cell| {
                let Some(obj) = cell.as_object() else {
                    return true;
                };
                if value_str(obj, "shape") != "erdRelation" {
                    return true;
                }
                let id = value_str(obj, "id").trim();
                !deleted_relations.contains(id) && !override_ids.contains(id)
            });
        }
    }

    for spec in &overrides.relation_overrides {
        let id = spec.id.trim();
        if id.is_empty() || deleted_relations.contains(id) {
            continue;
        }
        let source_table = spec.source_table.trim();
        let target_table = spec.target_table.trim();
        let (Some(source_entity), Some(target_entity)) = (
            table_entities.get(source_table),
            table_entities.get(target_table),
        ) else {
            continue;
        };
        let source_field_id = field_entities.get(&(
            source_table.to_string(),
            spec.source_field.trim().to_string(),
        ));
        let target_field_id = field_entities.get(&(
            target_table.to_string(),
            spec.target_field.trim().to_string(),
        ));
        let (Some(source_field_id), Some(target_field_id)) = (source_field_id, target_field_id)
        else {
            continue;
        };
        let diagram_index = ensure_export_diagram(root, &spec.diagram);
        let diagrams = ensure_array_mut(root, "diagrams");
        let Some(diagram) = diagrams
            .get_mut(diagram_index)
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        if !diagram.get("canvasData").is_some_and(Value::is_object) {
            diagram.insert("canvasData".to_string(), json!({ "cells": [] }));
        }
        let Some(canvas) = diagram.get_mut("canvasData").and_then(Value::as_object_mut) else {
            continue;
        };
        let cells = ensure_array_mut(canvas, "cells");
        let source_cell = ensure_export_table_cell(cells, source_entity);
        let target_cell = ensure_export_table_cell(cells, target_entity);
        cells.push(json!({
            "id": id,
            "shape": "erdRelation",
            "relation": spec.relation.trim(),
            "source": {
                "cell": source_cell,
                "port": format!("{source_field_id}%out"),
            },
            "target": {
                "cell": target_cell,
                "port": format!("{target_field_id}%in"),
            },
        }));
    }
}

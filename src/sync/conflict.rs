//! Field-level conflict comparison, custom merge and resolution.

use super::*;

// ---------------------------------------------------------------------------
// Conflict comparison & custom merge (field-level granularity)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ConflictSelection {
    pub key: String,
    pub choice: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConflictItem {
    pub key: String,
    pub group: String,
    pub label: String,
    pub local_exists: bool,
    pub remote_exists: bool,
    pub local_text: String,
    pub remote_text: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConflictCompareResult {
    pub project_id: String,
    pub name: String,
    pub kind: String,
    pub remote_author: String,
    pub remote_time: String,
    pub remote_message: String,
    pub local_exists: bool,
    pub remote_exists: bool,
    pub items: Vec<ConflictItem>,
}

pub(super) const ENTRY_SCALAR_FIELDS: [(&str, &str); 4] = [
    ("name", "项目名称"),
    ("description", "项目描述"),
    ("fileName", "来源文件名"),
    ("importedAtMs", "导入时间"),
];
pub(super) const DB_FIELDS: [(&str, &str); 9] = [
    ("name", "名称"),
    ("engine", "引擎"),
    ("engineKey", "引擎标识"),
    ("driver", "驱动"),
    ("host", "主机"),
    ("port", "端口"),
    ("database", "数据库名"),
    ("endpoint", "连接地址"),
    ("dbTypeId", "数据库类型 ID"),
];
/// Fields compared for database conflicts.  `engine` (display label) and
/// `dbTypeId` are derived from `engineKey`, and `endpoint` is derived from
/// `host`/`port` (see store::update_database_info), so they are excluded from
/// the item list and recomputed after a merge instead.
pub(super) const DB_CONFLICT_FIELDS: [(&str, &str); 6] = [
    ("name", "名称"),
    ("engineKey", "引擎标识"),
    ("driver", "驱动"),
    ("host", "主机"),
    ("port", "端口"),
    ("database", "数据库名"),
];
pub(super) const ADDED_TABLE_FIELDS: [(&str, &str); 4] = [
    ("key", "表名"),
    ("name", "显示名称"),
    ("comment", "备注"),
    ("groupId", "所属分组"),
];
pub(super) const FIELD_PROP_FIELDS: [(&str, &str); 12] = [
    ("key", "字段名"),
    ("name", "中文名称"),
    ("comment", "备注"),
    ("dataType", "数据类型"),
    ("length", "长度"),
    ("scale", "精度"),
    ("primaryKey", "主键"),
    ("notNull", "非空"),
    ("autoIncrement", "自增"),
    ("defaultValue", "默认值"),
    ("domain", "数据域"),
    ("dict", "数据字典"),
];
pub(super) const TABLE_OVERRIDE_FIELDS: [(&str, &str); 8] = [
    ("key", "重命名"),
    ("name", "显示名称"),
    ("groupId", "所属分组"),
    ("comment", "表注释"),
    ("properties", "自定义属性"),
    ("deletedIndexes", "删除索引"),
    ("indexOverrides", "索引修改"),
    ("addedIndexes", "新增索引"),
];
pub(super) const DICT_FIELDS: [(&str, &str); 4] = [
    ("defKey", "字典代码"),
    ("defName", "显示名称"),
    ("intro", "说明"),
    ("items", "字典条目"),
];
pub(super) const DOMAIN_FIELDS: [(&str, &str); 5] = [
    ("defKey", "数据域代码"),
    ("defName", "显示名称"),
    ("applyFor", "数据类型"),
    ("len", "长度"),
    ("scale", "精度"),
];
pub(super) const DATA_TYPE_FIELDS: [(&str, &str); 3] = [
    ("defKey", "类型代码"),
    ("defName", "显示名称"),
    ("engineTypes", "数据库映射"),
];
pub(super) const VIEW_FIELDS: [(&str, &str); 4] = [
    ("defKey", "多表透视代码"),
    ("defName", "显示名称"),
    ("comment", "说明"),
    ("fields", "字段列表"),
];
pub(super) const GROUP_FIELDS: [(&str, &str); 1] = [("name", "名称")];
pub(super) const RELATION_FIELDS: [(&str, &str); 6] = [
    ("relation", "关联类型"),
    ("diagram", "关系图"),
    ("sourceTable", "源表"),
    ("sourceField", "源字段"),
    ("targetTable", "目标表"),
    ("targetField", "目标字段"),
];

pub(super) fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push('…');
    out
}

pub(super) fn value_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "（无）".to_string(),
        Some(Value::String(text)) => {
            if text.is_empty() {
                "（空）".to_string()
            } else {
                truncate_chars(text, 500)
            }
        }
        Some(Value::Bool(flag)) => {
            if *flag {
                "是".to_string()
            } else {
                "否".to_string()
            }
        }
        Some(Value::Number(number)) => number.to_string(),
        Some(other) => truncate_chars(&serde_json::to_string(other).unwrap_or_default(), 500),
    }
}

pub(super) fn field_str<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

pub(super) fn element_id(value: &Value, id_field: &str) -> String {
    if let Some(id) = value.get(id_field).and_then(Value::as_str) {
        if !id.is_empty() {
            return id.to_string();
        }
    }
    for fallback in ["id", "originalKey", "key", "name"] {
        if let Some(id) = value.get(fallback).and_then(Value::as_str) {
            if !id.is_empty() {
                return id.to_string();
            }
        }
    }
    serde_json::to_string(value).unwrap_or_default()
}

pub(super) fn union_ids(
    local_arr: Option<&Vec<Value>>,
    remote_arr: Option<&Vec<Value>>,
    id_field: &str,
) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for arr in [local_arr, remote_arr].into_iter().flatten() {
        for element in arr {
            let id = element_id(element, id_field);
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

pub(super) fn find_element<'a>(
    arr: Option<&'a Vec<Value>>,
    id_field: &str,
    id: &str,
) -> Option<&'a Value> {
    arr.and_then(|items| {
        items
            .iter()
            .find(|element| element_id(element, id_field) == id)
    })
}

// ---- Display summaries -----------------------------------------------------

pub(super) fn db_label(value: &Value) -> String {
    let name = field_str(value, "name");
    if !name.is_empty() {
        return name.to_string();
    }
    let id = field_str(value, "id");
    if !id.is_empty() {
        return id.to_string();
    }
    "未命名数据库".to_string()
}

pub(super) fn db_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    for (field, label) in DB_FIELDS {
        let text = value_text(value.get(field));
        if text == "（空）" || text == "（无）" {
            continue;
        }
        parts.push(format!("{label}：{text}"));
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

pub(super) fn added_field_display(value: &Value) -> String {
    let key = field_str(value, "key");
    if !key.is_empty() {
        return key.to_string();
    }
    let name = field_str(value, "name");
    if !name.is_empty() {
        return name.to_string();
    }
    field_str(value, "id").to_string()
}

pub(super) fn field_override_display(value: &Value) -> String {
    let original = field_str(value, "originalKey");
    if !original.is_empty() {
        return original.to_string();
    }
    let key = field_str(value, "key");
    if !key.is_empty() {
        return key.to_string();
    }
    "未命名字段".to_string()
}

pub(super) fn field_prop_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    let key = field_str(value, "key");
    if !key.is_empty() {
        parts.push(format!("字段名：{key}"));
    }
    let name = field_str(value, "name");
    if !name.is_empty() {
        parts.push(format!("中文名称：{name}"));
    }
    let data_type = field_str(value, "dataType");
    if !data_type.is_empty() {
        parts.push(format!("类型：{data_type}"));
    }
    for (field, label) in [
        ("primaryKey", "主键"),
        ("notNull", "非空"),
        ("autoIncrement", "自增"),
    ] {
        if value.get(field).and_then(Value::as_bool) == Some(true) {
            parts.push(label.to_string());
        }
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

pub(super) fn added_table_name(value: &Value) -> String {
    let key = field_str(value, "key");
    if !key.is_empty() {
        return key.to_string();
    }
    let name = field_str(value, "name");
    if !name.is_empty() {
        return name.to_string();
    }
    field_str(value, "id").to_string()
}

pub(super) fn added_table_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    let key = field_str(value, "key");
    if !key.is_empty() {
        parts.push(format!("表名：{key}"));
    }
    let name = field_str(value, "name");
    if !name.is_empty() {
        parts.push(format!("显示名称：{name}"));
    }
    if let Some(fields) = value.get("fields").and_then(Value::as_array) {
        parts.push(format!("字段：{} 个", fields.len()));
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

pub(super) fn table_override_name(value: &Value) -> String {
    let original = field_str(value, "originalKey");
    if original.is_empty() {
        "未命名表".to_string()
    } else {
        original.to_string()
    }
}

pub(super) fn table_override_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(key) = value.get("key").and_then(Value::as_str) {
        if !key.is_empty() && key != field_str(value, "originalKey") {
            parts.push(format!("重命名为：{key}"));
        }
    }
    if let Some(name) = value.get("name").and_then(Value::as_str) {
        if !name.is_empty() {
            parts.push(format!("显示名称：{name}"));
        }
    }
    if let Some(group) = value.get("groupId").and_then(Value::as_str) {
        if !group.is_empty() {
            parts.push(format!("所属分组：{group}"));
        }
    }
    for (field, label) in [
        ("deletedFields", "删除字段"),
        ("fieldOverrides", "字段修改"),
        ("addedFields", "新增字段"),
    ] {
        if let Some(fields) = value.get(field).and_then(Value::as_array) {
            if !fields.is_empty() {
                parts.push(format!("{label}：{} 个", fields.len()));
            }
        }
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

pub(super) fn dict_name(value: &Value) -> String {
    let key = field_str(value, "defKey").trim();
    let name = field_str(value, "defName").trim();
    if name.is_empty() || name == key {
        if key.is_empty() {
            "未命名字典".to_string()
        } else {
            key.to_string()
        }
    } else if key.is_empty() {
        name.to_string()
    } else {
        format!("{key}({name})")
    }
}

pub(super) fn dict_summary(value: &Value) -> String {
    let count = value
        .get("items")
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    format!("{count} 个条目")
}

pub(super) fn domain_name(value: &Value) -> String {
    let key = field_str(value, "defKey").trim();
    let name = field_str(value, "defName").trim();
    if name.is_empty() || name == key {
        if key.is_empty() {
            "未命名数据域".to_string()
        } else {
            key.to_string()
        }
    } else if key.is_empty() {
        name.to_string()
    } else {
        format!("{key}({name})")
    }
}

pub(super) fn domain_summary(value: &Value) -> String {
    let len = field_str(value, "len").trim();
    let scale = field_str(value, "scale").trim();
    if scale.is_empty() {
        format!("长度 {len}")
    } else {
        format!("长度 {len}, 精度 {scale}")
    }
}

pub(super) fn data_type_name(value: &Value) -> String {
    let key = field_str(value, "defKey").trim();
    let name = field_str(value, "defName").trim();
    if name.is_empty() || name == key {
        if key.is_empty() {
            "未命名类型".to_string()
        } else {
            key.to_string()
        }
    } else if key.is_empty() {
        name.to_string()
    } else {
        format!("{key}({name})")
    }
}

pub(super) fn data_type_summary(value: &Value) -> String {
    let count = value
        .as_object()
        .map(|obj| {
            obj.keys()
                .filter(|key| !matches!(key.as_str(), "id" | "defKey" | "defName"))
                .count()
        })
        .unwrap_or(0);
    format!("{count} 个数据库映射")
}

pub(super) fn view_name(value: &Value) -> String {
    let key = field_str(value, "defKey").trim();
    let name = field_str(value, "defName").trim();
    if name.is_empty() || name == key {
        if key.is_empty() {
            "未命名多表透视".to_string()
        } else {
            key.to_string()
        }
    } else if key.is_empty() {
        name.to_string()
    } else {
        format!("{key}({name})")
    }
}

pub(super) fn view_summary(value: &Value) -> String {
    let count = value
        .get("fields")
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    format!("{count} 个字段")
}

pub(super) fn group_name(value: &Value) -> String {
    let name = field_str(value, "name");
    if !name.is_empty() {
        return name.to_string();
    }
    field_str(value, "id").to_string()
}

pub(super) fn group_summary(value: &Value) -> String {
    let id = field_str(value, "id");
    let name = field_str(value, "name");
    if id.is_empty() {
        format!("名称：{name}")
    } else {
        format!("ID：{id}；名称：{name}")
    }
}

pub(super) fn relation_name(value: &Value) -> String {
    let relation = field_str(value, "relation");
    if !relation.is_empty() {
        return relation.to_string();
    }
    let id = field_str(value, "id");
    if !id.is_empty() {
        return id.to_string();
    }
    "关联关系".to_string()
}

pub(super) fn relation_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    let relation = field_str(value, "relation");
    if !relation.is_empty() {
        parts.push(format!("类型：{relation}"));
    }
    let source_table = field_str(value, "sourceTable");
    let source_field = field_str(value, "sourceField");
    let target_table = field_str(value, "targetTable");
    let target_field = field_str(value, "targetField");
    if !source_table.is_empty() || !target_table.is_empty() {
        parts.push(format!(
            "关联：{source_table}.{source_field} → {target_table}.{target_field}"
        ));
    }
    let diagram = field_str(value, "diagram");
    if !diagram.is_empty() {
        parts.push(format!("关系图：{diagram}"));
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

// ---- Item collectors -------------------------------------------------------

pub(super) fn collect_scalar_item(
    local_obj: Option<&Map<String, Value>>,
    remote_obj: Option<&Map<String, Value>>,
    field: &str,
    key: String,
    group: &str,
    label: &str,
    items: &mut Vec<ConflictItem>,
) {
    let local_value = local_obj.and_then(|obj| obj.get(field));
    let remote_value = remote_obj.and_then(|obj| obj.get(field));
    if local_value == remote_value {
        return;
    }
    items.push(ConflictItem {
        key,
        group: group.to_string(),
        label: label.to_string(),
        local_exists: local_value.is_some(),
        remote_exists: remote_value.is_some(),
        local_text: value_text(local_value),
        remote_text: value_text(remote_value),
    });
}

pub(super) fn collect_object_field_items(
    local: Option<&Map<String, Value>>,
    remote: Option<&Map<String, Value>>,
    fields: &[(&'static str, &'static str)],
    key_prefix: &str,
    group: &str,
    label_prefix: &str,
    items: &mut Vec<ConflictItem>,
) {
    for (field, label) in fields {
        let local_value = local.and_then(|obj| obj.get(*field));
        let remote_value = remote.and_then(|obj| obj.get(*field));
        if local_value == remote_value {
            continue;
        }
        items.push(ConflictItem {
            key: format!("{key_prefix}:{field}"),
            group: group.to_string(),
            label: format!("{label_prefix} · {label}"),
            local_exists: local_value.is_some(),
            remote_exists: remote_value.is_some(),
            local_text: value_text(local_value),
            remote_text: value_text(remote_value),
        });
    }
}

pub(super) fn collect_unknown_object_fields(
    local: Option<&Map<String, Value>>,
    remote: Option<&Map<String, Value>>,
    known: &[&str],
    key_prefix: &str,
    group: &str,
    label_prefix: &str,
    items: &mut Vec<ConflictItem>,
) {
    let mut keys: Vec<String> = Vec::new();
    for key in local
        .into_iter()
        .flat_map(|obj| obj.keys())
        .chain(remote.into_iter().flat_map(|obj| obj.keys()))
    {
        if !known.contains(&key.as_str()) && !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    for key in keys {
        let local_value = local.and_then(|obj| obj.get(&key));
        let remote_value = remote.and_then(|obj| obj.get(&key));
        if local_value == remote_value {
            continue;
        }
        items.push(ConflictItem {
            key: format!("{key_prefix}:field:{key}"),
            group: group.to_string(),
            label: format!("{label_prefix} · {key}"),
            local_exists: local_value.is_some(),
            remote_exists: remote_value.is_some(),
            local_text: value_text(local_value),
            remote_text: value_text(remote_value),
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_keyed_object_items(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    id_field: &str,
    entity_prefix: &str,
    group: &str,
    label_prefix: &str,
    name_fn: fn(&Value) -> String,
    summary_fn: fn(&Value) -> String,
    fields: &[(&'static str, &'static str)],
    known_fields: &[(&'static str, &'static str)],
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    for id in union_ids(local_arr, remote_arr, id_field) {
        let local_element = find_element(local_arr, id_field, &id);
        let remote_element = find_element(remote_arr, id_field, &id);
        if local_element == remote_element {
            continue;
        }
        let base_key = format!("{entity_prefix}{id}");
        match (local_element, remote_element) {
            (Some(local_el), Some(remote_el)) => {
                let display = name_fn(local_el);
                let label_base = format!("{label_prefix}「{display}」");
                collect_object_field_items(
                    local_el.as_object(),
                    remote_el.as_object(),
                    fields,
                    &base_key,
                    group,
                    &label_base,
                    items,
                );
                let unknown_known: Vec<&str> =
                    known_fields.iter().map(|(field, _)| *field).collect();
                collect_unknown_object_fields(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &unknown_known,
                    &base_key,
                    group,
                    &label_base,
                    items,
                );
            }
            (Some(local_el), None) => {
                let display = name_fn(local_el);
                items.push(ConflictItem {
                    key: base_key,
                    group: group.to_string(),
                    label: format!("{label_prefix}「{display}」"),
                    local_exists: true,
                    remote_exists: false,
                    local_text: format!("存在（{}）", summary_fn(local_el)),
                    remote_text: "不存在".to_string(),
                });
            }
            (None, Some(remote_el)) => {
                let display = name_fn(remote_el);
                items.push(ConflictItem {
                    key: base_key,
                    group: group.to_string(),
                    label: format!("{label_prefix}「{display}」"),
                    local_exists: false,
                    remote_exists: true,
                    local_text: "不存在".to_string(),
                    remote_text: format!("存在（{}）", summary_fn(remote_el)),
                });
            }
            (None, None) => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_nested_objects(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    id_field: &str,
    parent_prefix: &str,
    parent_label: &str,
    token: &str,
    entity_label: &str,
    name_fn: fn(&Value) -> String,
    summary_fn: fn(&Value) -> String,
    fields: &[(&'static str, &'static str)],
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let entity_label_text = if entity_label.is_empty() {
        "字段".to_string()
    } else {
        entity_label.to_string()
    };
    for id in union_ids(local_arr, remote_arr, id_field) {
        let local_element = find_element(local_arr, id_field, &id);
        let remote_element = find_element(remote_arr, id_field, &id);
        if local_element == remote_element {
            continue;
        }
        let base_key = format!("{parent_prefix}:{token}:{id}");
        match (local_element, remote_element) {
            (Some(local_el), Some(remote_el)) => {
                let display = name_fn(local_el);
                let label_base = format!("{parent_label} · {entity_label_text}「{display}」");
                collect_object_field_items(
                    local_el.as_object(),
                    remote_el.as_object(),
                    fields,
                    &base_key,
                    "字段",
                    &label_base,
                    items,
                );
                let unknown_known: Vec<&str> = fields.iter().map(|(field, _)| *field).collect();
                collect_unknown_object_fields(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &unknown_known,
                    &base_key,
                    "字段",
                    &label_base,
                    items,
                );
            }
            (Some(local_el), None) => {
                let display = name_fn(local_el);
                items.push(ConflictItem {
                    key: base_key,
                    group: "字段".to_string(),
                    label: format!("{parent_label} · {entity_label_text}「{display}」"),
                    local_exists: true,
                    remote_exists: false,
                    local_text: format!("存在（{}）", summary_fn(local_el)),
                    remote_text: "不存在".to_string(),
                });
            }
            (None, Some(remote_el)) => {
                let display = name_fn(remote_el);
                items.push(ConflictItem {
                    key: base_key,
                    group: "字段".to_string(),
                    label: format!("{parent_label} · {entity_label_text}「{display}」"),
                    local_exists: false,
                    remote_exists: true,
                    local_text: "不存在".to_string(),
                    remote_text: format!("存在（{}）", summary_fn(remote_el)),
                });
            }
            (None, None) => {}
        }
    }
}

pub(super) fn collect_membership_items(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    key_prefix: &str,
    group: &str,
    label_prefix: &str,
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut keys: Vec<String> = Vec::new();
    let mut add_key = |element: &Value| {
        let key = element
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| serde_json::to_string(element).unwrap_or_default());
        if !keys.contains(&key) {
            keys.push(key);
        }
    };
    for element in local_arr.into_iter().flatten() {
        add_key(element);
    }
    for element in remote_arr.into_iter().flatten() {
        add_key(element);
    }
    for key in keys {
        let in_local = local_arr.is_some_and(|arr| {
            arr.iter().any(|el| {
                el.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| serde_json::to_string(el).unwrap_or_default())
                    == key
            })
        });
        let in_remote = remote_arr.is_some_and(|arr| {
            arr.iter().any(|el| {
                el.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| serde_json::to_string(el).unwrap_or_default())
                    == key
            })
        });
        if in_local == in_remote {
            continue;
        }
        items.push(ConflictItem {
            key: format!("{key_prefix}:{key}"),
            group: group.to_string(),
            label: format!("{label_prefix}「{key}」"),
            local_exists: in_local,
            remote_exists: in_remote,
            local_text: if in_local {
                "已删除".to_string()
            } else {
                "未删除（保留）".to_string()
            },
            remote_text: if in_remote {
                "已删除".to_string()
            } else {
                "未删除（保留）".to_string()
            },
        });
    }
}

pub(super) fn collect_added_table_items(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    for id in union_ids(local_arr, remote_arr, "id") {
        let local_element = find_element(local_arr, "id", &id);
        let remote_element = find_element(remote_arr, "id", &id);
        if local_element == remote_element {
            continue;
        }
        let base_key = format!("schema:addedTables:{id}");
        match (local_element, remote_element) {
            (Some(local_el), Some(remote_el)) => {
                let display = added_table_name(local_el);
                let label_base = format!("新增数据表「{display}」");
                collect_object_field_items(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &ADDED_TABLE_FIELDS,
                    &base_key,
                    "数据表",
                    &label_base,
                    items,
                );
                collect_nested_objects(
                    local_el.get("fields"),
                    remote_el.get("fields"),
                    "id",
                    &base_key,
                    &label_base,
                    "field",
                    "字段",
                    added_field_display,
                    field_prop_summary,
                    &FIELD_PROP_FIELDS,
                    items,
                );
                let mut known: Vec<&str> =
                    ADDED_TABLE_FIELDS.iter().map(|(field, _)| *field).collect();
                known.push("fields");
                collect_unknown_object_fields(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &known,
                    &base_key,
                    "数据表",
                    &label_base,
                    items,
                );
            }
            (Some(local_el), None) => {
                items.push(ConflictItem {
                    key: base_key,
                    group: "数据表".to_string(),
                    label: format!("新增数据表「{}」", added_table_name(local_el)),
                    local_exists: true,
                    remote_exists: false,
                    local_text: format!("存在（{}）", added_table_summary(local_el)),
                    remote_text: "不存在".to_string(),
                });
            }
            (None, Some(remote_el)) => {
                items.push(ConflictItem {
                    key: base_key,
                    group: "数据表".to_string(),
                    label: format!("新增数据表「{}」", added_table_name(remote_el)),
                    local_exists: false,
                    remote_exists: true,
                    local_text: "不存在".to_string(),
                    remote_text: format!("存在（{}）", added_table_summary(remote_el)),
                });
            }
            (None, None) => {}
        }
    }
}

pub(super) fn collect_table_override_items(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    for id in union_ids(local_arr, remote_arr, "originalKey") {
        let local_element = find_element(local_arr, "originalKey", &id);
        let remote_element = find_element(remote_arr, "originalKey", &id);
        if local_element == remote_element {
            continue;
        }
        let base_key = format!("schema:tableOverrides:{id}");
        match (local_element, remote_element) {
            (Some(local_el), Some(remote_el)) => {
                let label_base = format!("数据表修改「{id}」");
                collect_object_field_items(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &TABLE_OVERRIDE_FIELDS,
                    &base_key,
                    "数据表",
                    &label_base,
                    items,
                );
                collect_membership_items(
                    local_el.get("deletedFields"),
                    remote_el.get("deletedFields"),
                    &format!("{base_key}:deletedField"),
                    "数据表",
                    &format!("{label_base} · 删除字段"),
                    items,
                );
                collect_nested_objects(
                    local_el.get("fieldOverrides"),
                    remote_el.get("fieldOverrides"),
                    "originalKey",
                    &base_key,
                    &label_base,
                    "fieldOverride",
                    "字段修改",
                    field_override_display,
                    field_prop_summary,
                    &FIELD_PROP_FIELDS,
                    items,
                );
                collect_nested_objects(
                    local_el.get("addedFields"),
                    remote_el.get("addedFields"),
                    "id",
                    &base_key,
                    &label_base,
                    "addedField",
                    "新增字段",
                    added_field_display,
                    field_prop_summary,
                    &FIELD_PROP_FIELDS,
                    items,
                );
                let mut known: Vec<&str> = TABLE_OVERRIDE_FIELDS
                    .iter()
                    .map(|(field, _)| *field)
                    .collect();
                known.extend(["deletedFields", "fieldOverrides", "addedFields"]);
                collect_unknown_object_fields(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &known,
                    &base_key,
                    "数据表",
                    &label_base,
                    items,
                );
            }
            (Some(local_el), None) => {
                items.push(ConflictItem {
                    key: base_key,
                    group: "数据表".to_string(),
                    label: format!("数据表修改「{}」", table_override_name(local_el)),
                    local_exists: true,
                    remote_exists: false,
                    local_text: format!("存在（{}）", table_override_summary(local_el)),
                    remote_text: "不存在".to_string(),
                });
            }
            (None, Some(remote_el)) => {
                items.push(ConflictItem {
                    key: base_key,
                    group: "数据表".to_string(),
                    label: format!("数据表修改「{}」", table_override_name(remote_el)),
                    local_exists: false,
                    remote_exists: true,
                    local_text: "不存在".to_string(),
                    remote_text: format!("存在（{}）", table_override_summary(remote_el)),
                });
            }
            (None, None) => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Semantic normalisation of inherit-style overrides
// ---------------------------------------------------------------------------
//
// `TableOverrideSpec` stores `key`/`name`/`groupId` as `Option` and
// `FieldOverrideSpec` stores `data_type`/`length`/`scale` as `Option` (plus an
// empty `key` meaning "not renamed"): `None`/empty means "inherit the raw
// value".  The store writes explicit values once a table/field is edited, so
// the same effective content can be encoded differently on two clients.  We
// resolve both sides to effective values before diffing/merging so unchanged
// attributes never show up as conflicts.

pub(super) struct BaselineTable {
    name: String,
    group_id: String,
}

pub(super) struct BaselineField {
    data_type: String,
    length: String,
    scale: String,
}

#[derive(Default)]
pub(super) struct ConflictBaseline {
    tables: HashMap<String, BaselineTable>,
    fields: HashMap<(String, String), BaselineField>,
}

/// Build the "no overrides" baseline from the raw model so inherit-style
/// override fields can be resolved to their effective values.
pub(super) fn conflict_baseline(files: Option<&ProjectFiles>) -> Option<ConflictBaseline> {
    let files = files?;
    let source = std::str::from_utf8(&files.model).ok()?;
    let model = model::build_model(source, "").ok()?;
    let mut baseline = ConflictBaseline::default();
    for database in &model.databases {
        for group in &database.detail.groups {
            for table in &group.tables {
                baseline
                    .tables
                    .entry(table.key.clone())
                    .or_insert_with(|| BaselineTable {
                        name: table.name.clone(),
                        group_id: group.id.clone(),
                    });
                for field in &table.fields {
                    baseline
                        .fields
                        .entry((table.key.clone(), field.key.clone()))
                        .or_insert_with(|| BaselineField {
                            data_type: field.base_type.clone(),
                            length: field.length.clone(),
                            scale: field.scale.clone(),
                        });
                }
            }
        }
    }
    Some(baseline)
}

pub(super) fn inherit_or(obj: &Map<String, Value>, field: &str, fallback: &str) -> String {
    obj.get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback.to_string())
}

/// Replace a missing/null override field with the inherited baseline value.
pub(super) fn fill_inherited(obj: &mut Map<String, Value>, field: &str, fallback: &str) {
    if matches!(obj.get(field), None | Some(Value::Null)) {
        obj.insert(field.to_string(), Value::String(fallback.to_string()));
    }
}

pub(super) fn normalize_table_overrides(state: &mut Value, baseline: Option<&ConflictBaseline>) {
    let Some(overrides) = state
        .get_mut("entry")
        .and_then(|entry| entry.get_mut("schema"))
        .and_then(|schema| schema.get_mut("tableOverrides"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for spec in overrides.iter_mut() {
        let Some(obj) = spec.as_object_mut() else {
            continue;
        };
        let original_key = obj
            .get("originalKey")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if original_key.is_empty() {
            continue;
        }
        // `key` empty/missing means "not renamed" → effective table name.
        let effective_key = inherit_or(obj, "key", &original_key);
        obj.insert("key".to_string(), Value::String(effective_key));
        if let Some(base) = baseline.and_then(|b| b.tables.get(&original_key)) {
            fill_inherited(obj, "name", &base.name);
            fill_inherited(obj, "groupId", &base.group_id);
        }
        if obj
            .get("groupId")
            .and_then(Value::as_str)
            .is_some_and(|group| group.trim().is_empty())
        {
            if let Some(base) = baseline.and_then(|b| b.tables.get(&original_key)) {
                obj.insert("groupId".to_string(), Value::String(base.group_id.clone()));
            }
        }
        let Some(field_overrides) = obj.get_mut("fieldOverrides").and_then(Value::as_array_mut)
        else {
            continue;
        };
        for field in field_overrides.iter_mut() {
            let Some(fobj) = field.as_object_mut() else {
                continue;
            };
            let original_field = fobj
                .get("originalKey")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if original_field.is_empty() {
                continue;
            }
            let effective_field = inherit_or(fobj, "key", &original_field);
            fobj.insert("key".to_string(), Value::String(effective_field));
            if let Some(base) = baseline.and_then(|b| {
                b.fields
                    .get(&(original_key.clone(), original_field.clone()))
            }) {
                fill_inherited(fobj, "dataType", &base.data_type);
                fill_inherited(fobj, "length", &base.length);
                fill_inherited(fobj, "scale", &base.scale);
            }
        }
    }
}

pub(super) fn parsed_conflict_states(
    local: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
) -> (Option<Value>, Option<Value>) {
    let baseline = conflict_baseline(local.or(remote));
    let parse = |files: Option<&ProjectFiles>| -> Option<Value> {
        let files = files?;
        let mut value = serde_json::from_slice::<Value>(&files.state).ok()?;
        normalize_table_overrides(&mut value, baseline.as_ref());
        Some(value)
    };
    (parse(local), parse(remote))
}

pub(super) fn whole_project_item(local: bool, remote: bool) -> ConflictItem {
    ConflictItem {
        key: "project".to_string(),
        group: "项目".to_string(),
        label: "项目整体内容".to_string(),
        local_exists: local,
        remote_exists: remote,
        local_text: if local {
            "使用本地项目内容（状态与模型）".to_string()
        } else {
            "已删除".to_string()
        },
        remote_text: if remote {
            "使用远端项目内容（状态与模型）".to_string()
        } else {
            "已删除".to_string()
        },
    }
}

pub(super) fn build_conflict_items(
    local: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
) -> Vec<ConflictItem> {
    match (local, remote) {
        (None, None) => Vec::new(),
        (None, Some(_)) => vec![whole_project_item(false, true)],
        (Some(_), None) => vec![whole_project_item(true, false)],
        (Some(local_files), Some(remote_files)) => {
            let (local_state, remote_state) =
                parsed_conflict_states(Some(local_files), Some(remote_files));
            let mut items = Vec::new();
            if let (Some(local_state), Some(remote_state)) = (&local_state, &remote_state) {
                let local_entry = local_state.get("entry").and_then(Value::as_object);
                let remote_entry = remote_state.get("entry").and_then(Value::as_object);
                if let (Some(local_entry), Some(remote_entry)) = (local_entry, remote_entry) {
                    for (field, label) in ENTRY_SCALAR_FIELDS {
                        collect_scalar_item(
                            Some(local_entry),
                            Some(remote_entry),
                            field,
                            format!("state:{field}"),
                            "项目信息",
                            label,
                            &mut items,
                        );
                    }
                    collect_keyed_object_items(
                        local_entry.get("databases"),
                        remote_entry.get("databases"),
                        "id",
                        "db:",
                        "数据库",
                        "数据库",
                        db_label,
                        db_summary,
                        &DB_CONFLICT_FIELDS,
                        &DB_FIELDS,
                        &mut items,
                    );
                    let local_schema = local_entry.get("schema").and_then(Value::as_object);
                    let remote_schema = remote_entry.get("schema").and_then(Value::as_object);
                    collect_added_table_items(
                        local_schema.and_then(|obj| obj.get("addedTables")),
                        remote_schema.and_then(|obj| obj.get("addedTables")),
                        &mut items,
                    );
                    collect_table_override_items(
                        local_schema.and_then(|obj| obj.get("tableOverrides")),
                        remote_schema.and_then(|obj| obj.get("tableOverrides")),
                        &mut items,
                    );
                    collect_keyed_object_items(
                        local_schema.and_then(|obj| obj.get("addedGroups")),
                        remote_schema.and_then(|obj| obj.get("addedGroups")),
                        "id",
                        "schema:addedGroups:",
                        "分组",
                        "新增分组",
                        group_name,
                        group_summary,
                        &GROUP_FIELDS,
                        &GROUP_FIELDS,
                        &mut items,
                    );
                    collect_keyed_object_items(
                        local_schema.and_then(|obj| obj.get("groupOverrides")),
                        remote_schema.and_then(|obj| obj.get("groupOverrides")),
                        "id",
                        "schema:groupOverrides:",
                        "分组",
                        "分组修改",
                        group_name,
                        group_summary,
                        &GROUP_FIELDS,
                        &GROUP_FIELDS,
                        &mut items,
                    );
                    collect_keyed_object_items(
                        local_schema.and_then(|obj| obj.get("relationOverrides")),
                        remote_schema.and_then(|obj| obj.get("relationOverrides")),
                        "id",
                        "schema:relationOverrides:",
                        "关联关系",
                        "关联关系",
                        relation_name,
                        relation_summary,
                        &RELATION_FIELDS,
                        &RELATION_FIELDS,
                        &mut items,
                    );
                    collect_membership_items(
                        local_schema.and_then(|obj| obj.get("deletedTables")),
                        remote_schema.and_then(|obj| obj.get("deletedTables")),
                        "schema:deletedTables",
                        "数据表",
                        "已删除的数据表",
                        &mut items,
                    );
                    collect_membership_items(
                        local_schema.and_then(|obj| obj.get("deletedRelations")),
                        remote_schema.and_then(|obj| obj.get("deletedRelations")),
                        "schema:deletedRelations",
                        "关联关系",
                        "已删除的关联关系",
                        &mut items,
                    );
                    for (field, prefix, group, label, name_fn, summary_fn, fields) in [
                        (
                            "dicts",
                            "entry:dict:",
                            "数据字典",
                            "数据字典",
                            dict_name as fn(&Value) -> String,
                            dict_summary as fn(&Value) -> String,
                            &DICT_FIELDS[..],
                        ),
                        (
                            "domains",
                            "entry:domain:",
                            "数据域",
                            "数据域",
                            domain_name as fn(&Value) -> String,
                            domain_summary as fn(&Value) -> String,
                            &DOMAIN_FIELDS[..],
                        ),
                        (
                            "dataTypes",
                            "entry:dataType:",
                            "基础数据类型",
                            "基础数据类型",
                            data_type_name as fn(&Value) -> String,
                            data_type_summary as fn(&Value) -> String,
                            &DATA_TYPE_FIELDS[..],
                        ),
                        (
                            "views",
                            "entry:view:",
                            "多表透视",
                            "多表透视",
                            view_name as fn(&Value) -> String,
                            view_summary as fn(&Value) -> String,
                            &VIEW_FIELDS[..],
                        ),
                    ] {
                        collect_keyed_object_items(
                            local_entry.get(field),
                            remote_entry.get(field),
                            "id",
                            prefix,
                            group,
                            label,
                            name_fn,
                            summary_fn,
                            fields,
                            fields,
                            &mut items,
                        );
                    }
                    let mut entry_known: Vec<&str> = ENTRY_SCALAR_FIELDS
                        .iter()
                        .map(|(field, _)| *field)
                        .collect();
                    entry_known.extend([
                        "databases",
                        "schema",
                        "dicts",
                        "domains",
                        "dataTypes",
                        "views",
                    ]);
                    collect_unknown_object_fields(
                        Some(local_entry),
                        Some(remote_entry),
                        &entry_known,
                        "entry",
                        "其他",
                        "项目信息",
                        &mut items,
                    );
                    let mut schema_known: Vec<&str> = vec![
                        "deletedTables",
                        "addedTables",
                        "tableOverrides",
                        "addedGroups",
                        "groupOverrides",
                        "deletedRelations",
                        "relationOverrides",
                    ];
                    schema_known.sort_unstable();
                    collect_unknown_object_fields(
                        local_schema,
                        remote_schema,
                        &schema_known,
                        "schema",
                        "其他",
                        "表结构配置",
                        &mut items,
                    );
                } else {
                    items.push(whole_project_item(true, true));
                }
            } else {
                items.push(whole_project_item(true, true));
            }
            if canonical(&local_files.model) != canonical(&remote_files.model) {
                items.push(ConflictItem {
                    key: "model".to_string(),
                    group: "模型文件".to_string(),
                    label: "原始模型文件".to_string(),
                    local_exists: true,
                    remote_exists: true,
                    local_text: format!("本地模型文件（{} 字节）", local_files.model.len()),
                    remote_text: format!("远端模型文件（{} 字节）", remote_files.model.len()),
                });
            }
            if items.is_empty() {
                items.push(whole_project_item(true, true));
            }
            items
        }
    }
}

pub fn compare_conflict(
    store: &ProjectStore,
    id: &str,
) -> Result<ConflictCompareResult, SyncError> {
    if !is_safe_id(id) {
        return Err(SyncError::invalid("项目 ID 不合法。"));
    }
    let root = sync_root(store.dir());
    let (meta, remote_snapshot) = read_conflict(&root, id)
        .ok_or_else(|| SyncError::invalid("该项目没有待处理的同步冲突。"))?;
    let local = read_local_files(store.dir(), id);
    let items = build_conflict_items(local.as_ref(), remote_snapshot.as_ref());
    Ok(ConflictCompareResult {
        project_id: meta.project_id,
        name: meta.name,
        kind: meta.kind,
        remote_author: meta.remote_author,
        remote_time: meta.remote_time,
        remote_message: meta.remote_message,
        local_exists: local.is_some(),
        remote_exists: remote_snapshot.is_some(),
        items,
    })
}

// ---- Merge helpers ---------------------------------------------------------

pub(super) fn apply_plain_choice(
    merged: &mut Map<String, Value>,
    local: Option<&Map<String, Value>>,
    remote: Option<&Map<String, Value>>,
    field: &str,
    key: &str,
    choices: &HashMap<String, String>,
) {
    let Some(choice) = choices.get(key).map(String::as_str) else {
        return;
    };
    let chosen = if choice == "remote" {
        remote.and_then(|obj| obj.get(field))
    } else {
        local.and_then(|obj| obj.get(field))
    };
    match chosen {
        Some(value) => {
            merged.insert(field.to_string(), value.clone());
        }
        None => {
            merged.remove(field);
        }
    }
}

pub(super) fn apply_field_choices(
    merged: &mut Map<String, Value>,
    local: &Map<String, Value>,
    remote: &Map<String, Value>,
    fields: &[(&'static str, &'static str)],
    key_prefix: &str,
    choices: &HashMap<String, String>,
) {
    for (field, _) in fields {
        apply_plain_choice(
            merged,
            Some(local),
            Some(remote),
            field,
            &format!("{key_prefix}:{field}"),
            choices,
        );
    }
    let mut extra: Vec<String> = Vec::new();
    for key in local.keys().chain(remote.keys()) {
        if !fields.iter().any(|(field, _)| field == key) && !extra.contains(key) {
            extra.push(key.clone());
        }
    }
    for key in extra {
        apply_plain_choice(
            merged,
            Some(local),
            Some(remote),
            &key,
            &format!("{key_prefix}:field:{key}"),
            choices,
        );
    }
}

/// Recompute the derived `endpoint` field from the merged `host`/`port`.
pub(super) fn derive_db_endpoint(merged: &mut Map<String, Value>) {
    let host = merged
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let endpoint = if host.is_empty() {
        String::new()
    } else {
        match merged.get("port").and_then(Value::as_u64) {
            Some(port) => format!("{host}:{port}"),
            None => host,
        }
    };
    merged.insert("endpoint".to_string(), Value::String(endpoint));
}

/// Recompute all derived database fields after a per-field merge:
/// `engine` / `dbTypeId` follow the chosen `engineKey`, and `endpoint` is
/// re-derived from the merged `host` / `port`.
pub(super) fn finalize_merged_database(
    merged: &mut Map<String, Value>,
    local: &Map<String, Value>,
    remote: &Map<String, Value>,
    entity_key: &str,
    choices: &HashMap<String, String>,
) {
    let use_remote = choices
        .get(&format!("{entity_key}:engineKey"))
        .is_some_and(|choice| choice == "remote");
    let source = if use_remote { remote } else { local };
    for field in ["engineKey", "engine", "dbTypeId"] {
        match source.get(field) {
            Some(value) => {
                merged.insert(field.to_string(), value.clone());
            }
            None => {
                merged.remove(field);
            }
        }
    }
    derive_db_endpoint(merged);
}

pub(super) fn merge_keyed_objects_simple(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    id_field: &str,
    entity_prefix: &str,
    fields: &[(&'static str, &'static str)],
    choices: &HashMap<String, String>,
    derive_endpoint: bool,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut out = Vec::new();
    for id in union_ids(local_arr, remote_arr, id_field) {
        let local_element = find_element(local_arr, id_field, &id);
        let remote_element = find_element(remote_arr, id_field, &id);
        let entity_key = format!("{entity_prefix}{id}");
        if let (Some(local_el), Some(remote_el)) = (local_element, remote_element) {
            if local_el == remote_el {
                out.push(local_el.clone());
                continue;
            }
            let mut merged = local_el.clone();
            if let (Some(merged_obj), Some(local_obj), Some(remote_obj)) = (
                merged.as_object_mut(),
                local_el.as_object(),
                remote_el.as_object(),
            ) {
                apply_field_choices(
                    merged_obj,
                    local_obj,
                    remote_obj,
                    fields,
                    &entity_key,
                    choices,
                );
                if derive_endpoint {
                    finalize_merged_database(
                        merged_obj,
                        local_obj,
                        remote_obj,
                        &entity_key,
                        choices,
                    );
                }
            }
            out.push(merged);
        } else {
            let choice = choices
                .get(&entity_key)
                .map(String::as_str)
                .unwrap_or("local");
            let chosen = if choice == "remote" {
                remote_element
            } else {
                local_element
            };
            if let Some(element) = chosen {
                out.push(element.clone());
            }
        }
    }
    Value::Array(out)
}

pub(super) fn merge_nested_objects(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    id_field: &str,
    parent_prefix: &str,
    token: &str,
    fields: &[(&'static str, &'static str)],
    choices: &HashMap<String, String>,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut out = Vec::new();
    for id in union_ids(local_arr, remote_arr, id_field) {
        let local_element = find_element(local_arr, id_field, &id);
        let remote_element = find_element(remote_arr, id_field, &id);
        let entity_key = format!("{parent_prefix}:{token}:{id}");
        if let (Some(local_el), Some(remote_el)) = (local_element, remote_element) {
            if local_el == remote_el {
                out.push(local_el.clone());
                continue;
            }
            let mut merged = local_el.clone();
            if let (Some(merged_obj), Some(local_obj), Some(remote_obj)) = (
                merged.as_object_mut(),
                local_el.as_object(),
                remote_el.as_object(),
            ) {
                apply_field_choices(
                    merged_obj,
                    local_obj,
                    remote_obj,
                    fields,
                    &entity_key,
                    choices,
                );
            }
            out.push(merged);
        } else {
            let choice = choices
                .get(&entity_key)
                .map(String::as_str)
                .unwrap_or("local");
            let chosen = if choice == "remote" {
                remote_element
            } else {
                local_element
            };
            if let Some(element) = chosen {
                out.push(element.clone());
            }
        }
    }
    Value::Array(out)
}

pub(super) fn merge_membership_array(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    key_prefix: &str,
    choices: &HashMap<String, String>,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut keys: Vec<String> = Vec::new();
    let mut value_for: HashMap<String, Value> = HashMap::new();
    for element in local_arr.into_iter().chain(remote_arr).flatten() {
        let key = element
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| serde_json::to_string(element).unwrap_or_default());
        if !keys.contains(&key) {
            keys.push(key.clone());
        }
        value_for.entry(key).or_insert_with(|| element.clone());
    }
    let contains = |arr: Option<&Vec<Value>>, key: &str| -> bool {
        arr.is_some_and(|items| {
            items.iter().any(|el| {
                el.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| serde_json::to_string(el).unwrap_or_default())
                    == key
            })
        })
    };
    let mut out = Vec::new();
    for key in keys {
        let in_local = contains(local_arr, &key);
        let in_remote = contains(remote_arr, &key);
        let include = if in_local == in_remote {
            in_local
        } else {
            let choice = choices
                .get(&format!("{key_prefix}:{key}"))
                .map(String::as_str)
                .unwrap_or("local");
            if choice == "remote" {
                in_remote
            } else {
                in_local
            }
        };
        if include {
            if let Some(value) = value_for.get(&key) {
                out.push(value.clone());
            }
        }
    }
    Value::Array(out)
}

pub(super) fn merge_added_tables(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    choices: &HashMap<String, String>,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut out = Vec::new();
    for id in union_ids(local_arr, remote_arr, "id") {
        let local_element = find_element(local_arr, "id", &id);
        let remote_element = find_element(remote_arr, "id", &id);
        let base_key = format!("schema:addedTables:{id}");
        if let (Some(local_el), Some(remote_el)) = (local_element, remote_element) {
            if local_el == remote_el {
                out.push(local_el.clone());
                continue;
            }
            let mut merged = local_el.clone();
            if let (Some(merged_obj), Some(local_obj), Some(remote_obj)) = (
                merged.as_object_mut(),
                local_el.as_object(),
                remote_el.as_object(),
            ) {
                apply_field_choices(
                    merged_obj,
                    local_obj,
                    remote_obj,
                    &ADDED_TABLE_FIELDS,
                    &base_key,
                    choices,
                );
                if local_el.get("fields").is_some() || remote_el.get("fields").is_some() {
                    let fields = merge_nested_objects(
                        local_el.get("fields"),
                        remote_el.get("fields"),
                        "id",
                        &base_key,
                        "field",
                        &FIELD_PROP_FIELDS,
                        choices,
                    );
                    merged_obj.insert("fields".to_string(), fields);
                }
                let mut known: Vec<&str> =
                    ADDED_TABLE_FIELDS.iter().map(|(field, _)| *field).collect();
                known.push("fields");
                let mut extra: Vec<String> = Vec::new();
                for key in local_obj.keys().chain(remote_obj.keys()) {
                    if !known.contains(&key.as_str()) && !extra.contains(key) {
                        extra.push(key.clone());
                    }
                }
                for key in extra {
                    apply_plain_choice(
                        merged_obj,
                        Some(local_obj),
                        Some(remote_obj),
                        &key,
                        &format!("{base_key}:field:{key}"),
                        choices,
                    );
                }
            }
            out.push(merged);
        } else {
            let choice = choices
                .get(&base_key)
                .map(String::as_str)
                .unwrap_or("local");
            let chosen = if choice == "remote" {
                remote_element
            } else {
                local_element
            };
            if let Some(element) = chosen {
                out.push(element.clone());
            }
        }
    }
    Value::Array(out)
}

pub(super) fn merge_table_overrides(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    choices: &HashMap<String, String>,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut out = Vec::new();
    for id in union_ids(local_arr, remote_arr, "originalKey") {
        let local_element = find_element(local_arr, "originalKey", &id);
        let remote_element = find_element(remote_arr, "originalKey", &id);
        let base_key = format!("schema:tableOverrides:{id}");
        if let (Some(local_el), Some(remote_el)) = (local_element, remote_element) {
            if local_el == remote_el {
                out.push(local_el.clone());
                continue;
            }
            let mut merged = local_el.clone();
            if let (Some(merged_obj), Some(local_obj), Some(remote_obj)) = (
                merged.as_object_mut(),
                local_el.as_object(),
                remote_el.as_object(),
            ) {
                apply_field_choices(
                    merged_obj,
                    local_obj,
                    remote_obj,
                    &TABLE_OVERRIDE_FIELDS,
                    &base_key,
                    choices,
                );
                if local_el.get("deletedFields").is_some()
                    || remote_el.get("deletedFields").is_some()
                {
                    let deleted = merge_membership_array(
                        local_el.get("deletedFields"),
                        remote_el.get("deletedFields"),
                        &format!("{base_key}:deletedField"),
                        choices,
                    );
                    merged_obj.insert("deletedFields".to_string(), deleted);
                }
                if local_el.get("fieldOverrides").is_some()
                    || remote_el.get("fieldOverrides").is_some()
                {
                    let field_overrides = merge_nested_objects(
                        local_el.get("fieldOverrides"),
                        remote_el.get("fieldOverrides"),
                        "originalKey",
                        &base_key,
                        "fieldOverride",
                        &FIELD_PROP_FIELDS,
                        choices,
                    );
                    merged_obj.insert("fieldOverrides".to_string(), field_overrides);
                }
                if local_el.get("addedFields").is_some() || remote_el.get("addedFields").is_some() {
                    let added_fields = merge_nested_objects(
                        local_el.get("addedFields"),
                        remote_el.get("addedFields"),
                        "id",
                        &base_key,
                        "addedField",
                        &FIELD_PROP_FIELDS,
                        choices,
                    );
                    merged_obj.insert("addedFields".to_string(), added_fields);
                }
                let mut known: Vec<&str> = TABLE_OVERRIDE_FIELDS
                    .iter()
                    .map(|(field, _)| *field)
                    .collect();
                known.extend(["deletedFields", "fieldOverrides", "addedFields"]);
                let mut extra: Vec<String> = Vec::new();
                for key in local_obj.keys().chain(remote_obj.keys()) {
                    if !known.contains(&key.as_str()) && !extra.contains(key) {
                        extra.push(key.clone());
                    }
                }
                for key in extra {
                    apply_plain_choice(
                        merged_obj,
                        Some(local_obj),
                        Some(remote_obj),
                        &key,
                        &format!("{base_key}:field:{key}"),
                        choices,
                    );
                }
            }
            out.push(merged);
        } else {
            let choice = choices
                .get(&base_key)
                .map(String::as_str)
                .unwrap_or("local");
            let chosen = if choice == "remote" {
                remote_element
            } else {
                local_element
            };
            if let Some(element) = chosen {
                out.push(element.clone());
            }
        }
    }
    Value::Array(out)
}

pub(super) fn merge_state_values(
    merged: &mut Value,
    local_state: &Value,
    remote_state: &Value,
    choices: &HashMap<String, String>,
) {
    let (Some(merged_root), Some(local_root), Some(remote_root)) = (
        merged.as_object_mut(),
        local_state.as_object(),
        remote_state.as_object(),
    ) else {
        return;
    };
    let (Some(merged_entry), Some(local_entry), Some(remote_entry)) = (
        merged_root.get_mut("entry").and_then(Value::as_object_mut),
        local_root.get("entry").and_then(Value::as_object),
        remote_root.get("entry").and_then(Value::as_object),
    ) else {
        return;
    };

    for (field, _) in ENTRY_SCALAR_FIELDS {
        apply_plain_choice(
            merged_entry,
            Some(local_entry),
            Some(remote_entry),
            field,
            &format!("state:{field}"),
            choices,
        );
    }
    if local_entry.get("databases") != remote_entry.get("databases")
        && (local_entry.get("databases").is_some() || remote_entry.get("databases").is_some())
    {
        let databases = merge_keyed_objects_simple(
            local_entry.get("databases"),
            remote_entry.get("databases"),
            "id",
            "db:",
            &DB_FIELDS,
            choices,
            true,
        );
        merged_entry.insert("databases".to_string(), databases);
    }
    let mut entry_known: Vec<&str> = ENTRY_SCALAR_FIELDS
        .iter()
        .map(|(field, _)| *field)
        .collect();
    entry_known.extend([
        "databases",
        "schema",
        "dicts",
        "domains",
        "dataTypes",
        "views",
    ]);
    for (field, prefix, fields) in [
        ("dicts", "entry:dict:", &DICT_FIELDS[..]),
        ("domains", "entry:domain:", &DOMAIN_FIELDS[..]),
        ("dataTypes", "entry:dataType:", &DATA_TYPE_FIELDS[..]),
        ("views", "entry:view:", &VIEW_FIELDS[..]),
    ] {
        let local_value = local_entry.get(field);
        let remote_value = remote_entry.get(field);
        if local_value != remote_value && (local_value.is_some() || remote_value.is_some()) {
            let merged = merge_keyed_objects_simple(
                local_value,
                remote_value,
                "id",
                prefix,
                fields,
                choices,
                false,
            );
            merged_entry.insert(field.to_string(), merged);
        }
    }
    let mut extra_entry_keys: Vec<String> = Vec::new();
    for key in local_entry.keys().chain(remote_entry.keys()) {
        if !entry_known.contains(&key.as_str()) && !extra_entry_keys.contains(key) {
            extra_entry_keys.push(key.clone());
        }
    }
    for key in extra_entry_keys {
        apply_plain_choice(
            merged_entry,
            Some(local_entry),
            Some(remote_entry),
            &key,
            &format!("entry:field:{key}"),
            choices,
        );
    }

    let local_schema = local_entry.get("schema").and_then(Value::as_object);
    let remote_schema = remote_entry.get("schema").and_then(Value::as_object);
    let mut merged_schema = local_schema.cloned().unwrap_or_default();
    if local_schema.and_then(|obj| obj.get("addedTables"))
        != remote_schema.and_then(|obj| obj.get("addedTables"))
        && (local_schema
            .and_then(|obj| obj.get("addedTables"))
            .is_some()
            || remote_schema
                .and_then(|obj| obj.get("addedTables"))
                .is_some())
    {
        let value = merge_added_tables(
            local_schema.and_then(|obj| obj.get("addedTables")),
            remote_schema.and_then(|obj| obj.get("addedTables")),
            choices,
        );
        merged_schema.insert("addedTables".to_string(), value);
    }
    if local_schema.and_then(|obj| obj.get("tableOverrides"))
        != remote_schema.and_then(|obj| obj.get("tableOverrides"))
        && (local_schema
            .and_then(|obj| obj.get("tableOverrides"))
            .is_some()
            || remote_schema
                .and_then(|obj| obj.get("tableOverrides"))
                .is_some())
    {
        let value = merge_table_overrides(
            local_schema.and_then(|obj| obj.get("tableOverrides")),
            remote_schema.and_then(|obj| obj.get("tableOverrides")),
            choices,
        );
        merged_schema.insert("tableOverrides".to_string(), value);
    }
    for (field, prefix) in [
        ("addedGroups", "schema:addedGroups:"),
        ("groupOverrides", "schema:groupOverrides:"),
    ] {
        if local_schema.and_then(|obj| obj.get(field))
            != remote_schema.and_then(|obj| obj.get(field))
            && (local_schema.and_then(|obj| obj.get(field)).is_some()
                || remote_schema.and_then(|obj| obj.get(field)).is_some())
        {
            let value = merge_keyed_objects_simple(
                local_schema.and_then(|obj| obj.get(field)),
                remote_schema.and_then(|obj| obj.get(field)),
                "id",
                prefix,
                &GROUP_FIELDS,
                choices,
                false,
            );
            merged_schema.insert(field.to_string(), value);
        }
    }
    if local_schema.and_then(|obj| obj.get("relationOverrides"))
        != remote_schema.and_then(|obj| obj.get("relationOverrides"))
        && (local_schema
            .and_then(|obj| obj.get("relationOverrides"))
            .is_some()
            || remote_schema
                .and_then(|obj| obj.get("relationOverrides"))
                .is_some())
    {
        let value = merge_keyed_objects_simple(
            local_schema.and_then(|obj| obj.get("relationOverrides")),
            remote_schema.and_then(|obj| obj.get("relationOverrides")),
            "id",
            "schema:relationOverrides:",
            &RELATION_FIELDS,
            choices,
            false,
        );
        merged_schema.insert("relationOverrides".to_string(), value);
    }
    for (field, prefix) in [
        ("deletedTables", "schema:deletedTables"),
        ("deletedRelations", "schema:deletedRelations"),
    ] {
        if local_schema.and_then(|obj| obj.get(field))
            != remote_schema.and_then(|obj| obj.get(field))
        {
            let value = merge_membership_array(
                local_schema.and_then(|obj| obj.get(field)),
                remote_schema.and_then(|obj| obj.get(field)),
                prefix,
                choices,
            );
            merged_schema.insert(field.to_string(), value);
        }
    }
    let mut schema_known: Vec<&str> = vec![
        "deletedTables",
        "addedTables",
        "tableOverrides",
        "addedGroups",
        "groupOverrides",
        "deletedRelations",
        "relationOverrides",
    ];
    schema_known.sort_unstable();
    let mut extra_schema_keys: Vec<String> = Vec::new();
    for key in local_schema
        .into_iter()
        .flat_map(|obj| obj.keys())
        .chain(remote_schema.into_iter().flat_map(|obj| obj.keys()))
    {
        if !schema_known.contains(&key.as_str()) && !extra_schema_keys.contains(key) {
            extra_schema_keys.push(key.clone());
        }
    }
    for key in extra_schema_keys {
        apply_plain_choice(
            &mut merged_schema,
            local_schema,
            remote_schema,
            &key,
            &format!("schema:field:{key}"),
            choices,
        );
    }
    if merged_schema.is_empty() {
        merged_entry.remove("schema");
    } else {
        merged_entry.insert("schema".to_string(), Value::Object(merged_schema));
    }
}

pub(super) fn merge_conflict_files(
    local: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
    choices: &HashMap<String, String>,
) -> Result<Option<ProjectFiles>, String> {
    let items = build_conflict_items(local, remote);
    for item in &items {
        let Some(choice) = choices.get(&item.key) else {
            return Err(format!(
                "请为冲突项「{}」选择使用本地还是远端。",
                item.label
            ));
        };
        if choice != "local" && choice != "remote" {
            return Err(format!("冲突项「{}」的处理方式无效。", item.label));
        }
    }
    match (local, remote) {
        (None, Some(remote_files)) => {
            let choice = choices
                .get("project")
                .map(String::as_str)
                .unwrap_or("local");
            Ok(if choice == "remote" {
                Some(remote_files.clone())
            } else {
                None
            })
        }
        (Some(local_files), None) => {
            let choice = choices
                .get("project")
                .map(String::as_str)
                .unwrap_or("local");
            Ok(if choice == "remote" {
                None
            } else {
                Some(local_files.clone())
            })
        }
        (Some(local_files), Some(remote_files)) => {
            if items.len() == 1 && items[0].key == "project" {
                let choice = choices
                    .get("project")
                    .map(String::as_str)
                    .unwrap_or("local");
                return Ok(Some(if choice == "remote" {
                    remote_files.clone()
                } else {
                    local_files.clone()
                }));
            }
            let (local_parsed, remote_parsed) =
                parsed_conflict_states(Some(local_files), Some(remote_files));
            let (Some(local_state), Some(remote_state)) = (local_parsed, remote_parsed) else {
                let choice = choices
                    .get("project")
                    .map(String::as_str)
                    .unwrap_or("local");
                return Ok(Some(if choice == "remote" {
                    remote_files.clone()
                } else {
                    local_files.clone()
                }));
            };
            let model_choice = choices.get("model").map(String::as_str).unwrap_or("local");
            let model = if model_choice == "remote" {
                remote_files.model.clone()
            } else {
                local_files.model.clone()
            };
            let mut merged_value = local_state.clone();
            merge_state_values(&mut merged_value, &local_state, &remote_state, choices);
            let mut state_bytes =
                serde_json::to_vec_pretty(&merged_value).map_err(|err| err.to_string())?;
            state_bytes.push(b'\n');
            Ok(Some(ProjectFiles {
                state: state_bytes,
                model,
            }))
        }
        (None, None) => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Conflict resolution
// ---------------------------------------------------------------------------

pub fn resolve_conflict(
    store: &ProjectStore,
    id: &str,
    choice: &str,
    selections: &[ConflictSelection],
) -> Result<(), SyncError> {
    if !is_safe_id(id) {
        return Err(SyncError::invalid("项目 ID 不合法。"));
    }
    let dir = store.dir().to_path_buf();
    let root = sync_root(&dir);
    let (meta, remote_snapshot) = read_conflict(&root, id)
        .ok_or_else(|| SyncError::invalid("该项目没有待处理的同步冲突。"))?;
    let repo = meta.repo.trim().to_string();
    if repo.is_empty() {
        return Err(SyncError::internal("冲突记录缺少 Git 仓库信息，无法处理。"));
    }
    let cache = ensure_repo(&dir, &repo)?;
    let branch = cache.branch.clone();
    let refspec = format!("origin/{branch}");
    let current_remote = read_remote_files(&cache.path, &refspec, id);
    let snapshot_has_remote = meta.remote_hash != "absent";
    let remote_matches = if snapshot_has_remote {
        match (&current_remote, &remote_snapshot) {
            (Some(current), Some(snapshot)) => files_equal(current, snapshot),
            (None, None) => true,
            _ => false,
        }
    } else {
        current_remote.is_none()
    };

    if !remote_matches {
        let local = read_local_files(&dir, id);
        let commit = commit_info(&cache, id);
        let kind = conflict_kind(local.as_ref(), current_remote.as_ref());
        write_conflict(
            &root,
            id,
            &meta.name,
            &repo,
            kind,
            local.as_ref(),
            current_remote.as_ref(),
            commit.as_ref(),
        )?;
        return Err(SyncError::invalid(
            "远端内容已更新，冲突信息已刷新，请重新处理。",
        ));
    }

    match choice {
        "remote" => {
            match &current_remote {
                Some(files) => {
                    store.write_project_files_raw(id, &files.state, &files.model)?;
                    write_baseline(&root, id, &repo, files)?;
                }
                None => {
                    store.delete_project_files_raw(id)?;
                    clear_baseline(&root, id);
                }
            }
            clear_conflict(&root, id);
            store.reload_from_disk()?;
            Ok(())
        }
        "local" => {
            let local = read_local_files(&dir, id);
            let expected = if snapshot_has_remote {
                remote_snapshot.as_ref()
            } else {
                None
            };
            let message = format!("dbManer: 解决冲突，保留本地版本 {} ({id})", meta.name);
            let outcome =
                push_project_change(&cache, &repo, id, local.as_ref(), expected, &message)?;
            match outcome {
                PushOutcome::Pushed | PushOutcome::Unchanged { .. } => {
                    match &local {
                        Some(files) => write_baseline(&root, id, &repo, files)?,
                        None => clear_baseline(&root, id),
                    }
                    clear_conflict(&root, id);
                    store.reload_from_disk()?;
                    Ok(())
                }
                PushOutcome::Conflict { remote } => {
                    let kind = conflict_kind(local.as_ref(), remote.as_ref());
                    let commit = if remote.is_some() {
                        commit_info(&cache, id)
                    } else {
                        None
                    };
                    write_conflict(
                        &root,
                        id,
                        &meta.name,
                        &repo,
                        kind,
                        local.as_ref(),
                        remote.as_ref(),
                        commit.as_ref(),
                    )?;
                    Err(SyncError::invalid(
                        "远端内容已更新，冲突信息已刷新，请重新处理。",
                    ))
                }
            }
        }
        "custom" => {
            let local = read_local_files(&dir, id);
            let choices: HashMap<String, String> = selections
                .iter()
                .map(|item| (item.key.clone(), item.choice.trim().to_string()))
                .collect();
            let merged = merge_conflict_files(local.as_ref(), remote_snapshot.as_ref(), &choices)?;
            let matches_remote = opt_files_equal(merged.as_ref(), current_remote.as_ref());
            if matches_remote {
                match &current_remote {
                    Some(files) => {
                        store.write_project_files_raw(id, &files.state, &files.model)?;
                        write_baseline(&root, id, &repo, files)?;
                    }
                    None => {
                        store.delete_project_files_raw(id)?;
                        clear_baseline(&root, id);
                    }
                }
                clear_conflict(&root, id);
                store.reload_from_disk()?;
                return Ok(());
            }
            let matches_local = opt_files_equal(merged.as_ref(), local.as_ref());
            let expected = if snapshot_has_remote {
                remote_snapshot.as_ref()
            } else {
                None
            };
            let message = if matches_local {
                format!("dbManer: 解决冲突，保留本地版本 {} ({id})", meta.name)
            } else {
                format!("dbManer: 解决冲突（自定义合并） {} ({id})", meta.name)
            };
            let outcome =
                push_project_change(&cache, &repo, id, merged.as_ref(), expected, &message)?;
            match outcome {
                PushOutcome::Pushed | PushOutcome::Unchanged { .. } => {
                    match &merged {
                        Some(files) => {
                            store.write_project_files_raw(id, &files.state, &files.model)?;
                            write_baseline(&root, id, &repo, files)?;
                        }
                        None => {
                            store.delete_project_files_raw(id)?;
                            clear_baseline(&root, id);
                        }
                    }
                    clear_conflict(&root, id);
                    store.reload_from_disk()?;
                    Ok(())
                }
                PushOutcome::Conflict { remote } => {
                    let kind = conflict_kind(local.as_ref(), remote.as_ref());
                    let commit = if remote.is_some() {
                        commit_info(&cache, id)
                    } else {
                        None
                    };
                    write_conflict(
                        &root,
                        id,
                        &meta.name,
                        &repo,
                        kind,
                        local.as_ref(),
                        remote.as_ref(),
                        commit.as_ref(),
                    )?;
                    Err(SyncError::invalid(
                        "远端内容已更新，冲突信息已刷新，请重新处理。",
                    ))
                }
            }
        }
        _ => Err(SyncError::invalid("无效的冲突处理方式。")),
    }
}

pub(super) fn conflict_kind(
    local: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
) -> &'static str {
    match (local, remote) {
        (None, Some(_)) => "local-deleted",
        (Some(_), None) => "remote-deleted",
        _ => "both-modified",
    }
}

//! Parsing and normalization of PDManer (`.pdma.json`) models.
//!
//! The model file is a logical schema attached to one or more database
//! connections.  Everything sent to the browser is built here, so raw
//! credentials never leave the process.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

// ---------------------------------------------------------------------------
// Public API payloads
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    /// Storage id assigned when the project is imported.
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub created_at: String,
    pub updated_at: String,
    pub source_file: String,
    /// Import time in milliseconds since the Unix epoch (filled by the store).
    pub imported_at: u64,
    pub table_count: usize,
    pub field_count: usize,
    pub group_count: usize,
    pub domain_count: usize,
    pub index_count: usize,
    pub relation_count: usize,
}

/// Compact project description used by the home page list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub source_file: String,
    pub imported_at: u64,
    pub updated_at: String,
    pub database_count: usize,
    pub table_count: usize,
    pub field_count: usize,
    pub group_count: usize,
    pub index_count: usize,
    pub relation_count: usize,
    pub databases: Vec<DatabaseBrief>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseBrief {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub engine_key: String,
    pub host: String,
    pub port: Option<u16>,
    pub database: String,
    pub endpoint: String,
    pub table_count: usize,
    pub field_count: usize,
    pub group_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupSummary {
    pub id: String,
    pub name: String,
    pub table_count: usize,
    pub field_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSummary {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub engine_key: String,
    pub driver: String,
    pub host: String,
    pub port: Option<u16>,
    pub database: String,
    pub endpoint: String,
    pub table_count: usize,
    pub field_count: usize,
    pub index_count: usize,
    pub relation_count: usize,
    pub group_count: usize,
    pub groups: Vec<GroupSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupDetail {
    pub id: String,
    pub name: String,
    pub table_count: usize,
    pub field_count: usize,
    pub tables: Vec<Table>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Property {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub id: String,
    pub key: String,
    pub name: String,
    pub comment: String,
    /// Type as it should be shown for the selected database engine,
    /// including length / precision.
    pub display_type: String,
    pub base_type: String,
    pub length: String,
    pub scale: String,
    /// `explicit`, `domain` or `unknown`.
    pub type_origin: String,
    pub domain_key: String,
    pub domain_name: String,
    pub primary_key: bool,
    pub not_null: bool,
    pub auto_increment: bool,
    pub default_value: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexField {
    pub key: String,
    /// `A` (ascending) or `D` (descending).
    pub order: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub key: String,
    pub caption: String,
    pub unique: bool,
    pub comment: String,
    pub fields: Vec<IndexField>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub id: String,
    pub key: String,
    pub name: String,
    pub comment: String,
    pub group_id: String,
    pub group_name: String,
    pub field_count: usize,
    pub primary_key_count: usize,
    pub index_count: usize,
    pub fields: Vec<Field>,
    pub indexes: Vec<Index>,
    pub properties: Vec<Property>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub id: String,
    pub relation: String,
    pub diagram: String,
    pub source_table: String,
    pub source_table_name: String,
    pub source_field: String,
    pub target_table: String,
    pub target_table_name: String,
    pub target_field: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseDetail {
    #[serde(flatten)]
    pub summary: DatabaseSummary,
    pub groups: Vec<GroupDetail>,
    pub relations: Vec<Relation>,
}

/// Persisted description of one database entry inside a project.  These
/// values can be customized per project (add / remove / rename databases)
/// without rewriting the original uploaded JSON file.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct DatabaseSpec {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub engine_key: String,
    pub driver: String,
    pub host: String,
    pub port: Option<u16>,
    pub database: String,
    pub endpoint: String,
    /// Database type id used to resolve data-domain field types.
    pub db_type_id: String,
}

/// Project-level schema customization: hide original tables and/or add new
/// (initially empty) tables.  Persisted in the project index so the original
/// uploaded JSON file stays untouched.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct SchemaOverrides {
    /// Keys of tables from the original JSON that are hidden.
    pub deleted_tables: Vec<String>,
    /// Tables created in dbManer.
    pub added_tables: Vec<AddedTableSpec>,
    /// Edits applied to tables from the original JSON (rename, move, fields).
    pub table_overrides: Vec<TableOverrideSpec>,
    /// Groups created in dbManer.
    pub added_groups: Vec<AddedGroupSpec>,
    /// Renamed groups keyed by effective group id.
    pub group_overrides: Vec<GroupOverrideSpec>,
    /// Raw relation ids hidden in dbManer.
    pub deleted_relations: Vec<String>,
    /// Relations edited or created in dbManer.
    pub relation_overrides: Vec<RelationSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AddedGroupSpec {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupOverrideSpec {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct RelationSpec {
    pub id: String,
    pub relation: String,
    pub diagram: String,
    pub source_table: String,
    pub source_field: String,
    pub target_table: String,
    pub target_field: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AddedTableSpec {
    pub id: String,
    pub key: String,
    pub name: String,
    pub comment: String,
    pub group_id: String,
    pub fields: Vec<AddedFieldSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AddedFieldSpec {
    pub id: String,
    pub key: String,
    pub name: String,
    pub comment: String,
    pub data_type: String,
    pub length: String,
    pub scale: String,
    pub primary_key: bool,
    pub not_null: bool,
    pub auto_increment: bool,
    pub default_value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct FieldOverrideSpec {
    /// Key of the field in the original JSON.
    pub original_key: String,
    pub key: String,
    pub name: String,
    pub comment: String,
    /// Explicit type override; `None` keeps the raw explicit type or the
    /// data-domain mapping for the current database engine.
    pub data_type: Option<String>,
    pub length: Option<String>,
    pub scale: Option<String>,
    pub primary_key: bool,
    pub not_null: bool,
    pub auto_increment: bool,
    pub default_value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct TableOverrideSpec {
    /// Key of the table in the original JSON.
    pub original_key: String,
    /// New key when renamed; empty/None keeps `original_key`.
    pub key: Option<String>,
    /// New display name when edited; `None` keeps the raw display name.
    pub name: Option<String>,
    /// Target group id; `None` keeps the raw group.
    pub group_id: Option<String>,
    /// Original field keys hidden from the table.
    pub deleted_fields: Vec<String>,
    pub field_overrides: Vec<FieldOverrideSpec>,
    pub added_fields: Vec<AddedFieldSpec>,
}

impl SchemaOverrides {
    pub fn is_empty(&self) -> bool {
        self.deleted_tables.is_empty()
            && self.added_tables.is_empty()
            && self.table_overrides.is_empty()
            && self.added_groups.is_empty()
            && self.group_overrides.is_empty()
            && self.deleted_relations.is_empty()
            && self.relation_overrides.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct DatabaseRecord {
    pub spec: DatabaseSpec,
    pub summary: DatabaseSummary,
    pub detail: DatabaseDetail,
}

#[derive(Debug, Clone)]
pub struct ModelData {
    pub project: ProjectInfo,
    pub databases: Vec<DatabaseRecord>,
    /// Schema overrides applied when this model was built.
    pub schema_overrides: SchemaOverrides,
    /// Raw `profile.dataTypeSupports`: support defKey -> type id.
    pub type_support_ids: HashMap<String, String>,
}

impl ModelData {
    /// Attach persisted identity metadata after the model has been imported.
    pub fn assign_identity(&mut self, id: &str, imported_at: u64) {
        self.project.id = id.to_string();
        self.project.imported_at = imported_at;
    }

    /// Return the current database list in the form persisted by the store.
    pub fn database_specs(&self) -> Vec<DatabaseSpec> {
        self.databases.iter().map(|db| db.spec.clone()).collect()
    }

    /// Build the compact payload shown on the project library page.
    pub fn summary(&self) -> ProjectSummary {
        let databases = self
            .databases
            .iter()
            .map(|db| DatabaseBrief {
                id: db.summary.id.clone(),
                name: db.summary.name.clone(),
                engine: db.summary.engine.clone(),
                engine_key: db.summary.engine_key.clone(),
                host: db.summary.host.clone(),
                port: db.summary.port,
                database: db.summary.database.clone(),
                endpoint: db.summary.endpoint.clone(),
                table_count: db.summary.table_count,
                field_count: db.summary.field_count,
                group_count: db.summary.group_count,
            })
            .collect();
        ProjectSummary {
            id: self.project.id.clone(),
            name: self.project.name.clone(),
            description: self.project.description.clone(),
            version: self.project.version.clone(),
            source_file: self.project.source_file.clone(),
            imported_at: self.project.imported_at,
            updated_at: self.project.updated_at.clone(),
            database_count: self.databases.len(),
            table_count: self.project.table_count,
            field_count: self.project.field_count,
            group_count: self.project.group_count,
            index_count: self.project.index_count,
            relation_count: self.project.relation_count,
            databases,
        }
    }
}

// ---------------------------------------------------------------------------
// Raw PDManer structures (only fields we need; unknown fields are ignored)
// ---------------------------------------------------------------------------

/// Treat an explicit JSON `null` the same as a missing value for collections
/// and nested objects.  PDManer files in the wild contain both forms.
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawModel {
    name: String,
    describe: String,
    version: String,
    created_time: String,
    updated_time: String,
    #[serde(deserialize_with = "null_as_default")]
    db_conn: Vec<RawDbConn>,
    #[serde(deserialize_with = "null_as_default")]
    db_conns: Vec<RawDbConn>,
    #[serde(deserialize_with = "null_as_default")]
    profile: RawProfile,
    #[serde(deserialize_with = "null_as_default")]
    entities: Vec<RawEntity>,
    #[serde(deserialize_with = "null_as_default")]
    view_groups: Vec<RawViewGroup>,
    #[serde(deserialize_with = "null_as_default")]
    data_type_mapping: RawDataTypeMapping,
    #[serde(deserialize_with = "null_as_default")]
    domains: Vec<RawDomain>,
    #[serde(deserialize_with = "null_as_default")]
    diagrams: Vec<RawDiagram>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawDbConn {
    def_key: String,
    def_name: String,
    #[serde(rename = "type")]
    conn_type: String,
    properties: HashMap<String, Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawProfile {
    #[serde(deserialize_with = "null_as_default")]
    data_type_supports: Vec<RawTypeSupport>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawTypeSupport {
    def_key: String,
    id: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawEntity {
    id: String,
    def_key: String,
    def_name: String,
    comment: String,
    properties: Value,
    env: Value,
    #[serde(deserialize_with = "null_as_default")]
    fields: Vec<RawField>,
    #[serde(deserialize_with = "null_as_default")]
    indexes: Vec<RawIndex>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawField {
    id: String,
    def_key: String,
    def_name: String,
    comment: String,
    domain: Option<String>,
    #[serde(rename = "type")]
    data_type: String,
    len: Value,
    scale: Value,
    primary_key: bool,
    not_null: bool,
    auto_increment: bool,
    default_value: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawIndex {
    def_key: String,
    def_name: Value,
    unique: bool,
    comment: String,
    #[serde(deserialize_with = "null_as_default")]
    fields: Vec<RawIndexField>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawIndexField {
    field_def_key: String,
    asc_or_desc: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawViewGroup {
    def_key: String,
    def_name: String,
    #[serde(deserialize_with = "null_as_default")]
    ref_entities: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawDataTypeMapping {
    #[serde(deserialize_with = "null_as_default")]
    mappings: Vec<RawDataTypeMap>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawDataTypeMap {
    id: String,
    def_key: String,
    def_name: String,
    /// Database type id -> physical type name (e.g. MySQL -> VARCHAR).
    #[serde(flatten)]
    engine_types: HashMap<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawDomain {
    id: String,
    def_key: String,
    def_name: String,
    apply_for: String,
    len: Value,
    scale: Value,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawDiagram {
    def_key: String,
    def_name: String,
    #[serde(deserialize_with = "null_as_default")]
    canvas_data: RawCanvasData,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawCanvasData {
    #[serde(deserialize_with = "null_as_default")]
    cells: Vec<RawDiagramCell>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawDiagramCell {
    id: String,
    shape: String,
    origin_key: String,
    source: Option<RawPort>,
    target: Option<RawPort>,
    relation: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawPort {
    cell: String,
    port: String,
}

// ---------------------------------------------------------------------------
// Model building
// ---------------------------------------------------------------------------

struct GroupPlan {
    id: String,
    name: String,
    entity_indices: Vec<usize>,
}

struct TypeContext<'a> {
    domains: HashMap<&'a str, &'a RawDomain>,
    mappings_by_id: HashMap<&'a str, &'a RawDataTypeMap>,
    mappings_by_key: HashMap<&'a str, &'a RawDataTypeMap>,
    db_type_id: &'a str,
}

impl<'a> TypeContext<'a> {
    fn new(raw: &'a RawModel, db_type_id: &'a str) -> Self {
        let domains = raw
            .domains
            .iter()
            .filter(|d| !d.id.trim().is_empty())
            .map(|d| (d.id.trim(), d))
            .collect();
        let mut mappings_by_id = HashMap::new();
        let mut mappings_by_key = HashMap::new();
        for mapping in &raw.data_type_mapping.mappings {
            if !mapping.id.trim().is_empty() {
                mappings_by_id.insert(mapping.id.trim(), mapping);
            }
            if !mapping.def_key.trim().is_empty() {
                mappings_by_key.insert(mapping.def_key.trim(), mapping);
            }
        }
        Self {
            domains,
            mappings_by_id,
            mappings_by_key,
            db_type_id,
        }
    }
}

fn value_to_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

fn trimmed(value: &str) -> String {
    value.trim().to_string()
}

fn unique_id(base: &str, fallback: impl FnOnce() -> String, used: &mut HashSet<String>) -> String {
    let root = if base.trim().is_empty() {
        fallback()
    } else {
        base.trim().to_string()
    };
    let mut candidate = root.clone();
    let mut n = 2;
    while !used.insert(candidate.clone()) {
        candidate = format!("{root}-{n}");
        n += 1;
    }
    candidate
}

/// Build the complete, engine-aware model from the JSON source.
pub fn build_model(source: &str, source_file: &str) -> Result<ModelData, String> {
    build_model_with_overrides(source, source_file, None, None)
}

/// Build a model from raw JSON with optional persisted database and schema
/// overrides.  An empty database slice yields a project with zero databases;
/// schema overrides can hide original tables and append custom tables.
pub fn build_model_with_overrides(
    source: &str,
    source_file: &str,
    database_specs: Option<&[DatabaseSpec]>,
    schema_overrides: Option<&SchemaOverrides>,
) -> Result<ModelData, String> {
    let value: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))
        .map_err(|err| format!("JSON 格式不正确：{err}"))?;
    if !value.is_object() {
        return Err("JSON 根节点必须是一个对象（包含项目与数据表的模型文件）。".to_string());
    }
    let explicit_empty_connections = value
        .get("dbConn")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
        && value
            .get("dbConns")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty);
    let raw: RawModel = serde_json::from_value(value)
        .map_err(|err| format!("JSON 结构不符合模型文件格式：{err}"))?;

    let entity_keys: Vec<String> = raw
        .entities
        .iter()
        .enumerate()
        .map(|(index, entity)| entity_key(entity, index))
        .collect();

    let mut group_plans = build_group_plans(&raw);
    let effective_overrides = schema_overrides.cloned().unwrap_or_default();
    {
        let mut used_group_ids: HashSet<String> =
            group_plans.iter().map(|group| group.id.clone()).collect();
        for (index, added) in effective_overrides.added_groups.iter().enumerate() {
            let name = trimmed(&added.name);
            if name.is_empty() {
                continue;
            }
            let id = unique_id(
                &added.id,
                || format!("group-added-{}", index + 1),
                &mut used_group_ids,
            );
            group_plans.push(GroupPlan {
                id,
                name,
                entity_indices: Vec::new(),
            });
        }
    }
    let deleted_keys: HashSet<String> = effective_overrides
        .deleted_tables
        .iter()
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty())
        .collect();

    let added_table_count = effective_overrides
        .added_tables
        .iter()
        .filter(|table| !table.key.trim().is_empty())
        .count();
    // Added tables need a group to live in.  An originally empty schema gets a
    // default "全部数据表" group as soon as the first custom table is added.
    if group_plans.is_empty() && added_table_count > 0 {
        group_plans.push(GroupPlan {
            id: "all".to_string(),
            name: "全部数据表".to_string(),
            entity_indices: Vec::new(),
        });
    }
    for override_spec in &effective_overrides.group_overrides {
        let id = override_spec.id.trim();
        let name = trimmed(&override_spec.name);
        if id.is_empty() || name.is_empty() {
            continue;
        }
        if let Some(group) = group_plans.iter_mut().find(|group| group.id == id) {
            group.name = name;
        }
    }
    let valid_group_ids: HashSet<String> =
        group_plans.iter().map(|group| group.id.clone()).collect();
    let fallback_group_id = group_plans
        .last()
        .map(|group| group.id.clone())
        .unwrap_or_default();
    let mut added_by_group: HashMap<String, Vec<AddedTableSpec>> = HashMap::new();
    for original in &effective_overrides.added_tables {
        if original.key.trim().is_empty() {
            continue;
        }
        let mut table = original.clone();
        let group_id = if valid_group_ids.contains(table.group_id.trim()) {
            table.group_id.trim().to_string()
        } else {
            fallback_group_id.clone()
        };
        table.group_id = group_id.clone();
        added_by_group.entry(group_id).or_default().push(table);
    }

    let overrides_by_original: HashMap<String, &TableOverrideSpec> = effective_overrides
        .table_overrides
        .iter()
        .filter(|spec| !spec.original_key.trim().is_empty())
        .map(|spec| (spec.original_key.trim().to_string(), spec))
        .collect();

    // Original tables can be moved to another group by an override.  Build
    // per-group entity lists from the effective group assignment so every raw
    // entity appears exactly once.
    let mut original_group_by_index: HashMap<usize, String> = HashMap::new();
    for group in &group_plans {
        for &entity_index in &group.entity_indices {
            original_group_by_index.insert(entity_index, group.id.clone());
        }
    }
    let mut entities_by_group: HashMap<String, Vec<usize>> = HashMap::new();
    for (entity_index, entity_key_value) in entity_keys.iter().enumerate() {
        let raw_key = entity_key_value.as_str();
        let original_group = original_group_by_index
            .get(&entity_index)
            .cloned()
            .unwrap_or_else(|| fallback_group_id.clone());
        let moved_group = overrides_by_original
            .get(raw_key)
            .and_then(|spec| spec.group_id.as_deref())
            .map(str::trim)
            .filter(|group_id| valid_group_ids.contains(*group_id))
            .map(str::to_string);
        let effective_group = moved_group.unwrap_or(original_group);
        entities_by_group
            .entry(effective_group)
            .or_default()
            .push(entity_index);
    }

    let entity_index_by_key: HashMap<&str, usize> = entity_keys
        .iter()
        .enumerate()
        .map(|(index, key)| (key.as_str(), index))
        .collect();

    let (effective_table_fields, effective_table_names) = build_effective_table_maps(
        &raw,
        &entity_keys,
        &deleted_keys,
        &overrides_by_original,
        &effective_overrides,
    );

    // Keep only relations whose endpoints are still visible original tables.
    // Custom tables have no raw relations of their own, but relations edited
    // or created in dbManer are merged afterwards.  Renamed tables and fields are
    // remapped to their effective names.
    let retained_base_keys: HashSet<&str> = raw
        .entities
        .iter()
        .enumerate()
        .map(|(index, _)| entity_keys[index].as_str())
        .filter(|key| !deleted_keys.contains(*key))
        .collect();
    let deleted_relations: HashSet<&str> = effective_overrides
        .deleted_relations
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .collect();
    let mut relations: Vec<Relation> = build_relations(&raw, &entity_keys)
        .into_iter()
        .filter(|relation| {
            retained_base_keys.contains(relation.source_table.as_str())
                && retained_base_keys.contains(relation.target_table.as_str())
                && !deleted_relations.contains(relation.id.as_str())
        })
        .filter_map(|mut relation| {
            let source_original = relation.source_table.clone();
            let target_original = relation.target_table.clone();
            let source_spec = overrides_by_original.get(&source_original).copied();
            let target_spec = overrides_by_original.get(&target_original).copied();
            let source_raw_field = relation.source_field.clone();
            let target_raw_field = relation.target_field.clone();
            if field_is_deleted(source_spec, &source_raw_field)
                || field_is_deleted(target_spec, &target_raw_field)
            {
                return None;
            }
            relation.source_table = effective_table_key(&source_original, source_spec);
            relation.target_table = effective_table_key(&target_original, target_spec);
            if let Some(&index) = entity_index_by_key.get(source_original.as_str()) {
                relation.source_table_name =
                    effective_table_name(source_spec, &trimmed(&raw.entities[index].def_name));
            }
            if let Some(&index) = entity_index_by_key.get(target_original.as_str()) {
                relation.target_table_name =
                    effective_table_name(target_spec, &trimmed(&raw.entities[index].def_name));
            }
            relation.source_field = effective_field_key(source_spec, &source_raw_field);
            relation.target_field = effective_field_key(target_spec, &target_raw_field);
            Some(relation)
        })
        .collect();

    for spec in &effective_overrides.relation_overrides {
        let id = spec.id.trim();
        if id.is_empty() || deleted_relations.contains(id) {
            continue;
        }
        let source_table = spec.source_table.trim();
        let target_table = spec.target_table.trim();
        let source_field = trimmed(&spec.source_field);
        let target_field = trimmed(&spec.target_field);
        let source_exists = effective_table_fields
            .get(source_table)
            .is_some_and(|fields| fields.contains(&source_field));
        let target_exists = effective_table_fields
            .get(target_table)
            .is_some_and(|fields| fields.contains(&target_field));
        if !source_exists || !target_exists {
            continue;
        }
        let diagram = trimmed(&spec.diagram);
        let relation = Relation {
            id: id.to_string(),
            relation: trimmed(&spec.relation),
            diagram: if diagram.is_empty() {
                "默认关系图".to_string()
            } else {
                diagram
            },
            source_table: source_table.to_string(),
            source_table_name: effective_table_names
                .get(source_table)
                .cloned()
                .unwrap_or_default(),
            source_field,
            target_table: target_table.to_string(),
            target_table_name: effective_table_names
                .get(target_table)
                .cloned()
                .unwrap_or_default(),
            target_field,
        };
        if let Some(existing) = relations.iter_mut().find(|item| item.id == id) {
            *existing = relation;
        } else {
            relations.push(relation);
        }
    }

    let specs: Vec<DatabaseSpec> = match database_specs {
        Some(specs) => specs.to_vec(),
        None if explicit_empty_connections => Vec::new(),
        None => default_database_specs(&raw),
    };

    let type_support_ids: HashMap<String, String> = raw
        .profile
        .data_type_supports
        .iter()
        .filter(|t| !t.def_key.trim().is_empty() && !t.id.trim().is_empty())
        .map(|t| (t.def_key.trim().to_string(), t.id.trim().to_string()))
        .collect();

    let mut databases = Vec::with_capacity(specs.len());

    for spec in specs {
        let type_ctx = TypeContext::new(&raw, &spec.db_type_id);

        let mut group_details = Vec::with_capacity(group_plans.len());
        for group in &group_plans {
            let entity_indices = entities_by_group.get(&group.id);
            let retained_indices = entity_indices
                .map(|indices| {
                    indices
                        .iter()
                        .filter(|&&index| !deleted_keys.contains(&entity_keys[index]))
                        .count()
                })
                .unwrap_or(0);
            let added_count = added_by_group
                .get(&group.id)
                .map(|tables| tables.len())
                .unwrap_or(0);
            let mut tables = Vec::with_capacity(retained_indices + added_count);
            if let Some(indices) = entity_indices {
                for &entity_index in indices {
                    if deleted_keys.contains(&entity_keys[entity_index]) {
                        continue;
                    }
                    let entity = &raw.entities[entity_index];
                    let override_spec = overrides_by_original
                        .get(&entity_keys[entity_index])
                        .copied();
                    tables.push(build_table(
                        entity,
                        &entity_keys[entity_index],
                        group,
                        &type_ctx,
                        override_spec,
                    ));
                }
            }
            if let Some(extra_tables) = added_by_group.get(&group.id) {
                for extra in extra_tables {
                    tables.push(build_added_table(extra, group));
                }
            }
            let field_count: usize = tables.iter().map(|t| t.field_count).sum();
            group_details.push(GroupDetail {
                id: group.id.clone(),
                name: group.name.clone(),
                table_count: tables.len(),
                field_count,
                tables,
            });
        }

        let table_count: usize = group_details.iter().map(|g| g.table_count).sum();
        let field_count: usize = group_details.iter().map(|g| g.field_count).sum();
        let index_count: usize = group_details
            .iter()
            .flat_map(|g| g.tables.iter())
            .map(|t| t.index_count)
            .sum();
        let group_summaries: Vec<GroupSummary> = group_details
            .iter()
            .map(|g| GroupSummary {
                id: g.id.clone(),
                name: g.name.clone(),
                table_count: g.table_count,
                field_count: g.field_count,
            })
            .collect();

        let summary = DatabaseSummary {
            id: spec.id.clone(),
            name: spec.name.clone(),
            engine: spec.engine.clone(),
            engine_key: spec.engine_key.clone(),
            driver: spec.driver.clone(),
            host: spec.host.clone(),
            port: spec.port,
            database: spec.database.clone(),
            endpoint: spec.endpoint.clone(),
            table_count,
            field_count,
            index_count,
            relation_count: relations.len(),
            group_count: group_summaries.len(),
            groups: group_summaries,
        };
        let detail = DatabaseDetail {
            summary: summary.clone(),
            groups: group_details,
            relations: relations.clone(),
        };
        databases.push(DatabaseRecord {
            spec,
            summary,
            detail,
        });
    }

    let retained_base_entities: Vec<usize> = raw
        .entities
        .iter()
        .enumerate()
        .filter(|(index, _)| !deleted_keys.contains(&entity_keys[*index]))
        .map(|(index, _)| index)
        .collect();
    let (table_total, field_total, index_total, group_total) =
        if let Some(first) = databases.first() {
            (
                first.summary.table_count,
                first.summary.field_count,
                first.summary.index_count,
                first.summary.group_count,
            )
        } else {
            let mut field_total = 0usize;
            let mut index_total = 0usize;
            for &index in &retained_base_entities {
                let entity = &raw.entities[index];
                let spec = overrides_by_original.get(&entity_keys[index]).copied();
                let deleted_fields: HashSet<&str> = spec
                    .map(|spec| {
                        spec.deleted_fields
                            .iter()
                            .map(|key| key.trim())
                            .filter(|key| !key.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let raw_fields = entity
                    .fields
                    .iter()
                    .filter(|field| !deleted_fields.contains(field.def_key.trim()))
                    .count();
                let added_fields = spec
                    .map(|spec| {
                        spec.added_fields
                            .iter()
                            .filter(|field| !field.key.trim().is_empty())
                            .count()
                    })
                    .unwrap_or(0);
                field_total += raw_fields + added_fields;
                index_total += entity.indexes.len();
            }
            let mut table_total = retained_base_entities.len();
            for table in &effective_overrides.added_tables {
                if table.key.trim().is_empty() {
                    continue;
                }
                table_total += 1;
                field_total += table
                    .fields
                    .iter()
                    .filter(|field| !field.key.trim().is_empty())
                    .count();
            }
            (table_total, field_total, index_total, group_plans.len())
        };
    let project = ProjectInfo {
        id: String::new(),
        name: if raw.name.trim().is_empty() {
            "未命名模型".to_string()
        } else {
            trimmed(&raw.name)
        },
        description: trimmed(&raw.describe),
        version: trimmed(&raw.version),
        created_at: trimmed(&raw.created_time),
        updated_at: trimmed(&raw.updated_time),
        source_file: if source_file.trim().is_empty() {
            "未命名模型文件".to_string()
        } else {
            trimmed(source_file)
        },
        imported_at: 0,
        table_count: table_total,
        field_count: field_total,
        group_count: group_total,
        domain_count: raw.domains.len(),
        index_count: index_total,
        relation_count: relations.len(),
    };

    Ok(ModelData {
        project,
        databases,
        schema_overrides: effective_overrides,
        type_support_ids,
    })
}

fn effective_table_key(original_key: &str, spec: Option<&TableOverrideSpec>) -> String {
    spec.and_then(|spec| spec.key.as_deref())
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| original_key.to_string())
}

fn effective_table_name(spec: Option<&TableOverrideSpec>, original_name: &str) -> String {
    spec.and_then(|spec| spec.name.as_deref())
        .map(trimmed)
        .unwrap_or_else(|| original_name.to_string())
}

fn field_is_deleted(spec: Option<&TableOverrideSpec>, original_key: &str) -> bool {
    spec.is_some_and(|spec| {
        spec.deleted_fields
            .iter()
            .any(|key| key.trim() == original_key)
    })
}

fn effective_field_key(spec: Option<&TableOverrideSpec>, original_key: &str) -> String {
    spec.and_then(|spec| {
        spec.field_overrides
            .iter()
            .find(|field| field.original_key.trim() == original_key)
            .map(|field| field.key.trim())
            .filter(|key| !key.is_empty())
            .map(str::to_string)
    })
    .unwrap_or_else(|| original_key.to_string())
}

fn build_effective_table_maps(
    raw: &RawModel,
    entity_keys: &[String],
    deleted_keys: &HashSet<String>,
    overrides_by_original: &HashMap<String, &TableOverrideSpec>,
    overrides: &SchemaOverrides,
) -> (HashMap<String, HashSet<String>>, HashMap<String, String>) {
    let mut fields_by_table: HashMap<String, HashSet<String>> = HashMap::new();
    let mut names_by_table: HashMap<String, String> = HashMap::new();
    for (index, entity) in raw.entities.iter().enumerate() {
        let original_key = &entity_keys[index];
        if deleted_keys.contains(original_key) {
            continue;
        }
        let spec = overrides_by_original.get(original_key).copied();
        let table_key = effective_table_key(original_key, spec);
        names_by_table.insert(
            table_key.clone(),
            effective_table_name(spec, &trimmed(&entity.def_name)),
        );
        let deleted_fields: HashSet<&str> = spec
            .map(|spec| {
                spec.deleted_fields
                    .iter()
                    .map(|key| key.trim())
                    .filter(|key| !key.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let field_overrides: HashMap<&str, &FieldOverrideSpec> = spec
            .map(|spec| {
                spec.field_overrides
                    .iter()
                    .filter(|field| !field.original_key.trim().is_empty())
                    .map(|field| (field.original_key.trim(), field))
                    .collect()
            })
            .unwrap_or_default();
        let mut fields = HashSet::new();
        for raw_field in &entity.fields {
            let raw_field_key = trimmed(&raw_field.def_key);
            if deleted_fields.contains(raw_field_key.as_str()) {
                continue;
            }
            let field_key = field_overrides
                .get(raw_field_key.as_str())
                .map(|field| field.key.trim())
                .filter(|key| !key.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| raw_field_key.clone());
            fields.insert(field_key);
        }
        if let Some(spec) = spec {
            for added in &spec.added_fields {
                if !added.key.trim().is_empty() {
                    fields.insert(trimmed(&added.key));
                }
            }
        }
        fields_by_table.insert(table_key, fields);
    }
    for table in &overrides.added_tables {
        if table.key.trim().is_empty() {
            continue;
        }
        let table_key = trimmed(&table.key);
        names_by_table.insert(table_key.clone(), trimmed(&table.name));
        let fields = table
            .fields
            .iter()
            .filter(|field| !field.key.trim().is_empty())
            .map(|field| trimmed(&field.key))
            .collect();
        fields_by_table.insert(table_key, fields);
    }
    (fields_by_table, names_by_table)
}

fn build_added_field(spec: &AddedFieldSpec) -> Field {
    let base_type = trimmed(&spec.data_type);
    let length = trimmed(&spec.length);
    let scale = trimmed(&spec.scale);
    Field {
        id: trimmed(&spec.id),
        key: trimmed(&spec.key),
        name: trimmed(&spec.name),
        comment: trimmed(&spec.comment),
        display_type: format_data_type(&base_type, &length, &scale),
        type_origin: if base_type.is_empty() {
            "unknown".to_string()
        } else {
            "explicit".to_string()
        },
        base_type,
        length,
        scale,
        domain_key: String::new(),
        domain_name: String::new(),
        primary_key: spec.primary_key,
        not_null: spec.not_null,
        auto_increment: spec.auto_increment,
        default_value: trimmed(&spec.default_value),
    }
}

fn apply_field_override(field: &mut Field, spec: &FieldOverrideSpec) {
    let key = spec.key.trim();
    if !key.is_empty() {
        field.key = key.to_string();
    }
    field.name = trimmed(&spec.name);
    field.comment = trimmed(&spec.comment);
    field.primary_key = spec.primary_key;
    field.not_null = spec.not_null;
    field.auto_increment = spec.auto_increment;
    field.default_value = trimmed(&spec.default_value);
    if let Some(data_type) = &spec.data_type {
        let base_type = data_type.trim().to_string();
        field.base_type = base_type.clone();
        field.type_origin = if base_type.is_empty() {
            "unknown".to_string()
        } else {
            "explicit".to_string()
        };
    }
    if let Some(length) = &spec.length {
        field.length = length.trim().to_string();
    }
    if let Some(scale) = &spec.scale {
        field.scale = scale.trim().to_string();
    }
    field.display_type = format_data_type(&field.base_type, &field.length, &field.scale);
}

fn build_added_table(spec: &AddedTableSpec, group: &GroupPlan) -> Table {
    let fields: Vec<Field> = spec
        .fields
        .iter()
        .filter(|field| !field.key.trim().is_empty())
        .map(build_added_field)
        .collect();
    let primary_key_count = fields.iter().filter(|field| field.primary_key).count();
    Table {
        id: spec.id.clone(),
        key: trimmed(&spec.key),
        name: trimmed(&spec.name),
        comment: trimmed(&spec.comment),
        group_id: group.id.clone(),
        group_name: group.name.clone(),
        field_count: fields.len(),
        primary_key_count,
        index_count: 0,
        fields,
        indexes: Vec::new(),
        properties: Vec::new(),
    }
}

/// Single source of truth for database engines supported by dbManer.
/// Both the read path (connection metadata), the edit path and the frontend
/// metadata endpoint derive from this catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineDefinition {
    pub key: &'static str,
    pub label: &'static str,
    pub support_key: &'static str,
    pub default_driver: &'static str,
}

pub const ENGINE_DEFINITIONS: &[EngineDefinition] = &[
    EngineDefinition {
        key: "mysql",
        label: "MySQL",
        support_key: "MYSQL",
        default_driver: "com.mysql.cj.jdbc.Driver",
    },
    EngineDefinition {
        key: "gbase",
        label: "GBase 8s",
        support_key: "GBase",
        default_driver: "com.gbasedbt.jdbc.Driver",
    },
    EngineDefinition {
        key: "oracle",
        label: "Oracle",
        support_key: "ORACLE",
        default_driver: "oracle.jdbc.OracleDriver",
    },
    EngineDefinition {
        key: "postgresql",
        label: "PostgreSQL",
        support_key: "PostgreSQL",
        default_driver: "org.postgresql.Driver",
    },
    EngineDefinition {
        key: "sqlserver",
        label: "SQL Server",
        support_key: "SQLServer",
        default_driver: "com.microsoft.sqlserver.jdbc.SQLServerDriver",
    },
    EngineDefinition {
        key: "dm",
        label: "达梦 DM",
        support_key: "DM",
        default_driver: "dm.jdbc.driver.DmDriver",
    },
    EngineDefinition {
        key: "gaussdb",
        label: "GaussDB",
        support_key: "GaussDB",
        default_driver: "com.huawei.gaussdb.jdbc.Driver",
    },
    EngineDefinition {
        key: "kingbase",
        label: "KingbaseES",
        support_key: "Kingbase",
        default_driver: "com.kingbase8.Driver",
    },
    EngineDefinition {
        key: "sqlite",
        label: "SQLite",
        support_key: "SQLite",
        default_driver: "org.sqlite.JDBC",
    },
    EngineDefinition {
        key: "db2",
        label: "IBM Db2",
        support_key: "DB2",
        default_driver: "com.ibm.db2.jcc.DB2Driver",
    },
    EngineDefinition {
        key: "maxcompute",
        label: "MaxCompute",
        support_key: "MaxCompute",
        default_driver: "com.aliyun.odps.jdbc.OdpsDriver",
    },
    EngineDefinition {
        key: "hive",
        label: "Hive",
        support_key: "Hive",
        default_driver: "org.apache.hive.jdbc.HiveDriver",
    },
    EngineDefinition {
        key: "doris",
        label: "Apache Doris",
        support_key: "Doris",
        default_driver: "com.mysql.cj.jdbc.Driver",
    },
    EngineDefinition {
        key: "generic",
        label: "逻辑模型",
        support_key: "GENERIC",
        default_driver: "",
    },
];

pub fn engine_definition(key: &str) -> Option<&'static EngineDefinition> {
    let normalized = key.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return None;
    }
    ENGINE_DEFINITIONS
        .iter()
        .find(|definition| definition.key == normalized)
}

fn engine_definition_by_support(support_key: &str) -> Option<&'static EngineDefinition> {
    let normalized = support_key.trim();
    if normalized.is_empty() {
        return None;
    }
    ENGINE_DEFINITIONS.iter().find(|definition| {
        definition.support_key.eq_ignore_ascii_case(normalized)
            || definition.key.eq_ignore_ascii_case(normalized)
    })
}

/// Build a downloadable model document in the same JSON shape as the
/// originally imported file, with all dbManer edits merged in.  JDBC credentials
/// are intentionally stripped from exported connection properties.
pub fn export_model_json(
    source: &str,
    project_name: &str,
    project_description: &str,
    database_specs: &[DatabaseSpec],
    schema_overrides: &SchemaOverrides,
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
    strip_sensitive_fields(&mut root);
    serde_json::to_string_pretty(&root).map_err(|err| err.to_string())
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
    map.insert("domain".to_string(), Value::String(String::new()));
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
    map.insert("refDict".to_string(), Value::String(String::new()));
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
    map.insert("indexes".to_string(), Value::Array(Vec::new()));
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

    let deleted_fields: HashSet<&str> = spec
        .deleted_fields
        .iter()
        .map(|key| key.trim())
        .filter(|key| !key.is_empty())
        .collect();
    let fields = ensure_array_mut(entity, "fields");
    fields.retain(|value| {
        value
            .as_object()
            .map(|obj| !deleted_fields.contains(value_str(obj, "defKey").trim()))
            .unwrap_or(true)
    });
    for field in fields.iter_mut() {
        let Some(field_obj) = field.as_object() else {
            continue;
        };
        let raw_field_key = value_str(field_obj, "defKey").trim().to_string();
        if let Some(field_spec) = spec
            .field_overrides
            .iter()
            .find(|item| item.original_key.trim() == raw_field_key)
        {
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
    let lookup = if target_name.is_empty() {
        "默认关系图"
    } else {
        target_name
    };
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

/// Derive the initial database list from the raw `dbConn` / `dbConns` entries.
fn default_database_specs(raw: &RawModel) -> Vec<DatabaseSpec> {
    // PDManer 4.x keeps connections in `dbConn`; a few builds use `dbConns`.
    // Merge both and de-duplicate by id (or connection signature when the id
    // is missing).
    let mut seen_connections = HashSet::new();
    let mut raw_connections: Vec<&RawDbConn> = Vec::new();
    for conn in raw.db_conn.iter().chain(raw.db_conns.iter()) {
        let id = conn.def_key.trim();
        let signature = if id.is_empty() {
            format!(
                "sig:{}|{}|{}|{}",
                conn.def_name.trim(),
                conn.conn_type.trim(),
                property(conn, "driver_class_name"),
                property(conn, "url")
            )
        } else {
            format!("id:{id}")
        };
        if seen_connections.insert(signature) {
            raw_connections.push(conn);
        }
    }

    let is_synthetic = raw.db_conn.is_empty() && raw.db_conns.is_empty();
    let synthetic_conn;
    let connections: Vec<&RawDbConn> = if raw_connections.is_empty() {
        synthetic_conn = RawDbConn {
            def_key: "default".to_string(),
            def_name: if raw.name.trim().is_empty() {
                "默认数据库".to_string()
            } else {
                trimmed(&raw.name)
            },
            conn_type: String::new(),
            properties: HashMap::new(),
        };
        vec![&synthetic_conn]
    } else {
        raw_connections
    };

    let type_supports: HashMap<&str, &str> = raw
        .profile
        .data_type_supports
        .iter()
        .filter(|t| !t.id.trim().is_empty())
        .map(|t| (t.id.trim(), t.def_key.trim()))
        .collect();

    let mut used_db_ids = HashSet::new();
    let mut specs = Vec::with_capacity(connections.len());

    for (db_index, conn) in connections.iter().enumerate() {
        let parsed = parse_jdbc_url(&property(conn, "url"));
        let driver = property(conn, "driver_class_name");
        let url = property(conn, "url");

        let db_id = unique_id(
            &conn.def_key,
            || format!("database-{}", db_index + 1),
            &mut used_db_ids,
        );
        let name = if !conn.def_name.trim().is_empty() {
            trimmed(&conn.def_name)
        } else if !parsed.database.is_empty() {
            parsed.database.clone()
        } else if !db_id.is_empty() {
            db_id.clone()
        } else {
            format!("数据库 {}", db_index + 1)
        };

        let type_key = type_supports
            .get(conn.conn_type.trim())
            .map(|key| (*key).to_string());
        let (engine, engine_key) = if is_synthetic {
            ("逻辑模型".to_string(), "generic".to_string())
        } else {
            engine_label(type_key.as_deref().unwrap_or(""), &driver, &url)
        };

        let endpoint = if parsed.host.is_empty() {
            String::new()
        } else {
            match parsed.port {
                Some(port) => format!("{}:{port}", parsed.host),
                None => parsed.host.clone(),
            }
        };

        specs.push(DatabaseSpec {
            id: db_id,
            name,
            engine,
            engine_key,
            driver,
            host: parsed.host,
            port: parsed.port,
            database: parsed.database,
            endpoint,
            db_type_id: conn.conn_type.trim().to_string(),
        });
    }

    specs
}

fn property(conn: &RawDbConn, key: &str) -> String {
    conn.properties
        .get(key)
        .map(value_to_string)
        .unwrap_or_default()
}

fn entity_key(entity: &RawEntity, index: usize) -> String {
    if !entity.def_key.trim().is_empty() {
        trimmed(&entity.def_key)
    } else if !entity.id.trim().is_empty() {
        trimmed(&entity.id)
    } else {
        format!("table_{}", index + 1)
    }
}

fn build_group_plans(raw: &RawModel) -> Vec<GroupPlan> {
    let entity_lookup: HashMap<&str, usize> = raw
        .entities
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.id.trim().is_empty())
        .map(|(index, e)| (e.id.trim(), index))
        .collect();

    let mut assigned = vec![false; raw.entities.len()];
    let mut used_group_ids = HashSet::new();
    let mut groups = Vec::new();

    for (group_index, raw_group) in raw.view_groups.iter().enumerate() {
        let mut indices = Vec::new();
        for ref_id in &raw_group.ref_entities {
            if let Some(&entity_index) = entity_lookup.get(ref_id.trim()) {
                if !assigned[entity_index] {
                    assigned[entity_index] = true;
                    indices.push(entity_index);
                }
            }
        }
        let id = unique_id(
            &raw_group.def_key,
            || format!("group-{}", group_index + 1),
            &mut used_group_ids,
        );
        let name = if raw_group.def_name.trim().is_empty() {
            format!("分组 {}", group_index + 1)
        } else {
            trimmed(&raw_group.def_name)
        };
        groups.push(GroupPlan {
            id,
            name,
            entity_indices: indices,
        });
    }

    let unassigned: Vec<usize> = (0..raw.entities.len()).filter(|&i| !assigned[i]).collect();
    if !unassigned.is_empty() {
        // `unassigned` is collected in entity order, which is the order shown
        // in the tree.
        if groups.is_empty() {
            groups.push(GroupPlan {
                id: unique_id("all", || "all".to_string(), &mut used_group_ids),
                name: "全部数据表".to_string(),
                entity_indices: unassigned,
            });
        } else {
            groups.push(GroupPlan {
                id: unique_id("ungrouped", || "ungrouped".to_string(), &mut used_group_ids),
                name: "未分组".to_string(),
                entity_indices: unassigned,
            });
        }
    }
    groups
}

fn build_table(
    entity: &RawEntity,
    original_key: &str,
    group: &GroupPlan,
    type_ctx: &TypeContext<'_>,
    override_spec: Option<&TableOverrideSpec>,
) -> Table {
    let deleted_fields: HashSet<&str> = override_spec
        .map(|spec| {
            spec.deleted_fields
                .iter()
                .map(|key| key.trim())
                .filter(|key| !key.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let field_override_by_original: HashMap<&str, &FieldOverrideSpec> = override_spec
        .map(|spec| {
            spec.field_overrides
                .iter()
                .filter(|field| !field.original_key.trim().is_empty())
                .map(|field| (field.original_key.trim(), field))
                .collect()
        })
        .unwrap_or_default();

    let mut fields = Vec::new();
    let mut effective_field_keys: HashMap<String, String> = HashMap::new();
    for raw_field in &entity.fields {
        let raw_field_key = trimmed(&raw_field.def_key);
        if deleted_fields.contains(raw_field_key.as_str()) {
            continue;
        }
        let field_override = field_override_by_original
            .get(raw_field_key.as_str())
            .copied();
        let mut field = resolve_field(raw_field, type_ctx);
        if let Some(spec) = field_override {
            apply_field_override(&mut field, spec);
        }
        effective_field_keys.insert(raw_field_key, field.key.clone());
        fields.push(field);
    }
    if let Some(spec) = override_spec {
        for added in &spec.added_fields {
            if added.key.trim().is_empty() {
                continue;
            }
            fields.push(build_added_field(added));
        }
    }
    let primary_key_count = fields.iter().filter(|f| f.primary_key).count();

    let field_keys: HashMap<&str, &str> = entity
        .fields
        .iter()
        .filter(|f| !f.id.trim().is_empty())
        .map(|f| (f.id.trim(), f.def_key.trim()))
        .collect();

    let indexes: Vec<Index> = entity
        .indexes
        .iter()
        .enumerate()
        .map(|(index, raw_index)| {
            let caption = value_to_string(&raw_index.def_name);
            let index_key = if raw_index.def_key.trim().is_empty() {
                format!("index_{}", index + 1)
            } else {
                trimmed(&raw_index.def_key)
            };
            let index_fields = raw_index
                .fields
                .iter()
                .map(|raw_field| {
                    let field_id = raw_field.field_def_key.trim();
                    let raw_field_key = field_keys
                        .get(field_id)
                        .map(|key| (*key).to_string())
                        .unwrap_or_else(|| field_id.to_string());
                    let field_key = effective_field_keys
                        .get(&raw_field_key)
                        .cloned()
                        .unwrap_or(raw_field_key);
                    IndexField {
                        key: field_key,
                        order: if raw_field.asc_or_desc.trim().eq_ignore_ascii_case("D") {
                            "D".to_string()
                        } else {
                            "A".to_string()
                        },
                    }
                })
                .collect();
            Index {
                key: index_key,
                caption,
                unique: raw_index.unique,
                comment: trimmed(&raw_index.comment),
                fields: index_fields,
            }
        })
        .collect();

    let mut all_properties = BTreeMap::new();
    collect_properties(&entity.properties, "", &mut all_properties);
    collect_properties(&entity.env, "env", &mut all_properties);
    let properties = all_properties
        .into_iter()
        .map(|(key, value)| Property { key, value })
        .collect();

    Table {
        id: trimmed(&entity.id),
        key: effective_table_key(original_key, override_spec),
        name: effective_table_name(override_spec, &trimmed(&entity.def_name)),
        comment: trimmed(&entity.comment),
        group_id: group.id.clone(),
        group_name: group.name.clone(),
        field_count: fields.len(),
        primary_key_count,
        index_count: indexes.len(),
        fields,
        indexes,
        properties,
    }
}

fn resolve_field(field: &RawField, type_ctx: &TypeContext<'_>) -> Field {
    let domain_id = field.domain.as_deref().unwrap_or("").trim();
    let domain = type_ctx.domains.get(domain_id);
    let domain_key = domain.map(|d| trimmed(&d.def_key)).unwrap_or_default();
    let domain_name = domain.map(|d| trimmed(&d.def_name)).unwrap_or_default();

    let raw_type = field.data_type.trim();
    let mut base_type = String::new();
    let mut type_origin = "unknown";

    if !raw_type.is_empty() {
        base_type = raw_type.to_string();
        type_origin = "explicit";
    } else if let Some(domain) = domain {
        let apply_for = domain.apply_for.trim();
        let mapping = type_ctx
            .mappings_by_id
            .get(apply_for)
            .or_else(|| type_ctx.mappings_by_key.get(apply_for));
        if let Some(mapping) = mapping {
            let mapped = if type_ctx.db_type_id.is_empty() {
                String::new()
            } else {
                mapping
                    .engine_types
                    .get(type_ctx.db_type_id)
                    .map(value_to_string)
                    .unwrap_or_default()
            };
            base_type = if mapped.is_empty() {
                trimmed(&mapping.def_name)
            } else {
                mapped
            };
        }
        if !base_type.is_empty() {
            type_origin = "domain";
        }
    }

    let mut length = value_to_string(&field.len);
    if length.is_empty() {
        length = domain.map(|d| value_to_string(&d.len)).unwrap_or_default();
    }
    let mut scale = value_to_string(&field.scale);
    if scale.is_empty() {
        scale = domain
            .map(|d| value_to_string(&d.scale))
            .unwrap_or_default();
    }

    Field {
        id: trimmed(&field.id),
        key: trimmed(&field.def_key),
        name: trimmed(&field.def_name),
        comment: trimmed(&field.comment),
        display_type: format_data_type(&base_type, &length, &scale),
        base_type,
        length,
        scale,
        type_origin: type_origin.to_string(),
        domain_key,
        domain_name,
        primary_key: field.primary_key,
        not_null: field.not_null,
        auto_increment: field.auto_increment,
        default_value: value_to_string(&field.default_value),
    }
}

fn format_data_type(base_type: &str, length: &str, scale: &str) -> String {
    if base_type.is_empty() {
        return String::new();
    }
    if length.is_empty() {
        return base_type.to_string();
    }
    if scale.is_empty() {
        format!("{base_type}({length})")
    } else {
        format!("{base_type}({length},{scale})")
    }
}

fn collect_properties(value: &Value, prefix: &str, out: &mut BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let next = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                collect_properties(child, &next, out);
            }
        }
        Value::Null => {}
        Value::String(text) => {
            let text = text.trim();
            if !text.is_empty() && !prefix.is_empty() {
                out.insert(prefix.to_string(), text.to_string());
            }
        }
        Value::Bool(_) | Value::Number(_) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string(), value_to_string(value));
            }
        }
        Value::Array(items) => {
            if !items.is_empty() && !prefix.is_empty() {
                out.insert(prefix.to_string(), value.to_string());
            }
        }
    }
}

struct EntityLookup {
    key: String,
    name: String,
    field_keys: HashMap<String, String>,
}

fn build_relations(raw: &RawModel, entity_keys: &[String]) -> Vec<Relation> {
    let mut lookups: HashMap<String, EntityLookup> = HashMap::new();
    for (index, entity) in raw.entities.iter().enumerate() {
        let id = entity.id.trim();
        if id.is_empty() {
            continue;
        }
        let field_keys = entity
            .fields
            .iter()
            .filter(|f| !f.id.trim().is_empty())
            .map(|f| (trimmed(&f.id), trimmed(&f.def_key)))
            .collect();
        lookups.insert(
            id.to_string(),
            EntityLookup {
                key: entity_keys[index].clone(),
                name: trimmed(&entity.def_name),
                field_keys,
            },
        );
    }

    let mut relations = Vec::new();
    let mut seen = HashSet::new();
    let mut used_ids = HashSet::new();

    for diagram in &raw.diagrams {
        let cells = &diagram.canvas_data.cells;
        let cell_to_entity: HashMap<&str, &str> = cells
            .iter()
            .filter(|cell| cell.shape == "table" && !cell.id.trim().is_empty())
            .map(|cell| (cell.id.trim(), cell.origin_key.trim()))
            .collect();

        let diagram_name = if !diagram.def_name.trim().is_empty() {
            trimmed(&diagram.def_name)
        } else if !diagram.def_key.trim().is_empty() {
            trimmed(&diagram.def_key)
        } else {
            "关系图".to_string()
        };

        for cell in cells.iter().filter(|cell| cell.shape == "erdRelation") {
            let (Some(source), Some(target)) = (cell.source.as_ref(), cell.target.as_ref()) else {
                continue;
            };
            let Some(source_entity_id) = cell_to_entity.get(source.cell.trim()) else {
                continue;
            };
            let Some(target_entity_id) = cell_to_entity.get(target.cell.trim()) else {
                continue;
            };
            let (Some(source_lookup), Some(target_lookup)) = (
                lookups.get(*source_entity_id),
                lookups.get(*target_entity_id),
            ) else {
                continue;
            };

            let source_field = port_field_key(source, source_lookup);
            let target_field = port_field_key(target, target_lookup);
            let relation = trimmed(&cell.relation);
            let dedupe_key = (
                source_lookup.key.clone(),
                source_field.clone(),
                target_lookup.key.clone(),
                target_field.clone(),
                relation.clone(),
            );
            if !seen.insert(dedupe_key) {
                continue;
            }

            let id = unique_id(
                &cell.id,
                || format!("relation-{}", relations.len() + 1),
                &mut used_ids,
            );
            relations.push(Relation {
                id,
                relation,
                diagram: diagram_name.clone(),
                source_table: source_lookup.key.clone(),
                source_table_name: source_lookup.name.clone(),
                source_field,
                target_table: target_lookup.key.clone(),
                target_table_name: target_lookup.name.clone(),
                target_field,
            });
        }
    }

    relations
}

fn port_field_key(port: &RawPort, lookup: &EntityLookup) -> String {
    let field_id = port.port.split('%').next().unwrap_or("").trim();
    lookup.field_keys.get(field_id).cloned().unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Engine + JDBC helpers
// ---------------------------------------------------------------------------

fn engine_label(type_key: &str, driver: &str, url: &str) -> (String, String) {
    let driver_lower = driver.to_ascii_lowercase();
    let url_lower = url.to_ascii_lowercase();
    let mut key = type_key.trim().to_ascii_uppercase();

    if key.is_empty() {
        if driver_lower.contains("mysql") || url_lower.contains("mysql") {
            key = "MYSQL".to_string();
        } else if driver_lower.contains("gbasedbt") || url_lower.contains("gbasedbt") {
            key = "GBASE".to_string();
        } else if driver_lower.contains("postgres") {
            key = "POSTGRESQL".to_string();
        } else if driver_lower.contains("oracle") {
            key = "ORACLE".to_string();
        } else if driver_lower.contains("sqlserver") || driver_lower.contains("mssql") {
            key = "SQLSERVER".to_string();
        } else if driver_lower.contains("sqlite") {
            key = "SQLITE".to_string();
        }
    }

    if key.is_empty() {
        return ("数据库".to_string(), "generic".to_string());
    }
    if key == "GBASE" {
        let label = if driver_lower.contains("gbasedbt") || url_lower.contains("gbasedbt") {
            "GBase 8s"
        } else {
            "GBase"
        };
        return (label.to_string(), "gbase".to_string());
    }
    if let Some(definition) = engine_definition_by_support(&key) {
        return (definition.label.to_string(), definition.key.to_string());
    }
    if driver_lower.contains("gbasedbt") || url_lower.contains("gbasedbt") {
        return ("GBase 8s".to_string(), "gbase".to_string());
    }
    let label = type_key.trim().to_string();
    let slug: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    (
        label,
        if slug.is_empty() {
            "generic".to_string()
        } else {
            slug
        },
    )
}

struct ParsedJdbc {
    host: String,
    port: Option<u16>,
    database: String,
}

fn parse_jdbc_url(url: &str) -> ParsedJdbc {
    let trimmed_url = url.trim();
    let rest = trimmed_url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed_url);
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = parse_host_port(authority);
    let database = path
        .split(['?', ';', ':'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    ParsedJdbc {
        host,
        port,
        database,
    }
}

fn parse_host_port(authority: &str) -> (String, Option<u16>) {
    let authority = authority
        .split(['?', ';'])
        .next()
        .unwrap_or(authority)
        .trim();
    if let Some(rest) = authority.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let host = rest[..end].to_string();
            let port = rest[end + 1..]
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok());
            return (host, port);
        }
    }
    if let Some((host, port_text)) = authority.rsplit_once(':') {
        if let Ok(port) = port_text.parse::<u16>() {
            return (host.to_string(), Some(port));
        }
    }
    (authority.to_string(), None)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_source() -> String {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdma.json");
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
}

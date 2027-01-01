//! Parsing and normalization of PDManer (`.pdma.json`) models.
//!
//! The model file is a logical schema attached to one or more database
//! connections.  Everything sent to the browser is built here, so raw
//! credentials never leave the process.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

mod build;
mod engine;
mod raw;
#[cfg(test)]
mod tests;

pub use build::*;
use engine::*;
mod export;
pub use export::{export_model_json, sanitize_model_json};
use raw::*;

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
    pub dict_count: usize,
    pub view_count: usize,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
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
    pub domain_id: String,
    pub domain_key: String,
    pub domain_name: String,
    pub dict_id: String,
    pub dict_key: String,
    pub dict_name: String,
    pub primary_key: bool,
    pub not_null: bool,
    pub auto_increment: bool,
    pub default_value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct IndexField {
    pub key: String,
    /// `A` (ascending) or `D` (descending).
    pub order: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Index {
    pub key: String,
    pub caption: String,
    pub unique: bool,
    pub comment: String,
    pub fields: Vec<IndexField>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct IndexOverrideSpec {
    /// Key of the index in the original JSON.
    pub original_key: String,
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
    pub indexes: Vec<Index>,
    pub properties: Vec<Property>,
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
    /// Bound domain id (empty = unbound).
    pub domain: String,
    /// Bound dictionary id (empty = unbound).
    pub dict: String,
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
    /// Domain binding override; `Some("")` clears the raw binding, `None`
    /// keeps the raw `domain`.
    pub domain: Option<String>,
    /// Dictionary binding override; `Some("")` clears the raw `refDict`,
    /// `None` keeps the raw value.
    pub dict: Option<String>,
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
    /// Table comment override; `None` keeps the raw comment.
    pub comment: Option<String>,
    /// Custom properties override; `None` keeps the raw properties.
    pub properties: Option<Vec<Property>>,
    /// Original field keys hidden from the table.
    pub deleted_fields: Vec<String>,
    pub field_overrides: Vec<FieldOverrideSpec>,
    pub added_fields: Vec<AddedFieldSpec>,
    /// Original index keys hidden from the table.
    pub deleted_indexes: Vec<String>,
    /// Edits applied to original indexes (keyed by `original_key`).
    pub index_overrides: Vec<IndexOverrideSpec>,
    /// Indexes created in dbManer.
    pub added_indexes: Vec<Index>,
}

/// Dictionary entry definition (project-level model data).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct DictItemDef {
    pub id: String,
    pub def_key: String,
    pub def_name: String,
    pub parent_key: String,
    pub sort: String,
    pub intro: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub attr1: String,
    pub attr2: String,
    pub attr3: String,
}

fn default_true() -> bool {
    true
}

fn null_bool_as_true<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(true))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct DictDef {
    pub id: String,
    pub def_key: String,
    pub def_name: String,
    pub intro: String,
    pub items: Vec<DictItemDef>,
}

/// Data domain definition (project-level model data).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct DomainDef {
    pub id: String,
    pub def_key: String,
    pub def_name: String,
    pub apply_for: String,
    pub len: String,
    pub scale: String,
}

/// Basic data type mapping definition: one logical type mapped per database
/// type id (flattened into the JSON object like PDManer does).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct DataTypeMappingDef {
    pub id: String,
    pub def_key: String,
    pub def_name: String,
    pub engine_types: BTreeMap<String, String>,
}

/// A field belonging to a multi-table view.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ViewFieldDef {
    pub id: String,
    pub def_key: String,
    pub def_name: String,
    pub comment: String,
    #[serde(rename = "type")]
    pub data_type: String,
    #[serde(rename = "len")]
    pub length: String,
    pub scale: String,
    pub primary_key: bool,
    pub not_null: bool,
    pub auto_increment: bool,
    pub default_value: String,
    /// Referenced table key.
    pub ref_entity: String,
    /// Referenced field key.
    pub ref_entity_field: String,
}

/// Multi-table view definition (project-level model data).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ViewDef {
    pub id: String,
    pub def_key: String,
    pub def_name: String,
    pub comment: String,
    pub fields: Vec<ViewFieldDef>,
}

/// Project-level model data overrides.  `None` means "derive from the raw
/// imported model JSON"; `Some(list)` replaces that list entirely.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectDataOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dicts: Option<Vec<DictDef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domains: Option<Vec<DomainDef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_types: Option<Vec<DataTypeMappingDef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views: Option<Vec<ViewDef>>,
}

impl ProjectDataOverrides {
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.dicts.is_none()
            && self.domains.is_none()
            && self.data_types.is_none()
            && self.views.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct TypeSupportDef {
    pub id: String,
    pub def_key: String,
}

impl SchemaOverrides {
    #[allow(dead_code)]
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
    /// Project-level model data overrides applied when this model was built.
    pub project_data: ProjectDataOverrides,
    /// Effective dictionaries (raw or overridden).
    pub dictionaries: Vec<DictDef>,
    /// Effective data domains (raw or overridden).
    pub domains: Vec<DomainDef>,
    /// Effective basic data type mappings (raw or overridden).
    pub data_types: Vec<DataTypeMappingDef>,
    /// Effective multi-table views (raw or overridden).
    pub views: Vec<ViewDef>,
    /// Database type supports (`profile.dataTypeSupports`).
    pub type_supports: Vec<TypeSupportDef>,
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
// Tests
// ---------------------------------------------------------------------------

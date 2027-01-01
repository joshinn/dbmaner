//! Raw PDManer JSON shapes (only fields we consume; everything else is ignored).

use super::*;

// ---------------------------------------------------------------------------
// Raw PDManer structures (only fields we need; unknown fields are ignored)
// ---------------------------------------------------------------------------

/// Treat an explicit JSON `null` the same as a missing value for collections
/// and nested objects.  PDManer files in the wild contain both forms.
pub(super) fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawModel {
    pub(super) name: String,
    pub(super) describe: String,
    pub(super) version: String,
    pub(super) created_time: String,
    pub(super) updated_time: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) db_conn: Vec<RawDbConn>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) db_conns: Vec<RawDbConn>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) profile: RawProfile,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) entities: Vec<RawEntity>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) view_groups: Vec<RawViewGroup>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) data_type_mapping: RawDataTypeMapping,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) domains: Vec<RawDomain>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) dicts: Vec<RawDict>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) views: Vec<RawView>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) diagrams: Vec<RawDiagram>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawDbConn {
    pub(super) def_key: String,
    pub(super) def_name: String,
    #[serde(rename = "type")]
    pub(super) conn_type: String,
    pub(super) properties: HashMap<String, Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawProfile {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) data_type_supports: Vec<RawTypeSupport>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawTypeSupport {
    pub(super) def_key: String,
    pub(super) id: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawEntity {
    pub(super) id: String,
    pub(super) def_key: String,
    pub(super) def_name: String,
    pub(super) comment: String,
    pub(super) properties: Value,
    pub(super) env: Value,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) fields: Vec<RawField>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) indexes: Vec<RawIndex>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawField {
    pub(super) id: String,
    pub(super) def_key: String,
    pub(super) def_name: String,
    pub(super) comment: String,
    pub(super) domain: Option<String>,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) ref_dict: String,
    #[serde(rename = "type")]
    pub(super) data_type: String,
    pub(super) len: Value,
    pub(super) scale: Value,
    pub(super) primary_key: bool,
    pub(super) not_null: bool,
    pub(super) auto_increment: bool,
    pub(super) default_value: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawIndex {
    pub(super) def_key: String,
    pub(super) def_name: Value,
    pub(super) unique: bool,
    pub(super) comment: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) fields: Vec<RawIndexField>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawIndexField {
    pub(super) field_def_key: String,
    pub(super) asc_or_desc: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawViewGroup {
    pub(super) def_key: String,
    pub(super) def_name: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) ref_entities: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawDataTypeMapping {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) mappings: Vec<RawDataTypeMap>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawDataTypeMap {
    pub(super) id: String,
    pub(super) def_key: String,
    pub(super) def_name: String,
    /// Database type id -> physical type name (e.g. MySQL -> VARCHAR).
    #[serde(flatten)]
    pub(super) engine_types: HashMap<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawDomain {
    pub(super) id: String,
    pub(super) def_key: String,
    pub(super) def_name: String,
    pub(super) apply_for: String,
    pub(super) len: Value,
    pub(super) scale: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawDict {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) id: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) def_key: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) def_name: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) intro: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) items: Vec<RawDictItem>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawDictItem {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) id: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) def_key: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) def_name: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) parent_key: String,
    pub(super) sort: Value,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) intro: String,
    #[serde(default = "default_true", deserialize_with = "null_bool_as_true")]
    pub(super) enabled: bool,
    pub(super) attr1: Value,
    pub(super) attr2: Value,
    pub(super) attr3: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawView {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) id: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) def_key: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) def_name: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) comment: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) fields: Vec<RawViewField>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawViewField {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) id: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) def_key: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) def_name: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) comment: String,
    #[serde(rename = "type", deserialize_with = "null_as_default")]
    pub(super) data_type: String,
    pub(super) len: Value,
    pub(super) scale: Value,
    pub(super) primary_key: bool,
    pub(super) not_null: bool,
    pub(super) auto_increment: bool,
    pub(super) default_value: Value,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) ref_entity: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) ref_entity_field: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawDiagram {
    pub(super) def_key: String,
    pub(super) def_name: String,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) canvas_data: RawCanvasData,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawCanvasData {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) cells: Vec<RawDiagramCell>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawDiagramCell {
    pub(super) id: String,
    pub(super) shape: String,
    pub(super) origin_key: String,
    pub(super) source: Option<RawPort>,
    pub(super) target: Option<RawPort>,
    pub(super) relation: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawPort {
    pub(super) cell: String,
    pub(super) port: String,
}

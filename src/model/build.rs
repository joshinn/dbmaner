//! Model building: raw JSON to normalized schema, overrides and added entities.

use super::*;

// ---------------------------------------------------------------------------
// Model building
// ---------------------------------------------------------------------------

pub(super) struct GroupPlan {
    id: String,
    name: String,
    entity_indices: Vec<usize>,
}

pub(super) struct TypeContext<'a> {
    domains: HashMap<&'a str, &'a DomainDef>,
    domains_by_key: HashMap<&'a str, &'a DomainDef>,
    mappings_by_id: HashMap<&'a str, &'a DataTypeMappingDef>,
    mappings_by_key: HashMap<&'a str, &'a DataTypeMappingDef>,
    db_type_id: &'a str,
}

impl<'a> TypeContext<'a> {
    fn new(
        domains: &'a [DomainDef],
        mappings: &'a [DataTypeMappingDef],
        db_type_id: &'a str,
    ) -> Self {
        let mut domain_by_id = HashMap::new();
        let mut domain_by_key = HashMap::new();
        for domain in domains {
            if !domain.id.trim().is_empty() {
                domain_by_id.insert(domain.id.trim(), domain);
            }
            if !domain.def_key.trim().is_empty() {
                domain_by_key.entry(domain.def_key.trim()).or_insert(domain);
            }
        }
        let mut mappings_by_id = HashMap::new();
        let mut mappings_by_key = HashMap::new();
        for mapping in mappings {
            if !mapping.id.trim().is_empty() {
                mappings_by_id.insert(mapping.id.trim(), mapping);
            }
            if !mapping.def_key.trim().is_empty() {
                mappings_by_key.insert(mapping.def_key.trim(), mapping);
            }
        }
        Self {
            domains: domain_by_id,
            domains_by_key: domain_by_key,
            mappings_by_id,
            mappings_by_key,
            db_type_id,
        }
    }

    fn find_domain(&self, reference: &str) -> Option<&'a DomainDef> {
        let reference = reference.trim();
        if reference.is_empty() {
            return None;
        }
        self.domains
            .get(reference)
            .or_else(|| self.domains_by_key.get(reference))
            .copied()
    }
}

pub(super) fn raw_domain_to_def(raw: &RawDomain) -> DomainDef {
    DomainDef {
        id: trimmed(&raw.id),
        def_key: trimmed(&raw.def_key),
        def_name: trimmed(&raw.def_name),
        apply_for: trimmed(&raw.apply_for),
        len: value_to_string(&raw.len),
        scale: value_to_string(&raw.scale),
    }
}

pub(super) fn raw_mapping_to_def(raw: &RawDataTypeMap) -> DataTypeMappingDef {
    let engine_types = raw
        .engine_types
        .iter()
        .map(|(key, value)| (key.clone(), value_to_string(value)))
        .collect();
    DataTypeMappingDef {
        id: trimmed(&raw.id),
        def_key: trimmed(&raw.def_key),
        def_name: trimmed(&raw.def_name),
        engine_types,
    }
}

pub(super) fn raw_dict_to_def(raw: &RawDict) -> DictDef {
    DictDef {
        id: trimmed(&raw.id),
        def_key: trimmed(&raw.def_key),
        def_name: trimmed(&raw.def_name),
        intro: trimmed(&raw.intro),
        items: raw
            .items
            .iter()
            .map(|item| DictItemDef {
                id: trimmed(&item.id),
                def_key: trimmed(&item.def_key),
                def_name: trimmed(&item.def_name),
                parent_key: trimmed(&item.parent_key),
                sort: value_to_string(&item.sort),
                intro: trimmed(&item.intro),
                enabled: item.enabled,
                attr1: value_to_string(&item.attr1),
                attr2: value_to_string(&item.attr2),
                attr3: value_to_string(&item.attr3),
            })
            .collect(),
    }
}

pub(super) fn raw_views_to_defs(raw: &RawModel, entity_keys: &[String]) -> Vec<ViewDef> {
    let mut entity_by_id: HashMap<&str, usize> = HashMap::new();
    for (index, entity) in raw.entities.iter().enumerate() {
        if !entity.id.trim().is_empty() {
            entity_by_id.insert(entity.id.trim(), index);
        }
    }
    raw.views
        .iter()
        .map(|view| ViewDef {
            id: trimmed(&view.id),
            def_key: trimmed(&view.def_key),
            def_name: trimmed(&view.def_name),
            comment: trimmed(&view.comment),
            fields: view
                .fields
                .iter()
                .map(|field| {
                    let entity_index = entity_by_id.get(field.ref_entity.trim()).copied();
                    let ref_entity = entity_index
                        .map(|index| entity_keys[index].clone())
                        .unwrap_or_else(|| trimmed(&field.ref_entity));
                    let ref_entity_field = entity_index
                        .and_then(|index| {
                            raw.entities[index]
                                .fields
                                .iter()
                                .find(|f| f.id.trim() == field.ref_entity_field.trim())
                                .map(|f| trimmed(&f.def_key))
                        })
                        .filter(|key| !key.is_empty())
                        .unwrap_or_else(|| trimmed(&field.ref_entity_field));
                    ViewFieldDef {
                        id: trimmed(&field.id),
                        def_key: trimmed(&field.def_key),
                        def_name: trimmed(&field.def_name),
                        comment: trimmed(&field.comment),
                        data_type: trimmed(&field.data_type),
                        length: value_to_string(&field.len),
                        scale: value_to_string(&field.scale),
                        primary_key: field.primary_key,
                        not_null: field.not_null,
                        auto_increment: field.auto_increment,
                        default_value: value_to_string(&field.default_value),
                        ref_entity,
                        ref_entity_field,
                    }
                })
                .collect(),
        })
        .collect()
}

pub(super) fn value_to_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

pub(super) fn trimmed(value: &str) -> String {
    value.trim().to_string()
}

pub(super) fn unique_id(
    base: &str,
    fallback: impl FnOnce() -> String,
    used: &mut HashSet<String>,
) -> String {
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
    build_model_with_state_inner(source, source_file, database_specs, schema_overrides, None)
}

/// Build a model including persisted project-level model data overrides
/// (dictionaries, domains, basic data types and views).
pub fn build_model_with_state(
    source: &str,
    source_file: &str,
    database_specs: Option<&[DatabaseSpec]>,
    schema_overrides: Option<&SchemaOverrides>,
    data_overrides: Option<&ProjectDataOverrides>,
) -> Result<ModelData, String> {
    build_model_with_state_inner(
        source,
        source_file,
        database_specs,
        schema_overrides,
        data_overrides,
    )
}

pub(super) fn build_model_with_state_inner(
    source: &str,
    source_file: &str,
    database_specs: Option<&[DatabaseSpec]>,
    schema_overrides: Option<&SchemaOverrides>,
    data_overrides: Option<&ProjectDataOverrides>,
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

    let effective_data = data_overrides.cloned().unwrap_or_default();
    let effective_domains: Vec<DomainDef> = match &effective_data.domains {
        Some(domains) => domains.clone(),
        None => raw.domains.iter().map(raw_domain_to_def).collect(),
    };
    let effective_mappings: Vec<DataTypeMappingDef> = match &effective_data.data_types {
        Some(mappings) => mappings.clone(),
        None => raw
            .data_type_mapping
            .mappings
            .iter()
            .map(raw_mapping_to_def)
            .collect(),
    };
    let effective_dicts: Vec<DictDef> = match &effective_data.dicts {
        Some(dicts) => dicts.clone(),
        None => raw.dicts.iter().map(raw_dict_to_def).collect(),
    };
    let effective_views: Vec<ViewDef> = match &effective_data.views {
        Some(views) => views.clone(),
        None => raw_views_to_defs(&raw, &entity_keys),
    };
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
        let relation = Relation {
            id: id.to_string(),
            relation: trimmed(&spec.relation),
            diagram: default_diagram_name(&spec.diagram),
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
        let type_ctx = TypeContext::new(&effective_domains, &effective_mappings, &spec.db_type_id);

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
                        &effective_dicts,
                    ));
                }
            }
            if let Some(extra_tables) = added_by_group.get(&group.id) {
                for extra in extra_tables {
                    tables.push(build_added_table(extra, group, &type_ctx, &effective_dicts));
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
        domain_count: effective_domains.len(),
        dict_count: effective_dicts.len(),
        view_count: effective_views.len(),
        index_count: index_total,
        relation_count: relations.len(),
    };

    let type_supports: Vec<TypeSupportDef> = raw
        .profile
        .data_type_supports
        .iter()
        .filter(|t| !t.def_key.trim().is_empty() && !t.id.trim().is_empty())
        .map(|t| TypeSupportDef {
            id: trimmed(&t.id),
            def_key: trimmed(&t.def_key),
        })
        .collect();

    Ok(ModelData {
        project,
        databases,
        schema_overrides: effective_overrides,
        project_data: effective_data,
        dictionaries: effective_dicts,
        domains: effective_domains,
        data_types: effective_mappings,
        views: effective_views,
        type_supports,
        type_support_ids,
    })
}

pub(super) fn effective_table_key(original_key: &str, spec: Option<&TableOverrideSpec>) -> String {
    spec.and_then(|spec| spec.key.as_deref())
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| original_key.to_string())
}

pub(super) fn effective_table_name(
    spec: Option<&TableOverrideSpec>,
    original_name: &str,
) -> String {
    spec.and_then(|spec| spec.name.as_deref())
        .map(trimmed)
        .unwrap_or_else(|| original_name.to_string())
}

pub(super) fn field_is_deleted(spec: Option<&TableOverrideSpec>, original_key: &str) -> bool {
    spec.is_some_and(|spec| {
        spec.deleted_fields
            .iter()
            .any(|key| key.trim() == original_key)
    })
}

pub(super) fn field_override_for<'a>(
    spec: Option<&'a TableOverrideSpec>,
    original_key: &str,
) -> Option<&'a FieldOverrideSpec> {
    spec?
        .field_overrides
        .iter()
        .find(|field| field.original_key.trim() == original_key)
}

pub(super) fn effective_field_key(spec: Option<&TableOverrideSpec>, original_key: &str) -> String {
    field_override_for(spec, original_key)
        .map(|field| field.key.trim())
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| original_key.to_string())
}

pub(super) fn default_diagram_name(raw: &str) -> String {
    let name = raw.trim();
    if name.is_empty() {
        "默认关系图".to_string()
    } else {
        name.to_string()
    }
}

pub(super) fn build_effective_table_maps(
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
        let mut fields = HashSet::new();
        for raw_field in &entity.fields {
            let raw_field_key = trimmed(&raw_field.def_key);
            if field_is_deleted(spec, &raw_field_key) {
                continue;
            }
            fields.insert(effective_field_key(spec, &raw_field_key));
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

pub(super) fn find_dict<'a>(dicts: &'a [DictDef], reference: &str) -> Option<&'a DictDef> {
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    dicts
        .iter()
        .find(|dict| dict.id.trim() == reference)
        .or_else(|| dicts.iter().find(|dict| dict.def_key.trim() == reference))
}

pub(super) fn mapped_domain_type(
    domain: &DomainDef,
    type_ctx: &TypeContext<'_>,
) -> (String, String, String) {
    let apply_for = domain.apply_for.trim();
    let mapping = type_ctx
        .mappings_by_id
        .get(apply_for)
        .or_else(|| type_ctx.mappings_by_key.get(apply_for));
    let base_type = match mapping {
        Some(mapping) => {
            let mapped = if type_ctx.db_type_id.is_empty() {
                String::new()
            } else {
                mapping
                    .engine_types
                    .get(type_ctx.db_type_id)
                    .cloned()
                    .unwrap_or_default()
            };
            if mapped.is_empty() {
                mapping.def_name.clone()
            } else {
                mapped
            }
        }
        None => String::new(),
    };
    (base_type, domain.len.clone(), domain.scale.clone())
}

pub(super) fn build_added_field(
    spec: &AddedFieldSpec,
    type_ctx: &TypeContext<'_>,
    dicts: &[DictDef],
) -> Field {
    let mut base_type = trimmed(&spec.data_type);
    let mut type_origin = if base_type.is_empty() {
        "unknown".to_string()
    } else {
        "explicit".to_string()
    };
    let mut length = trimmed(&spec.length);
    let mut scale = trimmed(&spec.scale);
    let mut domain_id = String::new();
    let mut domain_key = String::new();
    let mut domain_name = String::new();
    if let Some(domain) = type_ctx.find_domain(&spec.domain) {
        domain_id = trimmed(&domain.id);
        domain_key = trimmed(&domain.def_key);
        domain_name = trimmed(&domain.def_name);
        if base_type.is_empty() {
            let (mapped_type, mapped_len, mapped_scale) = mapped_domain_type(domain, type_ctx);
            if !mapped_type.is_empty() {
                base_type = mapped_type;
                type_origin = "domain".to_string();
            }
            if length.is_empty() {
                length = mapped_len;
            }
            if scale.is_empty() {
                scale = mapped_scale;
            }
        }
    }
    let dict = find_dict(dicts, &spec.dict);
    Field {
        id: trimmed(&spec.id),
        key: trimmed(&spec.key),
        name: trimmed(&spec.name),
        comment: trimmed(&spec.comment),
        display_type: format_data_type(&base_type, &length, &scale),
        type_origin,
        base_type,
        length,
        scale,
        domain_id,
        domain_key,
        domain_name,
        dict_id: dict.map(|d| trimmed(&d.id)).unwrap_or_default(),
        dict_key: dict.map(|d| trimmed(&d.def_key)).unwrap_or_default(),
        dict_name: dict.map(|d| trimmed(&d.def_name)).unwrap_or_default(),
        primary_key: spec.primary_key,
        not_null: spec.not_null,
        auto_increment: spec.auto_increment,
        default_value: trimmed(&spec.default_value),
    }
}

pub(super) fn apply_field_override(field: &mut Field, spec: &FieldOverrideSpec) {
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

pub(super) fn build_added_table(
    spec: &AddedTableSpec,
    group: &GroupPlan,
    type_ctx: &TypeContext<'_>,
    dicts: &[DictDef],
) -> Table {
    let fields: Vec<Field> = spec
        .fields
        .iter()
        .filter(|field| !field.key.trim().is_empty())
        .map(|field| build_added_field(field, type_ctx, dicts))
        .collect();
    let primary_key_count = fields.iter().filter(|field| field.primary_key).count();
    let defined_fields: HashSet<String> = fields
        .iter()
        .map(|field| field.key.trim().to_lowercase())
        .collect();
    let indexes: Vec<Index> = spec
        .indexes
        .iter()
        .filter(|index| !index.key.trim().is_empty())
        .map(|index| Index {
            key: trimmed(&index.key),
            caption: trimmed(&index.caption),
            unique: index.unique,
            comment: trimmed(&index.comment),
            fields: normalize_index_fields(&index.fields)
                .into_iter()
                .filter(|field| defined_fields.contains(&field.key.trim().to_lowercase()))
                .collect(),
        })
        .collect();
    let properties = spec
        .properties
        .iter()
        .filter(|item| !item.key.trim().is_empty())
        .map(|item| Property {
            key: item.key.trim().to_string(),
            value: item.value.clone(),
        })
        .collect();
    Table {
        id: spec.id.clone(),
        key: trimmed(&spec.key),
        name: trimmed(&spec.name),
        comment: trimmed(&spec.comment),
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

pub(super) fn engine_definition_by_support(support_key: &str) -> Option<&'static EngineDefinition> {
    let normalized = support_key.trim();
    if normalized.is_empty() {
        return None;
    }
    ENGINE_DEFINITIONS.iter().find(|definition| {
        definition.support_key.eq_ignore_ascii_case(normalized)
            || definition.key.eq_ignore_ascii_case(normalized)
    })
}

/// Derive the initial database list from the raw `dbConn` / `dbConns` entries.
pub(super) fn default_database_specs(raw: &RawModel) -> Vec<DatabaseSpec> {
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

pub(super) fn property(conn: &RawDbConn, key: &str) -> String {
    conn.properties
        .get(key)
        .map(value_to_string)
        .unwrap_or_default()
}

pub(super) fn entity_key(entity: &RawEntity, index: usize) -> String {
    if !entity.def_key.trim().is_empty() {
        trimmed(&entity.def_key)
    } else if !entity.id.trim().is_empty() {
        trimmed(&entity.id)
    } else {
        format!("table_{}", index + 1)
    }
}

pub(super) fn build_group_plans(raw: &RawModel) -> Vec<GroupPlan> {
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

pub(super) fn build_table(
    entity: &RawEntity,
    original_key: &str,
    group: &GroupPlan,
    type_ctx: &TypeContext<'_>,
    override_spec: Option<&TableOverrideSpec>,
    dicts: &[DictDef],
) -> Table {
    let mut fields = Vec::new();
    let mut effective_field_keys: HashMap<String, String> = HashMap::new();
    for raw_field in &entity.fields {
        let raw_field_key = trimmed(&raw_field.def_key);
        if field_is_deleted(override_spec, &raw_field_key) {
            continue;
        }
        let field_override = field_override_for(override_spec, &raw_field_key);
        let raw_domain = raw_field.domain.as_deref().unwrap_or("").trim();
        let raw_dict = raw_field.ref_dict.trim();
        let domain_ref = field_override
            .and_then(|spec| spec.domain.as_deref())
            .map(str::trim)
            .unwrap_or(raw_domain);
        let dict_ref = field_override
            .and_then(|spec| spec.dict.as_deref())
            .map(str::trim)
            .unwrap_or(raw_dict);
        let force_domain_type = field_override
            .and_then(|spec| spec.domain.as_deref())
            .is_some_and(|domain| !domain.trim().is_empty())
            && field_override
                .and_then(|spec| spec.data_type.as_deref())
                .is_none();
        let mut field = resolve_field(
            raw_field,
            type_ctx,
            domain_ref,
            dict_ref,
            dicts,
            force_domain_type,
        );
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
            fields.push(build_added_field(added, type_ctx, dicts));
        }
    }
    let defined_field_keys: HashSet<String> = fields
        .iter()
        .map(|field| field.key.to_lowercase())
        .collect();
    let primary_key_count = fields.iter().filter(|f| f.primary_key).count();

    let field_keys: HashMap<&str, &str> = entity
        .fields
        .iter()
        .filter(|f| !f.id.trim().is_empty())
        .map(|f| (f.id.trim(), f.def_key.trim()))
        .collect();

    let base_indexes: Vec<(String, Index)> = entity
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
                        order: normalize_index_order(&raw_field.asc_or_desc),
                    }
                })
                .collect();
            (
                index_key.clone(),
                Index {
                    key: index_key,
                    caption,
                    unique: raw_index.unique,
                    comment: trimmed(&raw_index.comment),
                    fields: index_fields,
                },
            )
        })
        .collect();

    let deleted_indexes: HashSet<String> = override_spec
        .map(|spec| {
            spec.deleted_indexes
                .iter()
                .map(|key| key.trim().to_lowercase())
                .filter(|key| !key.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut indexes: Vec<Index> = Vec::new();
    for (original_index_key, base_index) in base_indexes {
        if deleted_indexes.contains(&original_index_key.to_lowercase()) {
            continue;
        }
        let replacement = override_spec.and_then(|spec| {
            spec.index_overrides.iter().find(|item| {
                item.original_key
                    .trim()
                    .eq_ignore_ascii_case(original_index_key.trim())
            })
        });
        if let Some(spec) = replacement {
            indexes.push(Index {
                key: trimmed(&spec.key),
                caption: trimmed(&spec.caption),
                unique: spec.unique,
                comment: trimmed(&spec.comment),
                fields: normalize_index_fields(&spec.fields),
            });
        } else {
            indexes.push(base_index);
        }
    }
    if let Some(spec) = override_spec {
        for added in &spec.added_indexes {
            if added.key.trim().is_empty() {
                continue;
            }
            indexes.push(Index {
                key: trimmed(&added.key),
                caption: trimmed(&added.caption),
                unique: added.unique,
                comment: trimmed(&added.comment),
                fields: normalize_index_fields(&added.fields),
            });
        }
    }
    for index in indexes.iter_mut() {
        index
            .fields
            .retain(|field| defined_field_keys.contains(&field.key.trim().to_lowercase()));
    }

    let properties = match override_spec.and_then(|spec| spec.properties.as_ref()) {
        Some(list) => list
            .iter()
            .filter(|item| !item.key.trim().is_empty())
            .map(|item| Property {
                key: item.key.trim().to_string(),
                value: item.value.clone(),
            })
            .collect(),
        None => {
            let mut all_properties = BTreeMap::new();
            collect_properties(&entity.properties, "", &mut all_properties);
            collect_properties(&entity.env, "env", &mut all_properties);
            all_properties
                .into_iter()
                .map(|(key, value)| Property { key, value })
                .collect()
        }
    };

    let comment = override_spec
        .and_then(|spec| spec.comment.as_deref())
        .map(str::trim)
        .map(str::to_string)
        .unwrap_or_else(|| trimmed(&entity.comment));

    Table {
        id: trimmed(&entity.id),
        key: effective_table_key(original_key, override_spec),
        name: effective_table_name(override_spec, &trimmed(&entity.def_name)),
        comment,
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

pub(super) fn normalize_index_order(raw: &str) -> String {
    if raw.trim().eq_ignore_ascii_case("D") {
        "D".to_string()
    } else {
        "A".to_string()
    }
}

pub(super) fn normalize_index_fields(fields: &[IndexField]) -> Vec<IndexField> {
    fields
        .iter()
        .filter(|field| !field.key.trim().is_empty())
        .map(|field| IndexField {
            key: field.key.trim().to_string(),
            order: normalize_index_order(&field.order),
        })
        .collect()
}

pub(super) fn resolve_field(
    field: &RawField,
    type_ctx: &TypeContext<'_>,
    domain_ref: &str,
    dict_ref: &str,
    dicts: &[DictDef],
    force_domain_type: bool,
) -> Field {
    let domain = type_ctx.find_domain(domain_ref);
    let domain_id = domain
        .map(|d| trimmed(&d.id))
        .unwrap_or_else(|| trimmed(domain_ref));
    let domain_key = domain.map(|d| trimmed(&d.def_key)).unwrap_or_default();
    let domain_name = domain.map(|d| trimmed(&d.def_name)).unwrap_or_default();

    let raw_type = field.data_type.trim();
    let mut base_type = String::new();
    let mut type_origin = "unknown";

    if !raw_type.is_empty() && !force_domain_type {
        base_type = raw_type.to_string();
        type_origin = "explicit";
    } else {
        if let Some(domain) = domain {
            let (mapped, _, _) = mapped_domain_type(domain, type_ctx);
            if !mapped.is_empty() {
                base_type = mapped;
                type_origin = "domain";
            }
        }
        if base_type.is_empty() && !raw_type.is_empty() {
            base_type = raw_type.to_string();
            type_origin = "explicit";
        }
    }

    let mut length = value_to_string(&field.len);
    if length.is_empty() {
        length = domain.map(|d| d.len.clone()).unwrap_or_default();
    }
    let mut scale = value_to_string(&field.scale);
    if scale.is_empty() {
        scale = domain.map(|d| d.scale.clone()).unwrap_or_default();
    }

    let dict = find_dict(dicts, dict_ref);
    let dict_id = dict
        .map(|d| trimmed(&d.id))
        .unwrap_or_else(|| trimmed(dict_ref));
    let dict_key = dict.map(|d| trimmed(&d.def_key)).unwrap_or_default();
    let dict_name = dict.map(|d| trimmed(&d.def_name)).unwrap_or_default();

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
        domain_id,
        domain_key,
        domain_name,
        dict_id,
        dict_key,
        dict_name,
        primary_key: field.primary_key,
        not_null: field.not_null,
        auto_increment: field.auto_increment,
        default_value: value_to_string(&field.default_value),
    }
}

pub(super) fn format_data_type(base_type: &str, length: &str, scale: &str) -> String {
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

pub(super) fn collect_properties(value: &Value, prefix: &str, out: &mut BTreeMap<String, String>) {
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

pub(super) struct EntityLookup {
    key: String,
    name: String,
    field_keys: HashMap<String, String>,
}

pub(super) fn build_relations(raw: &RawModel, entity_keys: &[String]) -> Vec<Relation> {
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

pub(super) fn port_field_key(port: &RawPort, lookup: &EntityLookup) -> String {
    let field_id = port.port.split('%').next().unwrap_or("").trim();
    lookup.field_keys.get(field_id).cloned().unwrap_or_default()
}

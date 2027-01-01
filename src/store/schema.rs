//! Schema editing: databases, groups, tables, fields, relations and indexes.

use super::*;

impl ProjectStore {
    /// Add a logical database to a project (name-only convenience wrapper).
    #[cfg(test)]
    pub fn add_database(
        &self,
        project_id: &str,
        name: &str,
    ) -> Result<ProjectView, DatabaseEditError> {
        self.add_database_with_info(
            project_id,
            &DatabaseInfoUpdate {
                name: name.to_string(),
                engine_key: None,
                host: None,
                port: None,
                database: None,
                driver: None,
            },
        )
    }

    /// Add a database with the same fields as database info editing: name,
    /// engine, host, port, database name and JDBC driver.
    pub fn add_database_with_info(
        &self,
        project_id: &str,
        update: &DatabaseInfoUpdate,
    ) -> Result<ProjectView, DatabaseEditError> {
        let clean_name =
            normalize_database_name(&update.name).map_err(DatabaseEditError::Invalid)?;
        let requested_key = update
            .engine_key
            .as_deref()
            .map(|key| key.trim().to_ascii_lowercase())
            .filter(|key| !key.is_empty());
        let (engine, engine_key, support_key, default_driver, is_generic) =
            match requested_key.as_deref() {
                None => (
                    "逻辑模型".to_string(),
                    "generic".to_string(),
                    "GENERIC",
                    "",
                    true,
                ),
                Some(key) => {
                    let Some(definition) = engine_definition(key) else {
                        return Err(DatabaseEditError::Invalid(format!(
                            "不支持的数据库引擎：{key}"
                        )));
                    };
                    (
                        definition.label.to_string(),
                        definition.key.to_string(),
                        definition.support_key,
                        definition.default_driver,
                        definition.key == "generic",
                    )
                }
            };
        let (host, port, database, driver) = if is_generic {
            (String::new(), None, String::new(), String::new())
        } else {
            let host = normalize_limited_text(
                update.host.as_deref().unwrap_or(""),
                "主机地址",
                MAX_HOST_CHARS,
            )
            .map_err(DatabaseEditError::Invalid)?;
            let port = update.port.flatten();
            let database = normalize_limited_text(
                update.database.as_deref().unwrap_or(""),
                "数据库名",
                MAX_DB_NAME_CHARS,
            )
            .map_err(DatabaseEditError::Invalid)?;
            let driver = match update.driver.as_deref() {
                Some(raw) => normalize_limited_text(raw, "JDBC 驱动", MAX_DRIVER_CHARS)
                    .map_err(DatabaseEditError::Invalid)?,
                None => default_driver.to_string(),
            };
            (host, port, database, driver)
        };
        let endpoint = if host.is_empty() {
            String::new()
        } else {
            match port {
                Some(port) => format!("{host}:{port}"),
                None => host.clone(),
            }
        };

        let _mutation = self.lock_mutations().map_err(DatabaseEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(DatabaseEditError::ProjectNotFound);
        };

        let current = &projects[position];
        let mut specs = current.model.database_specs();
        ensure_unique_database_name(&specs, &clean_name, None)
            .map_err(DatabaseEditError::Invalid)?;

        let now_ms = unix_ms();
        let new_id = self.generate_database_id(&specs, now_ms);
        let db_type_id = support_type_id(&current.model, support_key);
        specs.push(DatabaseSpec {
            id: new_id,
            name: clean_name,
            engine,
            engine_key,
            driver,
            host,
            port,
            database,
            endpoint,
            db_type_id,
        });

        let mut overrides = current.model.schema_overrides.clone();
        if current.model.project.group_count == 0 {
            let used_ids: HashSet<String> = overrides
                .added_groups
                .iter()
                .map(|group| group.id.trim().to_string())
                .filter(|id| !id.is_empty())
                .collect();
            let group_id = loop {
                let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
                let candidate = format!("grp-{now_ms:x}-{counter:x}");
                if !used_ids.contains(&candidate) {
                    break candidate;
                }
            };
            overrides.added_groups.push(AddedGroupSpec {
                id: group_id,
                name: "默认分组".to_string(),
            });
        }
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)?;
        drop(projects);
        self.commit_database_change(rebuilt)
    }

    /// Rename an existing database (the only editable database attribute).
    pub fn update_database(
        &self,
        project_id: &str,
        database_id: &str,
        name: &str,
    ) -> Result<ProjectView, DatabaseEditError> {
        let clean_name = normalize_database_name(name).map_err(DatabaseEditError::Invalid)?;
        let _mutation = self.lock_mutations().map_err(DatabaseEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(DatabaseEditError::ProjectNotFound);
        };

        let current = &projects[position];
        let mut specs = current.model.database_specs();
        let Some(index) = specs.iter().position(|db| db.id == database_id) else {
            return Err(DatabaseEditError::DatabaseNotFound);
        };
        ensure_unique_database_name(&specs, &clean_name, Some(database_id))
            .map_err(DatabaseEditError::Invalid)?;
        if specs[index].name == clean_name {
            return Ok(current.clone());
        }

        specs[index].name = clean_name;
        let rebuilt = rebuild_project_with_databases(current, &specs)?;
        drop(projects);
        self.commit_database_change(rebuilt)
    }

    /// Update full database information from the database overview page:
    /// display name, engine, host, port, database name and JDBC driver.
    pub fn update_database_info(
        &self,
        project_id: &str,
        database_id: &str,
        update: &DatabaseInfoUpdate,
    ) -> Result<ProjectView, DatabaseEditError> {
        let clean_name =
            normalize_database_name(&update.name).map_err(DatabaseEditError::Invalid)?;
        let _mutation = self.lock_mutations().map_err(DatabaseEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(DatabaseEditError::ProjectNotFound);
        };

        let current = &projects[position];
        let mut specs = current.model.database_specs();
        let Some(index) = specs.iter().position(|db| db.id == database_id) else {
            return Err(DatabaseEditError::DatabaseNotFound);
        };
        ensure_unique_database_name(&specs, &clean_name, Some(database_id))
            .map_err(DatabaseEditError::Invalid)?;
        let current_spec = specs[index].clone();
        let current_key_lower = current_spec.engine_key.trim().to_ascii_lowercase();
        let requested_key = update
            .engine_key
            .as_deref()
            .map(|key| key.trim().to_ascii_lowercase());

        let (next_engine, next_engine_key, next_type_id, default_driver, is_generic) =
            match requested_key.as_deref() {
                None => (
                    current_spec.engine.clone(),
                    current_spec.engine_key.clone(),
                    current_spec.db_type_id.clone(),
                    current_spec.driver.clone(),
                    current_key_lower == "generic",
                ),
                Some(key) if key == current_key_lower => (
                    current_spec.engine.clone(),
                    current_spec.engine_key.clone(),
                    current_spec.db_type_id.clone(),
                    current_spec.driver.clone(),
                    key == "generic",
                ),
                Some(key) => {
                    let Some(definition) = engine_definition(key) else {
                        return Err(DatabaseEditError::Invalid(format!(
                            "不支持的数据库引擎：{key}"
                        )));
                    };
                    (
                        definition.label.to_string(),
                        definition.key.to_string(),
                        support_type_id(&current.model, definition.support_key),
                        definition.default_driver.to_string(),
                        definition.key == "generic",
                    )
                }
            };
        let engine_changed = next_engine_key != current_spec.engine_key;

        let (next_host, next_port, next_database, next_driver) = if is_generic {
            // Logical databases are deliberately not bound to a connection.
            (String::new(), None, String::new(), String::new())
        } else {
            let host = match update.host.as_deref() {
                Some(raw) => normalize_limited_text(raw, "主机地址", MAX_HOST_CHARS)
                    .map_err(DatabaseEditError::Invalid)?,
                None => current_spec.host.clone(),
            };
            let port = match update.port {
                Some(value) => value,
                None => current_spec.port,
            };
            let database = match update.database.as_deref() {
                Some(raw) => normalize_limited_text(raw, "数据库名", MAX_DB_NAME_CHARS)
                    .map_err(DatabaseEditError::Invalid)?,
                None => current_spec.database.clone(),
            };
            let driver = match update.driver.as_deref() {
                Some(raw) => normalize_limited_text(raw, "JDBC 驱动", MAX_DRIVER_CHARS)
                    .map_err(DatabaseEditError::Invalid)?,
                None => {
                    if engine_changed {
                        default_driver
                    } else {
                        current_spec.driver.clone()
                    }
                }
            };
            (host, port, database, driver)
        };

        let endpoint = if next_host.is_empty() {
            String::new()
        } else {
            match next_port {
                Some(port) => format!("{next_host}:{port}"),
                None => next_host.clone(),
            }
        };
        let next_spec = DatabaseSpec {
            id: current_spec.id.clone(),
            name: clean_name,
            engine: next_engine,
            engine_key: next_engine_key,
            driver: next_driver,
            host: next_host,
            port: next_port,
            database: next_database,
            endpoint,
            db_type_id: next_type_id,
        };
        if next_spec == current_spec {
            return Ok(current.clone());
        }

        specs[index] = next_spec;
        let rebuilt = rebuild_project_with_databases(current, &specs)?;
        drop(projects);
        self.commit_database_change(rebuilt)
    }

    /// Add a custom (initially empty) table to the project schema.
    #[cfg(test)]
    pub fn add_table(
        &self,
        project_id: &str,
        key: &str,
        name: &str,
        group_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        self.add_table_with_details(
            project_id,
            &TableDetailsEdit {
                key: key.to_string(),
                name: name.to_string(),
                group_id: group_id.to_string(),
                comment: None,
                properties: None,
            },
        )
    }

    /// Create a table together with its comment and custom properties so the
    /// create endpoint accepts the same fields as the update endpoint.
    pub fn add_table_with_details(
        &self,
        project_id: &str,
        input: &TableDetailsEdit,
    ) -> Result<ProjectView, TableEditError> {
        let clean_key = normalize_table_key(&input.key).map_err(TableEditError::Invalid)?;
        let clean_name = normalize_table_name(&input.name).map_err(TableEditError::Invalid)?;
        let clean_comment = match &input.comment {
            Some(raw) => normalize_limited_text(raw, "表注释", MAX_FIELD_COMMENT_CHARS)
                .map_err(TableEditError::Invalid)?,
            None => String::new(),
        };
        let clean_properties = match &input.properties {
            Some(list) => normalize_properties(list).map_err(TableEditError::Invalid)?,
            None => Vec::new(),
        };
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];

        // Groups and tables are identical across all databases of a project;
        // read them from the first database (or the schema itself when the
        // project currently has zero databases).
        let groups: SchemaGroups = current
            .model
            .databases
            .first()
            .map(|db| {
                db.detail
                    .groups
                    .iter()
                    .map(|group| {
                        (
                            group.id.clone(),
                            group.name.clone(),
                            group
                                .tables
                                .iter()
                                .map(|table| (table.key.clone(), table.id.clone()))
                                .collect(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        let existing = groups
            .iter()
            .flat_map(|(_, _, tables)| tables.iter())
            .find(|(table_key, _)| table_keys_match(table_key, &clean_key));
        if let Some((table_key, _)) = existing {
            return Err(TableEditError::Invalid(format!(
                "已存在同名数据表「{table_key}」，请换一个名称。"
            )));
        }
        let requested_group = input.group_id.trim();
        let effective_group_id = if groups.is_empty() {
            String::new()
        } else if requested_group.is_empty() {
            groups[0].0.clone()
        } else if groups.iter().any(|(id, _, _)| id == requested_group) {
            requested_group.to_string()
        } else {
            return Err(TableEditError::Invalid("所属分组不存在。".to_string()));
        };

        let now_ms = unix_ms();
        let used_ids: HashSet<String> = groups
            .iter()
            .flat_map(|(_, _, tables)| tables.iter().map(|(_, id)| id.clone()))
            .collect();
        let new_id = loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("tbl-{now_ms:x}-{counter:x}");
            if !used_ids.contains(&candidate) {
                break candidate;
            }
        };

        let mut overrides = current.model.schema_overrides.clone();
        overrides.added_tables.push(AddedTableSpec {
            id: new_id,
            key: clean_key,
            name: clean_name,
            comment: clean_comment,
            group_id: effective_group_id,
            fields: Vec::new(),
            indexes: Vec::new(),
            properties: clean_properties,
        });
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Delete a table from the project schema.  Original tables are hidden via
    /// overrides; custom tables are removed from the added list.
    pub fn remove_table(
        &self,
        project_id: &str,
        table_key: &str,
    ) -> Result<ProjectView, TableEditError> {
        let requested_key = table_key.trim().to_string();
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let target_key = resolve_table_key(&current.model, &requested_key)
            .ok_or(TableEditError::TableNotFound)?;

        let mut overrides = current.model.schema_overrides.clone();
        if let Some(index) = overrides
            .added_tables
            .iter()
            .position(|table| table_keys_match(&table.key, &target_key))
        {
            overrides.added_tables.remove(index);
        } else {
            let mut original_key = target_key.clone();
            if let Some(index) = overrides
                .table_overrides
                .iter()
                .position(|spec| table_keys_match(&override_table_key(spec), &target_key))
            {
                let removed = overrides.table_overrides.remove(index);
                original_key = removed.original_key.trim().to_string();
            }
            if !overrides
                .deleted_tables
                .iter()
                .any(|key| key == &original_key)
            {
                overrides.deleted_tables.push(original_key);
            }
        }
        overrides.relation_overrides.retain(|relation| {
            !table_keys_match(&relation.source_table, &target_key)
                && !table_keys_match(&relation.target_table, &target_key)
        });

        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Add a group to the project schema.  Groups are project-level and appear
    /// under every database of the project, even when initially empty.
    pub fn add_group(&self, project_id: &str, name: &str) -> Result<ProjectView, TableEditError> {
        let clean_name = normalize_group_name(name).map_err(TableEditError::Invalid)?;
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let groups = model_groups(&current.model);
        let duplicate_name = groups
            .iter()
            .map(|(_, group_name, _)| group_name.as_str())
            .chain(
                current
                    .model
                    .schema_overrides
                    .added_groups
                    .iter()
                    .map(|group| group.name.trim()),
            )
            .find(|group_name| group_name.eq_ignore_ascii_case(&clean_name));
        if let Some(existing) = duplicate_name {
            return Err(TableEditError::Invalid(format!(
                "已存在同名分组「{existing}」，请换一个名称。"
            )));
        }

        let mut used_ids: HashSet<String> = current
            .model
            .schema_overrides
            .added_groups
            .iter()
            .map(|group| group.id.trim().to_string())
            .filter(|id| !id.is_empty())
            .collect();
        for (group_id, _, _) in &groups {
            used_ids.insert(group_id.clone());
        }
        let now_ms = unix_ms();
        let new_id = loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("grp-{now_ms:x}-{counter:x}");
            if !used_ids.contains(&candidate) {
                break candidate;
            }
        };

        let mut overrides = current.model.schema_overrides.clone();
        overrides.added_groups.push(AddedGroupSpec {
            id: new_id,
            name: clean_name,
        });
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Rename a group (raw or custom).  Group ids stay unchanged so tables
    /// and moved-table overrides keep pointing at the same group.
    pub fn rename_group(
        &self,
        project_id: &str,
        group_id: &str,
        name: &str,
    ) -> Result<ProjectView, TableEditError> {
        let clean_name = normalize_group_name(name).map_err(TableEditError::Invalid)?;
        let target_id = group_id.trim().to_string();
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let groups = model_groups(&current.model);
        let Some((_, current_name, _)) = groups.iter().find(|(id, _, _)| id == &target_id) else {
            return Err(TableEditError::GroupNotFound);
        };
        if let Some((_, existing_name, _)) = groups
            .iter()
            .find(|(id, name, _)| id != &target_id && name.eq_ignore_ascii_case(&clean_name))
        {
            return Err(TableEditError::Invalid(format!(
                "已存在同名分组「{existing_name}」，请换一个名称。"
            )));
        }
        if current_name == &clean_name {
            return Ok(current.clone());
        }

        let mut overrides = current.model.schema_overrides.clone();
        if let Some(group) = overrides
            .added_groups
            .iter_mut()
            .find(|group| group.id.trim() == target_id)
        {
            group.name = clean_name;
            overrides
                .group_overrides
                .retain(|group| group.id.trim() != target_id);
        } else if let Some(spec) = overrides
            .group_overrides
            .iter_mut()
            .find(|group| group.id.trim() == target_id)
        {
            spec.name = clean_name;
        } else {
            overrides.group_overrides.push(GroupOverrideSpec {
                id: target_id,
                name: clean_name,
            });
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Edit a table's key, display name and group.  Works for both original
    /// tables (stored as an override) and custom tables.
    #[allow(dead_code)]
    pub fn update_table(
        &self,
        project_id: &str,
        table_key: &str,
        key: &str,
        name: &str,
        group_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        self.update_table_details(
            project_id,
            table_key,
            &TableDetailsEdit {
                key: key.to_string(),
                name: name.to_string(),
                group_id: group_id.to_string(),
                comment: None,
                properties: None,
            },
        )
    }

    /// Edit a table's key, display name, group and optionally comment and
    /// custom properties.
    pub fn update_table_details(
        &self,
        project_id: &str,
        table_key: &str,
        input: &TableDetailsEdit,
    ) -> Result<ProjectView, TableEditError> {
        let clean_key = normalize_table_key(&input.key).map_err(TableEditError::Invalid)?;
        let clean_name = normalize_table_name(&input.name).map_err(TableEditError::Invalid)?;
        let clean_comment = match &input.comment {
            Some(raw) => Some(
                normalize_limited_text(raw, "表注释", MAX_FIELD_COMMENT_CHARS)
                    .map_err(TableEditError::Invalid)?,
            ),
            None => None,
        };
        let clean_properties = match &input.properties {
            Some(list) => Some(normalize_properties(list).map_err(TableEditError::Invalid)?),
            None => None,
        };
        let requested_key = table_key.trim().to_string();
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let Some(target_key) = resolve_table_key(&current.model, &requested_key) else {
            return Err(TableEditError::TableNotFound);
        };
        let groups = model_groups(&current.model);
        let current_table = groups
            .iter()
            .flat_map(|(_, _, tables)| tables.iter())
            .find(|(key, _)| table_keys_match(key, &target_key));
        let Some((_, _)) = current_table else {
            return Err(TableEditError::TableNotFound);
        };
        if let Some((existing_key, _)) = groups
            .iter()
            .flat_map(|(_, _, tables)| tables.iter())
            .find(|(key, _)| {
                !table_keys_match(key, &target_key) && table_keys_match(key, &clean_key)
            })
        {
            return Err(TableEditError::Invalid(format!(
                "已存在同名数据表「{existing_key}」，请换一个名称。"
            )));
        }
        let current_group_id = groups
            .iter()
            .find(|(_, _, tables)| {
                tables
                    .iter()
                    .any(|(key, _)| table_keys_match(key, &target_key))
            })
            .map(|(group_id, _, _)| group_id.clone())
            .unwrap_or_default();
        let requested_group = input.group_id.trim();
        let effective_group_id = if groups.is_empty() {
            String::new()
        } else if requested_group.is_empty() {
            current_group_id
        } else if groups.iter().any(|(id, _, _)| id == requested_group) {
            requested_group.to_string()
        } else {
            return Err(TableEditError::Invalid("所属分组不存在。".to_string()));
        };

        let mut overrides = current.model.schema_overrides.clone();
        let renamed_to = clean_key.clone();
        if let Some(table) = overrides
            .added_tables
            .iter_mut()
            .find(|table| table_keys_match(&table.key, &target_key))
        {
            table.key = clean_key;
            table.name = clean_name;
            table.group_id = effective_group_id;
            if let Some(comment) = clean_comment {
                table.comment = comment;
            }
            if let Some(properties) = clean_properties {
                table.properties = properties;
            }
        } else if let Some(index) = find_table_override_index(&overrides, &target_key) {
            let spec = &mut overrides.table_overrides[index];
            spec.key = Some(clean_key);
            spec.name = Some(clean_name);
            spec.group_id = Some(effective_group_id);
            if let Some(comment) = clean_comment {
                spec.comment = Some(comment);
            }
            if let Some(properties) = clean_properties {
                spec.properties = Some(properties);
            }
        } else {
            overrides.table_overrides.push(TableOverrideSpec {
                original_key: target_key.clone(),
                key: Some(clean_key),
                name: Some(clean_name),
                group_id: Some(effective_group_id),
                comment: clean_comment,
                properties: clean_properties,
                ..Default::default()
            });
        }
        if renamed_to != target_key {
            for relation in &mut overrides.relation_overrides {
                if table_keys_match(&relation.source_table, &target_key) {
                    relation.source_table = renamed_to.clone();
                }
                if table_keys_match(&relation.target_table, &target_key) {
                    relation.target_table = renamed_to.clone();
                }
            }
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Add a custom field to an existing table (original or custom).
    pub fn add_field(
        &self,
        project_id: &str,
        table_key: &str,
        input: &FieldEdit,
    ) -> Result<ProjectView, TableEditError> {
        let mut clean = normalize_field_edit(input).map_err(TableEditError::Invalid)?;
        let requested_table_key = table_key.trim().to_string();
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        validate_field_bindings(&current.model, &mut clean).map_err(TableEditError::Invalid)?;
        let Some(table_key) = resolve_table_key(&current.model, &requested_table_key) else {
            return Err(TableEditError::TableNotFound);
        };
        let Some(table) = find_model_table(&current.model, &table_key) else {
            return Err(TableEditError::TableNotFound);
        };
        if let Some(existing) = table
            .fields
            .iter()
            .find(|field| field.key.eq_ignore_ascii_case(&clean.key))
        {
            return Err(TableEditError::Invalid(format!(
                "已存在同名字段「{}」，请换一个名称。",
                existing.key
            )));
        }
        let used_ids = used_field_ids(&current.model);
        let now_ms = unix_ms();
        let new_id = loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("fld-{now_ms:x}-{counter:x}");
            if !used_ids.contains(&candidate) {
                break candidate;
            }
        };

        let mut overrides = current.model.schema_overrides.clone();
        if let Some(table_spec) = overrides
            .added_tables
            .iter_mut()
            .find(|table| table_keys_match(&table.key, &table_key))
        {
            table_spec.fields.push(clean.into_added(new_id));
        } else {
            let index = ensure_table_override_index(&mut overrides, &table_key);
            overrides.table_overrides[index]
                .added_fields
                .push(clean.into_added(new_id));
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Update a field's key, Chinese name, type, constraints, default value and
    /// comment.
    pub fn update_field(
        &self,
        project_id: &str,
        table_key: &str,
        field_key: &str,
        input: &FieldEdit,
    ) -> Result<ProjectView, TableEditError> {
        let mut clean = normalize_field_edit(input).map_err(TableEditError::Invalid)?;
        let requested_table_key = table_key.trim().to_string();
        let field_key = field_key.trim().to_string();
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        validate_field_bindings(&current.model, &mut clean).map_err(TableEditError::Invalid)?;
        let Some(table_key) = resolve_table_key(&current.model, &requested_table_key) else {
            return Err(TableEditError::TableNotFound);
        };
        let Some(table) = find_model_table(&current.model, &table_key) else {
            return Err(TableEditError::TableNotFound);
        };
        let Some(current_field) = table.fields.iter().find(|field| field.key == field_key) else {
            return Err(TableEditError::FieldNotFound);
        };
        if let Some(existing) = table
            .fields
            .iter()
            .find(|field| field.key != field_key && field.key.eq_ignore_ascii_case(&clean.key))
        {
            return Err(TableEditError::Invalid(format!(
                "已存在同名字段「{}」，请换一个名称。",
                existing.key
            )));
        }

        let mut overrides = current.model.schema_overrides.clone();
        let renamed_field_key = clean.key.clone();
        if let Some(table_spec) = overrides
            .added_tables
            .iter_mut()
            .find(|table| table_keys_match(&table.key, &table_key))
        {
            let Some(field_spec) = table_spec
                .fields
                .iter_mut()
                .find(|field| field.key == field_key)
            else {
                return Err(TableEditError::FieldNotFound);
            };
            clean.apply_to_added(field_spec, current_field);
        } else {
            let index = ensure_table_override_index(&mut overrides, &table_key);
            let spec = &mut overrides.table_overrides[index];
            if let Some(field_spec) = spec
                .added_fields
                .iter_mut()
                .find(|field| field.key == field_key)
            {
                clean.apply_to_added(field_spec, current_field);
            } else {
                let existing_index = spec
                    .field_overrides
                    .iter()
                    .position(|field| override_field_key(field) == field_key);
                let existing = existing_index.map(|i| spec.field_overrides[i].clone());
                let original_key = existing
                    .as_ref()
                    .map(|field| field.original_key.trim().to_string())
                    .filter(|key| !key.is_empty())
                    .unwrap_or_else(|| field_key.clone());
                let next_override =
                    clean.into_override(original_key, existing.as_ref(), current_field);
                if let Some(i) = existing_index {
                    spec.field_overrides[i] = next_override;
                } else {
                    spec.field_overrides.push(next_override);
                }
            }
        }
        if renamed_field_key != field_key {
            rename_field_in_indexes(&mut overrides, &table_key, &field_key, &renamed_field_key);
            for relation in &mut overrides.relation_overrides {
                if table_keys_match(&relation.source_table, &table_key)
                    && relation.source_field.trim() == field_key
                {
                    relation.source_field = renamed_field_key.clone();
                }
                if table_keys_match(&relation.target_table, &table_key)
                    && relation.target_field.trim() == field_key
                {
                    relation.target_field = renamed_field_key.clone();
                }
            }
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Delete a field from a table.  Original fields are hidden via overrides;
    /// custom fields are removed from their added list.
    pub fn remove_field(
        &self,
        project_id: &str,
        table_key: &str,
        field_key: &str,
    ) -> Result<ProjectView, TableEditError> {
        let requested_table_key = table_key.trim().to_string();
        let field_key = field_key.trim().to_string();
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let Some(table_key) = resolve_table_key(&current.model, &requested_table_key) else {
            return Err(TableEditError::TableNotFound);
        };
        let Some(table) = find_model_table(&current.model, &table_key) else {
            return Err(TableEditError::TableNotFound);
        };
        if !table.fields.iter().any(|field| field.key == field_key) {
            return Err(TableEditError::FieldNotFound);
        }

        let mut overrides = current.model.schema_overrides.clone();
        if let Some(table_spec) = overrides
            .added_tables
            .iter_mut()
            .find(|table| table_keys_match(&table.key, &table_key))
        {
            let Some(index) = table_spec
                .fields
                .iter()
                .position(|field| field.key == field_key)
            else {
                return Err(TableEditError::FieldNotFound);
            };
            table_spec.fields.remove(index);
        } else {
            let index = ensure_table_override_index(&mut overrides, &table_key);
            let spec = &mut overrides.table_overrides[index];
            if let Some(index) = spec
                .added_fields
                .iter()
                .position(|field| field.key == field_key)
            {
                spec.added_fields.remove(index);
            } else {
                let existing_index = spec
                    .field_overrides
                    .iter()
                    .position(|field| override_field_key(field) == field_key);
                let original_key = if let Some(index) = existing_index {
                    spec.field_overrides
                        .remove(index)
                        .original_key
                        .trim()
                        .to_string()
                } else {
                    field_key.clone()
                };
                if !spec
                    .deleted_fields
                    .iter()
                    .any(|key| key.trim() == original_key)
                {
                    spec.deleted_fields.push(original_key);
                }
            }
        }
        overrides.relation_overrides.retain(|relation| {
            !((table_keys_match(&relation.source_table, &table_key)
                && relation.source_field.trim() == field_key)
                || (table_keys_match(&relation.target_table, &table_key)
                    && relation.target_field.trim() == field_key))
        });
        remove_field_from_indexes(&mut overrides, &table_key, &field_key);
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Add a relation between two tables/fields in the project schema.
    pub fn add_relation(
        &self,
        project_id: &str,
        input: &RelationEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let clean =
            normalize_relation_edit(&current.model, input).map_err(TableEditError::Invalid)?;
        let mut used_ids: HashSet<String> = current
            .model
            .databases
            .first()
            .map(|db| {
                db.detail
                    .relations
                    .iter()
                    .map(|relation| relation.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        used_ids.extend(
            current
                .model
                .schema_overrides
                .relation_overrides
                .iter()
                .map(|relation| relation.id.trim().to_string()),
        );
        used_ids.extend(
            current
                .model
                .schema_overrides
                .deleted_relations
                .iter()
                .map(|id| id.trim().to_string()),
        );
        let now_ms = unix_ms();
        let new_id = loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("dbManer-rel-{now_ms:x}-{counter:x}");
            if !used_ids.contains(&candidate) {
                break candidate;
            }
        };

        let mut overrides = current.model.schema_overrides.clone();
        overrides.relation_overrides.push(RelationSpec {
            id: new_id,
            relation: clean.relation,
            diagram: clean.diagram,
            source_table: clean.source_table,
            source_field: clean.source_field,
            target_table: clean.target_table,
            target_field: clean.target_field,
        });
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Edit an existing relation (raw or custom).
    pub fn update_relation(
        &self,
        project_id: &str,
        relation_id: &str,
        input: &RelationEdit,
    ) -> Result<ProjectView, TableEditError> {
        let target_id = relation_id.trim().to_string();
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let exists = current.model.databases.first().is_some_and(|db| {
            db.detail
                .relations
                .iter()
                .any(|relation| relation.id == target_id)
        });
        if !exists {
            return Err(TableEditError::RelationNotFound);
        }
        let clean =
            normalize_relation_edit(&current.model, input).map_err(TableEditError::Invalid)?;
        let mut overrides = current.model.schema_overrides.clone();
        overrides
            .deleted_relations
            .retain(|id| id.trim() != target_id);
        if let Some(spec) = overrides
            .relation_overrides
            .iter_mut()
            .find(|relation| relation.id.trim() == target_id)
        {
            spec.relation = clean.relation;
            spec.diagram = clean.diagram;
            spec.source_table = clean.source_table;
            spec.source_field = clean.source_field;
            spec.target_table = clean.target_table;
            spec.target_field = clean.target_field;
        } else {
            overrides.relation_overrides.push(RelationSpec {
                id: target_id,
                relation: clean.relation,
                diagram: clean.diagram,
                source_table: clean.source_table,
                source_field: clean.source_field,
                target_table: clean.target_table,
                target_field: clean.target_field,
            });
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Delete a relation from the project schema.
    pub fn remove_relation(
        &self,
        project_id: &str,
        relation_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        let target_id = relation_id.trim().to_string();
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let exists = current.model.databases.first().is_some_and(|db| {
            db.detail
                .relations
                .iter()
                .any(|relation| relation.id == target_id)
        });
        if !exists {
            return Err(TableEditError::RelationNotFound);
        }
        let mut overrides = current.model.schema_overrides.clone();
        let removed_override = if let Some(index) = overrides
            .relation_overrides
            .iter()
            .position(|relation| relation.id.trim() == target_id)
        {
            overrides.relation_overrides.remove(index);
            true
        } else {
            false
        };
        if !(removed_override && target_id.starts_with("dbManer-rel-"))
            && !overrides
                .deleted_relations
                .iter()
                .any(|id| id.trim() == target_id)
        {
            overrides.deleted_relations.push(target_id);
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Remove a database from a project.  The tables belong to the project and
    /// stay intact even when the last database is removed.
    pub fn remove_database(
        &self,
        project_id: &str,
        database_id: &str,
    ) -> Result<ProjectView, DatabaseEditError> {
        let _mutation = self.lock_mutations().map_err(DatabaseEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(DatabaseEditError::ProjectNotFound);
        };

        let current = &projects[position];
        let mut specs = current.model.database_specs();
        let Some(index) = specs.iter().position(|db| db.id == database_id) else {
            return Err(DatabaseEditError::DatabaseNotFound);
        };
        specs.remove(index);

        let rebuilt = rebuild_project_with_databases(current, &specs)?;
        drop(projects);
        self.commit_database_change(rebuilt)
    }

    pub(super) fn generate_database_id(&self, specs: &[DatabaseSpec], now_ms: u64) -> String {
        let used: HashSet<&str> = specs.iter().map(|db| db.id.as_str()).collect();
        loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("db-{now_ms:x}-{counter:x}");
            if !used.contains(candidate.as_str()) {
                return candidate;
            }
        }
    }

    pub(super) fn commit_database_change(
        &self,
        rebuilt: ProjectView,
    ) -> Result<ProjectView, DatabaseEditError> {
        write_project_state(&self.projects_dir, &rebuilt)
            .map_err(|err| DatabaseEditError::Storage(format!("无法更新项目状态：{err}")))?;
        let mut projects = self.write_projects().map_err(DatabaseEditError::Storage)?;
        let Some(position) = projects.iter().position(|project| project.id == rebuilt.id) else {
            return Err(DatabaseEditError::ProjectNotFound);
        };
        projects[position] = rebuilt.clone();
        Ok(rebuilt)
    }

    pub(super) fn commit_table_change(
        &self,
        rebuilt: ProjectView,
    ) -> Result<ProjectView, TableEditError> {
        write_project_state(&self.projects_dir, &rebuilt)
            .map_err(|err| TableEditError::Storage(format!("无法更新项目状态：{err}")))?;
        let mut projects = self.write_projects().map_err(TableEditError::Storage)?;
        let Some(position) = projects.iter().position(|project| project.id == rebuilt.id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        projects[position] = rebuilt.clone();
        Ok(rebuilt)
    }

    // -----------------------------------------------------------------------
    // Index editing
    // -----------------------------------------------------------------------

    /// Add an index to a table (original or custom).
    pub fn add_index(
        &self,
        project_id: &str,
        table_key: &str,
        input: &IndexEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let table_key =
            resolve_table_key(&current.model, table_key).ok_or(TableEditError::TableNotFound)?;
        let table =
            find_model_table(&current.model, &table_key).ok_or(TableEditError::TableNotFound)?;
        let clean = normalize_index_edit(table, &table_key, None, input)
            .map_err(TableEditError::Invalid)?;
        let mut overrides = current.model.schema_overrides.clone();
        if let Some(table_spec) = overrides
            .added_tables
            .iter_mut()
            .find(|item| table_keys_match(&item.key, &table_key))
        {
            table_spec.indexes.push(clean);
        } else {
            let index = ensure_table_override_index(&mut overrides, &table_key);
            overrides.table_overrides[index].added_indexes.push(clean);
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Edit an existing index (raw or custom).
    pub fn update_index(
        &self,
        project_id: &str,
        table_key: &str,
        index_key: &str,
        input: &IndexEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let table_key =
            resolve_table_key(&current.model, table_key).ok_or(TableEditError::TableNotFound)?;
        let table =
            find_model_table(&current.model, &table_key).ok_or(TableEditError::TableNotFound)?;
        let current_index = table
            .indexes
            .iter()
            .find(|item| item.key.trim() == index_key.trim())
            .or_else(|| {
                table
                    .indexes
                    .iter()
                    .find(|item| item.key.trim().eq_ignore_ascii_case(index_key.trim()))
            })
            .ok_or(TableEditError::IndexNotFound)?;
        let current_key = current_index.key.clone();
        let clean = normalize_index_edit(table, &table_key, Some(&current_key), input)
            .map_err(TableEditError::Invalid)?;
        let mut overrides = current.model.schema_overrides.clone();
        if let Some(table_spec) = overrides
            .added_tables
            .iter_mut()
            .find(|item| table_keys_match(&item.key, &table_key))
        {
            let Some(target) = table_spec
                .indexes
                .iter_mut()
                .find(|item| item.key.trim() == current_key)
            else {
                return Err(TableEditError::IndexNotFound);
            };
            *target = clean;
            table_spec
                .indexes
                .retain(|item| !item.key.trim().is_empty());
        } else {
            let index = ensure_table_override_index(&mut overrides, &table_key);
            let spec = &mut overrides.table_overrides[index];
            if let Some(target) = spec
                .added_indexes
                .iter_mut()
                .find(|item| item.key.trim() == current_key)
            {
                *target = clean;
            } else if let Some(target) = spec.index_overrides.iter_mut().find(|item| {
                item.key.trim() == current_key || item.key.trim().eq_ignore_ascii_case(&current_key)
            }) {
                target.key = clean.key.clone();
                target.caption = clean.caption.clone();
                target.unique = clean.unique;
                target.comment = clean.comment.clone();
                target.fields = clean.fields.clone();
            } else {
                spec.index_overrides.push(IndexOverrideSpec {
                    original_key: current_key,
                    key: clean.key.clone(),
                    caption: clean.caption.clone(),
                    unique: clean.unique,
                    comment: clean.comment.clone(),
                    fields: clean.fields.clone(),
                });
            }
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    /// Delete an index from a table (raw or custom).
    pub fn remove_index(
        &self,
        project_id: &str,
        table_key: &str,
        index_key: &str,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let table_key =
            resolve_table_key(&current.model, table_key).ok_or(TableEditError::TableNotFound)?;
        let table =
            find_model_table(&current.model, &table_key).ok_or(TableEditError::TableNotFound)?;
        let current_key = table
            .indexes
            .iter()
            .find(|item| item.key.trim() == index_key.trim())
            .or_else(|| {
                table
                    .indexes
                    .iter()
                    .find(|item| item.key.trim().eq_ignore_ascii_case(index_key.trim()))
            })
            .map(|item| item.key.clone())
            .ok_or(TableEditError::IndexNotFound)?;
        let mut overrides = current.model.schema_overrides.clone();
        if let Some(table_spec) = overrides
            .added_tables
            .iter_mut()
            .find(|item| table_keys_match(&item.key, &table_key))
        {
            table_spec
                .indexes
                .retain(|item| item.key.trim() != current_key);
        } else {
            let index = ensure_table_override_index(&mut overrides, &table_key);
            let spec = &mut overrides.table_overrides[index];
            if let Some(pos) = spec
                .added_indexes
                .iter()
                .position(|item| item.key.trim() == current_key)
            {
                spec.added_indexes.remove(pos);
            } else if let Some(pos) = spec.index_overrides.iter().position(|item| {
                item.key.trim() == current_key || item.key.trim().eq_ignore_ascii_case(&current_key)
            }) {
                let removed = spec.index_overrides.remove(pos);
                let original = if removed.original_key.trim().is_empty() {
                    current_key.clone()
                } else {
                    removed.original_key.trim().to_string()
                };
                if !spec
                    .deleted_indexes
                    .iter()
                    .any(|key| key.trim() == original)
                {
                    spec.deleted_indexes.push(original);
                }
            } else if !spec
                .deleted_indexes
                .iter()
                .any(|key| key.trim() == current_key)
            {
                spec.deleted_indexes.push(current_key);
            }
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_schema(current, &specs, &overrides)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }
}

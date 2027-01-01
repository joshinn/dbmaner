//! Project-level model data editing: dictionaries, domains, data types and views.

use super::*;

impl ProjectStore {
    // -----------------------------------------------------------------------
    // Project-level model data: dictionaries, domains, data types, views
    // -----------------------------------------------------------------------

    fn rebuild_with_data(
        &self,
        current: &ProjectView,
        data: ProjectDataOverrides,
    ) -> Result<ProjectView, TableEditError> {
        let specs = current.model.database_specs();
        let schema = current.model.schema_overrides.clone();
        rebuild_project_with_data(current, &specs, &schema, &data)
            .map_err(|err| TableEditError::Storage(err.message()))
    }

    pub fn add_dict(
        &self,
        project_id: &str,
        input: &DictEdit,
    ) -> Result<ProjectView, TableEditError> {
        let clean = normalize_dict_edit(input, None).map_err(TableEditError::Invalid)?;
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        if current.model.dictionaries.iter().any(|dict| {
            dict.def_key
                .trim()
                .eq_ignore_ascii_case(clean.def_key.trim())
        }) {
            return Err(TableEditError::Invalid(format!(
                "已存在同名字典代码「{}」。",
                clean.def_key
            )));
        }
        let mut list = current.model.dictionaries.clone();
        let now_ms = unix_ms();
        let used_ids: HashSet<String> = list.iter().map(|d| d.id.trim().to_string()).collect();
        let id = loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("dbManer-dict-{now_ms:x}-{counter:x}");
            if !used_ids.contains(&candidate) {
                break candidate;
            }
        };
        let mut dict = clean;
        dict.id = id;
        assign_dict_item_ids(&mut dict.items, &self.id_counter, now_ms);
        list.push(dict);
        let mut data = current.model.project_data.clone();
        data.dicts = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn update_dict(
        &self,
        project_id: &str,
        dict_id: &str,
        input: &DictEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let existing = current
            .model
            .dictionaries
            .iter()
            .find(|dict| dict.id.trim() == dict_id.trim() || dict.def_key.trim() == dict_id.trim())
            .cloned()
            .ok_or(TableEditError::DictNotFound)?;
        let mut clean =
            normalize_dict_edit(input, Some(&existing)).map_err(TableEditError::Invalid)?;
        if current.model.dictionaries.iter().any(|dict| {
            dict.id.trim() != existing.id.trim()
                && dict
                    .def_key
                    .trim()
                    .eq_ignore_ascii_case(clean.def_key.trim())
        }) {
            return Err(TableEditError::Invalid(format!(
                "已存在同名字典代码「{}」。",
                clean.def_key
            )));
        }
        let now_ms = unix_ms();
        clean.id = existing.id.clone();
        assign_dict_item_ids(&mut clean.items, &self.id_counter, now_ms);
        let mut list = current.model.dictionaries.clone();
        if let Some(slot) = list
            .iter_mut()
            .find(|dict| dict.id.trim() == existing.id.trim())
        {
            *slot = clean;
        }
        let mut data = current.model.project_data.clone();
        data.dicts = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn remove_dict(
        &self,
        project_id: &str,
        dict_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let existing = current
            .model
            .dictionaries
            .iter()
            .find(|dict| dict.id.trim() == dict_id.trim())
            .cloned()
            .ok_or(TableEditError::DictNotFound)?;
        let mut list = current.model.dictionaries.clone();
        list.retain(|dict| dict.id.trim() != existing.id.trim());
        let mut data = current.model.project_data.clone();
        data.dicts = Some(list);
        let mut overrides = current.model.schema_overrides.clone();
        for table in overrides.added_tables.iter_mut() {
            for field in table.fields.iter_mut() {
                if field.dict.trim() == existing.id.trim()
                    || field
                        .dict
                        .trim()
                        .eq_ignore_ascii_case(existing.def_key.trim())
                {
                    field.dict.clear();
                }
            }
        }
        for spec in overrides.table_overrides.iter_mut() {
            for field in spec.added_fields.iter_mut() {
                if field.dict.trim() == existing.id.trim()
                    || field
                        .dict
                        .trim()
                        .eq_ignore_ascii_case(existing.def_key.trim())
                {
                    field.dict.clear();
                }
            }
            for field in spec.field_overrides.iter_mut() {
                if field.dict.as_deref().is_some_and(|value| {
                    value.trim() == existing.id.trim()
                        || value.trim().eq_ignore_ascii_case(existing.def_key.trim())
                }) {
                    field.dict = Some(String::new());
                }
            }
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_data(current, &specs, &overrides, &data)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn add_domain(
        &self,
        project_id: &str,
        input: &DomainEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let mut clean =
            normalize_domain_edit(&current.model, input, None).map_err(TableEditError::Invalid)?;
        let now_ms = unix_ms();
        let used_ids: HashSet<String> = current
            .model
            .domains
            .iter()
            .map(|d| d.id.trim().to_string())
            .collect();
        let id = loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("dbManer-domain-{now_ms:x}-{counter:x}");
            if !used_ids.contains(&candidate) {
                break candidate;
            }
        };
        clean.id = id;
        let mut list = current.model.domains.clone();
        list.push(clean);
        let mut data = current.model.project_data.clone();
        data.domains = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn update_domain(
        &self,
        project_id: &str,
        domain_id: &str,
        input: &DomainEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let existing = current
            .model
            .domains
            .iter()
            .find(|domain| {
                domain.id.trim() == domain_id.trim()
                    || domain.def_key.trim().eq_ignore_ascii_case(domain_id.trim())
            })
            .cloned()
            .ok_or(TableEditError::DomainNotFound)?;
        let mut clean = normalize_domain_edit(&current.model, input, Some(&existing))
            .map_err(TableEditError::Invalid)?;
        clean.id = existing.id.clone();
        let mut list = current.model.domains.clone();
        if let Some(slot) = list
            .iter_mut()
            .find(|domain| domain.id.trim() == existing.id.trim())
        {
            *slot = clean;
        }
        let mut data = current.model.project_data.clone();
        data.domains = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn remove_domain(
        &self,
        project_id: &str,
        domain_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let existing = current
            .model
            .domains
            .iter()
            .find(|domain| domain.id.trim() == domain_id.trim())
            .cloned()
            .ok_or(TableEditError::DomainNotFound)?;
        let mut list = current.model.domains.clone();
        list.retain(|domain| domain.id.trim() != existing.id.trim());
        let mut data = current.model.project_data.clone();
        data.domains = Some(list);
        let mut overrides = current.model.schema_overrides.clone();
        for table in overrides.added_tables.iter_mut() {
            for field in table.fields.iter_mut() {
                if field.domain.trim() == existing.id.trim() {
                    field.domain.clear();
                }
            }
        }
        for spec in overrides.table_overrides.iter_mut() {
            for field in spec.added_fields.iter_mut() {
                if field.domain.trim() == existing.id.trim() {
                    field.domain.clear();
                }
            }
            for field in spec.field_overrides.iter_mut() {
                if field
                    .domain
                    .as_deref()
                    .is_some_and(|value| value.trim() == existing.id.trim())
                {
                    field.domain = Some(String::new());
                }
            }
        }
        let specs = current.model.database_specs();
        let rebuilt = rebuild_project_with_data(current, &specs, &overrides, &data)
            .map_err(|err| TableEditError::Storage(err.message()))?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn add_data_type(
        &self,
        project_id: &str,
        input: &DataTypeEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let mut clean = normalize_data_type_edit(&current.model, input, None)
            .map_err(TableEditError::Invalid)?;
        let now_ms = unix_ms();
        let used_ids: HashSet<String> = current
            .model
            .data_types
            .iter()
            .map(|d| d.id.trim().to_string())
            .collect();
        let id = loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("dbManer-datatype-{now_ms:x}-{counter:x}");
            if !used_ids.contains(&candidate) {
                break candidate;
            }
        };
        clean.id = id;
        let mut list = current.model.data_types.clone();
        list.push(clean);
        let mut data = current.model.project_data.clone();
        data.data_types = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn update_data_type(
        &self,
        project_id: &str,
        type_id: &str,
        input: &DataTypeEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let existing = current
            .model
            .data_types
            .iter()
            .find(|item| {
                item.id.trim() == type_id.trim()
                    || item.def_key.trim().eq_ignore_ascii_case(type_id.trim())
            })
            .cloned()
            .ok_or(TableEditError::DataTypeNotFound)?;
        let mut clean = normalize_data_type_edit(&current.model, input, Some(&existing))
            .map_err(TableEditError::Invalid)?;
        clean.id = existing.id.clone();
        let mut list = current.model.data_types.clone();
        if let Some(slot) = list
            .iter_mut()
            .find(|item| item.id.trim() == existing.id.trim())
        {
            *slot = clean;
        }
        let mut data = current.model.project_data.clone();
        data.data_types = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn remove_data_type(
        &self,
        project_id: &str,
        type_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let existing = current
            .model
            .data_types
            .iter()
            .find(|item| item.id.trim() == type_id.trim())
            .cloned()
            .ok_or(TableEditError::DataTypeNotFound)?;
        let mut list = current.model.data_types.clone();
        list.retain(|item| item.id.trim() != existing.id.trim());
        let mut data = current.model.project_data.clone();
        data.data_types = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn add_view(
        &self,
        project_id: &str,
        input: &ViewEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let mut clean = normalize_view_edit(&current.model, input, None, &self.id_counter)
            .map_err(TableEditError::Invalid)?;
        if current.model.views.iter().any(|view| {
            view.def_key
                .trim()
                .eq_ignore_ascii_case(clean.def_key.trim())
        }) {
            return Err(TableEditError::Invalid(format!(
                "已存在同名的多表透视代码「{}」。",
                clean.def_key
            )));
        }
        let now_ms = unix_ms();
        let used_ids: HashSet<String> = current.model.views.iter().map(|v| v.id.clone()).collect();
        let id = loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("dbManer-view-{now_ms:x}-{counter:x}");
            if !used_ids.contains(&candidate) {
                break candidate;
            }
        };
        clean.id = id;
        assign_view_field_ids(&mut clean.fields, &self.id_counter, now_ms);
        let mut list = current.model.views.clone();
        list.push(clean);
        let mut data = current.model.project_data.clone();
        data.views = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn update_view(
        &self,
        project_id: &str,
        view_id: &str,
        input: &ViewEdit,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let existing = current
            .model
            .views
            .iter()
            .find(|view| view.id.trim() == view_id.trim() || view.def_key.trim() == view_id.trim())
            .cloned()
            .ok_or(TableEditError::ViewNotFound)?;
        let mut clean =
            normalize_view_edit(&current.model, input, Some(&existing), &self.id_counter)
                .map_err(TableEditError::Invalid)?;
        clean.id = existing.id.clone();
        let now_ms = unix_ms();
        assign_view_field_ids(&mut clean.fields, &self.id_counter, now_ms);
        let mut list = current.model.views.clone();
        if let Some(slot) = list
            .iter_mut()
            .find(|view| view.id.trim() == existing.id.trim())
        {
            *slot = clean;
        }
        let mut data = current.model.project_data.clone();
        data.views = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }

    pub fn remove_view(
        &self,
        project_id: &str,
        view_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        let _mutation = self.lock_mutations().map_err(TableEditError::Storage)?;
        let projects = self.read_projects();
        let Some(position) = projects.iter().position(|project| project.id == project_id) else {
            return Err(TableEditError::ProjectNotFound);
        };
        let current = &projects[position];
        let existing = current
            .model
            .views
            .iter()
            .find(|view| view.id.trim() == view_id.trim())
            .cloned()
            .ok_or(TableEditError::ViewNotFound)?;
        let mut list = current.model.views.clone();
        list.retain(|view| view.id.trim() != existing.id.trim());
        let mut data = current.model.project_data.clone();
        data.views = Some(list);
        let rebuilt = self.rebuild_with_data(current, data)?;
        drop(projects);
        self.commit_table_change(rebuilt)
    }
}

fn normalize_dict_edit(input: &DictEdit, existing: Option<&DictDef>) -> Result<DictDef, String> {
    let def_key = normalize_limited_text(&input.def_key, "字典代码", MAX_FIELD_KEY_CHARS)?;
    if def_key.is_empty() {
        return Err("字典代码不能为空。".to_string());
    }
    let def_name = normalize_limited_text(&input.def_name, "字典名称", MAX_FIELD_NAME_CHARS)?;
    let intro = normalize_limited_text(&input.intro, "字典说明", MAX_FIELD_COMMENT_CHARS)?;
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for item in &input.items {
        let item_key = item.def_key.trim();
        if item_key.is_empty() {
            return Err("字典条目代码不能为空。".to_string());
        }
        if item_key.chars().count() > MAX_FIELD_KEY_CHARS {
            return Err(format!(
                "字典条目代码不能超过 {MAX_FIELD_KEY_CHARS} 个字符。"
            ));
        }
        if !seen.insert(item_key.to_lowercase()) {
            return Err(format!("字典条目代码「{item_key}」重复。"));
        }
        let item_name =
            normalize_limited_text(&item.def_name, "条目显示名称", MAX_FIELD_NAME_CHARS)?;
        let parent_key =
            normalize_limited_text(&item.parent_key, "父条目代码", MAX_FIELD_KEY_CHARS)?;
        let sort = normalize_limited_text(&item.sort, "排序码", MAX_FIELD_LENGTH_CHARS)?;
        let intro = normalize_limited_text(&item.intro, "条目描述", MAX_FIELD_COMMENT_CHARS)?;
        let attr1 = normalize_limited_text(&item.attr1, "拓展属性值1", MAX_FIELD_COMMENT_CHARS)?;
        let attr2 = normalize_limited_text(&item.attr2, "拓展属性值2", MAX_FIELD_COMMENT_CHARS)?;
        let attr3 = normalize_limited_text(&item.attr3, "拓展属性值3", MAX_FIELD_COMMENT_CHARS)?;
        let id = existing
            .and_then(|dict| dict.items.iter().find(|old| old.def_key.trim() == item_key))
            .map(|old| old.id.clone())
            .filter(|id| !id.trim().is_empty())
            .unwrap_or_else(|| item.id.trim().to_string());
        items.push(DictItemDef {
            id,
            def_key: item_key.to_string(),
            def_name: item_name,
            parent_key,
            sort,
            intro,
            enabled: item.enabled,
            attr1,
            attr2,
            attr3,
        });
    }
    Ok(DictDef {
        id: existing.map(|dict| dict.id.clone()).unwrap_or_default(),
        def_key,
        def_name,
        intro,
        items,
    })
}

fn assign_dict_item_ids(items: &mut [DictItemDef], id_counter: &AtomicU64, now_ms: u64) {
    let mut used: HashSet<String> = items
        .iter()
        .map(|item| item.id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect();
    for item in items.iter_mut() {
        if item.id.trim().is_empty() {
            loop {
                let counter = id_counter.fetch_add(1, Ordering::Relaxed);
                let candidate = format!("dbManer-dict-item-{now_ms:x}-{counter:x}");
                if !used.contains(&candidate) {
                    used.insert(candidate.clone());
                    item.id = candidate;
                    break;
                }
            }
        }
    }
}

fn normalize_domain_edit(
    model: &ModelData,
    input: &DomainEdit,
    existing: Option<&DomainDef>,
) -> Result<DomainDef, String> {
    let def_key = normalize_limited_text(&input.def_key, "数据域代码", MAX_FIELD_KEY_CHARS)?;
    if def_key.is_empty() {
        return Err("数据域代码不能为空。".to_string());
    }
    if model.domains.iter().any(|domain| {
        existing.map(|item| item.id.as_str()) != Some(domain.id.as_str())
            && domain.def_key.trim().eq_ignore_ascii_case(def_key.trim())
    }) {
        return Err(format!("已存在同名的数据域代码「{def_key}」。"));
    }
    let def_name = normalize_limited_text(&input.def_name, "数据域名称", MAX_FIELD_NAME_CHARS)?;
    if def_name.is_empty() {
        return Err("数据域名称不能为空。".to_string());
    }
    let apply_for = input.apply_for.trim().to_string();
    if !apply_for.is_empty()
        && !model.data_types.iter().any(|item| {
            item.id.trim() == apply_for || item.def_key.trim().eq_ignore_ascii_case(&apply_for)
        })
    {
        return Err(format!("数据类型「{apply_for}」不存在。"));
    }
    let len = normalize_limited_text(&input.len, "长度", MAX_FIELD_LENGTH_CHARS)?;
    let scale = normalize_limited_text(&input.scale, "精度", MAX_FIELD_LENGTH_CHARS)?;
    Ok(DomainDef {
        id: existing.map(|domain| domain.id.clone()).unwrap_or_default(),
        def_key,
        def_name,
        apply_for,
        len,
        scale,
    })
}

fn normalize_data_type_edit(
    model: &ModelData,
    input: &DataTypeEdit,
    existing: Option<&DataTypeMappingDef>,
) -> Result<DataTypeMappingDef, String> {
    let def_key = normalize_limited_text(&input.def_key, "类型代码", MAX_FIELD_KEY_CHARS)?;
    if def_key.is_empty() {
        return Err("类型代码不能为空。".to_string());
    }
    if model.data_types.iter().any(|item| {
        existing.map(|old| old.id.as_str()) != Some(item.id.as_str())
            && item.def_key.trim().eq_ignore_ascii_case(def_key.trim())
    }) {
        return Err(format!("已存在同名的基础数据类型「{def_key}」。"));
    }
    let def_name = normalize_limited_text(&input.def_name, "类型名称", MAX_FIELD_NAME_CHARS)?;
    let mut engine_types = std::collections::BTreeMap::new();
    for (support_id, value) in &input.types {
        let support_id = support_id.trim();
        if support_id.is_empty() {
            continue;
        }
        if !model
            .type_supports
            .iter()
            .any(|support| support.id.trim() == support_id)
        {
            return Err(format!("数据库类型「{support_id}」不存在。"));
        }
        let value = normalize_limited_text(value, "物理类型", MAX_FIELD_TYPE_CHARS)?;
        engine_types.insert(support_id.to_string(), value);
    }
    Ok(DataTypeMappingDef {
        id: existing.map(|item| item.id.clone()).unwrap_or_default(),
        def_key,
        def_name,
        engine_types,
    })
}

fn normalize_view_edit(
    model: &ModelData,
    input: &ViewEdit,
    existing: Option<&ViewDef>,
    id_counter: &AtomicU64,
) -> Result<ViewDef, String> {
    let def_key = normalize_limited_text(&input.def_key, "多表透视代码", MAX_FIELD_KEY_CHARS)?;
    if def_key.is_empty() {
        return Err("多表透视代码不能为空。".to_string());
    }
    let def_name = normalize_limited_text(&input.def_name, "多表透视名称", MAX_FIELD_NAME_CHARS)?;
    let comment = normalize_limited_text(&input.comment, "说明", MAX_FIELD_COMMENT_CHARS)?;
    let mut fields = Vec::new();
    let mut seen = HashSet::new();
    let now_ms = unix_ms();
    for field in &input.fields {
        let field_key = field.def_key.trim();
        if field_key.is_empty() {
            return Err("多表透视字段代码不能为空。".to_string());
        }
        if !seen.insert(field_key.to_lowercase()) {
            return Err(format!("多表透视字段代码「{field_key}」重复。"));
        }
        let table_key = field.ref_entity.trim();
        let table = find_model_table(model, table_key)
            .ok_or_else(|| format!("引用的数据表「{table_key}」不存在。"))?;
        let source_field_key = field.ref_entity_field.trim();
        let source_field = table
            .fields
            .iter()
            .find(|item| item.key == source_field_key)
            .ok_or_else(|| format!("数据表「{table_key}」中不存在字段「{source_field_key}」。"))?;
        let def_name = if field.def_name.trim().is_empty() {
            source_field.name.clone()
        } else {
            normalize_limited_text(&field.def_name, "字段显示名称", MAX_FIELD_NAME_CHARS)?
        };
        let comment = normalize_limited_text(&field.comment, "字段说明", MAX_FIELD_COMMENT_CHARS)?;
        let id = existing
            .and_then(|view| {
                view.fields
                    .iter()
                    .find(|old| old.def_key.trim() == field_key)
            })
            .map(|old| old.id.clone())
            .filter(|id| !id.trim().is_empty())
            .unwrap_or_else(|| {
                let counter = id_counter.fetch_add(1, Ordering::Relaxed);
                format!("dbManer-view-field-{now_ms:x}-{counter:x}")
            });
        fields.push(ViewFieldDef {
            id,
            def_key: field_key.to_string(),
            def_name,
            comment,
            data_type: source_field.base_type.clone(),
            length: source_field.length.clone(),
            scale: source_field.scale.clone(),
            primary_key: source_field.primary_key,
            not_null: source_field.not_null,
            auto_increment: source_field.auto_increment,
            default_value: source_field.default_value.clone(),
            ref_entity: table.key.clone(),
            ref_entity_field: source_field.key.clone(),
        });
    }
    if fields.is_empty() {
        return Err("多表透视至少需要包含一个字段。".to_string());
    }
    Ok(ViewDef {
        id: existing.map(|view| view.id.clone()).unwrap_or_default(),
        def_key,
        def_name,
        comment,
        fields,
    })
}

fn assign_view_field_ids(fields: &mut [ViewFieldDef], id_counter: &AtomicU64, now_ms: u64) {
    let mut used: HashSet<String> = fields
        .iter()
        .map(|field| field.id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect();
    for field in fields.iter_mut() {
        if field.id.trim().is_empty() {
            loop {
                let counter = id_counter.fetch_add(1, Ordering::Relaxed);
                let candidate = format!("dbManer-view-field-{now_ms:x}-{counter:x}");
                if !used.contains(&candidate) {
                    used.insert(candidate.clone());
                    field.id = candidate;
                    break;
                }
            }
        }
    }
}

//! Local, persistent project library.
//!
//! Every imported JSON file becomes one project.  The original file text is
//! stored under `<store>/models/<id>.json`, while each project's metadata and
//! overrides live in its own `<store>/projects/<id>/state.json` shard.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::model::{
    build_model, build_model_with_state, engine_definition, export_model_json, sanitize_model_json,
    AddedFieldSpec, AddedGroupSpec, AddedTableSpec, DataTypeMappingDef, DatabaseSpec, DictDef,
    DictItemDef, DomainDef, Field, FieldOverrideSpec, GroupOverrideSpec, Index, IndexField,
    IndexOverrideSpec, ModelData, ProjectDataOverrides, ProjectSummary, Property, RelationSpec,
    SchemaOverrides, TableOverrideSpec, ViewDef, ViewFieldDef,
};

const INDEX_VERSION: u32 = 1;
pub const MAX_FILENAME_CHARS: usize = 160;
pub const MAX_PROJECT_NAME_CHARS: usize = 80;
pub const MAX_PROJECT_DESCRIPTION_CHARS: usize = 300;
pub const MAX_DATABASE_NAME_CHARS: usize = 80;
pub const MAX_TABLE_KEY_CHARS: usize = 64;
pub const MAX_TABLE_NAME_CHARS: usize = 80;
pub const MAX_GROUP_NAME_CHARS: usize = 80;
pub const MAX_FIELD_KEY_CHARS: usize = 64;
pub const MAX_FIELD_NAME_CHARS: usize = 80;
pub const MAX_FIELD_TYPE_CHARS: usize = 64;
pub const MAX_FIELD_LENGTH_CHARS: usize = 32;
pub const MAX_FIELD_COMMENT_CHARS: usize = 300;
pub const MAX_FIELD_DEFAULT_CHARS: usize = 200;
pub const MAX_RELATION_LABEL_CHARS: usize = 32;
pub const MAX_RELATION_DIAGRAM_CHARS: usize = 80;
pub const MAX_HOST_CHARS: usize = 255;
pub const MAX_DB_NAME_CHARS: usize = 128;
pub const MAX_DRIVER_CHARS: usize = 255;
const DEFAULT_FILENAME: &str = "未命名项目.json";

/// (group id, group name, [(table key, table id)])
type SchemaGroups = Vec<(String, String, Vec<(String, String)>)>;

#[derive(Debug, Clone, Default)]
pub struct DatabaseInfoUpdate {
    pub name: String,
    pub engine_key: Option<String>,
    pub host: Option<String>,
    /// Outer `Some` means the field was supplied; inner `None` clears the port.
    pub port: Option<Option<u16>>,
    pub database: Option<String>,
    pub driver: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RelationEdit {
    pub relation: String,
    pub diagram: String,
    pub source_table: String,
    pub source_field: String,
    pub target_table: String,
    pub target_field: String,
}

#[derive(Debug, Clone, Default)]
struct CleanRelation {
    relation: String,
    diagram: String,
    source_table: String,
    source_field: String,
    target_table: String,
    target_field: String,
}

#[derive(Debug, Clone, Default)]
pub struct FieldEdit {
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
    /// Domain id/key binding; `None` leaves the binding unchanged, `Some("")`
    /// clears it.
    pub domain_key: Option<String>,
    /// Dictionary id/key binding; `None` leaves the binding unchanged,
    /// `Some("")` clears it.
    pub dict_key: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct CleanField {
    key: String,
    name: String,
    comment: String,
    data_type: String,
    length: String,
    scale: String,
    primary_key: bool,
    not_null: bool,
    auto_increment: bool,
    default_value: String,
    domain: Option<String>,
    dict: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TableDetailsEdit {
    pub key: String,
    pub name: String,
    pub group_id: String,
    pub comment: Option<String>,
    pub properties: Option<Vec<Property>>,
}

#[derive(Debug, Clone, Default)]
pub struct IndexEdit {
    pub key: String,
    pub caption: String,
    pub unique: bool,
    pub comment: String,
    pub fields: Vec<IndexField>,
}

#[derive(Debug, Clone, Default)]
pub struct DictItemEdit {
    pub id: String,
    pub def_key: String,
    pub def_name: String,
    pub parent_key: String,
    pub sort: String,
    pub intro: String,
    pub enabled: bool,
    pub attr1: String,
    pub attr2: String,
    pub attr3: String,
}

#[derive(Debug, Clone, Default)]
pub struct DictEdit {
    pub def_key: String,
    pub def_name: String,
    pub intro: String,
    pub items: Vec<DictItemEdit>,
}

#[derive(Debug, Clone, Default)]
pub struct DomainEdit {
    pub def_key: String,
    pub def_name: String,
    pub apply_for: String,
    pub len: String,
    pub scale: String,
}

#[derive(Debug, Clone, Default)]
pub struct DataTypeEdit {
    pub def_key: String,
    pub def_name: String,
    pub types: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct ViewFieldEdit {
    pub def_key: String,
    pub def_name: String,
    pub comment: String,
    pub ref_entity: String,
    pub ref_entity_field: String,
}

#[derive(Debug, Clone, Default)]
pub struct ViewEdit {
    pub def_key: String,
    pub def_name: String,
    pub comment: String,
    pub fields: Vec<ViewFieldEdit>,
}

#[derive(Debug, Clone)]
pub enum ProjectEditError {
    Invalid(String),
    Storage(String),
}

impl ProjectEditError {
    pub fn message(&self) -> String {
        match self {
            ProjectEditError::Invalid(message) | ProjectEditError::Storage(message) => {
                message.clone()
            }
        }
    }
}

impl std::fmt::Display for ProjectEditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableEditError {
    ProjectNotFound,
    TableNotFound,
    FieldNotFound,
    RelationNotFound,
    GroupNotFound,
    IndexNotFound,
    DictNotFound,
    DomainNotFound,
    DataTypeNotFound,
    ViewNotFound,
    Invalid(String),
    Storage(String),
}

impl TableEditError {
    pub fn message(&self) -> String {
        match self {
            TableEditError::ProjectNotFound => "项目不存在或已被移除。".to_string(),
            TableEditError::TableNotFound => "数据表不存在或已被移除。".to_string(),
            TableEditError::FieldNotFound => "字段不存在或已被移除。".to_string(),
            TableEditError::RelationNotFound => "关联关系不存在或已被移除。".to_string(),
            TableEditError::GroupNotFound => "分组不存在或已被移除。".to_string(),
            TableEditError::IndexNotFound => "索引不存在或已被移除。".to_string(),
            TableEditError::DictNotFound => "数据字典不存在或已被移除。".to_string(),
            TableEditError::DomainNotFound => "数据域不存在或已被移除。".to_string(),
            TableEditError::DataTypeNotFound => "数据类型不存在或已被移除。".to_string(),
            TableEditError::ViewNotFound => "多表透视不存在或已被移除。".to_string(),
            TableEditError::Invalid(message) | TableEditError::Storage(message) => message.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatabaseEditError {
    ProjectNotFound,
    DatabaseNotFound,
    Invalid(String),
    Storage(String),
}

impl DatabaseEditError {
    pub fn message(&self) -> String {
        match self {
            DatabaseEditError::ProjectNotFound => "项目不存在或已被移除。".to_string(),
            DatabaseEditError::DatabaseNotFound => "数据库不存在或已被移除。".to_string(),
            DatabaseEditError::Invalid(message) | DatabaseEditError::Storage(message) => {
                message.clone()
            }
        }
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct ProjectView {
    pub id: String,
    pub source_file: String,
    pub imported_at_ms: u64,
    pub source: Arc<String>,
    pub model: Arc<ModelData>,
}

impl ProjectView {
    pub fn summary(&self) -> ProjectSummary {
        self.model.summary()
    }
}

#[derive(Debug, Clone)]
pub enum ImportOutcome {
    Created(ProjectView),
    Duplicate(ProjectView),
}

impl ImportOutcome {
    pub fn created(&self) -> bool {
        matches!(self, ImportOutcome::Created(_))
    }

    pub fn view(&self) -> &ProjectView {
        match self {
            ImportOutcome::Created(view) | ImportOutcome::Duplicate(view) => view,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectStateFile {
    #[serde(default)]
    version: u32,
    entry: IndexEntry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexEntry {
    id: String,
    file_name: String,
    imported_at_ms: u64,
    /// Current (possibly user-edited) project name.  Optional so indexes
    /// written before name editing existed keep working.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// Current (possibly user-edited) project description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    /// Complete persisted database list once databases have been customized.
    /// `None` means "derive from the raw model's dbConn entries".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    databases: Option<Vec<DatabaseSpec>>,
    /// Persisted table additions / deletions.  `None` means "use raw tables".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    schema: Option<SchemaOverrides>,
    /// Project-level model data overrides.  `None` means "derive from raw".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dicts: Option<Vec<DictDef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    domains: Option<Vec<DomainDef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    data_types: Option<Vec<DataTypeMappingDef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    views: Option<Vec<ViewDef>>,
}

pub struct ProjectStore {
    dir: PathBuf,
    models_dir: PathBuf,
    projects_dir: PathBuf,
    projects: RwLock<Vec<ProjectView>>,
    /// Serializes writers without blocking readers; disk I/O happens outside
    /// the `projects` lock.
    mutation_lock: Mutex<()>,
    id_counter: AtomicU64,
    /// Cross-process single-instance lock; released automatically on drop,
    /// and explicitly before a self-restart so the new process can acquire it.
    lock_handle: Arc<Mutex<Option<fs::File>>>,
}

impl ProjectStore {
    /// Open (or create) a project library at `dir` and load all stored models.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, String> {
        let dir = dir.into();
        let models_dir = dir.join("models");
        let projects_dir = dir.join("projects");

        fs::create_dir_all(&models_dir).map_err(|err| {
            format!(
                "无法创建项目文件目录 {}：{err}",
                models_dir.as_path().display()
            )
        })?;
        fs::create_dir_all(&projects_dir).map_err(|err| {
            format!(
                "无法创建项目状态目录 {}：{err}",
                projects_dir.as_path().display()
            )
        })?;
        let lock = acquire_store_lock(&dir)?;
        let projects = scan_projects(&models_dir, &projects_dir)?;

        Ok(Self {
            dir,
            models_dir,
            projects_dir,
            projects: RwLock::new(projects),
            mutation_lock: Mutex::new(()),
            id_counter: AtomicU64::new(0),
            lock_handle: Arc::new(Mutex::new(Some(lock))),
        })
    }

    /// Release the single-instance lock before spawning a replacement process.
    pub fn release_lock(&self) {
        if let Ok(mut guard) = self.lock_handle.lock() {
            drop(guard.take());
        }
    }

    /// Take the single-instance lock back when a port restart failed and this
    /// process keeps serving.
    pub fn reacquire_lock(&self) -> Result<(), String> {
        let lock = acquire_store_lock(&self.dir)?;
        let mut guard = self
            .lock_handle
            .lock()
            .map_err(|_| "项目库锁状态异常。".to_string())?;
        *guard = Some(lock);
        Ok(())
    }

    fn lock_mutations(&self) -> Result<std::sync::MutexGuard<'_, ()>, String> {
        self.mutation_lock.lock().map_err(|_| {
            eprintln!("错误：项目库写入锁已中毒（先前线程异常退出），请重启 dbManer。");
            "项目库状态异常，请重启 dbManer 后重试。".to_string()
        })
    }

    fn write_projects(&self) -> Result<std::sync::RwLockWriteGuard<'_, Vec<ProjectView>>, String> {
        self.projects.write().map_err(|_| {
            eprintln!("错误：项目库写锁已中毒（先前线程异常退出），请重启 dbManer。");
            "项目库状态异常，请重启 dbManer 后重试。".to_string()
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Read access to the in-memory project list.  A poisoned lock means a
    /// previous writer panicked; writes only swap a fully built snapshot, so
    /// the last consistent state is still safe to serve.  Log loudly instead
    /// of silently returning an empty library.
    fn read_projects(&self) -> std::sync::RwLockReadGuard<'_, Vec<ProjectView>> {
        self.projects.read().unwrap_or_else(|poisoned| {
            eprintln!("警告：项目库读锁已中毒（先前写入线程异常退出），继续使用上一次一致的数据。");
            poisoned.into_inner()
        })
    }

    pub fn count(&self) -> usize {
        self.read_projects().len()
    }

    /// Newest imported project first.
    pub fn list_summaries(&self) -> Vec<ProjectSummary> {
        self.read_projects()
            .iter()
            .map(ProjectView::summary)
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<ProjectView> {
        self.read_projects()
            .iter()
            .find(|project| project.id == id)
            .cloned()
    }

    /// Rebuild the in-memory project list from disk.  Used by the sync engine
    /// after pulling / removing project files written by another client.
    pub fn reload_from_disk(&self) -> Result<(), String> {
        let _mutation = self.lock_mutations()?;
        let projects = scan_projects(&self.models_dir, &self.projects_dir)?;
        let mut guard = self.write_projects()?;
        *guard = projects;
        Ok(())
    }

    /// Atomically replace one project's persisted state shard and model file
    /// (used when syncing remote project data into the local library).
    pub fn write_project_files_raw(
        &self,
        id: &str,
        state_json: &[u8],
        model_json: &[u8],
    ) -> Result<ProjectView, String> {
        if !is_safe_id(id) {
            return Err("项目 ID 不合法。".to_string());
        }
        let _mutation = self.lock_mutations()?;
        let models_dir = self.models_dir.clone();
        let projects_dir = self.projects_dir.clone();
        fs::create_dir_all(&projects_dir).map_err(|err| format!("无法创建项目状态目录：{err}"))?;
        let model_path = models_dir.join(format!("{id}.json"));
        let state_dir = projects_dir.join(id);
        fs::create_dir_all(&state_dir).map_err(|err| format!("无法创建项目状态目录：{err}"))?;
        let state_path = state_dir.join("state.json");
        // Keep the previous state so a failed model write restores the old
        // pair instead of deleting the existing project's model file.
        let previous_state = fs::read(&state_path).ok();
        atomic_write(&state_path, state_json).map_err(|err| format!("无法写入项目状态：{err}"))?;
        if let Err(err) = atomic_write(&model_path, model_json) {
            match previous_state {
                Some(bytes) => {
                    let _ = atomic_write(&state_path, &bytes);
                }
                None => {
                    let _ = fs::remove_file(&state_path);
                }
            }
            return Err(format!("无法写入项目模型：{err}"));
        }
        let projects = scan_projects(&models_dir, &projects_dir)?;
        let view = projects
            .iter()
            .find(|project| project.id == id)
            .cloned()
            .ok_or_else(|| "同步下来的项目文件无法解析，已跳过。".to_string())?;
        let mut guard = self.write_projects()?;
        *guard = projects;
        Ok(view)
    }

    /// Remove one project's persisted files even if it is not currently in
    /// memory (remote deletion / conflict resolution).
    pub fn delete_project_files_raw(&self, id: &str) -> Result<bool, String> {
        if !is_safe_id(id) {
            return Err("项目 ID 不合法。".to_string());
        }
        let _mutation = self.lock_mutations()?;
        let model_path = self.models_dir.join(format!("{id}.json"));
        let project_dir = self.projects_dir.join(id);
        let existed = model_path.exists() || project_dir.exists();
        match fs::remove_file(&model_path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("无法删除项目模型文件：{err}")),
        }
        match fs::remove_dir_all(&project_dir) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("无法删除项目状态目录：{err}")),
        }
        let projects = scan_projects(&self.models_dir, &self.projects_dir)?;
        let mut guard = self.write_projects()?;
        *guard = projects;
        Ok(existed)
    }

    /// Build a downloadable JSON document for a project with all edits merged
    /// into the original imported model structure.
    pub fn export_project(&self, id: &str) -> Result<Option<String>, String> {
        let Some(project) = self.get(id) else {
            return Ok(None);
        };
        let specs = project.model.database_specs();
        let overrides = project.model.schema_overrides.clone();
        let json = export_model_json(
            project.source.as_str(),
            &project.model.project.name,
            &project.model.project.description,
            &specs,
            &overrides,
            &project.model.project_data,
        )?;
        Ok(Some(json))
    }

    /// Validate and persist a model.  Importing the exact same file content
    /// again returns `Duplicate` instead of creating a second copy.
    pub fn import_str(
        &self,
        filename: &str,
        source: &str,
    ) -> Result<ImportOutcome, ProjectEditError> {
        if source.trim().is_empty() {
            return Err(ProjectEditError::Invalid(
                "文件内容为空，无法导入。".to_string(),
            ));
        }
        let file_name = sanitize_filename(filename);
        // Imported models can carry JDBC credentials; strip them before they
        // are stored anywhere on disk (the store directory may later be shared
        // through Git).
        let sanitized = sanitize_model_json(source).map_err(ProjectEditError::Invalid)?;
        let model = build_model(&sanitized, &file_name).map_err(ProjectEditError::Invalid)?;

        let _mutation = self.lock_mutations().map_err(ProjectEditError::Storage)?;
        if let Some(existing) = self
            .read_projects()
            .iter()
            .find(|project| project.source.as_str() == sanitized.as_str())
        {
            return Ok(ImportOutcome::Duplicate(existing.clone()));
        }

        let view = self.persist_new_project(file_name, sanitized, model)?;
        Ok(ImportOutcome::Created(view))
    }

    /// Create an empty project from the home page.  The generated placeholder
    /// model keeps the same JSON structure as imported files so it can be
    /// exported or reopened later.
    pub fn create_project(
        &self,
        name: &str,
        description: &str,
    ) -> Result<ProjectView, ProjectEditError> {
        let clean_name = normalize_project_name(name).map_err(ProjectEditError::Invalid)?;
        let clean_description =
            normalize_project_description(description).map_err(ProjectEditError::Invalid)?;
        // New projects have no source JSON file; the card hides the file name.
        let file_name = String::new();
        let source = serde_json::to_string_pretty(&serde_json::json!({
            "name": clean_name,
            "describe": clean_description,
            "version": "",
            "dbConn": [],
            "dbConns": [],
            "profile": { "dataTypeSupports": [] },
            "entities": [],
            "viewGroups": [],
            "dataTypeMapping": { "mappings": [] },
            "domains": [],
            "diagrams": []
        }))
        .map_err(|err| ProjectEditError::Storage(format!("无法生成项目模型：{err}")))?;
        let mut model = build_model(&source, &file_name).map_err(ProjectEditError::Invalid)?;
        model.project.source_file = String::new();
        let _mutation = self.lock_mutations().map_err(ProjectEditError::Storage)?;
        self.persist_new_project(file_name, source, model)
    }

    /// Caller must hold `mutation_lock`.
    fn persist_new_project(
        &self,
        file_name: String,
        source: String,
        mut model: ModelData,
    ) -> Result<ProjectView, ProjectEditError> {
        let now_ms = unix_ms();
        let mut used_ids: HashSet<String> =
            self.read_projects().iter().map(|p| p.id.clone()).collect();
        let mut id = String::new();
        for attempt in 0..10_000u64 {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed) + attempt;
            let candidate = format!("p-{now_ms:x}-{counter:x}");
            if used_ids.contains(&candidate) {
                continue;
            }
            if self.models_dir.join(format!("{candidate}.json")).exists() {
                continue;
            }
            used_ids.insert(candidate.clone());
            id = candidate;
            break;
        }
        if id.is_empty() {
            return Err(ProjectEditError::Storage(
                "无法生成项目 ID，请稍后重试。".to_string(),
            ));
        }

        model.assign_identity(&id, now_ms);
        let model_path = self.models_dir.join(format!("{id}.json"));
        if let Err(err) = atomic_write(&model_path, source.as_bytes()) {
            return Err(ProjectEditError::Storage(format!(
                "无法保存项目文件：{err}"
            )));
        }

        let view = ProjectView {
            id: id.clone(),
            source_file: file_name,
            imported_at_ms: now_ms,
            source: Arc::new(source),
            model: Arc::new(model),
        };

        if let Err(err) = write_project_state(&self.projects_dir, &view) {
            let _ = fs::remove_file(&model_path);
            return Err(ProjectEditError::Storage(format!(
                "无法更新项目状态：{err}"
            )));
        }

        let mut projects = self.write_projects().map_err(ProjectEditError::Storage)?;
        projects.push(view.clone());
        sort_newest_first(&mut projects);
        Ok(view)
    }

    /// Update the display name and (optionally) description of a stored
    /// project.  The raw model file is left untouched; edited values are
    /// persisted in the project state and win over the original JSON.  Passing
    /// `None` for `description` keeps the current description.  Returns
    /// `Ok(None)` when the id does not exist.
    pub fn update_details(
        &self,
        id: &str,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<ProjectView>, ProjectEditError> {
        let new_name = normalize_project_name(name).map_err(ProjectEditError::Invalid)?;
        let requested_description = match description {
            Some(raw) => {
                Some(normalize_project_description(raw).map_err(ProjectEditError::Invalid)?)
            }
            None => None,
        };

        let _mutation = self.lock_mutations().map_err(ProjectEditError::Storage)?;
        let updated = {
            let projects = self.read_projects();
            let Some(position) = projects.iter().position(|project| project.id == id) else {
                return Ok(None);
            };
            let current = &projects[position];
            let next_description =
                requested_description.unwrap_or_else(|| current.model.project.description.clone());
            if current.model.project.name == new_name
                && current.model.project.description == next_description
            {
                return Ok(Some(current.clone()));
            }
            let mut model = (*current.model).clone();
            model.project.name = new_name;
            model.project.description = next_description;
            ProjectView {
                id: current.id.clone(),
                source_file: current.source_file.clone(),
                imported_at_ms: current.imported_at_ms,
                source: current.source.clone(),
                model: Arc::new(model),
            }
        };
        write_project_state(&self.projects_dir, &updated)
            .map_err(|err| ProjectEditError::Storage(format!("无法更新项目状态：{err}")))?;
        let mut projects = self.write_projects().map_err(ProjectEditError::Storage)?;
        if let Some(position) = projects.iter().position(|project| project.id == updated.id) {
            projects[position] = updated.clone();
        }
        Ok(Some(updated))
    }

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

    fn generate_database_id(&self, specs: &[DatabaseSpec], now_ms: u64) -> String {
        let used: HashSet<&str> = specs.iter().map(|db| db.id.as_str()).collect();
        loop {
            let counter = self.id_counter.fetch_add(1, Ordering::Relaxed);
            let candidate = format!("db-{now_ms:x}-{counter:x}");
            if !used.contains(candidate.as_str()) {
                return candidate;
            }
        }
    }

    fn commit_database_change(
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

    fn commit_table_change(&self, rebuilt: ProjectView) -> Result<ProjectView, TableEditError> {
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

    /// Remove a project's state shard and stored model file.
    /// Returns `Ok(false)` when the id does not exist.
    pub fn remove(&self, id: &str) -> Result<bool, String> {
        let _mutation = self.lock_mutations()?;
        if !self.read_projects().iter().any(|project| project.id == id) {
            return Ok(false);
        }
        if !is_safe_id(id) {
            return Err("项目 ID 不合法。".to_string());
        }

        let model_path = self.models_dir.join(format!("{id}.json"));
        if let Err(err) = fs::remove_file(&model_path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                eprintln!(
                    "提示：项目已移除，但模型文件 {} 删除失败（{err}）。",
                    model_path.as_path().display()
                );
            }
        }
        let project_dir = self.projects_dir.join(id);
        if let Err(err) = fs::remove_dir_all(&project_dir) {
            if err.kind() != std::io::ErrorKind::NotFound {
                eprintln!(
                    "提示：项目已移除，但状态目录 {} 删除失败（{err}）。",
                    project_dir.as_path().display()
                );
            }
        }

        let mut projects = self.write_projects()?;
        projects.retain(|project| project.id != id);
        Ok(true)
    }
}

impl CleanField {
    fn into_added(self, id: String) -> AddedFieldSpec {
        AddedFieldSpec {
            id,
            key: self.key,
            name: self.name,
            comment: self.comment,
            data_type: self.data_type,
            length: self.length,
            scale: self.scale,
            primary_key: self.primary_key,
            not_null: self.not_null,
            auto_increment: self.auto_increment,
            default_value: self.default_value,
            domain: self.domain.unwrap_or_default(),
            dict: self.dict.unwrap_or_default(),
        }
    }

    /// Apply the edit to a custom added field.  Changing the domain binding
    /// clears explicit type overrides so the domain's per-engine mapping takes
    /// effect; clearing the domain pins the currently displayed type.
    fn apply_to_added(&self, spec: &mut AddedFieldSpec, current: &Field) {
        spec.key = self.key.clone();
        spec.name = self.name.clone();
        spec.comment = self.comment.clone();
        spec.data_type = self.data_type.clone();
        spec.length = self.length.clone();
        spec.scale = self.scale.clone();
        spec.primary_key = self.primary_key;
        spec.not_null = self.not_null;
        spec.auto_increment = self.auto_increment;
        spec.default_value = self.default_value.clone();
        if let Some(domain) = &self.domain {
            if domain.trim() != current.domain_id.trim() {
                spec.domain = domain.clone();
                if domain.trim().is_empty() {
                    spec.data_type = current.base_type.clone();
                    spec.length = current.length.clone();
                    spec.scale = current.scale.clone();
                } else {
                    spec.data_type.clear();
                    spec.length.clear();
                    spec.scale.clear();
                }
            }
        }
        if let Some(dict) = &self.dict {
            if dict.trim() != current.dict_id.trim() {
                spec.dict = dict.clone();
            }
        }
    }

    fn into_override(
        self,
        original_key: String,
        existing: Option<&FieldOverrideSpec>,
        current: &Field,
    ) -> FieldOverrideSpec {
        let domain_changed = self
            .domain
            .as_ref()
            .is_some_and(|domain| domain.trim() != current.domain_id.trim());
        let dict_changed = self
            .dict
            .as_ref()
            .is_some_and(|dict| dict.trim() != current.dict_id.trim());
        let clearing_domain = domain_changed
            && self
                .domain
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty();

        let (data_type, length, scale) = if domain_changed {
            if clearing_domain {
                (
                    if current.base_type.is_empty() {
                        None
                    } else {
                        Some(current.base_type.clone())
                    },
                    if current.length.is_empty() {
                        None
                    } else {
                        Some(current.length.clone())
                    },
                    if current.scale.is_empty() {
                        None
                    } else {
                        Some(current.scale.clone())
                    },
                )
            } else {
                (None, None, None)
            }
        } else {
            let data_type = if self.data_type != current.base_type {
                Some(self.data_type)
            } else {
                existing.and_then(|field| field.data_type.clone())
            };
            let length = if self.length != current.length {
                Some(self.length)
            } else {
                existing.and_then(|field| field.length.clone())
            };
            let scale = if self.scale != current.scale {
                Some(self.scale)
            } else {
                existing.and_then(|field| field.scale.clone())
            };
            (data_type, length, scale)
        };

        let domain = match &self.domain {
            Some(domain) if domain_changed => Some(domain.clone()),
            Some(_) => existing.and_then(|field| field.domain.clone()),
            None => existing.and_then(|field| field.domain.clone()),
        };
        let dict = match &self.dict {
            Some(dict) if dict_changed => Some(dict.clone()),
            Some(_) => existing.and_then(|field| field.dict.clone()),
            None => existing.and_then(|field| field.dict.clone()),
        };

        FieldOverrideSpec {
            original_key,
            key: self.key,
            name: self.name,
            comment: self.comment,
            data_type,
            length,
            scale,
            primary_key: self.primary_key,
            not_null: self.not_null,
            auto_increment: self.auto_increment,
            default_value: self.default_value,
            domain,
            dict,
        }
    }
}

fn override_table_key(spec: &TableOverrideSpec) -> String {
    spec.key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| spec.original_key.trim().to_string())
}

fn override_field_key(spec: &FieldOverrideSpec) -> String {
    let key = spec.key.trim();
    if key.is_empty() {
        spec.original_key.trim().to_string()
    } else {
        key.to_string()
    }
}

fn find_table_override_index(overrides: &SchemaOverrides, table_key: &str) -> Option<usize> {
    overrides
        .table_overrides
        .iter()
        .position(|spec| override_table_key(spec) == table_key)
}

fn ensure_table_override_index(overrides: &mut SchemaOverrides, table_key: &str) -> usize {
    if let Some(index) = find_table_override_index(overrides, table_key) {
        index
    } else {
        overrides.table_overrides.push(TableOverrideSpec {
            original_key: table_key.to_string(),
            ..Default::default()
        });
        overrides.table_overrides.len() - 1
    }
}

fn model_groups(model: &ModelData) -> SchemaGroups {
    model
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
        .unwrap_or_default()
}

fn table_keys_match(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

/// Resolve a requested table key to its canonical stored key.  Exact matches
/// win; otherwise a case-insensitive match is accepted so lookups and the
/// duplicate check use the same semantics.
fn resolve_table_key(model: &ModelData, requested: &str) -> Option<String> {
    let target = requested.trim();
    let keys: Vec<String> = model_groups(model)
        .into_iter()
        .flat_map(|(_, _, tables)| tables.into_iter().map(|(key, _)| key))
        .collect();
    if let Some(exact) = keys.iter().find(|key| key.as_str() == target) {
        return Some(exact.clone());
    }
    keys.into_iter().find(|key| table_keys_match(key, target))
}

fn find_model_table<'a>(model: &'a ModelData, table_key: &str) -> Option<&'a crate::model::Table> {
    let requested = table_key.trim();
    let tables: Vec<&crate::model::Table> = model
        .databases
        .first()?
        .detail
        .groups
        .iter()
        .flat_map(|group| group.tables.iter())
        .collect();
    tables
        .iter()
        .copied()
        .find(|table| table.key == requested)
        .or_else(|| {
            tables
                .into_iter()
                .find(|table| table_keys_match(&table.key, requested))
        })
}

fn used_field_ids(model: &ModelData) -> HashSet<String> {
    model
        .databases
        .first()
        .map(|db| {
            db.detail
                .groups
                .iter()
                .flat_map(|group| group.tables.iter())
                .flat_map(|table| table.fields.iter())
                .map(|field| field.id.clone())
                .filter(|id| !id.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn normalize_field_edit(input: &FieldEdit) -> Result<CleanField, String> {
    Ok(CleanField {
        key: normalize_field_key(&input.key)?,
        name: normalize_limited_text(&input.name, "中文名称", MAX_FIELD_NAME_CHARS)?,
        comment: normalize_limited_text(&input.comment, "备注", MAX_FIELD_COMMENT_CHARS)?,
        data_type: normalize_limited_text(&input.data_type, "数据类型", MAX_FIELD_TYPE_CHARS)?,
        length: normalize_limited_text(&input.length, "长度", MAX_FIELD_LENGTH_CHARS)?,
        scale: normalize_limited_text(&input.scale, "精度", MAX_FIELD_LENGTH_CHARS)?,
        primary_key: input.primary_key,
        not_null: input.not_null,
        auto_increment: input.auto_increment,
        default_value: normalize_limited_text(
            &input.default_value,
            "默认值",
            MAX_FIELD_DEFAULT_CHARS,
        )?,
        domain: input
            .domain_key
            .as_ref()
            .map(|value| normalize_limited_text(value, "数据域", MAX_FIELD_KEY_CHARS))
            .transpose()?,
        dict: input
            .dict_key
            .as_ref()
            .map(|value| normalize_limited_text(value, "数据字典", MAX_FIELD_KEY_CHARS))
            .transpose()?,
    })
}

fn normalize_relation_ref(raw: &str, label: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(format!("{label}不能为空。"));
    }
    if value.chars().any(|ch| ch.is_control()) {
        return Err(format!("{label}不能包含换行或控制字符。"));
    }
    Ok(value.to_string())
}

fn normalize_relation_edit(
    model: &ModelData,
    input: &RelationEdit,
) -> Result<CleanRelation, String> {
    let relation = normalize_limited_text(&input.relation, "关联类型", MAX_RELATION_LABEL_CHARS)?;
    if relation.is_empty() {
        return Err("关联类型不能为空。".to_string());
    }
    let diagram_raw =
        normalize_limited_text(&input.diagram, "关系图名称", MAX_RELATION_DIAGRAM_CHARS)?;
    let diagram = if diagram_raw.is_empty() {
        "默认关系图".to_string()
    } else {
        diagram_raw
    };
    let source_table = normalize_relation_ref(&input.source_table, "源表")?;
    let source_field = normalize_relation_ref(&input.source_field, "源字段")?;
    let target_table = normalize_relation_ref(&input.target_table, "目标表")?;
    let target_field = normalize_relation_ref(&input.target_field, "目标字段")?;

    let Some(source) = find_model_table(model, &source_table) else {
        return Err(format!("源表「{source_table}」不存在。"));
    };
    let source_table = source.key.clone();
    if !source.fields.iter().any(|field| field.key == source_field) {
        return Err(format!(
            "源字段「{source_field}」在数据表「{source_table}」中不存在。"
        ));
    }
    let Some(target) = find_model_table(model, &target_table) else {
        return Err(format!("目标表「{target_table}」不存在。"));
    };
    let target_table = target.key.clone();
    if !target.fields.iter().any(|field| field.key == target_field) {
        return Err(format!(
            "目标字段「{target_field}」在数据表「{target_table}」中不存在。"
        ));
    }
    Ok(CleanRelation {
        relation,
        diagram,
        source_table,
        source_field,
        target_table,
        target_field,
    })
}

fn validate_field_bindings(model: &ModelData, clean: &mut CleanField) -> Result<(), String> {
    if let Some(domain) = clean.domain.clone() {
        let trimmed = domain.trim();
        if trimmed.is_empty() {
            clean.domain = Some(String::new());
        } else if let Some(found) = model.domains.iter().find(|item| {
            item.id.trim() == trimmed || item.def_key.trim().eq_ignore_ascii_case(trimmed)
        }) {
            clean.domain = Some(found.id.trim().to_string());
        } else {
            return Err(format!("数据域「{trimmed}」不存在。"));
        }
    }
    if let Some(dict) = clean.dict.clone() {
        let trimmed = dict.trim();
        if trimmed.is_empty() {
            clean.dict = Some(String::new());
        } else if let Some(found) = model.dictionaries.iter().find(|item| {
            item.id.trim() == trimmed || item.def_key.trim().eq_ignore_ascii_case(trimmed)
        }) {
            clean.dict = Some(found.id.trim().to_string());
        } else {
            return Err(format!("数据字典「{trimmed}」不存在。"));
        }
    }
    Ok(())
}

fn rename_index_fields(indexes: &mut [Index], old_key: &str, new_key: &str) {
    for index in indexes.iter_mut() {
        for field in index.fields.iter_mut() {
            if field.key.trim() == old_key {
                field.key = new_key.to_string();
            }
        }
    }
}

fn remove_field_from_indexes(overrides: &mut SchemaOverrides, table_key: &str, field_key: &str) {
    for table in overrides.added_tables.iter_mut() {
        if table_keys_match(&table.key, table_key) {
            for index in table.indexes.iter_mut() {
                index.fields.retain(|field| field.key.trim() != field_key);
            }
        }
    }
    for spec in overrides.table_overrides.iter_mut() {
        if table_keys_match(&override_table_key(spec), table_key) {
            for index in spec.added_indexes.iter_mut() {
                index.fields.retain(|field| field.key.trim() != field_key);
            }
            for index in spec.index_overrides.iter_mut() {
                index.fields.retain(|field| field.key.trim() != field_key);
            }
        }
    }
}

fn rename_field_in_indexes(
    overrides: &mut SchemaOverrides,
    table_key: &str,
    old_key: &str,
    new_key: &str,
) {
    for table in overrides.added_tables.iter_mut() {
        if table_keys_match(&table.key, table_key) {
            rename_index_fields(&mut table.indexes, old_key, new_key);
        }
    }
    for spec in overrides.table_overrides.iter_mut() {
        if table_keys_match(&override_table_key(spec), table_key) {
            rename_index_fields(&mut spec.added_indexes, old_key, new_key);
            for index in spec.index_overrides.iter_mut() {
                for field in index.fields.iter_mut() {
                    if field.key.trim() == old_key {
                        field.key = new_key.to_string();
                    }
                }
            }
        }
    }
}

fn normalize_properties(list: &[Property]) -> Result<Vec<Property>, String> {
    let mut out = Vec::with_capacity(list.len());
    let mut seen = HashSet::new();
    for item in list {
        let key = item.key.trim();
        if key.is_empty() {
            continue;
        }
        if key.chars().count() > MAX_FIELD_KEY_CHARS {
            return Err(format!("属性名不能超过 {MAX_FIELD_KEY_CHARS} 个字符。"));
        }
        if !seen.insert(key.to_lowercase()) {
            return Err(format!("属性名「{key}」重复。"));
        }
        let value = normalize_limited_text(&item.value, "属性值", MAX_FIELD_COMMENT_CHARS)?;
        out.push(Property {
            key: key.to_string(),
            value,
        });
    }
    Ok(out)
}

fn normalize_index_edit(
    table: &crate::model::Table,
    table_key: &str,
    original_key: Option<&str>,
    input: &IndexEdit,
) -> Result<Index, String> {
    let key = input.key.trim();
    if key.is_empty() {
        return Err("索引名不能为空。".to_string());
    }
    if key.chars().count() > MAX_FIELD_KEY_CHARS {
        return Err(format!("索引名不能超过 {MAX_FIELD_KEY_CHARS} 个字符。"));
    }
    if !key
        .chars()
        .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-' || ch == '$')
    {
        return Err("索引名只能包含字母、数字、下划线、连字符或 $。".to_string());
    }
    if table.indexes.iter().any(|item| {
        Some(item.key.trim()) != original_key && item.key.trim().eq_ignore_ascii_case(key)
    }) {
        return Err(format!("数据表「{table_key}」已存在同名索引「{key}」。"));
    }
    let caption = normalize_limited_text(&input.caption, "索引显示名称", MAX_TABLE_NAME_CHARS)?;
    let comment = normalize_limited_text(&input.comment, "索引备注", MAX_FIELD_COMMENT_CHARS)?;
    let mut fields = Vec::new();
    let mut seen = HashSet::new();
    for field in &input.fields {
        let field_key = field.key.trim();
        if field_key.is_empty() {
            continue;
        }
        if !table.fields.iter().any(|item| item.key == field_key) {
            return Err(format!(
                "索引字段「{field_key}」在数据表「{table_key}」中不存在。"
            ));
        }
        if !seen.insert(field_key.to_lowercase()) {
            return Err(format!("索引字段「{field_key}」重复。"));
        }
        fields.push(IndexField {
            key: field_key.to_string(),
            order: if field.order.trim().eq_ignore_ascii_case("D") {
                "D".to_string()
            } else {
                "A".to_string()
            },
        });
    }
    if fields.is_empty() {
        return Err("索引至少需要包含一个字段。".to_string());
    }
    Ok(Index {
        key: key.to_string(),
        caption,
        unique: input.unique,
        comment,
        fields,
    })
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

fn normalize_field_key(raw: &str) -> Result<String, String> {
    let key = raw.trim();
    if key.is_empty() {
        return Err("字段名不能为空。".to_string());
    }
    if key.chars().count() > MAX_FIELD_KEY_CHARS {
        return Err(format!("字段名不能超过 {MAX_FIELD_KEY_CHARS} 个字符。"));
    }
    if !key
        .chars()
        .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-' || ch == '$')
    {
        return Err(
            "字段名只能包含字母、数字、下划线、连字符或 $（不能包含空格或特殊符号）。".to_string(),
        );
    }
    Ok(key.to_string())
}

fn rebuild_project_with_databases(
    current: &ProjectView,
    specs: &[DatabaseSpec],
) -> Result<ProjectView, DatabaseEditError> {
    let schema = current.model.schema_overrides.clone();
    rebuild_project_with_schema(current, specs, &schema)
}

fn rebuild_project_with_schema(
    current: &ProjectView,
    specs: &[DatabaseSpec],
    schema_overrides: &SchemaOverrides,
) -> Result<ProjectView, DatabaseEditError> {
    let data = current.model.project_data.clone();
    rebuild_project_with_data(current, specs, schema_overrides, &data)
}

fn rebuild_project_with_data(
    current: &ProjectView,
    specs: &[DatabaseSpec],
    schema_overrides: &SchemaOverrides,
    data_overrides: &ProjectDataOverrides,
) -> Result<ProjectView, DatabaseEditError> {
    let mut model = build_model_with_state(
        current.source.as_str(),
        &current.source_file,
        Some(specs),
        Some(schema_overrides),
        Some(data_overrides),
    )
    .map_err(|err| DatabaseEditError::Storage(format!("无法重建项目结构：{err}")))?;
    // Structural changes must never undo user edits to the project name or
    // description.
    model.project.name = current.model.project.name.clone();
    model.project.description = current.model.project.description.clone();
    model.project.source_file = current.model.project.source_file.clone();
    model.assign_identity(&current.id, current.imported_at_ms);
    Ok(ProjectView {
        id: current.id.clone(),
        source_file: current.source_file.clone(),
        imported_at_ms: current.imported_at_ms,
        source: current.source.clone(),
        model: Arc::new(model),
    })
}

fn index_entry_for(project: &ProjectView) -> IndexEntry {
    IndexEntry {
        id: project.id.clone(),
        file_name: project.source_file.clone(),
        imported_at_ms: project.imported_at_ms,
        name: Some(project.model.project.name.clone()),
        description: Some(project.model.project.description.clone()),
        databases: Some(project.model.database_specs()),
        schema: schema_for_index(project),
        dicts: project.model.project_data.dicts.clone(),
        domains: project.model.project_data.domains.clone(),
        data_types: project.model.project_data.data_types.clone(),
        views: project.model.project_data.views.clone(),
    }
}

fn schema_for_index(project: &ProjectView) -> Option<SchemaOverrides> {
    if project.model.schema_overrides.is_empty() {
        None
    } else {
        Some(project.model.schema_overrides.clone())
    }
}

fn write_project_state(projects_dir: &Path, project: &ProjectView) -> Result<(), String> {
    let dir = projects_dir.join(&project.id);
    fs::create_dir_all(&dir)
        .map_err(|err| format!("无法创建项目状态目录 {}：{err}", dir.as_path().display()))?;
    let state = ProjectStateFile {
        version: INDEX_VERSION,
        entry: index_entry_for(project),
    };
    let mut bytes = serde_json::to_vec_pretty(&state).map_err(|err| err.to_string())?;
    bytes.push(b'\n');
    atomic_write(&dir.join("state.json"), &bytes).map_err(|err| err.to_string())
}

fn scan_projects(models_dir: &Path, projects_dir: &Path) -> Result<Vec<ProjectView>, String> {
    let mut projects = Vec::new();
    let mut project_dirs: Vec<PathBuf> = fs::read_dir(projects_dir)
        .map_err(|err| format!("无法读取项目状态目录 {}：{err}", projects_dir.display()))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    project_dirs.sort();

    for project_dir in project_dirs {
        let Some(dir_name) = project_dir.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !is_safe_id(dir_name) {
            eprintln!(
                "提示：跳过非法项目状态目录 {}。",
                project_dir.as_path().display()
            );
            continue;
        }
        let state_path = project_dir.join("state.json");
        let text = match fs::read_to_string(&state_path) {
            Ok(text) => text,
            Err(err) => {
                eprintln!(
                    "提示：跳过无法读取的项目状态文件 {}（{err}）。",
                    state_path.as_path().display()
                );
                continue;
            }
        };
        let state = match serde_json::from_str::<ProjectStateFile>(&text) {
            Ok(state) => state,
            Err(err) => {
                eprintln!(
                    "提示：跳过已损坏的项目状态文件 {}（{err}）。",
                    state_path.as_path().display()
                );
                continue;
            }
        };
        if state.version != 0 && state.version != INDEX_VERSION {
            eprintln!(
                "提示：跳过不受支持的项目状态版本 {}（{}）。",
                state.version,
                state_path.as_path().display()
            );
            continue;
        }
        if state.entry.id != dir_name {
            eprintln!(
                "提示：跳过项目状态目录 {}（内部 ID 不匹配）。",
                project_dir.as_path().display()
            );
            continue;
        }
        if let Some(view) = load_project_from_entry(models_dir, state.entry) {
            projects.push(view);
        }
    }
    sort_newest_first(&mut projects);
    Ok(projects)
}

fn load_project_from_entry(models_dir: &Path, entry: IndexEntry) -> Option<ProjectView> {
    if !is_safe_id(&entry.id) {
        eprintln!("提示：跳过非法项目 ID「{}」。", entry.id);
        return None;
    }
    let path = models_dir.join(format!("{}.json", entry.id));
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!(
                "提示：跳过无法读取的项目文件 {}（{err}）。",
                path.as_path().display()
            );
            return None;
        }
    };
    let file_name = if entry.file_name.trim().is_empty() || is_generated_placeholder_source(&source)
    {
        String::new()
    } else {
        sanitize_filename(&entry.file_name)
    };
    let project_data = ProjectDataOverrides {
        dicts: entry.dicts.clone(),
        domains: entry.domains.clone(),
        data_types: entry.data_types.clone(),
        views: entry.views.clone(),
    };
    let mut model = match build_model_with_state(
        &source,
        &file_name,
        entry.databases.as_deref(),
        entry.schema.as_ref(),
        Some(&project_data),
    ) {
        Ok(model) => model,
        Err(err) => {
            eprintln!(
                "提示：跳过无法解析的项目文件 {}（{err}）。",
                path.as_path().display()
            );
            return None;
        }
    };
    model.project.source_file = file_name.clone();
    if let Some(saved_name) = entry.name.as_deref() {
        if let Ok(valid_name) = normalize_project_name(saved_name) {
            model.project.name = valid_name;
        }
    }
    if let Some(saved_description) = entry.description.as_deref() {
        if let Ok(valid_description) = normalize_project_description(saved_description) {
            model.project.description = valid_description;
        }
    }
    model.assign_identity(&entry.id, entry.imported_at_ms);
    Some(ProjectView {
        id: entry.id,
        source_file: file_name,
        imported_at_ms: entry.imported_at_ms,
        source: Arc::new(source),
        model: Arc::new(model),
    })
}

fn acquire_store_lock(dir: &Path) -> Result<fs::File, String> {
    let path = dir.join(".dbmaner.lock");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Windows share_mode(0) denies other processes opening the lock file.
        options.share_mode(0);
    }
    let file = options
        .open(&path)
        .map_err(|err| format!("无法打开项目库锁文件 {}：{err}", path.as_path().display()))?;
    #[cfg(unix)]
    try_lock_exclusive(&file).map_err(|_| {
        format!(
            "存储目录 {} 已被另一个 dbManer 进程占用；请先关闭其他实例。",
            dir.display()
        )
    })?;
    let _ = file.set_len(0);
    let _ = std::io::Write::write_all(&mut &file, format!("{}\n", std::process::id()).as_bytes());
    Ok(file)
}

#[cfg(unix)]
fn try_lock_exclusive(file: &fs::File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn flock(fd: std::ffi::c_int, operation: std::ffi::c_int) -> std::ffi::c_int;
    }
    // LOCK_EX (2) | LOCK_NB (4): exclusive, non-blocking advisory lock.
    let rc = unsafe { flock(file.as_raw_fd(), 2 | 4) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "路径缺少父目录"))?;
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "dbManer".to_string());
    let nonce = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{file_name}.tmp-{}-{nonce}", std::process::id()));

    {
        use std::io::Write;
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The raw model file can contain imported JDBC credentials; keep it
        // readable only by the current user.
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    if let Err(err) = fs::rename(&tmp, path) {
        // Keep the previous file intact instead of deleting it first; callers
        // see the error and can retry without a data-loss window.
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    #[cfg(unix)]
    {
        // Best-effort directory fsync so the rename itself is durable.
        if let Ok(dir) = fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

fn sort_newest_first(projects: &mut [ProjectView]) {
    projects.sort_by(|a, b| {
        b.imported_at_ms
            .cmp(&a.imported_at_ms)
            .then_with(|| b.id.cmp(&a.id))
    });
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn normalize_project_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("项目名称不能为空。".to_string());
    }
    if name.chars().any(|ch| ch.is_control()) {
        return Err("项目名称不能包含换行或控制字符。".to_string());
    }
    if name.chars().count() > MAX_PROJECT_NAME_CHARS {
        return Err(format!(
            "项目名称不能超过 {MAX_PROJECT_NAME_CHARS} 个字符。"
        ));
    }
    Ok(name.to_string())
}

fn support_type_id(model: &ModelData, support_key: &str) -> String {
    if support_key.is_empty() {
        return String::new();
    }
    if let Some(id) = model.type_support_ids.get(support_key) {
        return id.clone();
    }
    model
        .type_support_ids
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(support_key))
        .map(|(_, id)| id.clone())
        .unwrap_or_default()
}

fn normalize_limited_text(raw: &str, label: &str, max_chars: usize) -> Result<String, String> {
    let value = raw.trim();
    if value.chars().any(|ch| ch.is_control()) {
        return Err(format!("{label}不能包含换行或控制字符。"));
    }
    if value.chars().count() > max_chars {
        return Err(format!("{label}不能超过 {max_chars} 个字符。"));
    }
    Ok(value.to_string())
}

fn normalize_table_key(raw: &str) -> Result<String, String> {
    let key = raw.trim();
    if key.is_empty() {
        return Err("表名不能为空。".to_string());
    }
    if key.chars().count() > MAX_TABLE_KEY_CHARS {
        return Err(format!("表名不能超过 {MAX_TABLE_KEY_CHARS} 个字符。"));
    }
    if !key
        .chars()
        .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-' || ch == '$')
    {
        return Err(
            "表名只能包含字母、数字、下划线、连字符或 $（不能包含空格或特殊符号）。".to_string(),
        );
    }
    Ok(key.to_string())
}

fn normalize_group_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("分组名称不能为空。".to_string());
    }
    if name.chars().any(|ch| ch.is_control()) {
        return Err("分组名称不能包含换行或控制字符。".to_string());
    }
    if name.chars().count() > MAX_GROUP_NAME_CHARS {
        return Err(format!("分组名称不能超过 {MAX_GROUP_NAME_CHARS} 个字符。"));
    }
    Ok(name.to_string())
}

fn normalize_table_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.chars().any(|ch| ch.is_control()) {
        return Err("显示名称不能包含换行或控制字符。".to_string());
    }
    if name.chars().count() > MAX_TABLE_NAME_CHARS {
        return Err(format!("显示名称不能超过 {MAX_TABLE_NAME_CHARS} 个字符。"));
    }
    Ok(name.to_string())
}

fn normalize_database_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("数据库名称不能为空。".to_string());
    }
    if name.chars().any(|ch| ch.is_control()) {
        return Err("数据库名称不能包含换行或控制字符。".to_string());
    }
    if name.chars().count() > MAX_DATABASE_NAME_CHARS {
        return Err(format!(
            "数据库名称不能超过 {MAX_DATABASE_NAME_CHARS} 个字符。"
        ));
    }
    Ok(name.to_string())
}

fn ensure_unique_database_name(
    specs: &[DatabaseSpec],
    candidate: &str,
    skip_id: Option<&str>,
) -> Result<(), String> {
    let key = candidate.to_lowercase();
    if let Some(existing) = specs
        .iter()
        .find(|db| Some(db.id.as_str()) != skip_id && db.name.trim().to_lowercase() == key)
    {
        return Err(format!(
            "已存在同名数据库「{}」，请换一个名称。",
            existing.name
        ));
    }
    Ok(())
}

fn normalize_project_description(raw: &str) -> Result<String, String> {
    let description = raw.trim();
    if description.chars().any(|ch| ch.is_control()) {
        return Err("项目描述不能包含换行或控制字符。".to_string());
    }
    if description.chars().count() > MAX_PROJECT_DESCRIPTION_CHARS {
        return Err(format!(
            "项目描述不能超过 {MAX_PROJECT_DESCRIPTION_CHARS} 个字符。"
        ));
    }
    Ok(description.to_string())
}

/// File names are only used for display; never turn them into storage paths.
/// New projects are stored with the placeholder JSON produced by
/// `create_project` (all collections empty and no extra keys).  Such projects
/// have no source JSON file, even when older state files still recorded a
/// synthetic `"<name>.json"` file name.
fn is_generated_placeholder_source(source: &str) -> bool {
    let Ok(value) =
        serde_json::from_str::<serde_json::Value>(source.trim_start_matches('\u{feff}'))
    else {
        return false;
    };
    let Some(obj) = value.as_object() else {
        return false;
    };
    const EXPECTED_KEYS: [&str; 11] = [
        "dataTypeMapping",
        "dbConn",
        "dbConns",
        "describe",
        "diagrams",
        "domains",
        "entities",
        "name",
        "profile",
        "version",
        "viewGroups",
    ];
    if obj.len() != EXPECTED_KEYS.len() || EXPECTED_KEYS.iter().any(|key| !obj.contains_key(*key)) {
        return false;
    }
    let empty_array = |key: &str| {
        obj.get(key)
            .and_then(serde_json::Value::as_array)
            .is_some_and(Vec::is_empty)
    };
    if ![
        "dbConn",
        "dbConns",
        "diagrams",
        "domains",
        "entities",
        "viewGroups",
    ]
    .iter()
    .all(|key| empty_array(key))
    {
        return false;
    }
    let empty_nested = |outer: &str, inner: &str| {
        obj.get(outer)
            .and_then(serde_json::Value::as_object)
            .is_some_and(|nested| {
                nested.len() == 1
                    && nested
                        .get(inner)
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(Vec::is_empty)
            })
    };
    if !empty_nested("dataTypeMapping", "mappings") || !empty_nested("profile", "dataTypeSupports")
    {
        return false;
    }
    obj.get("name").is_some_and(serde_json::Value::is_string)
        && obj
            .get("describe")
            .is_some_and(serde_json::Value::is_string)
        && obj.get("version").is_some_and(serde_json::Value::is_string)
}

fn sanitize_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>();
    let trimmed = base.trim();
    if trimmed.is_empty() {
        return DEFAULT_FILENAME.to_string();
    }
    trimmed.chars().take(MAX_FILENAME_CHARS).collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;

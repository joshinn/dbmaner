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

mod assets;
mod schema;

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
    project_view_from_source(entry, source, true)
}

/// Rebuild a project view from persisted model/state bytes, e.g. a historical
/// Git snapshot.  Uses the same validation as loading a local project.
pub(crate) fn project_view_from_snapshot(
    id: &str,
    model_bytes: &[u8],
    state_bytes: &[u8],
) -> Option<ProjectView> {
    if !is_safe_id(id) {
        return None;
    }
    let source = std::str::from_utf8(model_bytes).ok()?.to_string();
    let state_text = std::str::from_utf8(state_bytes).ok()?;
    let state = serde_json::from_str::<ProjectStateFile>(state_text).ok()?;
    if state.version != 0 && state.version != INDEX_VERSION {
        return None;
    }
    if state.entry.id != id {
        return None;
    }
    project_view_from_source(state.entry, source, false)
}

fn project_view_from_source(entry: IndexEntry, source: String, warn: bool) -> Option<ProjectView> {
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
            if warn {
                eprintln!("提示：跳过无法解析的项目文件「{}」（{err}）。", entry.id);
            }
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

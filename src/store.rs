//! Local, persistent project library.
//!
//! Every imported JSON file becomes one project.  The original file text is
//! stored under `<store>/models/<id>.json`, while each project's metadata and
//! overrides live in its own `<store>/projects/<id>/state.json` shard.  The
//! legacy monolithic `<store>/index.json` layout is migrated on first open.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::model::{
    build_model, build_model_with_overrides, engine_definition, export_model_json, AddedFieldSpec,
    AddedGroupSpec, AddedTableSpec, DatabaseSpec, Field, FieldOverrideSpec, GroupOverrideSpec,
    ModelData, ProjectSummary, RelationSpec, SchemaOverrides, TableOverrideSpec,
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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    projects: Vec<IndexEntry>,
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
    /// Cross-process single-instance lock; released automatically on drop.
    _lock: fs::File,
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

        let mut projects = Vec::new();
        let mut project_dirs: Vec<PathBuf> = fs::read_dir(&projects_dir)
            .map_err(|err| {
                format!(
                    "无法读取项目状态目录 {}：{err}",
                    projects_dir.as_path().display()
                )
            })?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        project_dirs.sort();

        if project_dirs.is_empty() {
            // One-time migration from the legacy monolithic index.json layout.
            let index_path = dir.join("index.json");
            if index_path.exists() {
                let text = fs::read_to_string(&index_path).map_err(|err| {
                    format!("无法读取项目索引 {}：{err}", index_path.as_path().display())
                })?;
                let index = if text.trim().is_empty() {
                    IndexFile::default()
                } else {
                    serde_json::from_str::<IndexFile>(&text).map_err(|err| {
                        format!(
                            "项目索引文件 {} 已损坏：{err}。请修复或删除该文件后重试。",
                            index_path.as_path().display()
                        )
                    })?
                };
                validate_index_version(&index_path, index.version)?;
                let mut migrated_all = true;
                for entry in index.projects {
                    let Some(view) = load_project_from_entry(&models_dir, entry) else {
                        continue;
                    };
                    if let Err(err) = write_project_state(&projects_dir, &view) {
                        eprintln!(
                            "提示：无法迁移项目「{}」到分片状态（{err}），保留旧索引以避免数据丢失。",
                            view.id
                        );
                        migrated_all = false;
                        break;
                    }
                    projects.push(view);
                }
                if migrated_all {
                    let migrated_path = dir.join("index.json.migrated");
                    if let Err(err) = fs::rename(&index_path, &migrated_path) {
                        eprintln!("提示：旧项目索引迁移成功，但重命名旧文件失败（{err}）。");
                    }
                }
            }
        } else {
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
                if let Some(view) = load_project_from_entry(&models_dir, state.entry) {
                    projects.push(view);
                }
            }
        }

        sort_newest_first(&mut projects);

        Ok(Self {
            dir,
            models_dir,
            projects_dir,
            projects: RwLock::new(projects),
            mutation_lock: Mutex::new(()),
            id_counter: AtomicU64::new(0),
            _lock: lock,
        })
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
        let model = build_model(source, &file_name).map_err(ProjectEditError::Invalid)?;

        let _mutation = self.lock_mutations().map_err(ProjectEditError::Storage)?;
        if let Some(existing) = self
            .read_projects()
            .iter()
            .find(|project| project.source.as_str() == source)
        {
            return Ok(ImportOutcome::Duplicate(existing.clone()));
        }

        let view = self.persist_new_project(file_name, source.to_string(), model)?;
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
        let file_name = sanitize_filename(&format!("{clean_name}.json"));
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
        let model = build_model(&source, &file_name).map_err(ProjectEditError::Invalid)?;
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
    pub fn add_table(
        &self,
        project_id: &str,
        key: &str,
        name: &str,
        group_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        let clean_key = normalize_table_key(key).map_err(TableEditError::Invalid)?;
        let clean_name = normalize_table_name(name).map_err(TableEditError::Invalid)?;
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
        let requested_group = group_id.trim();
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
            comment: String::new(),
            group_id: effective_group_id,
            fields: Vec::new(),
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
    pub fn update_table(
        &self,
        project_id: &str,
        table_key: &str,
        key: &str,
        name: &str,
        group_id: &str,
    ) -> Result<ProjectView, TableEditError> {
        let clean_key = normalize_table_key(key).map_err(TableEditError::Invalid)?;
        let clean_name = normalize_table_name(name).map_err(TableEditError::Invalid)?;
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
        let requested_group = group_id.trim();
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
        } else if let Some(index) = find_table_override_index(&overrides, &target_key) {
            let spec = &mut overrides.table_overrides[index];
            spec.key = Some(clean_key);
            spec.name = Some(clean_name);
            spec.group_id = Some(effective_group_id);
        } else {
            overrides.table_overrides.push(TableOverrideSpec {
                original_key: target_key.clone(),
                key: Some(clean_key),
                name: Some(clean_name),
                group_id: Some(effective_group_id),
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
        let clean = normalize_field_edit(input).map_err(TableEditError::Invalid)?;
        let requested_table_key = table_key.trim().to_string();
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
        let clean = normalize_field_edit(input).map_err(TableEditError::Invalid)?;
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
            clean.apply_to_added(field_spec);
        } else {
            let index = ensure_table_override_index(&mut overrides, &table_key);
            let spec = &mut overrides.table_overrides[index];
            if let Some(field_spec) = spec
                .added_fields
                .iter_mut()
                .find(|field| field.key == field_key)
            {
                clean.apply_to_added(field_spec);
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
        }
    }

    fn apply_to_added(&self, spec: &mut AddedFieldSpec) {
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
    }

    fn into_override(
        self,
        original_key: String,
        existing: Option<&FieldOverrideSpec>,
        current: &Field,
    ) -> FieldOverrideSpec {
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
    let mut model = build_model_with_overrides(
        current.source.as_str(),
        &current.source_file,
        Some(specs),
        Some(schema_overrides),
    )
    .map_err(|err| DatabaseEditError::Storage(format!("无法重建项目结构：{err}")))?;
    // Structural changes must never undo user edits to the project name or
    // description.
    model.project.name = current.model.project.name.clone();
    model.project.description = current.model.project.description.clone();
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
    let bytes = serde_json::to_vec_pretty(&state).map_err(|err| err.to_string())?;
    atomic_write(&dir.join("state.json"), &bytes).map_err(|err| err.to_string())
}

fn validate_index_version(index_path: &Path, version: u32) -> Result<(), String> {
    if version != 0 && version != INDEX_VERSION {
        return Err(format!(
            "项目索引文件 {} 的版本为 {}，当前 dbManer 仅支持索引版本 {}；请使用匹配版本或备份后重建项目库。",
            index_path.display(),
            version,
            INDEX_VERSION
        ));
    }
    Ok(())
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
    let file_name = sanitize_filename(&entry.file_name);
    let mut model = match build_model_with_overrides(
        &source,
        &file_name,
        entry.databases.as_deref(),
        entry.schema.as_ref(),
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

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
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
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_source() -> String {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdma.json");
        fs::read_to_string(path).expect("sample fixture should be readable")
    }

    fn temp_store_dir(label: &str) -> PathBuf {
        let nonce = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "dbManer-store-{label}-{}-{nonce}",
            std::process::id()
        ))
    }

    #[test]
    fn imports_persists_duplicates_and_removes_projects() {
        let dir = temp_store_dir("roundtrip");
        let source = sample_source();

        let store = ProjectStore::open(&dir).unwrap();
        assert_eq!(store.count(), 0);

        let created = store.import_str("巡检项目.json", &source).unwrap();
        assert!(created.created());
        let first = created.view().clone();
        assert_eq!(first.model.project.name, "智能巡检121");
        assert_eq!(first.source_file, "巡检项目.json");
        assert_eq!(first.summary().database_count, 2);
        assert_eq!(first.summary().table_count, 56);
        assert!(first.summary().imported_at > 0);

        // Same content again is skipped.
        let duplicate = store.import_str("另一个文件名.json", &source).unwrap();
        assert!(!duplicate.created());
        assert_eq!(duplicate.view().id, first.id);
        assert_eq!(store.count(), 1);

        // A distinct model becomes a second project.
        let renamed = source.replace("智能巡检121", "巡检项目二期");
        let second = store.import_str("二期.json", &renamed).unwrap();
        assert!(second.created());
        assert_eq!(second.view().model.project.name, "巡检项目二期");
        assert_eq!(store.count(), 2);
        assert_eq!(store.list_summaries()[0].id, second.view().id);

        // Editing trims inputs, validates them and updates summaries.
        let edited = store
            .update_details(&first.id, "  巡检项目·改  ", Some("  改造项目描述  "))
            .unwrap()
            .unwrap();
        assert_eq!(edited.model.project.name, "巡检项目·改");
        assert_eq!(edited.model.project.description, "改造项目描述");
        assert_eq!(edited.summary().name, "巡检项目·改");
        assert_eq!(edited.summary().description, "改造项目描述");
        assert_eq!(store.get(&first.id).unwrap().summary().name, "巡检项目·改");

        // Omitting the description keeps the previous one.
        let renamed_only = store
            .update_details(&first.id, "巡检项目·改二", None)
            .unwrap()
            .unwrap();
        assert_eq!(renamed_only.model.project.name, "巡检项目·改二");
        assert_eq!(renamed_only.model.project.description, "改造项目描述");

        // An empty description is allowed, then we set it back for persistence.
        let cleared = store
            .update_details(&first.id, "巡检项目·改二", Some("   "))
            .unwrap()
            .unwrap();
        assert_eq!(cleared.model.project.description, "");
        let final_edit = store
            .update_details(&first.id, "巡检项目·改二", Some("  改造项目描述  "))
            .unwrap()
            .unwrap();
        assert_eq!(final_edit.model.project.description, "改造项目描述");

        assert!(store
            .update_details(&first.id, "   ", Some("描述"))
            .is_err());
        assert!(store
            .update_details(&first.id, "名称\n换行", Some("描述"))
            .is_err());
        assert!(store
            .update_details(&first.id, &"长".repeat(81), None)
            .is_err());
        assert!(store
            .update_details(&first.id, "正常名称", Some("描述\n换行"))
            .is_err());
        assert!(store
            .update_details(&first.id, "正常名称", Some(&"长".repeat(301)))
            .is_err());
        assert!(store
            .update_details("missing-id", "新名称", None)
            .unwrap()
            .is_none());
        assert_eq!(
            store.get(&first.id).unwrap().model.project.name,
            "巡检项目·改二"
        );
        assert_eq!(
            store.get(&first.id).unwrap().model.project.description,
            "改造项目描述"
        );

        // Invalid JSON is rejected without touching the library.
        let bad = store.import_str("bad.json", "{ broken").unwrap_err();
        assert!(bad.message().contains("JSON"));
        assert_eq!(store.count(), 2);

        // Files are really on disk: raw model plus per-project state shard.
        assert!(!dir.join("index.json").exists());
        assert!(dir
            .join("projects")
            .join(&first.id)
            .join("state.json")
            .exists());
        assert!(dir
            .join("models")
            .join(format!("{}.json", first.id))
            .exists());
        drop(store);

        // Reopening restores both projects from disk.
        let reopened = ProjectStore::open(&dir).unwrap();
        assert_eq!(reopened.count(), 2);
        let restored = reopened.get(&first.id).unwrap();
        assert_eq!(restored.model.project.name, "巡检项目·改二");
        assert_eq!(restored.model.project.description, "改造项目描述");
        assert_eq!(restored.summary().name, "巡检项目·改二");
        assert_eq!(restored.summary().description, "改造项目描述");
        assert_eq!(restored.model.project.source_file, "巡检项目.json");
        assert_eq!(restored.source_file, "巡检项目.json");
        assert_eq!(restored.model.databases.len(), 2);
        assert_eq!(restored.model.databases[0].summary.table_count, 56);

        // Remove one project; the other remains after another reopen.
        assert!(reopened.remove(&first.id).unwrap());
        assert!(!reopened.remove(&first.id).unwrap());
        assert_eq!(reopened.count(), 1);
        assert!(!dir
            .join("models")
            .join(format!("{}.json", first.id))
            .exists());
        drop(reopened);

        let reopened_again = ProjectStore::open(&dir).unwrap();
        assert_eq!(reopened_again.count(), 1);
        assert_eq!(
            reopened_again
                .get(&second.view().id)
                .unwrap()
                .model
                .project
                .name,
            "巡检项目二期"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn adds_updates_removes_and_persists_databases() {
        let dir = temp_store_dir("databases");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();

        let created = store.import_str("巡检项目.json", &source).unwrap();
        let pid = created.view().id.clone();
        store
            .update_details(&pid, "项目改名", Some("项目描述"))
            .unwrap()
            .unwrap();

        // Add a logical database: only the name is customizable.
        let added = store.add_database(&pid, "  报表库  ").unwrap();
        assert_eq!(added.model.databases.len(), 3);
        let added_db = added
            .model
            .databases
            .iter()
            .find(|db| db.summary.name == "报表库")
            .unwrap();
        assert_eq!(added_db.summary.engine, "逻辑模型");
        assert_eq!(added_db.summary.engine_key, "generic");
        assert_eq!(added_db.summary.table_count, 56);
        assert_eq!(added_db.summary.index_count, 19);
        assert_eq!(added_db.summary.relation_count, 4);
        assert!(added_db.summary.id.starts_with("db-"));
        let added_id = added_db.summary.id.clone();
        // Database changes must preserve edited project metadata.
        assert_eq!(added.model.project.name, "项目改名");
        assert_eq!(added.model.project.description, "项目描述");

        // Duplicate / invalid names are rejected.
        let duplicate = store.add_database(&pid, "HPMS").unwrap_err();
        assert!(matches!(duplicate, DatabaseEditError::Invalid(ref m) if m.contains("同名数据库")));
        assert!(matches!(
            store.add_database(&pid, "   ").unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));
        assert!(matches!(
            store.add_database(&pid, &"库".repeat(81)).unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));

        // Rename an existing database.
        let renamed = store
            .update_database(&pid, &added_id, "  数据仓库  ")
            .unwrap();
        assert_eq!(
            renamed
                .model
                .databases
                .iter()
                .find(|db| db.summary.id == added_id)
                .unwrap()
                .summary
                .name,
            "数据仓库"
        );
        assert_eq!(renamed.model.project.name, "项目改名");
        assert_eq!(
            store
                .update_database("missing", &added_id, "x")
                .unwrap_err(),
            DatabaseEditError::ProjectNotFound
        );
        assert_eq!(
            store.update_database(&pid, "missing-db", "x").unwrap_err(),
            DatabaseEditError::DatabaseNotFound
        );
        assert!(matches!(
            store
                .update_database(&pid, &added_id, "hpms_gbase")
                .unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));
        // Renaming a database to its own name is a harmless no-op.
        let same = store.update_database(&pid, &added_id, "数据仓库").unwrap();
        assert_eq!(same.model.databases.len(), 3);

        // Custom databases and project metadata survive a reopen.
        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        let view = reopened.get(&pid).unwrap();
        let names: Vec<&str> = view
            .model
            .databases
            .iter()
            .map(|db| db.summary.name.as_str())
            .collect();
        assert_eq!(names, vec!["hpms", "hpms_gbase", "数据仓库"]);
        assert_eq!(view.model.project.name, "项目改名");
        assert_eq!(view.model.project.description, "项目描述");

        // Remove a raw database; tables stay in the project.
        let first_db_id = view.model.databases[0].summary.id.clone();
        let after_remove = reopened.remove_database(&pid, &first_db_id).unwrap();
        assert_eq!(after_remove.model.databases.len(), 2);
        assert!(after_remove
            .model
            .databases
            .iter()
            .all(|db| db.summary.id != first_db_id));
        assert_eq!(after_remove.model.project.table_count, 56);
        assert_eq!(
            reopened.remove_database(&pid, &first_db_id).unwrap_err(),
            DatabaseEditError::DatabaseNotFound
        );
        assert_eq!(
            reopened
                .remove_database("missing", &first_db_id)
                .unwrap_err(),
            DatabaseEditError::ProjectNotFound
        );

        // Remove the remaining databases; zero databases is a valid state.
        let remaining_ids: Vec<String> = after_remove
            .model
            .databases
            .iter()
            .map(|db| db.summary.id.clone())
            .collect();
        let mut last = after_remove;
        for id in remaining_ids {
            last = reopened.remove_database(&pid, &id).unwrap();
        }
        assert_eq!(last.model.databases.len(), 0);
        assert_eq!(last.summary().database_count, 0);
        assert_eq!(last.model.project.table_count, 56);
        assert_eq!(last.model.project.name, "项目改名");
        drop(reopened);

        let reopened_empty = ProjectStore::open(&dir).unwrap();
        assert_eq!(reopened_empty.get(&pid).unwrap().model.databases.len(), 0);
        assert_eq!(
            reopened_empty.get(&pid).unwrap().model.project.name,
            "项目改名"
        );

        // Even with zero databases a new one can be added later.
        let added_again = reopened_empty.add_database(&pid, "新库").unwrap();
        assert_eq!(added_again.model.databases.len(), 1);
        assert_eq!(added_again.model.databases[0].summary.name, "新库");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn updates_database_info_engines_and_persists() {
        let dir = temp_store_dir("db-info");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("巡检项目.json", &source).unwrap();
        let pid = created.view().id.clone();
        store
            .update_details(&pid, "项目改名", Some("项目描述"))
            .unwrap()
            .unwrap();
        let hpms_id = "B91EFCA5-201B-4719-B1BC-8F31036F404D";

        // Switch MySQL -> GBase 8s and edit connection info.
        let updated = store
            .update_database_info(
                &pid,
                hpms_id,
                &DatabaseInfoUpdate {
                    name: "主业务库".to_string(),
                    engine_key: Some("gbase".to_string()),
                    host: Some("10.0.0.5".to_string()),
                    port: Some(Some(5432)),
                    database: Some("maindb".to_string()),
                    driver: Some("com.custom.Driver".to_string()),
                },
            )
            .unwrap();
        let mut db = updated
            .model
            .databases
            .iter()
            .find(|db| db.summary.id == hpms_id)
            .unwrap();
        assert_eq!(db.summary.name, "主业务库");
        assert_eq!(db.summary.engine, "GBase 8s");
        assert_eq!(db.summary.engine_key, "gbase");
        assert_eq!(db.summary.host, "10.0.0.5");
        assert_eq!(db.summary.port, Some(5432));
        assert_eq!(db.summary.database, "maindb");
        assert_eq!(db.summary.endpoint, "10.0.0.5:5432");
        assert_eq!(db.summary.driver, "com.custom.Driver");
        assert_eq!(
            db.summary.id, hpms_id,
            "database id must stay stable across engine changes"
        );
        let field = |db: &crate::model::DatabaseRecord, table_key: &str, field_key: &str| {
            db.detail
                .groups
                .iter()
                .flat_map(|group| group.tables.iter())
                .find(|table| table.key == table_key)
                .unwrap()
                .fields
                .iter()
                .find(|field| field.key == field_key)
                .unwrap()
                .display_type
                .clone()
        };
        assert_eq!(field(db, "inspection_line", "CREATED_TIME"), "DATE");
        // Editing database info preserves edited project metadata.
        assert_eq!(updated.model.project.name, "项目改名");
        assert_eq!(updated.model.project.description, "项目描述");

        // Switch to MySQL without supplying connection fields: engine/driver
        // defaults apply, other existing fields stay.
        let mysql = store
            .update_database_info(
                &pid,
                hpms_id,
                &DatabaseInfoUpdate {
                    name: "主业务库".to_string(),
                    engine_key: Some("mysql".to_string()),
                    host: None,
                    port: None,
                    database: None,
                    driver: None,
                },
            )
            .unwrap();
        db = mysql
            .model
            .databases
            .iter()
            .find(|db| db.summary.id == hpms_id)
            .unwrap();
        assert_eq!(db.summary.engine, "MySQL");
        assert_eq!(db.summary.driver, "com.mysql.cj.jdbc.Driver");
        assert_eq!(db.summary.host, "10.0.0.5");
        assert_eq!(db.summary.port, Some(5432));
        assert_eq!(db.summary.database, "maindb");
        assert_eq!(field(db, "inspection_line", "CREATED_TIME"), "DATETIME");

        // Logical model clears connection fields and uses logical type names.
        let logical = store
            .update_database_info(
                &pid,
                hpms_id,
                &DatabaseInfoUpdate {
                    name: "逻辑库".to_string(),
                    engine_key: Some("generic".to_string()),
                    host: Some("ignored.example".to_string()),
                    port: Some(Some(1234)),
                    database: Some("ignored".to_string()),
                    driver: Some("ignored.Driver".to_string()),
                },
            )
            .unwrap();
        db = logical
            .model
            .databases
            .iter()
            .find(|db| db.summary.id == hpms_id)
            .unwrap();
        assert_eq!(db.summary.engine, "逻辑模型");
        assert_eq!(db.summary.engine_key, "generic");
        assert_eq!(db.summary.host, "");
        assert_eq!(db.summary.port, None);
        assert_eq!(db.summary.database, "");
        assert_eq!(db.summary.endpoint, "");
        assert_eq!(db.summary.driver, "");
        assert_eq!(field(db, "inspection_line", "CREATED_TIME"), "日期");

        // Oracle is available as a common engine and uses its own mapping.
        let oracle = store
            .update_database_info(
                &pid,
                hpms_id,
                &DatabaseInfoUpdate {
                    name: "主业务库".to_string(),
                    engine_key: Some("oracle".to_string()),
                    host: Some("db.internal".to_string()),
                    port: Some(Some(1521)),
                    database: Some("ORCL".to_string()),
                    driver: Some("oracle.jdbc.OracleDriver".to_string()),
                },
            )
            .unwrap();
        db = oracle
            .model
            .databases
            .iter()
            .find(|db| db.summary.id == hpms_id)
            .unwrap();
        assert_eq!(db.summary.engine, "Oracle");
        assert_eq!(db.summary.engine_key, "oracle");
        assert_eq!(db.summary.endpoint, "db.internal:1521");

        // Omitted engine keeps the current engine; host-only edits recompute endpoint.
        let host_only = store
            .update_database_info(
                &pid,
                hpms_id,
                &DatabaseInfoUpdate {
                    name: "主业务库".to_string(),
                    engine_key: None,
                    host: Some("10.2.2.2".to_string()),
                    port: None,
                    database: None,
                    driver: None,
                },
            )
            .unwrap();
        db = host_only
            .model
            .databases
            .iter()
            .find(|db| db.summary.id == hpms_id)
            .unwrap();
        assert_eq!(db.summary.engine, "Oracle");
        assert_eq!(db.summary.endpoint, "10.2.2.2:1521");
        assert_eq!(db.summary.database, "ORCL");

        // Validation failures leave the database untouched.
        assert!(matches!(
            store
                .update_database_info(
                    &pid,
                    hpms_id,
                    &DatabaseInfoUpdate {
                        name: "  ".to_string(),
                        engine_key: None,
                        host: None,
                        port: None,
                        database: None,
                        driver: None,
                    },
                )
                .unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .update_database_info(
                    &pid,
                    hpms_id,
                    &DatabaseInfoUpdate {
                        name: "主业务库".to_string(),
                        engine_key: Some("not-an-engine".to_string()),
                        host: None,
                        port: None,
                        database: None,
                        driver: None,
                    },
                )
                .unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .update_database_info(
                    &pid,
                    hpms_id,
                    &DatabaseInfoUpdate {
                        name: "主业务库".to_string(),
                        engine_key: Some("mysql".to_string()),
                        host: Some("换\n行".to_string()),
                        port: None,
                        database: None,
                        driver: None,
                    },
                )
                .unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .update_database_info(
                    &pid,
                    hpms_id,
                    &DatabaseInfoUpdate {
                        name: "hpms_gbase".to_string(),
                        engine_key: None,
                        host: None,
                        port: None,
                        database: None,
                        driver: None,
                    },
                )
                .unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));
        assert_eq!(
            store
                .update_database_info(
                    "missing",
                    hpms_id,
                    &DatabaseInfoUpdate {
                        name: "x".to_string(),
                        engine_key: None,
                        host: None,
                        port: None,
                        database: None,
                        driver: None,
                    },
                )
                .unwrap_err(),
            DatabaseEditError::ProjectNotFound
        );

        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        let persisted = reopened.get(&pid).unwrap();
        let db = persisted
            .model
            .databases
            .iter()
            .find(|db| db.summary.id == hpms_id)
            .unwrap();
        assert_eq!(db.summary.name, "主业务库");
        assert_eq!(db.summary.engine, "Oracle");
        assert_eq!(db.summary.host, "10.2.2.2");
        assert_eq!(db.summary.port, Some(1521));
        assert_eq!(db.summary.endpoint, "10.2.2.2:1521");
        assert_eq!(db.summary.driver, "oracle.jdbc.OracleDriver");
        assert_eq!(persisted.model.project.name, "项目改名");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn adds_removes_and_persists_tables() {
        let dir = temp_store_dir("tables");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("巡检项目.json", &source).unwrap();
        let pid = created.view().id.clone();
        store
            .update_details(&pid, "项目改名", Some("项目描述"))
            .unwrap()
            .unwrap();

        let table_count = |view: &ProjectView| view.model.project.table_count;
        let group_names =
            |view: &ProjectView, db_index: usize, group_index: usize| -> Vec<String> {
                view.model.databases[db_index].detail.groups[group_index]
                    .tables
                    .iter()
                    .map(|table| table.key.clone())
                    .collect()
            };

        // Add a table into 水利 (first group).
        let added = store
            .add_table(&pid, "  inspection_report  ", "  巡检报表  ", "sl")
            .unwrap();
        assert_eq!(table_count(&added), 57);
        assert_eq!(added.model.project.field_count, 750);
        assert_eq!(added.model.project.index_count, 19);
        assert_eq!(added.model.project.relation_count, 4);
        assert_eq!(added.model.project.group_count, 2);
        assert_eq!(added.model.project.name, "项目改名");
        let report = added.model.databases[0].detail.groups[0]
            .tables
            .iter()
            .find(|table| table.key == "inspection_report")
            .unwrap();
        assert_eq!(report.name, "巡检报表");
        assert_eq!(report.group_name, "水利");
        assert_eq!(report.field_count, 0);
        assert!(report.id.starts_with("tbl-"));
        // Group and database counts update for every database in the project.
        let group_sl = added.model.databases[0].detail.groups[0].table_count;
        assert_eq!(group_sl, 22);
        assert_eq!(added.model.databases[0].summary.table_count, 57);
        assert_eq!(added.model.databases[1].summary.table_count, 57);
        assert!(added.model.databases[1].detail.groups[0]
            .tables
            .iter()
            .any(|table| table.key == "inspection_report"));

        // A second table with no display name, in 水利水电.
        let added = store.add_table(&pid, "audit_log", "", "slsd").unwrap();
        assert_eq!(table_count(&added), 58);
        assert_eq!(added.model.databases[0].detail.groups[1].table_count, 36);

        // Duplicate / invalid table definitions are rejected.
        assert!(matches!(
            store
                .add_table(&pid, "INSPECTION_REPORT", "重复", "sl")
                .unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert!(matches!(
            store.add_table(&pid, "bad key", "", "sl").unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert!(matches!(
            store.add_table(&pid, "bad/key", "", "sl").unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .add_table(&pid, &"t".repeat(65), "", "sl")
                .unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .add_table(&pid, "valid_key", "", "no-such-group")
                .unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert_eq!(
            store
                .add_table("missing", "valid_key", "", "sl")
                .unwrap_err(),
            TableEditError::ProjectNotFound
        );

        // Delete an original table that participates in relations.
        let removed = store.remove_table(&pid, "inspection_item").unwrap();
        assert_eq!(table_count(&removed), 57);
        assert_eq!(removed.model.project.field_count, 750 - 28);
        assert_eq!(removed.model.project.index_count, 19);
        assert_eq!(removed.model.project.relation_count, 2);
        for db in &removed.model.databases {
            assert!(db
                .detail
                .groups
                .iter()
                .flat_map(|group| group.tables.iter())
                .all(|table| table.key != "inspection_item"));
        }

        // Delete a custom table: only the added list entry disappears.
        let removed = store.remove_table(&pid, "inspection_report").unwrap();
        assert_eq!(table_count(&removed), 56);
        assert_eq!(removed.model.project.field_count, 750 - 28);

        // A deleted original key can be re-created as a custom empty table.
        let recreated = store
            .add_table(&pid, "inspection_item", "重建巡检项", "slsd")
            .unwrap();
        assert_eq!(table_count(&recreated), 57);
        assert_eq!(recreated.model.project.field_count, 750 - 28);
        assert_eq!(recreated.model.project.relation_count, 2);
        let custom = recreated.model.databases[0].detail.groups[1]
            .tables
            .iter()
            .find(|table| table.key == "inspection_item")
            .unwrap();
        assert_eq!(custom.name, "重建巡检项");
        assert_eq!(custom.field_count, 0);
        assert!(custom.id.starts_with("tbl-"));

        assert_eq!(
            store
                .remove_table("missing", "inspection_map_data")
                .unwrap_err(),
            TableEditError::ProjectNotFound
        );
        assert_eq!(
            store.remove_table(&pid, "no_such_table").unwrap_err(),
            TableEditError::TableNotFound
        );

        // Persist across reopen.
        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        let view = reopened.get(&pid).unwrap();
        assert_eq!(table_count(&view), 57);
        assert_eq!(view.model.project.field_count, 750 - 28);
        assert_eq!(view.model.project.relation_count, 2);
        assert_eq!(view.model.project.name, "项目改名");
        assert_eq!(view.model.project.description, "项目描述");
        let keys = group_names(&view, 0, 1);
        assert!(keys.contains(&"audit_log".to_string()));
        assert!(keys.contains(&"inspection_item".to_string()));
        assert!(!keys.contains(&"inspection_report".to_string()));
        assert_eq!(view.model.databases[0].summary.table_count, 57);
        // Original field structure of untouched tables survives.
        let map_table = view.model.databases[0].detail.groups[0]
            .tables
            .iter()
            .find(|table| table.key == "inspection_map_data")
            .unwrap();
        assert_eq!(map_table.field_count, 8);

        // Removing the custom tables restores the original schema minus the
        // intentionally deleted original table.
        let after_cleanup = reopened.remove_table(&pid, "inspection_item").unwrap();
        assert_eq!(table_count(&after_cleanup), 56);
        let after_cleanup = reopened.remove_table(&pid, "audit_log").unwrap();
        assert_eq!(table_count(&after_cleanup), 55);
        assert_eq!(after_cleanup.model.project.relation_count, 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn edits_table_metadata_and_fields_and_persists() {
        let dir = temp_store_dir("fields");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("巡检项目.json", &source).unwrap();
        let pid = created.view().id.clone();

        let find_table = |view: &ProjectView, key: &str| {
            view.model.databases[0]
                .detail
                .groups
                .iter()
                .flat_map(|group| group.tables.iter())
                .find(|table| table.key == key)
                .cloned()
                .unwrap()
        };

        // Rename an original table, change its display name and move its group.
        let moved = store
            .update_table(
                &pid,
                "inspection_map_data",
                "map_data_v2",
                " 地图数据 ",
                "slsd",
            )
            .unwrap();
        let map_table = find_table(&moved, "map_data_v2");
        assert_eq!(map_table.name, "地图数据");
        assert_eq!(map_table.group_id, "slsd");
        assert_eq!(map_table.group_name, "水利水电");
        assert_eq!(map_table.field_count, 8);
        assert_eq!(moved.model.databases[0].detail.groups[0].table_count, 20);
        assert_eq!(moved.model.databases[0].detail.groups[1].table_count, 36);
        assert_eq!(moved.model.project.table_count, 56);
        assert!(moved.model.databases[0]
            .detail
            .groups
            .iter()
            .flat_map(|group| group.tables.iter())
            .all(|table| table.key != "inspection_map_data"));
        assert!(matches!(
            store
                .update_table(&pid, "map_data_v2", "inspection_line", "", "slsd")
                .unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .update_table(&pid, "map_data_v2", "map_data_v2", "", "missing")
                .unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert_eq!(
            store
                .update_table(&pid, "missing_table", "x", "", "sl")
                .unwrap_err(),
            TableEditError::TableNotFound
        );

        // Add a custom field, update an original field (keeping its domain
        // type mapping when only the Chinese name changes), and update another.
        let added = store
            .add_field(
                &pid,
                "map_data_v2",
                &FieldEdit {
                    key: " REMARK2 ".into(),
                    name: " 备注2 ".into(),
                    comment: " 字段说明 ".into(),
                    data_type: " VARCHAR ".into(),
                    length: " 128 ".into(),
                    scale: String::new(),
                    primary_key: false,
                    not_null: true,
                    auto_increment: false,
                    default_value: " '' ".into(),
                },
            )
            .unwrap();
        let map_table = find_table(&added, "map_data_v2");
        assert_eq!(map_table.field_count, 9);
        assert_eq!(added.model.project.field_count, 751);
        let remark = map_table
            .fields
            .iter()
            .find(|f| f.key == "REMARK2")
            .unwrap();
        assert_eq!(remark.name, "备注2");
        assert_eq!(remark.comment, "字段说明");
        assert_eq!(remark.display_type, "VARCHAR(128)");
        assert_eq!(remark.type_origin, "explicit");
        assert!(remark.not_null);
        assert_eq!(remark.default_value, "''");
        assert!(remark.id.starts_with("fld-"));

        let renamed_field = store
            .update_field(
                &pid,
                "map_data_v2",
                "RECORD_ID",
                &FieldEdit {
                    key: "RECORD_ID".into(),
                    name: "巡查记录编号".into(),
                    comment: "业务编号".into(),
                    data_type: "VARCHAR".into(),
                    length: "32".into(),
                    scale: String::new(),
                    primary_key: false,
                    not_null: false,
                    auto_increment: false,
                    default_value: String::new(),
                },
            )
            .unwrap();
        let map_table = find_table(&renamed_field, "map_data_v2");
        let record = map_table
            .fields
            .iter()
            .find(|f| f.key == "RECORD_ID")
            .unwrap();
        assert_eq!(record.name, "巡查记录编号");
        assert_eq!(record.comment, "业务编号");
        let map_override = renamed_field
            .model
            .schema_overrides
            .table_overrides
            .iter()
            .find(|spec| spec.original_key == "inspection_map_data")
            .unwrap();
        let record_override = map_override
            .field_overrides
            .iter()
            .find(|field| field.original_key == "RECORD_ID")
            .unwrap();
        assert!(record_override.data_type.is_none());
        assert!(record_override.length.is_none());

        let typed = store
            .update_field(
                &pid,
                "map_data_v2",
                "TIME",
                &FieldEdit {
                    key: "COLLECT_TIME".into(),
                    name: "采集时间".into(),
                    comment: String::new(),
                    data_type: "TIMESTAMP".into(),
                    length: "6".into(),
                    scale: String::new(),
                    primary_key: false,
                    not_null: true,
                    auto_increment: false,
                    default_value: "CURRENT_TIMESTAMP".into(),
                },
            )
            .unwrap();
        let map_table = find_table(&typed, "map_data_v2");
        let collect_time = map_table
            .fields
            .iter()
            .find(|f| f.key == "COLLECT_TIME")
            .unwrap();
        assert_eq!(collect_time.display_type, "TIMESTAMP(6)");
        assert_eq!(collect_time.type_origin, "explicit");
        assert!(collect_time.not_null);
        assert_eq!(collect_time.default_value, "CURRENT_TIMESTAMP");
        assert!(map_table.fields.iter().all(|f| f.key != "TIME"));

        // Duplicate field keys are rejected case-insensitively.
        assert!(matches!(
            store
                .add_field(
                    &pid,
                    "map_data_v2",
                    &FieldEdit {
                        key: "record_id".into(),
                        ..Default::default()
                    },
                )
                .unwrap_err(),
            TableEditError::Invalid(message) if message.contains("已存在同名字段")
        ));

        // Delete a custom field and an original field.
        let after_delete_custom = store.remove_field(&pid, "map_data_v2", "REMARK2").unwrap();
        let after_delete_original = store.remove_field(&pid, "map_data_v2", "LGTD").unwrap();
        let map_table = find_table(&after_delete_original, "map_data_v2");
        assert_eq!(map_table.field_count, 7);
        assert!(map_table.fields.iter().all(|f| f.key != "LGTD"));
        assert_eq!(after_delete_custom.model.project.field_count, 750);
        assert_eq!(after_delete_original.model.project.field_count, 749);
        assert_eq!(
            store
                .remove_field(&pid, "map_data_v2", "NO_SUCH_FIELD")
                .unwrap_err(),
            TableEditError::FieldNotFound
        );

        // Renaming a table and field also remaps relations.  Inspection item
        // participates in the diagram as a source table.
        let item_group = {
            let view = store.get(&pid).unwrap();
            view.model.databases[0]
                .detail
                .groups
                .iter()
                .find(|group| {
                    group
                        .tables
                        .iter()
                        .any(|table| table.key == "inspection_item")
                })
                .unwrap()
                .id
                .clone()
        };
        store
            .update_table(
                &pid,
                "inspection_item",
                "inspection_item_v2",
                "巡检项V2",
                &item_group,
            )
            .unwrap();
        let renamed_field = store
            .update_field(
                &pid,
                "inspection_item_v2",
                "ID",
                &FieldEdit {
                    key: "ITEM_PK".into(),
                    name: "主键".into(),
                    data_type: "VARCHAR".into(),
                    length: "32".into(),
                    primary_key: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let relation = renamed_field.model.databases[0]
            .detail
            .relations
            .iter()
            .find(|relation| relation.source_table == "inspection_item_v2")
            .expect("renamed table should keep relations");
        assert_eq!(relation.source_table_name, "巡检项V2");
        assert_eq!(relation.source_field, "ITEM_PK");
        assert!(renamed_field.model.databases[0]
            .detail
            .relations
            .iter()
            .all(|relation| relation.source_table != "inspection_item"
                && relation.target_table != "inspection_item"));

        // Custom tables support the same metadata + field edits.
        store
            .add_table(&pid, "audit_log", "审计日志", "sl")
            .unwrap();
        store
            .update_table(&pid, "audit_log", "audit_trail", "审计轨迹", "slsd")
            .unwrap();
        store
            .add_field(
                &pid,
                "audit_trail",
                &FieldEdit {
                    key: "ACTION".into(),
                    name: "动作".into(),
                    data_type: "VARCHAR".into(),
                    length: "64".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        let with_custom = store
            .update_field(
                &pid,
                "audit_trail",
                "ACTION",
                &FieldEdit {
                    key: "ACTION_TYPE".into(),
                    name: "动作类型".into(),
                    data_type: "VARCHAR".into(),
                    length: "128".into(),
                    primary_key: false,
                    not_null: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let custom = find_table(&with_custom, "audit_trail");
        assert_eq!(custom.name, "审计轨迹");
        assert_eq!(custom.group_id, "slsd");
        assert_eq!(custom.field_count, 1);
        assert_eq!(custom.fields[0].key, "ACTION_TYPE");
        assert_eq!(custom.fields[0].display_type, "VARCHAR(128)");
        let after_custom_delete = store
            .remove_field(&pid, "audit_trail", "ACTION_TYPE")
            .unwrap();
        assert_eq!(
            find_table(&after_custom_delete, "audit_trail").field_count,
            0
        );

        // Persist across reopen.
        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        let view = reopened.get(&pid).unwrap();
        let map_table = find_table(&view, "map_data_v2");
        assert_eq!(map_table.name, "地图数据");
        assert_eq!(map_table.group_name, "水利水电");
        assert_eq!(map_table.field_count, 7);
        assert!(map_table.fields.iter().any(|f| {
            f.key == "COLLECT_TIME"
                && f.display_type == "TIMESTAMP(6)"
                && f.default_value == "CURRENT_TIMESTAMP"
        }));
        let item = find_table(&view, "inspection_item_v2");
        assert_eq!(item.name, "巡检项V2");
        assert!(item.fields.iter().any(|f| f.key == "ITEM_PK"));
        assert_eq!(find_table(&view, "audit_trail").field_count, 0);
        assert!(view.model.databases[0]
            .detail
            .relations
            .iter()
            .any(|relation| relation.source_table == "inspection_item_v2"
                && relation.source_field == "ITEM_PK"));

        // Deleting a renamed original table hides its raw key, not the new key.
        let removed = reopened.remove_table(&pid, "inspection_item_v2").unwrap();
        assert!(removed
            .model
            .schema_overrides
            .deleted_tables
            .iter()
            .any(|key| key == "inspection_item"));
        assert!(find_table_safe(&removed, "inspection_item").is_none());
        assert!(find_table_safe(&removed, "inspection_item_v2").is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    fn find_table_safe(view: &ProjectView, key: &str) -> Option<crate::model::Table> {
        view.model.databases[0]
            .detail
            .groups
            .iter()
            .flat_map(|group| group.tables.iter())
            .find(|table| table.key == key)
            .cloned()
    }

    #[test]
    fn exports_project_json_roundtrip() {
        let dir = temp_store_dir("export");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("巡检项目.json", &source).unwrap();
        let pid = created.view().id.clone();

        store
            .update_details(&pid, "导出测试项目", Some("导出描述"))
            .unwrap()
            .unwrap();

        let first_db_id = created.view().model.databases[0].summary.id.clone();
        let second_db_id = created.view().model.databases[1].summary.id.clone();
        store.remove_database(&pid, &second_db_id).unwrap();
        store
            .update_database_info(
                &pid,
                &first_db_id,
                &DatabaseInfoUpdate {
                    name: "主库".into(),
                    engine_key: Some("postgresql".into()),
                    host: Some("db.example.com".into()),
                    port: Some(Some(5432)),
                    database: Some("inventory".into()),
                    driver: None,
                },
            )
            .unwrap();
        store.add_database(&pid, "逻辑库").unwrap();

        store
            .update_table(
                &pid,
                "inspection_map_data",
                "map_export",
                "地图导出",
                "slsd",
            )
            .unwrap();
        store
            .add_field(
                &pid,
                "map_export",
                &FieldEdit {
                    key: "REMARK".into(),
                    name: "备注".into(),
                    comment: "导出字段".into(),
                    data_type: "VARCHAR".into(),
                    length: "120".into(),
                    scale: String::new(),
                    primary_key: false,
                    not_null: true,
                    auto_increment: false,
                    default_value: "N/A".into(),
                },
            )
            .unwrap();
        store
            .update_field(
                &pid,
                "map_export",
                "TIME",
                &FieldEdit {
                    key: "COLLECT_TIME".into(),
                    name: "采集时间".into(),
                    comment: String::new(),
                    data_type: "TIMESTAMP".into(),
                    length: "6".into(),
                    scale: String::new(),
                    primary_key: false,
                    not_null: true,
                    auto_increment: false,
                    default_value: "CURRENT_TIMESTAMP".into(),
                },
            )
            .unwrap();
        store.remove_field(&pid, "map_export", "LGTD").unwrap();

        store
            .add_table(&pid, "audit_log", "审计日志", "sl")
            .unwrap();
        store
            .add_field(
                &pid,
                "audit_log",
                &FieldEdit {
                    key: "ACTION".into(),
                    name: "动作".into(),
                    data_type: "VARCHAR".into(),
                    length: "64".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        store
            .update_field(
                &pid,
                "audit_log",
                "ACTION",
                &FieldEdit {
                    key: "ACTION_TYPE".into(),
                    name: "动作类型".into(),
                    data_type: "VARCHAR".into(),
                    length: "128".into(),
                    primary_key: false,
                    not_null: true,
                    ..Default::default()
                },
            )
            .unwrap();

        let area_group = {
            let view = store.get(&pid).unwrap();
            view.model.databases[0]
                .detail
                .groups
                .iter()
                .find(|group| {
                    group
                        .tables
                        .iter()
                        .any(|table| table.key == "inspection_area")
                })
                .unwrap()
                .id
                .clone()
        };
        store
            .update_table(
                &pid,
                "inspection_area",
                "inspection_area_v2",
                "巡检区域V2",
                &area_group,
            )
            .unwrap();
        store
            .update_field(
                &pid,
                "inspection_area_v2",
                "ID",
                &FieldEdit {
                    key: "AREA_PK".into(),
                    name: "区域主键".into(),
                    data_type: "VARCHAR".into(),
                    length: "32".into(),
                    primary_key: true,
                    not_null: true,
                    ..Default::default()
                },
            )
            .unwrap();
        store.remove_table(&pid, "inspection_item").unwrap();

        let before = store.get(&pid).unwrap();
        let exported = store.export_project(&pid).unwrap().unwrap();
        assert!(!exported.contains("GBase8s.123"));
        assert!(!exported.contains("\"password\""));
        assert!(!exported.contains("\"username\""));
        assert!(exported.contains("导出测试项目"));
        let exported_value: serde_json::Value = serde_json::from_str(&exported).unwrap();
        assert!(exported_value
            .get("entities")
            .and_then(|v| v.as_array())
            .is_some());
        assert!(exported_value
            .get("profile")
            .and_then(|v| v.get("dataTypeSupports"))
            .and_then(|v| v.as_array())
            .is_some_and(|items| items
                .iter()
                .any(|item| { item.get("defKey").and_then(|v| v.as_str()) == Some("GENERIC") })));

        let export_dir = temp_store_dir("export-reimport");
        let reimport_store = ProjectStore::open(&export_dir).unwrap();
        let reimported = reimport_store
            .import_str("导出的项目.json", &exported)
            .unwrap();
        let after = reimported.view();

        assert_eq!(after.model.project.name, "导出测试项目");
        assert_eq!(after.model.project.description, "导出描述");
        assert_eq!(after.model.databases.len(), 2);
        let first = &after.model.databases[0];
        assert_eq!(first.summary.name, "主库");
        assert_eq!(first.summary.engine, "PostgreSQL");
        assert_eq!(first.summary.engine_key, "postgresql");
        assert_eq!(first.summary.host, "db.example.com");
        assert_eq!(first.summary.port, Some(5432));
        assert_eq!(first.summary.database, "inventory");
        assert_eq!(first.summary.driver, "org.postgresql.Driver");
        let logical = &after.model.databases[1];
        assert_eq!(logical.summary.name, "逻辑库");
        assert_eq!(logical.summary.engine, "逻辑模型");
        assert_eq!(logical.summary.engine_key, "generic");
        assert_eq!(logical.summary.host, "");
        assert_eq!(logical.summary.port, None);
        assert_eq!(logical.summary.database, "");
        assert_eq!(logical.summary.driver, "");

        assert_eq!(
            serde_json::to_value(&before.model.databases[0].detail).unwrap(),
            serde_json::to_value(&first.detail).unwrap()
        );
        assert_eq!(before.model.project.name, after.model.project.name);
        assert_eq!(
            before.model.project.description,
            after.model.project.description
        );
        assert_eq!(
            before.model.project.table_count,
            after.model.project.table_count
        );
        assert_eq!(
            before.model.project.field_count,
            after.model.project.field_count
        );
        assert_eq!(
            before.model.project.group_count,
            after.model.project.group_count
        );
        assert_eq!(
            before.model.project.index_count,
            after.model.project.index_count
        );
        assert_eq!(
            before.model.project.relation_count,
            after.model.project.relation_count
        );

        // Exporting a project with zero databases also round-trips cleanly.
        let zero_view = store.get(&pid).unwrap();
        for db in zero_view.model.databases.clone() {
            store.remove_database(&pid, &db.summary.id).unwrap();
        }
        let zero_export = store.export_project(&pid).unwrap().unwrap();
        let zero_dir = temp_store_dir("export-zero");
        let zero_store = ProjectStore::open(&zero_dir).unwrap();
        let zero_reimport = zero_store.import_str("zero.json", &zero_export).unwrap();
        assert_eq!(zero_reimport.view().model.databases.len(), 0);
        assert_eq!(zero_reimport.view().model.project.table_count, 56);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);
        let _ = fs::remove_dir_all(&zero_dir);
    }

    #[test]
    fn creates_empty_projects_and_persists() {
        let dir = temp_store_dir("create-project");
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.create_project("  新项目  ", "  项目描述  ").unwrap();
        assert_eq!(created.model.project.name, "新项目");
        assert_eq!(created.model.project.description, "项目描述");
        assert_eq!(created.model.project.table_count, 0);
        assert_eq!(created.model.project.field_count, 0);
        assert_eq!(created.model.project.group_count, 0);
        assert_eq!(created.model.databases.len(), 0);
        assert_eq!(created.source_file, "新项目.json");
        assert!(created.id.starts_with("p-"));

        // The same name/description can be used again; every new project is
        // persisted independently.
        let second = store.create_project("新项目", "项目描述").unwrap();
        assert_ne!(second.id, created.id);
        assert_eq!(store.count(), 2);

        assert!(store.create_project("   ", "").is_err());
        assert!(store
            .create_project(&"x".repeat(MAX_PROJECT_NAME_CHARS + 1), "")
            .is_err());
        assert!(store
            .create_project("项目", &"d".repeat(MAX_PROJECT_DESCRIPTION_CHARS + 1))
            .is_err());

        let with_db = store.add_database(&created.id, "逻辑库").unwrap();
        assert_eq!(with_db.model.databases.len(), 1);
        assert_eq!(with_db.model.project.name, "新项目");
        assert_eq!(with_db.model.project.group_count, 1);
        let default_group = &with_db.model.databases[0].detail.groups[0];
        assert_eq!(default_group.name, "默认分组");
        assert_eq!(default_group.table_count, 0);

        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        assert_eq!(reopened.count(), 2);
        let view = reopened.get(&created.id).unwrap();
        assert_eq!(view.model.project.name, "新项目");
        assert_eq!(view.model.project.description, "项目描述");
        assert_eq!(view.model.databases.len(), 1);
        assert!(view.source.contains("\"dbConn\": []"));
        let exported = reopened.export_project(&created.id).unwrap().unwrap();
        assert!(exported.contains("新项目"));
        assert!(exported.contains("逻辑库"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn adds_groups_and_persists() {
        let dir = temp_store_dir("groups");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("巡检项目.json", &source).unwrap();
        let pid = created.view().id.clone();

        let with_group = store.add_group(&pid, "  报表分组  ").unwrap();
        assert_eq!(with_group.model.project.group_count, 3);
        for db in &with_group.model.databases {
            let group = db.detail.groups.last().unwrap();
            assert_eq!(group.name, "报表分组");
            assert_eq!(group.table_count, 0);
            assert!(group.id.starts_with("grp-"));
        }
        let report_group_id = with_group.model.databases[0]
            .detail
            .groups
            .last()
            .unwrap()
            .id
            .clone();

        assert!(matches!(
            store.add_group(&pid, "报表分组").unwrap_err(),
            TableEditError::Invalid(message) if message.contains("已存在同名分组")
        ));
        assert!(matches!(
            store.add_group(&pid, "   ").unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .add_group(&pid, &"g".repeat(MAX_GROUP_NAME_CHARS + 1))
                .unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert_eq!(
            store.add_group("missing", "分组").unwrap_err(),
            TableEditError::ProjectNotFound
        );

        store
            .add_table(&pid, "report_table", "报表", &report_group_id)
            .unwrap();
        let with_empty = store.add_group(&pid, "空分组").unwrap();
        assert_eq!(with_empty.model.project.group_count, 4);

        let exported = store.export_project(&pid).unwrap().unwrap();
        assert!(exported.contains("报表分组"));
        assert!(exported.contains("空分组"));

        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        let view = reopened.get(&pid).unwrap();
        assert_eq!(view.model.project.group_count, 4);
        let report_group = view.model.databases[0]
            .detail
            .groups
            .iter()
            .find(|group| group.name == "报表分组")
            .unwrap();
        assert_eq!(report_group.table_count, 1);
        assert_eq!(report_group.tables[0].key, "report_table");
        let empty_group = view.model.databases[0]
            .detail
            .groups
            .iter()
            .find(|group| group.name == "空分组")
            .unwrap();
        assert_eq!(empty_group.table_count, 0);

        let export_dir = temp_store_dir("groups-export");
        let export_store = ProjectStore::open(&export_dir).unwrap();
        let reimported = export_store
            .import_str("导出的项目.json", &exported)
            .unwrap();
        let after = reimported.view();
        assert_eq!(after.model.project.group_count, 4);
        let report_group = after.model.databases[0]
            .detail
            .groups
            .iter()
            .find(|group| group.name == "报表分组")
            .unwrap();
        assert_eq!(report_group.table_count, 1);
        assert_eq!(report_group.tables[0].key, "report_table");
        assert!(after.model.databases[0]
            .detail
            .groups
            .iter()
            .any(|group| group.name == "空分组" && group.table_count == 0));

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn adds_database_with_full_info_and_persists() {
        let dir = temp_store_dir("add-db-info");
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.create_project("连接测试", "").unwrap();
        let pid = created.id.clone();

        let added = store
            .add_database_with_info(
                &pid,
                &DatabaseInfoUpdate {
                    name: " 主库 ".into(),
                    engine_key: Some("mysql".into()),
                    host: Some(" 10.0.0.8 ".into()),
                    port: Some(Some(3306)),
                    database: Some(" erp ".into()),
                    driver: None,
                },
            )
            .unwrap();
        assert_eq!(added.model.databases.len(), 1);
        let main_db = &added.model.databases[0].summary;
        assert_eq!(main_db.name, "主库");
        assert_eq!(main_db.engine, "MySQL");
        assert_eq!(main_db.engine_key, "mysql");
        assert_eq!(main_db.host, "10.0.0.8");
        assert_eq!(main_db.port, Some(3306));
        assert_eq!(main_db.database, "erp");
        assert_eq!(main_db.endpoint, "10.0.0.8:3306");
        assert_eq!(main_db.driver, "com.mysql.cj.jdbc.Driver");
        assert_eq!(added.model.project.group_count, 1);
        assert_eq!(added.model.databases[0].detail.groups[0].name, "默认分组");

        let generic = store
            .add_database_with_info(
                &pid,
                &DatabaseInfoUpdate {
                    name: "逻辑库".into(),
                    engine_key: Some("generic".into()),
                    host: Some("ignored".into()),
                    port: Some(Some(3306)),
                    database: Some("ignored".into()),
                    driver: Some("ignored.Driver".into()),
                },
            )
            .unwrap();
        assert_eq!(generic.model.databases.len(), 2);
        let logical = &generic.model.databases[1].summary;
        assert_eq!(logical.engine, "逻辑模型");
        assert_eq!(logical.engine_key, "generic");
        assert_eq!(logical.host, "");
        assert_eq!(logical.port, None);
        assert_eq!(logical.database, "");
        assert_eq!(logical.driver, "");
        // Existing project groups are kept; no second default group is added.
        assert_eq!(generic.model.project.group_count, 1);

        assert!(matches!(
            store
                .add_database_with_info(
                    &pid,
                    &DatabaseInfoUpdate {
                        name: "坏引擎".into(),
                        engine_key: Some("unknown-engine".into()),
                        ..Default::default()
                    },
                )
                .unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .add_database_with_info(
                    &pid,
                    &DatabaseInfoUpdate {
                        name: "主库".into(),
                        engine_key: Some("generic".into()),
                        ..Default::default()
                    },
                )
                .unwrap_err(),
            DatabaseEditError::Invalid(_)
        ));

        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        let view = reopened.get(&pid).unwrap();
        assert_eq!(view.model.databases.len(), 2);
        assert_eq!(view.model.databases[0].summary.engine, "MySQL");
        assert_eq!(view.model.databases[0].summary.endpoint, "10.0.0.8:3306");
        assert_eq!(view.model.databases[1].summary.engine_key, "generic");

        let exported = reopened.export_project(&pid).unwrap().unwrap();
        let export_dir = temp_store_dir("add-db-info-export");
        let export_store = ProjectStore::open(&export_dir).unwrap();
        let reimported = export_store
            .import_str("导出的项目.json", &exported)
            .unwrap();
        let after = reimported.view();
        assert_eq!(after.model.databases.len(), 2);
        assert_eq!(after.model.databases[0].summary.engine, "MySQL");
        assert_eq!(
            after.model.databases[0].summary.driver,
            "com.mysql.cj.jdbc.Driver"
        );
        assert_eq!(after.model.databases[0].summary.host, "10.0.0.8");
        assert_eq!(after.model.databases[0].summary.port, Some(3306));
        assert_eq!(after.model.databases[0].summary.database, "erp");
        assert_eq!(after.model.databases[1].summary.engine_key, "generic");

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn manages_relations_and_exports() {
        let dir = temp_store_dir("relations");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("巡检项目.json", &source).unwrap();
        let pid = created.view().id.clone();

        let initial = store.get(&pid).unwrap();
        let db_detail = &initial.model.databases[0].detail;
        assert_eq!(db_detail.relations.len(), 4);
        let raw_relation = db_detail.relations[0].clone();
        let deleted_relation_id = db_detail.relations[1].id.clone();

        let added = store
            .add_relation(
                &pid,
                &RelationEdit {
                    relation: "1:1".into(),
                    diagram: "巡检关系图".into(),
                    source_table: "inspection_line".into(),
                    source_field: "ID".into(),
                    target_table: "inspection_map_data".into(),
                    target_field: "ID".into(),
                },
            )
            .unwrap();
        assert_eq!(added.model.project.relation_count, 5);
        let added_relation = added.model.databases[0]
            .detail
            .relations
            .iter()
            .find(|relation| {
                relation.source_table == "inspection_line"
                    && relation.target_table == "inspection_map_data"
            })
            .unwrap()
            .clone();
        assert_eq!(added_relation.relation, "1:1");
        assert_eq!(added_relation.diagram, "巡检关系图");
        assert!(added_relation.id.starts_with("dbManer-rel-"));
        assert!(!added_relation.source_table_name.is_empty());
        assert!(!added_relation.target_table_name.is_empty());
        let added_id = added_relation.id.clone();

        let updated = store
            .update_relation(
                &pid,
                &added_id,
                &RelationEdit {
                    relation: "n:m".into(),
                    diagram: "自定义关系图".into(),
                    source_table: "inspection_line".into(),
                    source_field: "LINE_NAME".into(),
                    target_table: "inspection_map_data".into(),
                    target_field: "POINT_NAME".into(),
                },
            )
            .unwrap();
        let updated_relation = updated.model.databases[0]
            .detail
            .relations
            .iter()
            .find(|relation| relation.id == added_id)
            .unwrap();
        assert_eq!(updated_relation.relation, "n:m");
        assert_eq!(updated_relation.diagram, "自定义关系图");
        assert_eq!(updated_relation.source_field, "LINE_NAME");
        assert_eq!(updated_relation.target_field, "POINT_NAME");

        let updated_raw = store
            .update_relation(
                &pid,
                &raw_relation.id,
                &RelationEdit {
                    relation: "n:m".into(),
                    diagram: raw_relation.diagram.clone(),
                    source_table: raw_relation.source_table.clone(),
                    source_field: raw_relation.source_field.clone(),
                    target_table: raw_relation.target_table.clone(),
                    target_field: raw_relation.target_field.clone(),
                },
            )
            .unwrap();
        let raw_after_update = updated_raw.model.databases[0]
            .detail
            .relations
            .iter()
            .find(|relation| relation.id == raw_relation.id)
            .unwrap();
        assert_eq!(raw_after_update.relation, "n:m");

        assert!(matches!(
            store
                .add_relation(
                    &pid,
                    &RelationEdit {
                        relation: "1:n".into(),
                        diagram: "图".into(),
                        source_table: "inspection_line".into(),
                        source_field: "NO_SUCH_FIELD".into(),
                        target_table: "inspection_map_data".into(),
                        target_field: "ID".into(),
                    },
                )
                .unwrap_err(),
            TableEditError::Invalid(message) if message.contains("源字段")
        ));
        assert_eq!(
            store
                .update_relation(
                    &pid,
                    "missing-relation",
                    &RelationEdit {
                        relation: "1:n".into(),
                        diagram: "图".into(),
                        source_table: "inspection_line".into(),
                        source_field: "ID".into(),
                        target_table: "inspection_map_data".into(),
                        target_field: "ID".into(),
                    },
                )
                .unwrap_err(),
            TableEditError::RelationNotFound
        );

        // Renaming the target table/field keeps editable relations in sync.
        let map_group = store.get(&pid).unwrap().model.databases[0]
            .detail
            .groups
            .iter()
            .find(|group| {
                group
                    .tables
                    .iter()
                    .any(|table| table.key == "inspection_map_data")
            })
            .unwrap()
            .id
            .clone();
        store
            .update_table(
                &pid,
                "inspection_map_data",
                "map_rel",
                "地图关联",
                &map_group,
            )
            .unwrap();
        let renamed_field = store
            .update_field(
                &pid,
                "map_rel",
                "POINT_NAME",
                &FieldEdit {
                    key: "MAP_PK".into(),
                    name: "地图主键".into(),
                    data_type: "VARCHAR".into(),
                    length: "32".into(),
                    primary_key: true,
                    not_null: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let synced_relation = renamed_field.model.databases[0]
            .detail
            .relations
            .iter()
            .find(|relation| relation.id == added_id)
            .unwrap();
        assert_eq!(synced_relation.target_table, "map_rel");
        assert_eq!(synced_relation.target_field, "MAP_PK");
        assert_eq!(synced_relation.target_table_name, "地图关联");

        // A second custom relation can be deleted cleanly.
        let extra = store
            .add_relation(
                &pid,
                &RelationEdit {
                    relation: "1:n".into(),
                    diagram: "自定义关系图".into(),
                    source_table: "inspection_line".into(),
                    source_field: "ID".into(),
                    target_table: "map_rel".into(),
                    target_field: "RECORD_ID".into(),
                },
            )
            .unwrap();
        assert_eq!(extra.model.project.relation_count, 6);
        let extra_id = extra.model.databases[0]
            .detail
            .relations
            .iter()
            .find(|relation| {
                relation.source_table == "inspection_line"
                    && relation.target_table == "map_rel"
                    && relation.target_field == "RECORD_ID"
            })
            .unwrap()
            .id
            .clone();
        let after_extra_delete = store.remove_relation(&pid, &extra_id).unwrap();
        assert_eq!(after_extra_delete.model.project.relation_count, 5);
        assert!(after_extra_delete.model.databases[0]
            .detail
            .relations
            .iter()
            .all(|relation| relation.id != extra_id));

        // Delete a raw relation.
        let after_raw_delete = store.remove_relation(&pid, &deleted_relation_id).unwrap();
        assert_eq!(after_raw_delete.model.project.relation_count, 4);
        assert!(after_raw_delete
            .model
            .schema_overrides
            .deleted_relations
            .iter()
            .any(|id| id == &deleted_relation_id));
        assert!(after_raw_delete.model.databases[0]
            .detail
            .relations
            .iter()
            .all(|relation| relation.id != deleted_relation_id));

        let exported = store.export_project(&pid).unwrap().unwrap();
        assert!(exported.contains("自定义关系图"));
        assert!(exported.contains("n:m"));

        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        let view = reopened.get(&pid).unwrap();
        assert_eq!(view.model.project.relation_count, 4);
        assert!(view.model.databases[0]
            .detail
            .relations
            .iter()
            .all(|relation| relation.id != deleted_relation_id));
        assert_eq!(
            view.model.databases[0]
                .detail
                .relations
                .iter()
                .find(|relation| relation.id == raw_relation.id)
                .unwrap()
                .relation,
            "n:m"
        );

        let export_dir = temp_store_dir("relations-export");
        let export_store = ProjectStore::open(&export_dir).unwrap();
        let reimported = export_store
            .import_str("导出的项目.json", &exported)
            .unwrap();
        let after = reimported.view();
        assert_eq!(after.model.project.relation_count, 4);
        let reimported_custom = after.model.databases[0]
            .detail
            .relations
            .iter()
            .find(|relation| {
                relation.source_table == "inspection_line"
                    && relation.target_table == "map_rel"
                    && relation.source_field == "LINE_NAME"
                    && relation.target_field == "MAP_PK"
            })
            .expect("custom relation should survive export/reimport");
        assert_eq!(reimported_custom.relation, "n:m");
        assert_eq!(reimported_custom.diagram, "自定义关系图");
        assert!(after.model.databases[0]
            .detail
            .relations
            .iter()
            .all(|relation| relation.id != deleted_relation_id));
        assert_eq!(
            after.model.databases[0]
                .detail
                .relations
                .iter()
                .find(|relation| relation.id == raw_relation.id)
                .unwrap()
                .relation,
            "n:m"
        );

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn renames_groups_and_persists() {
        let dir = temp_store_dir("rename-groups");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("巡检项目.json", &source).unwrap();
        let pid = created.view().id.clone();

        let renamed_raw = store.rename_group(&pid, "sl", "  水利业务  ").unwrap();
        assert_eq!(renamed_raw.model.project.group_count, 2);
        for db in &renamed_raw.model.databases {
            let group = db
                .detail
                .groups
                .iter()
                .find(|group| group.id == "sl")
                .unwrap();
            assert_eq!(group.name, "水利业务");
        }
        let map_table = renamed_raw.model.databases[0]
            .detail
            .groups
            .iter()
            .find(|group| group.id == "sl")
            .unwrap()
            .tables
            .iter()
            .find(|table| table.key == "inspection_map_data")
            .unwrap();
        assert_eq!(map_table.group_name, "水利业务");

        let with_added = store.add_group(&pid, "临时分组").unwrap();
        let added_id = with_added.model.databases[0]
            .detail
            .groups
            .last()
            .unwrap()
            .id
            .clone();
        let renamed_added = store.rename_group(&pid, &added_id, "新分组").unwrap();
        assert!(renamed_added.model.databases[0]
            .detail
            .groups
            .iter()
            .any(|group| group.id == added_id && group.name == "新分组"));

        assert!(matches!(
            store.rename_group(&pid, "sl", "水利水电").unwrap_err(),
            TableEditError::Invalid(message) if message.contains("已存在同名分组")
        ));
        assert!(matches!(
            store.rename_group(&pid, "sl", "  ").unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert!(matches!(
            store
                .rename_group(&pid, "sl", &"组".repeat(MAX_GROUP_NAME_CHARS + 1))
                .unwrap_err(),
            TableEditError::Invalid(_)
        ));
        assert_eq!(
            store
                .rename_group(&pid, "missing-group", "名称")
                .unwrap_err(),
            TableEditError::GroupNotFound
        );

        let exported = store.export_project(&pid).unwrap().unwrap();
        assert!(exported.contains("水利业务"));
        assert!(exported.contains("新分组"));

        drop(store);
        let reopened = ProjectStore::open(&dir).unwrap();
        let view = reopened.get(&pid).unwrap();
        assert_eq!(
            view.model.databases[0]
                .detail
                .groups
                .iter()
                .find(|group| group.id == "sl")
                .unwrap()
                .name,
            "水利业务"
        );

        let export_dir = temp_store_dir("rename-groups-export");
        let export_store = ProjectStore::open(&export_dir).unwrap();
        let reimported = export_store
            .import_str("导出的项目.json", &exported)
            .unwrap();
        let after = reimported.view();
        assert_eq!(after.model.project.group_count, 3);
        assert!(after.model.databases[0]
            .detail
            .groups
            .iter()
            .any(|group| group.name == "水利业务"));
        assert!(after.model.databases[0]
            .detail
            .groups
            .iter()
            .any(|group| group.name == "新分组"));

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn export_strips_unknown_credential_fields_and_protects_raw_files() {
        let dir = temp_store_dir("export-sanitize");
        let store = ProjectStore::open(&dir).unwrap();
        let mut root: serde_json::Value = serde_json::from_str(&sample_source()).unwrap();
        root.as_object_mut().unwrap().insert(
            "legacyConnection".to_string(),
            serde_json::json!({
                "username": "sa",
                "password": "super-secret",
                "apiKey": "key-123",
                "secret_key": "sk-456",
                "host": "db.internal",
            }),
        );
        root.as_object_mut().unwrap().insert(
            "customMeta".to_string(),
            serde_json::json!({ "note": "keep-me" }),
        );
        let source = serde_json::to_string(&root).unwrap();
        let created = store.import_str("sanitize.json", &source).unwrap();
        let id = created.view().id.clone();
        let exported = store.export_project(&id).unwrap().unwrap();
        for secret in [
            "super-secret",
            "key-123",
            "sk-456",
            "\"sa\"",
            "username",
            "password",
        ] {
            assert!(!exported.contains(secret), "export leaked {secret}");
        }
        assert!(exported.contains("db.internal"));
        assert!(exported.contains("keep-me"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("models").join(format!("{id}.json")))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unsupported_index_versions() {
        let dir = temp_store_dir("bad-index-version");
        fs::create_dir_all(dir.join("models")).unwrap();
        fs::write(dir.join("index.json"), r#"{"version": 99, "projects": []}"#).unwrap();
        let error = match ProjectStore::open(&dir) {
            Ok(_) => panic!("expected unsupported index version to be rejected"),
            Err(error) => error,
        };
        assert!(error.contains("版本"), "unexpected error: {error}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn table_lookup_and_duplicate_checks_share_case_semantics() {
        let dir = temp_store_dir("table-case");
        let store = ProjectStore::open(&dir).unwrap();
        let project = store.create_project("大小写项目", "").unwrap();
        let pid = project.id.clone();
        let with_db = store.add_database(&pid, "库").unwrap();
        let db_id = with_db.model.databases[0].summary.id.clone();
        let added = store
            .add_table(
                &pid,
                "Foo",
                "Foo 表",
                &with_db.model.databases[0].detail.groups[0].id,
            )
            .unwrap();
        assert!(added.model.databases[0]
            .detail
            .groups
            .iter()
            .flat_map(|group| group.tables.iter())
            .any(|table| table.key == "Foo"));
        // Same table in different case is rejected by the duplicate check.
        let duplicate = store.add_table(&pid, "foo", "小写", "").unwrap_err();
        assert!(duplicate.message().contains("已存在同名数据表"));

        // Lookup accepts a different case and resolves to the canonical key.
        let renamed = store
            .update_table(&pid, "foo", "Foo2", "Foo2 表", "")
            .unwrap();
        assert!(renamed.model.databases[0]
            .detail
            .groups
            .iter()
            .flat_map(|group| group.tables.iter())
            .any(|table| table.key == "Foo2"));
        // Case-only rename is allowed and persisted.
        let cased = store
            .update_table(&pid, "FOO2", "foo2", "foo2 表", "")
            .unwrap();
        assert!(cased.model.databases[0]
            .detail
            .groups
            .iter()
            .flat_map(|group| group.tables.iter())
            .any(|table| table.key == "foo2"));
        let removed = store.remove_table(&pid, "Foo2").unwrap();
        assert!(!removed.model.databases[0]
            .detail
            .groups
            .iter()
            .flat_map(|group| group.tables.iter())
            .any(|table| table.key == "foo2"));
        let _ = db_id;
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exported_logical_and_new_engines_roundtrip() {
        let dir = temp_store_dir("engine-roundtrip");
        let export_dir = temp_store_dir("engine-roundtrip-import");
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.create_project("引擎往返", "").unwrap();
        let pid = created.id.clone();
        let with_db = store.add_database(&pid, "逻辑库").unwrap();
        let db_id = with_db.model.databases[0].summary.id.clone();
        let logical = store
            .update_database_info(
                &pid,
                &db_id,
                &DatabaseInfoUpdate {
                    name: "逻辑库".to_string(),
                    engine_key: Some("generic".to_string()),
                    host: Some("ignored.example".to_string()),
                    port: Some(Some(3306)),
                    database: Some("ignored".to_string()),
                    driver: Some("ignored.Driver".to_string()),
                },
            )
            .unwrap();
        assert_eq!(logical.model.databases[0].summary.engine_key, "generic");
        assert!(logical.model.databases[0].summary.host.is_empty());

        let doris = store
            .update_database_info(
                &pid,
                &db_id,
                &DatabaseInfoUpdate {
                    name: "分析库".to_string(),
                    engine_key: Some("doris".to_string()),
                    host: Some("10.0.0.8".to_string()),
                    port: Some(Some(9030)),
                    database: Some("analytics".to_string()),
                    driver: None,
                },
            )
            .unwrap();
        assert_eq!(doris.model.databases[0].summary.engine_key, "doris");
        assert_eq!(doris.model.databases[0].summary.engine, "Apache Doris");
        assert_eq!(
            doris.model.databases[0].summary.driver,
            "com.mysql.cj.jdbc.Driver"
        );

        let exported = store.export_project(&pid).unwrap().unwrap();
        drop(store);
        let imported_store = ProjectStore::open(&export_dir).unwrap();
        let reimported = imported_store
            .import_str("引擎往返.json", &exported)
            .unwrap();
        let db = &reimported.view().model.databases[0];
        assert_eq!(db.summary.engine_key, "doris");
        assert_eq!(db.summary.engine, "Apache Doris");
        assert_eq!(db.summary.host, "10.0.0.8");
        assert_eq!(db.summary.port, Some(9030));
        assert_eq!(db.summary.database, "analytics");
        drop(imported_store);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn rejects_second_process_opening_same_store() {
        let dir = temp_store_dir("single-instance");
        let first = ProjectStore::open(&dir).unwrap();
        let second = ProjectStore::open(&dir);
        assert!(second.is_err(), "second store instance must be rejected");
        drop(first);
        let reopened = ProjectStore::open(&dir).unwrap();
        drop(reopened);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recovers_logged_state_after_lock_poisoning() {
        let dir = temp_store_dir("lock-poison");
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("poison.json", &sample_source()).unwrap();
        let id = created.view().id.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = store.projects.write().unwrap();
            panic!("simulate poisoned writer");
        }));
        assert!(result.is_err());
        assert!(store.projects.is_poisoned());
        assert_eq!(store.count(), 1);
        assert_eq!(store.list_summaries().len(), 1);
        assert!(store.get(&id).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitizes_display_file_names() {
        assert_eq!(sanitize_filename("../../模型.json"), "模型.json");
        assert_eq!(sanitize_filename("C:\\temp\\模型.json"), "模型.json");
        assert_eq!(sanitize_filename("   "), DEFAULT_FILENAME);
    }

    #[test]
    fn skips_corrupt_entries_on_open_without_affecting_others() {
        let dir = temp_store_dir("corrupt");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("ok.json", &source).unwrap();
        let broken_id = created.view().id.clone();
        let kept = store.create_project("保留项目", "仍然可读").unwrap();
        drop(store);

        // Corrupt one project's raw model and register two more broken shards:
        // a missing model file and a state whose internal id does not match.
        fs::write(
            dir.join("models").join(format!("{broken_id}.json")),
            "{ broken",
        )
        .unwrap();
        let stale_dir = dir.join("projects").join("p-stale");
        fs::create_dir_all(&stale_dir).unwrap();
        fs::write(
            stale_dir.join("state.json"),
            r#"{"version":1,"entry":{"id":"p-stale","fileName":"stale.json","importedAtMs":1}}"#,
        )
        .unwrap();
        let mismatch_dir = dir.join("projects").join("p-mismatch");
        fs::create_dir_all(&mismatch_dir).unwrap();
        fs::write(
            mismatch_dir.join("state.json"),
            r#"{"version":1,"entry":{"id":"p-other","fileName":"other.json","importedAtMs":2}}"#,
        )
        .unwrap();

        let reopened = ProjectStore::open(&dir).unwrap();
        assert_eq!(reopened.count(), 1);
        assert!(reopened.get(&kept.id).is_some());
        assert!(reopened.get(&broken_id).is_none());
        assert!(reopened.get("p-stale").is_none());
        // The healthy shard is still on disk and untouched.
        assert!(dir
            .join("projects")
            .join(&kept.id)
            .join("state.json")
            .exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_legacy_index_json_layout() {
        let dir = temp_store_dir("legacy-index");
        fs::create_dir_all(dir.join("models")).unwrap();
        let legacy_id = "p-legacy1";
        let mut root: serde_json::Value = serde_json::from_str(&sample_source()).unwrap();
        root["name"] = serde_json::Value::String("旧项目".to_string());
        let source = serde_json::to_string(&root).unwrap();
        fs::write(
            dir.join("models").join(format!("{legacy_id}.json")),
            &source,
        )
        .unwrap();
        let legacy_index = format!(
            r#"{{
              "version": 1,
              "projects": [
                {{"id": "{legacy_id}", "fileName": "legacy.json", "importedAtMs": 1}}
              ]
            }}"#
        );
        fs::write(dir.join("index.json"), legacy_index).unwrap();

        let store = ProjectStore::open(&dir).unwrap();
        assert_eq!(store.count(), 1);
        let restored = store.get(legacy_id).unwrap();
        assert_eq!(restored.model.project.name, "旧项目");
        assert!(dir
            .join("projects")
            .join(legacy_id)
            .join("state.json")
            .exists());
        assert!(!dir.join("index.json").exists());
        assert!(dir.join("index.json.migrated").exists());
        drop(store);

        let reopened = ProjectStore::open(&dir).unwrap();
        assert_eq!(reopened.count(), 1);
        assert_eq!(
            reopened.get(legacy_id).unwrap().model.project.name,
            "旧项目"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

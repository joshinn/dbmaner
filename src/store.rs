//! Local, persistent project library.
//!
//! Every imported JSON file becomes one project.  The original file text is
//! stored under `<store>/models/<id>.json`, while `<store>/index.json` keeps
//! the ordered list of imported files.  On startup the index is read and each
//! model is parsed again into the normalized structure used by the API.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::model::{build_model, ModelData, ProjectSummary};

const INDEX_VERSION: u32 = 1;
const MAX_FILENAME_CHARS: usize = 160;
const MAX_PROJECT_NAME_CHARS: usize = 80;
const MAX_PROJECT_DESCRIPTION_CHARS: usize = 300;
const DEFAULT_FILENAME: &str = "未命名项目.json";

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
}

pub struct ProjectStore {
    dir: PathBuf,
    models_dir: PathBuf,
    index_path: PathBuf,
    projects: RwLock<Vec<ProjectView>>,
    id_counter: AtomicU64,
}

impl ProjectStore {
    /// Open (or create) a project library at `dir` and load all stored models.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, String> {
        let dir = dir.into();
        let models_dir = dir.join("models");
        let index_path = dir.join("index.json");

        fs::create_dir_all(&models_dir).map_err(|err| {
            format!(
                "无法创建项目存储目录 {}：{err}",
                models_dir.as_path().display()
            )
        })?;

        let index = if index_path.exists() {
            let text = fs::read_to_string(&index_path).map_err(|err| {
                format!("无法读取项目索引 {}：{err}", index_path.as_path().display())
            })?;
            if text.trim().is_empty() {
                IndexFile::default()
            } else {
                serde_json::from_str::<IndexFile>(&text).map_err(|err| {
                    format!(
                        "项目索引文件 {} 已损坏：{err}。请修复或删除该文件后重试。",
                        index_path.as_path().display()
                    )
                })?
            }
        } else {
            IndexFile::default()
        };

        let mut projects = Vec::new();
        let mut seen_ids = HashSet::new();
        let mut dirty = false;

        for entry in index.projects {
            if !is_safe_id(&entry.id) || !seen_ids.insert(entry.id.clone()) {
                dirty = true;
                continue;
            }
            let path = models_dir.join(format!("{}.json", entry.id));
            let source = match fs::read_to_string(&path) {
                Ok(source) => source,
                Err(err) => {
                    eprintln!(
                        "提示：跳过无法读取的项目文件 {}（{err}）。",
                        path.as_path().display()
                    );
                    dirty = true;
                    continue;
                }
            };
            let file_name = sanitize_filename(&entry.file_name);
            let mut model = match build_model(&source, &file_name) {
                Ok(model) => model,
                Err(err) => {
                    eprintln!(
                        "提示：跳过无法解析的项目文件 {}（{err}）。",
                        path.as_path().display()
                    );
                    dirty = true;
                    continue;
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
            projects.push(ProjectView {
                id: entry.id,
                source_file: file_name,
                imported_at_ms: entry.imported_at_ms,
                source: Arc::new(source),
                model: Arc::new(model),
            });
        }

        sort_newest_first(&mut projects);

        if dirty {
            // Drop stale entries that point at missing or unreadable files.
            let entries: Vec<IndexEntry> = projects
                .iter()
                .map(|project| IndexEntry {
                    id: project.id.clone(),
                    file_name: project.source_file.clone(),
                    imported_at_ms: project.imported_at_ms,
                    name: Some(project.model.project.name.clone()),
                    description: Some(project.model.project.description.clone()),
                })
                .collect();
            if let Err(err) = write_index(&index_path, entries) {
                eprintln!("提示：无法更新项目索引：{err}");
            }
        }

        Ok(Self {
            dir,
            models_dir,
            index_path,
            projects: RwLock::new(projects),
            id_counter: AtomicU64::new(0),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn count(&self) -> usize {
        self.projects.read().map(|items| items.len()).unwrap_or(0)
    }

    /// Newest imported project first.
    pub fn list_summaries(&self) -> Vec<ProjectSummary> {
        match self.projects.read() {
            Ok(projects) => projects.iter().map(ProjectView::summary).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn get(&self, id: &str) -> Option<ProjectView> {
        self.projects
            .read()
            .ok()
            .and_then(|projects| projects.iter().find(|project| project.id == id).cloned())
    }

    /// Validate and persist a model.  Importing the exact same file content
    /// again returns `Duplicate` instead of creating a second copy.
    pub fn import_str(&self, filename: &str, source: &str) -> Result<ImportOutcome, String> {
        if source.trim().is_empty() {
            return Err("文件内容为空，无法导入。".to_string());
        }
        let file_name = sanitize_filename(filename);
        let mut model = build_model(source, &file_name)?;

        let mut projects = self
            .projects
            .write()
            .map_err(|_| "项目库状态异常，请重启 DBV 后重试。".to_string())?;

        if let Some(existing) = projects
            .iter()
            .find(|project| project.source.as_str() == source)
        {
            return Ok(ImportOutcome::Duplicate(existing.clone()));
        }

        let now_ms = unix_ms();
        let mut used_ids: HashSet<String> = projects.iter().map(|p| p.id.clone()).collect();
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
            return Err("无法生成项目 ID，请稍后重试。".to_string());
        }

        model.assign_identity(&id, now_ms);
        let model_path = self.models_dir.join(format!("{id}.json"));
        if let Err(err) = atomic_write(&model_path, source.as_bytes()) {
            return Err(format!("无法保存项目文件：{err}"));
        }

        let view = ProjectView {
            id: id.clone(),
            source_file: file_name,
            imported_at_ms: now_ms,
            source: Arc::new(source.to_string()),
            model: Arc::new(model),
        };

        let mut next_projects = projects.clone();
        next_projects.push(view.clone());
        sort_newest_first(&mut next_projects);

        let entries = entries_for(&next_projects);
        if let Err(err) = write_index(&self.index_path, entries) {
            let _ = fs::remove_file(&model_path);
            return Err(format!("无法更新项目索引：{err}"));
        }

        *projects = next_projects;
        Ok(ImportOutcome::Created(view))
    }

    /// Update the display name and (optionally) description of a stored
    /// project.  The raw model file is left untouched; edited values are
    /// persisted in the index and win over the original JSON.  Passing `None`
    /// for `description` keeps the current description.  Returns `Ok(None)`
    /// when the id does not exist.
    pub fn update_details(
        &self,
        id: &str,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<ProjectView>, String> {
        let new_name = normalize_project_name(name)?;
        let requested_description = match description {
            Some(raw) => Some(normalize_project_description(raw)?),
            None => None,
        };

        let mut projects = self
            .projects
            .write()
            .map_err(|_| "项目库状态异常，请重启 DBV 后重试。".to_string())?;
        let Some(position) = projects.iter().position(|project| project.id == id) else {
            return Ok(None);
        };

        let next_description = requested_description
            .unwrap_or_else(|| projects[position].model.project.description.clone());
        if projects[position].model.project.name == new_name
            && projects[position].model.project.description == next_description
        {
            return Ok(Some(projects[position].clone()));
        }

        let mut next_projects = projects.clone();
        let mut model = (*next_projects[position].model).clone();
        model.project.name = new_name;
        model.project.description = next_description;
        next_projects[position].model = Arc::new(model);

        let entries = entries_for(&next_projects);
        write_index(&self.index_path, entries).map_err(|err| format!("无法更新项目索引：{err}"))?;

        let updated = next_projects[position].clone();
        *projects = next_projects;
        Ok(Some(updated))
    }

    /// Remove a project from the index and delete its stored model file.
    /// Returns `Ok(false)` when the id does not exist.
    pub fn remove(&self, id: &str) -> Result<bool, String> {
        let mut projects = self
            .projects
            .write()
            .map_err(|_| "项目库状态异常，请重启 DBV 后重试。".to_string())?;
        let Some(position) = projects.iter().position(|project| project.id == id) else {
            return Ok(false);
        };

        let mut next_projects = projects.clone();
        next_projects.remove(position);
        let entries = entries_for(&next_projects);
        write_index(&self.index_path, entries).map_err(|err| format!("无法更新项目索引：{err}"))?;

        let model_path = self.models_dir.join(format!("{id}.json"));
        if let Err(err) = fs::remove_file(&model_path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                eprintln!(
                    "提示：项目已移除，但模型文件 {} 删除失败（{err}）。",
                    model_path.as_path().display()
                );
            }
        }

        *projects = next_projects;
        Ok(true)
    }
}

fn entries_for(projects: &[ProjectView]) -> Vec<IndexEntry> {
    projects
        .iter()
        .map(|project| IndexEntry {
            id: project.id.clone(),
            file_name: project.source_file.clone(),
            imported_at_ms: project.imported_at_ms,
            name: Some(project.model.project.name.clone()),
            description: Some(project.model.project.description.clone()),
        })
        .collect()
}

fn write_index(path: &Path, projects: Vec<IndexEntry>) -> Result<(), String> {
    let index = IndexFile {
        version: INDEX_VERSION,
        projects,
    };
    let bytes = serde_json::to_vec_pretty(&index).map_err(|err| err.to_string())?;
    atomic_write(path, &bytes).map_err(|err| err.to_string())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "路径缺少父目录"))?;
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "dbv".to_string());
    let nonce = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{file_name}.tmp-{}-{nonce}", std::process::id()));

    fs::write(&tmp, bytes)?;
    if fs::rename(&tmp, path).is_err() {
        // Windows does not replace an existing destination with rename.
        let _ = fs::remove_file(path);
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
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
        std::env::temp_dir().join(format!("dbv-store-{label}-{}-{nonce}", std::process::id()))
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
        assert!(bad.contains("JSON"));
        assert_eq!(store.count(), 2);

        // Files are really on disk.
        assert!(dir.join("index.json").exists());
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
    fn sanitizes_display_file_names() {
        assert_eq!(sanitize_filename("../../模型.json"), "模型.json");
        assert_eq!(sanitize_filename("C:\\temp\\模型.json"), "模型.json");
        assert_eq!(sanitize_filename("   "), DEFAULT_FILENAME);
    }

    #[test]
    fn skips_corrupt_entries_on_open() {
        let dir = temp_store_dir("corrupt");
        let source = sample_source();
        let store = ProjectStore::open(&dir).unwrap();
        let created = store.import_str("ok.json", &source).unwrap();
        let id = created.view().id.clone();
        drop(store);

        // Corrupt the stored model, then register it together with a missing
        // entry and an unsafe id in the index.
        fs::write(dir.join("models").join(format!("{id}.json")), "{ broken").unwrap();
        let broken_index = format!(
            r#"{{
              "version": 1,
              "projects": [
                {{"id": "{id}", "fileName": "ok.json", "importedAtMs": 3}},
                {{"id": "p-stale", "fileName": "stale.json", "importedAtMs": 1}},
                {{"id": "../escape", "fileName": "evil.json", "importedAtMs": 2}}
              ]
            }}"#
        );
        fs::write(dir.join("index.json"), broken_index).unwrap();

        let reopened = ProjectStore::open(&dir).unwrap();
        assert_eq!(reopened.count(), 0);
        let index_text = fs::read_to_string(dir.join("index.json")).unwrap();
        assert!(index_text.contains("\"projects\": []"));
        let _ = fs::remove_dir_all(&dir);
    }
}

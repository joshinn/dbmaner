//! Git-backed multi-user project synchronization.
//!
//! The local project store stays a plain directory tree.  A hidden Git cache
//! clone per configured repository lives under `<store>/.dbmaner/sync/repos/`
//! and is used to read remote snapshots (`git ls-tree` / `git show`) and to
//! push local changes.  Per-project baselines and pending conflicts are kept
//! under `<store>/.dbmaner/sync/base|conflicts/`; none of that metadata is
//! ever committed.
//!
//! Sync is user triggered (home page "同步"): fetch remote snapshots, classify
//! each project with a three-way comparison (local L / remote R / baseline B),
//! let the user select which projects to pull to local or upload to Git, and
//! resolve conflicts on the project overview page (which then pushes
//! automatically).

mod conflict;
mod git;
mod history;

pub use conflict::{compare_conflict, resolve_conflict, ConflictSelection};
use git::*;
pub use history::{database_history, project_history, table_history};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::model;
use crate::store::{atomic_write, ProjectStore};

// ---------------------------------------------------------------------------
// Public API data types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfig {
    #[serde(default)]
    pub global_repo: String,
    #[serde(default)]
    pub projects: BTreeMap<String, ProjectRepoSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRepoSettings {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub repo: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SettingsUpdate {
    pub target: Option<String>,
    pub project_id: Option<String>,
    pub mode: Option<String>,
    pub repo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConflictMeta {
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub repo: String,
    pub kind: String,
    pub local_hash: String,
    pub remote_hash: String,
    #[serde(default)]
    pub remote_commit: String,
    #[serde(default)]
    pub remote_author: String,
    #[serde(default)]
    pub remote_time: String,
    #[serde(default)]
    pub remote_message: String,
    pub detected_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncItem {
    pub project_id: String,
    pub name: String,
    /// new | updated | deleted | conflict | local-new | local-updated | local-deleted
    pub kind: String,
    pub repo: String,
    pub conflict: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict_type: Option<String>,
    pub default_selected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CompareResult {
    pub repos: Vec<String>,
    pub remote_changes: Vec<SyncItem>,
    pub local_changes: Vec<SyncItem>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ApplyRequest {
    pub sync: Vec<String>,
    pub uploads: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    pub synced: Vec<String>,
    pub uploaded: Vec<String>,
    pub conflicts: Vec<SyncItem>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusResult {
    pub configured: bool,
    pub global_repo: String,
    pub conflicts: Vec<ConflictMeta>,
}

/// Error returned by the sync API.  Validation and user-actionable problems
/// map to HTTP 400, while Git/filesystem/network failures map to 500 so the
/// client can tell "fix your input" from "retry later".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncError {
    Invalid(String),
    Internal(String),
}

impl SyncError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Invalid(message) | Self::Internal(message) => message,
        }
    }
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for SyncError {}

impl From<String> for SyncError {
    fn from(message: String) -> Self {
        Self::Internal(message)
    }
}

impl From<&str> for SyncError {
    fn from(message: &str) -> Self {
        Self::Internal(message.to_string())
    }
}

// ---------------------------------------------------------------------------
// Internal data types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ProjectFiles {
    state: Vec<u8>,
    model: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct BaselineMeta {
    project_id: String,
    repo: String,
    fingerprint: String,
    synced_at_ms: u64,
}

#[derive(Clone, Default)]
struct CommitInfo {
    commit: String,
    author: String,
    time: String,
    message: String,
}

#[derive(Clone)]
struct CacheRepo {
    path: PathBuf,
    branch: String,
}

struct Fetched {
    config: SyncConfig,
    caches: HashMap<String, CacheRepo>,
    remotes: HashMap<String, HashMap<String, ProjectFiles>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RemoteKind {
    New,
    Updated,
    Deleted,
    Conflict,
}

#[derive(Clone)]
struct RemotePlanItem {
    id: String,
    name: String,
    repo: String,
    kind: RemoteKind,
    conflict_type: Option<String>,
    remote: Option<ProjectFiles>,
    local: Option<ProjectFiles>,
    commit: Option<CommitInfo>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LocalKind {
    New,
    Updated,
    Deleted,
}

#[derive(Clone)]
struct LocalPlanItem {
    id: String,
    name: String,
    repo: String,
    kind: LocalKind,
    local: Option<ProjectFiles>,
    base: Option<ProjectFiles>,
}

struct EqualPair {
    id: String,
    repo: String,
    files: ProjectFiles,
}

struct Plan {
    repos: Vec<String>,
    remote: Vec<RemotePlanItem>,
    local: Vec<LocalPlanItem>,
    equal: Vec<EqualPair>,
    cleanup: Vec<String>,
}

enum Classification {
    Equal,
    Cleanup,
    RemoteNew,
    RemoteUpdated,
    RemoteDeleted,
    LocalNew,
    LocalUpdated,
    LocalDeleted,
    Conflict(String),
}

enum PushOutcome {
    Pushed,
    Unchanged { remote: Option<ProjectFiles> },
    Conflict { remote: Option<ProjectFiles> },
}

// ---------------------------------------------------------------------------
// Filesystem helpers
// ---------------------------------------------------------------------------

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn fnv_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn repo_key(url: &str) -> String {
    fnv_hex(url.trim().as_bytes())
}

/// Validates a configured Git remote URL before it is stored or handed to
/// `git clone` / `git remote set-url`.  Rejects option-like values (leading
/// `-`), whitespace/control characters, and `ext::`-style remote helpers that
/// would let a URL run arbitrary commands.
fn validate_repo_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err("请输入 Git 仓库地址。".to_string());
    }
    if url.starts_with('-') {
        return Err("Git 仓库地址不能以「-」开头。".to_string());
    }
    if url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err("Git 仓库地址不能包含空白或控制字符。".to_string());
    }
    let lower = url.to_ascii_lowercase();
    if lower.contains("::") {
        return Err("不支持 Git 远端辅助命令（如 ext::）形式的仓库地址。".to_string());
    }
    let supported = lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ssh://")
        || lower.starts_with("git://")
        || lower.starts_with("file://")
        || Path::new(url).is_absolute()
        || (url.contains('@') && url.contains(':'));
    if !supported {
        return Err(
            "Git 仓库地址格式不受支持，请使用 http(s)://、ssh://、git@host:path 或本地绝对路径。"
                .to_string(),
        );
    }
    Ok(url.to_string())
}

fn sync_root(store_dir: &Path) -> PathBuf {
    store_dir.join(".dbmaner").join("sync")
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|err| err.to_string())?;
    bytes.push(b'\n');
    atomic_write(path, &bytes).map_err(|err| err.to_string())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn read_local_files(store_dir: &Path, id: &str) -> Option<ProjectFiles> {
    if !is_safe_id(id) {
        return None;
    }
    let model = fs::read(store_dir.join("models").join(format!("{id}.json"))).ok()?;
    let state = fs::read(store_dir.join("projects").join(id).join("state.json")).ok()?;
    Some(ProjectFiles { state, model })
}

fn canonical(bytes: &[u8]) -> Vec<u8> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(value) => serde_json::to_vec(&value).unwrap_or_else(|_| bytes.to_vec()),
        Err(_) => bytes.to_vec(),
    }
}

fn files_equal(left: &ProjectFiles, right: &ProjectFiles) -> bool {
    canonical(&left.state) == canonical(&right.state)
        && canonical(&left.model) == canonical(&right.model)
}

fn files_fingerprint(files: Option<&ProjectFiles>) -> String {
    let Some(files) = files else {
        return "absent".to_string();
    };
    let mut bytes = canonical(&files.state);
    bytes.push(0);
    bytes.extend_from_slice(&canonical(&files.model));
    fnv_hex(&bytes)
}

fn opt_files_equal(left: Option<&ProjectFiles>, right: Option<&ProjectFiles>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => files_equal(a, b),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------

pub fn read_config(store_dir: &Path) -> SyncConfig {
    read_json::<SyncConfig>(&sync_root(store_dir).join("config.json")).unwrap_or_default()
}

pub fn write_config(store_dir: &Path, config: &SyncConfig) -> Result<(), String> {
    write_json_atomic(&sync_root(store_dir).join("config.json"), config)
}

pub fn status(store: &ProjectStore) -> StatusResult {
    let dir = store.dir();
    let config = read_config(dir);
    StatusResult {
        configured: !config.global_repo.trim().is_empty() || !config.projects.is_empty(),
        global_repo: config.global_repo,
        conflicts: list_conflicts(dir),
    }
}

pub fn update_settings(
    store: &ProjectStore,
    update: SettingsUpdate,
) -> Result<SyncConfig, SyncError> {
    let dir = store.dir();
    let mut config = read_config(dir);
    match update.target.as_deref().unwrap_or("global") {
        "global" => {
            config.global_repo = validate_repo_url(&update.repo).map_err(SyncError::invalid)?;
        }
        "project" => {
            let id = update.project_id.unwrap_or_default();
            if !is_safe_id(id.trim()) {
                return Err(SyncError::invalid("缺少有效的项目 ID。"));
            }
            let id = id.trim().to_string();
            let mode = update.mode.unwrap_or_else(|| "global".to_string());
            if mode == "custom" {
                let repo = validate_repo_url(&update.repo).map_err(SyncError::invalid)?;
                config.projects.insert(
                    id,
                    ProjectRepoSettings {
                        mode: "custom".to_string(),
                        repo,
                    },
                );
            } else {
                config.projects.remove(&id);
            }
        }
        _ => return Err(SyncError::invalid("无效的设置类型。")),
    }
    write_config(dir, &config)?;
    Ok(config)
}

// ---------------------------------------------------------------------------
// Baselines & conflicts (local metadata under .dbmaner/sync)
// ---------------------------------------------------------------------------

fn baseline_dir(root: &Path, id: &str) -> PathBuf {
    root.join("base").join(id)
}

fn conflict_dir(root: &Path, id: &str) -> PathBuf {
    root.join("conflicts").join(id)
}

fn read_baseline_meta(root: &Path, id: &str) -> Option<BaselineMeta> {
    if !is_safe_id(id) {
        return None;
    }
    read_json::<BaselineMeta>(&baseline_dir(root, id).join("meta.json"))
}

fn read_baseline_files(root: &Path, id: &str) -> Option<ProjectFiles> {
    if !is_safe_id(id) {
        return None;
    }
    let dir = baseline_dir(root, id);
    let state = fs::read(dir.join("state.json")).ok()?;
    let model = fs::read(dir.join("model.json")).ok()?;
    Some(ProjectFiles { state, model })
}

fn list_baseline_metas(root: &Path) -> HashMap<String, BaselineMeta> {
    let mut map = HashMap::new();
    let base_dir = root.join("base");
    let Ok(entries) = fs::read_dir(&base_dir) else {
        return map;
    };
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let Some(id) = entry.file_name().to_str().map(|name| name.to_string()) else {
            continue;
        };
        if let Some(meta) = read_baseline_meta(root, &id) {
            map.insert(id, meta);
        }
    }
    map
}

fn write_baseline(root: &Path, id: &str, repo: &str, files: &ProjectFiles) -> Result<(), String> {
    if !is_safe_id(id) {
        return Err("项目 ID 不合法。".to_string());
    }
    let dir = baseline_dir(root, id);
    fs::create_dir_all(&dir).map_err(|err| format!("无法创建基线目录：{err}"))?;
    atomic_write(&dir.join("state.json"), &files.state).map_err(|err| err.to_string())?;
    atomic_write(&dir.join("model.json"), &files.model).map_err(|err| err.to_string())?;
    let meta = BaselineMeta {
        project_id: id.to_string(),
        repo: repo.to_string(),
        fingerprint: files_fingerprint(Some(files)),
        synced_at_ms: now_ms(),
    };
    write_json_atomic(&dir.join("meta.json"), &meta)
}

fn clear_baseline(root: &Path, id: &str) {
    if is_safe_id(id) {
        let _ = fs::remove_dir_all(baseline_dir(root, id));
    }
}

fn clear_conflict(root: &Path, id: &str) {
    if is_safe_id(id) {
        let _ = fs::remove_dir_all(conflict_dir(root, id));
    }
}

pub fn list_conflicts(store_dir: &Path) -> Vec<ConflictMeta> {
    let mut conflicts = Vec::new();
    let dir = sync_root(store_dir).join("conflicts");
    let Ok(entries) = fs::read_dir(&dir) else {
        return conflicts;
    };
    for entry in entries.flatten() {
        if let Some(meta) = read_json::<ConflictMeta>(&entry.path().join("meta.json")) {
            conflicts.push(meta);
        }
    }
    conflicts.sort_by(|a, b| a.project_id.cmp(&b.project_id));
    conflicts
}

pub fn conflict_map(store_dir: &Path) -> HashMap<String, ConflictMeta> {
    list_conflicts(store_dir)
        .into_iter()
        .map(|meta| (meta.project_id.clone(), meta))
        .collect()
}

fn read_conflict(root: &Path, id: &str) -> Option<(ConflictMeta, Option<ProjectFiles>)> {
    if !is_safe_id(id) {
        return None;
    }
    let dir = conflict_dir(root, id);
    let meta = read_json::<ConflictMeta>(&dir.join("meta.json"))?;
    let snapshot = if meta.remote_hash == "absent" {
        None
    } else {
        let state = fs::read(dir.join("remote").join("state.json")).ok();
        let model = fs::read(dir.join("remote").join("model.json")).ok();
        match (state, model) {
            (Some(state), Some(model)) => Some(ProjectFiles { state, model }),
            _ => None,
        }
    };
    Some((meta, snapshot))
}

#[allow(clippy::too_many_arguments)]
fn write_conflict(
    root: &Path,
    id: &str,
    name: &str,
    repo: &str,
    kind: &str,
    local: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
    commit: Option<&CommitInfo>,
) -> Result<ConflictMeta, String> {
    if !is_safe_id(id) {
        return Err("项目 ID 不合法。".to_string());
    }
    let dir = conflict_dir(root, id);
    let remote_dir = dir.join("remote");
    match remote {
        Some(files) => {
            fs::create_dir_all(&remote_dir).map_err(|err| format!("无法创建冲突快照：{err}"))?;
            atomic_write(&remote_dir.join("state.json"), &files.state)
                .map_err(|err| err.to_string())?;
            atomic_write(&remote_dir.join("model.json"), &files.model)
                .map_err(|err| err.to_string())?;
        }
        None => {
            let _ = fs::remove_dir_all(&remote_dir);
        }
    }
    let meta = ConflictMeta {
        project_id: id.to_string(),
        name: name.to_string(),
        repo: repo.to_string(),
        kind: kind.to_string(),
        local_hash: files_fingerprint(local),
        remote_hash: files_fingerprint(remote),
        remote_commit: commit.map(|c| c.commit.clone()).unwrap_or_default(),
        remote_author: commit.map(|c| c.author.clone()).unwrap_or_default(),
        remote_time: commit.map(|c| c.time.clone()).unwrap_or_default(),
        remote_message: commit.map(|c| c.message.clone()).unwrap_or_default(),
        detected_at_ms: now_ms(),
    };
    write_json_atomic(&dir.join("meta.json"), &meta)?;
    Ok(meta)
}

// ---------------------------------------------------------------------------
// Plan (comparison)
// ---------------------------------------------------------------------------

fn resolve_repo(id: &str, config: &SyncConfig, baseline: Option<&BaselineMeta>) -> String {
    if let Some(settings) = config.projects.get(id) {
        if settings.mode == "custom" {
            let repo = settings.repo.trim();
            if !repo.is_empty() {
                return repo.to_string();
            }
        }
    }
    let global = config.global_repo.trim();
    if !global.is_empty() {
        return global.to_string();
    }
    if let Some(meta) = baseline {
        let repo = meta.repo.trim();
        if !repo.is_empty() {
            return repo.to_string();
        }
    }
    String::new()
}

fn project_name(id: &str, local_name: Option<&str>, files: Option<&ProjectFiles>) -> String {
    if let Some(name) = local_name {
        if !name.trim().is_empty() {
            return name.to_string();
        }
    }
    if let Some(files) = files {
        if let Ok(value) = serde_json::from_slice::<Value>(&files.state) {
            if let Some(name) = value
                .get("entry")
                .and_then(|entry| entry.get("name"))
                .and_then(Value::as_str)
            {
                if !name.trim().is_empty() {
                    return name.to_string();
                }
            }
        }
        if let Ok(value) = serde_json::from_slice::<Value>(&files.model) {
            if let Some(name) = value.get("name").and_then(Value::as_str) {
                if !name.trim().is_empty() {
                    return name.to_string();
                }
            }
        }
    }
    id.to_string()
}

fn classify(
    local: Option<&ProjectFiles>,
    base: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
) -> Classification {
    match (local, base, remote) {
        (None, None, None) => Classification::Equal,
        (None, None, Some(_)) => Classification::RemoteNew,
        (Some(_), None, None) => Classification::LocalNew,
        (Some(l), None, Some(r)) => {
            if files_equal(l, r) {
                Classification::Equal
            } else {
                Classification::Conflict("no-base".to_string())
            }
        }
        (None, Some(_), None) => Classification::Cleanup,
        (None, Some(b), Some(r)) => {
            if files_equal(r, b) {
                Classification::LocalDeleted
            } else {
                Classification::Conflict("local-deleted".to_string())
            }
        }
        (Some(l), Some(b), None) => {
            if files_equal(l, b) {
                Classification::RemoteDeleted
            } else {
                Classification::Conflict("remote-deleted".to_string())
            }
        }
        (Some(l), Some(b), Some(r)) => {
            let local_same = files_equal(l, b);
            let remote_same = files_equal(r, b);
            if local_same && remote_same {
                Classification::Equal
            } else if local_same {
                Classification::RemoteUpdated
            } else if remote_same {
                Classification::LocalUpdated
            } else if files_equal(l, r) {
                Classification::Equal
            } else {
                Classification::Conflict("both-modified".to_string())
            }
        }
    }
}

fn build_plan(store: &ProjectStore, fetched: &Fetched) -> Result<Plan, String> {
    let dir = store.dir();
    let root = sync_root(dir);
    let baseline_metas = list_baseline_metas(&root);
    let conflicts = conflict_map(dir);
    let summaries = store.list_summaries();
    let local_names: HashMap<String, String> = summaries
        .iter()
        .map(|summary| (summary.id.clone(), summary.name.clone()))
        .collect();
    let global = fetched.config.global_repo.trim().to_string();

    let mut ids: HashSet<String> = HashSet::new();
    ids.extend(local_names.keys().cloned());
    ids.extend(baseline_metas.keys().cloned());
    ids.extend(conflicts.keys().cloned());
    for map in fetched.remotes.values() {
        ids.extend(map.keys().cloned());
    }
    let mut ids: Vec<String> = ids.into_iter().collect();
    ids.sort();

    let mut repos_used: Vec<String> = Vec::new();
    let mut plan = Plan {
        repos: Vec::new(),
        remote: Vec::new(),
        local: Vec::new(),
        equal: Vec::new(),
        cleanup: Vec::new(),
    };

    for id in ids {
        let local_files = read_local_files(dir, &id);
        let baseline_meta = baseline_metas.get(&id);
        let mut repo = resolve_repo(&id, &fetched.config, baseline_meta);
        let local_exists = local_files.is_some();
        let baseline_exists = baseline_meta.is_some();
        let remote_owner = fetched.remotes.iter().find_map(|(repo, map)| {
            if map.contains_key(&id) {
                Some(repo.clone())
            } else {
                None
            }
        });
        if !local_exists
            && !baseline_exists
            && (repo.is_empty()
                || !fetched
                    .remotes
                    .get(&repo)
                    .is_some_and(|map| map.contains_key(&id)))
        {
            if let Some(owner) = remote_owner.clone() {
                repo = owner;
            }
        }
        if repo.is_empty() {
            continue;
        }
        if !repos_used.contains(&repo) {
            repos_used.push(repo.clone());
        }
        let local_name = local_names.get(&id).map(|name| name.as_str());
        let base_files = baseline_meta
            .filter(|meta| meta.repo.trim().is_empty() || meta.repo.trim() == repo)
            .and_then(|_| read_baseline_files(&root, &id));
        let remote_files = fetched
            .remotes
            .get(&repo)
            .and_then(|map| map.get(&id))
            .cloned();
        let cache = fetched.caches.get(&repo);
        let commit = cache.and_then(|cache| commit_info(cache, &id));

        if let Some(meta) = conflicts.get(&id) {
            let name = if !meta.name.trim().is_empty() {
                meta.name.clone()
            } else {
                project_name(&id, local_name, remote_files.as_ref())
            };
            plan.remote.push(RemotePlanItem {
                id: id.clone(),
                name,
                repo: repo.clone(),
                kind: RemoteKind::Conflict,
                conflict_type: Some(meta.kind.clone()),
                remote: remote_files,
                local: local_files,
                commit: commit.clone(),
            });
            continue;
        }

        let classification = classify(
            local_files.as_ref(),
            base_files.as_ref(),
            remote_files.as_ref(),
        );
        match classification {
            Classification::Equal => {
                if let Some(files) = remote_files.or(local_files) {
                    plan.equal.push(EqualPair { id, repo, files });
                }
            }
            Classification::Cleanup => plan.cleanup.push(id),
            Classification::RemoteNew => {
                let name = project_name(&id, None, remote_files.as_ref());
                plan.remote.push(RemotePlanItem {
                    id,
                    name,
                    repo: repo.clone(),
                    kind: RemoteKind::New,
                    conflict_type: None,
                    commit: commit.clone(),
                    remote: remote_files,
                    local: None,
                });
            }
            Classification::RemoteUpdated => {
                let name = project_name(&id, local_name, remote_files.as_ref());
                plan.remote.push(RemotePlanItem {
                    id,
                    name,
                    repo: repo.clone(),
                    kind: RemoteKind::Updated,
                    conflict_type: None,
                    commit: commit.clone(),
                    remote: remote_files,
                    local: local_files,
                });
            }
            Classification::RemoteDeleted => {
                let name = project_name(&id, local_name, None);
                plan.remote.push(RemotePlanItem {
                    id,
                    name,
                    repo: repo.clone(),
                    kind: RemoteKind::Deleted,
                    conflict_type: None,
                    commit: commit.clone(),
                    remote: None,
                    local: local_files,
                });
            }
            Classification::Conflict(kind) => {
                let name = project_name(&id, local_name, remote_files.as_ref());
                plan.remote.push(RemotePlanItem {
                    id,
                    name,
                    repo: repo.clone(),
                    kind: RemoteKind::Conflict,
                    conflict_type: Some(kind),
                    commit: commit.clone(),
                    remote: remote_files,
                    local: local_files,
                });
            }
            Classification::LocalNew => {
                let name = project_name(&id, local_name, local_files.as_ref());
                plan.local.push(LocalPlanItem {
                    id,
                    name,
                    repo: repo.clone(),
                    kind: LocalKind::New,
                    local: local_files,
                    base: None,
                });
            }
            Classification::LocalUpdated => {
                let name = project_name(&id, local_name, local_files.as_ref());
                plan.local.push(LocalPlanItem {
                    id,
                    name,
                    repo: repo.clone(),
                    kind: LocalKind::Updated,
                    local: local_files,
                    base: base_files,
                });
            }
            Classification::LocalDeleted => {
                let name = project_name(&id, local_name, None);
                plan.local.push(LocalPlanItem {
                    id,
                    name,
                    repo: repo.clone(),
                    kind: LocalKind::Deleted,
                    local: None,
                    base: base_files,
                });
            }
        }
    }
    // 未在本地/基线中出现、且只存在于非默认仓库的远端新项目已由 pick 逻辑处理；
    // 但若同一项目出现在多个仓库，resolved repo 优先 global，其余忽略。
    let _ = global;
    plan.repos = repos_used;
    Ok(plan)
}

fn sync_item_from_remote(item: &RemotePlanItem) -> SyncItem {
    let (kind, conflict, default_selected) = match item.kind {
        RemoteKind::New => ("new", false, true),
        RemoteKind::Updated => ("updated", false, true),
        RemoteKind::Deleted => ("deleted", false, false),
        RemoteKind::Conflict => ("conflict", true, false),
    };
    SyncItem {
        project_id: item.id.clone(),
        name: item.name.clone(),
        kind: kind.to_string(),
        repo: item.repo.clone(),
        conflict,
        conflict_type: item.conflict_type.clone(),
        default_selected,
        remote_author: item.commit.as_ref().map(|c| c.author.clone()),
        remote_time: item.commit.as_ref().map(|c| c.time.clone()),
        remote_message: item.commit.as_ref().map(|c| c.message.clone()),
    }
}

fn sync_item_from_local(item: &LocalPlanItem) -> SyncItem {
    let kind = match item.kind {
        LocalKind::New => "local-new",
        LocalKind::Updated => "local-updated",
        LocalKind::Deleted => "local-deleted",
    };
    SyncItem {
        project_id: item.id.clone(),
        name: item.name.clone(),
        kind: kind.to_string(),
        repo: item.repo.clone(),
        conflict: false,
        conflict_type: None,
        default_selected: true,
        remote_author: None,
        remote_time: None,
        remote_message: None,
    }
}

fn sync_item_from_conflict(meta: &ConflictMeta) -> SyncItem {
    SyncItem {
        project_id: meta.project_id.clone(),
        name: meta.name.clone(),
        kind: "conflict".to_string(),
        repo: meta.repo.clone(),
        conflict: true,
        conflict_type: Some(meta.kind.clone()),
        default_selected: false,
        remote_author: if meta.remote_author.is_empty() {
            None
        } else {
            Some(meta.remote_author.clone())
        },
        remote_time: if meta.remote_time.is_empty() {
            None
        } else {
            Some(meta.remote_time.clone())
        },
        remote_message: if meta.remote_message.is_empty() {
            None
        } else {
            Some(meta.remote_message.clone())
        },
    }
}

pub fn compare(store: &ProjectStore) -> Result<CompareResult, SyncError> {
    let fetched = fetch_all(store)?;
    let plan = build_plan(store, &fetched)?;
    let mut repos = plan.repos.clone();
    repos.sort();
    Ok(CompareResult {
        repos,
        remote_changes: plan.remote.iter().map(sync_item_from_remote).collect(),
        local_changes: plan.local.iter().map(sync_item_from_local).collect(),
    })
}

// ---------------------------------------------------------------------------
// Apply (selective pull / upload / conflict marking)
// ---------------------------------------------------------------------------

pub fn apply(store: &ProjectStore, request: &ApplyRequest) -> Result<ApplyResult, SyncError> {
    let dir = store.dir().to_path_buf();
    let root = sync_root(&dir);
    let fetched = fetch_all(store)?;
    let plan = build_plan(store, &fetched)?;
    let global_repo = fetched.config.global_repo.trim().to_string();
    let mut config = fetched.config.clone();
    let mut config_changed = false;
    let mut result = ApplyResult::default();

    for pair in &plan.equal {
        write_baseline(&root, &pair.id, &pair.repo, &pair.files)?;
        clear_conflict(&root, &pair.id);
    }
    for id in &plan.cleanup {
        clear_baseline(&root, id);
        clear_conflict(&root, id);
    }

    let mut seen = HashSet::new();
    for id in &request.sync {
        if !seen.insert(id.clone()) {
            continue;
        }
        if !is_safe_id(id) {
            result.skipped.push(id.clone());
            continue;
        }
        let Some(item) = plan.remote.iter().find(|item| &item.id == id) else {
            result.skipped.push(id.clone());
            continue;
        };
        match item.kind {
            RemoteKind::New | RemoteKind::Updated => {
                let Some(remote) = item.remote.as_ref() else {
                    result.skipped.push(id.clone());
                    continue;
                };
                store.write_project_files_raw(id, &remote.state, &remote.model)?;
                write_baseline(&root, id, &item.repo, remote)?;
                clear_conflict(&root, id);
                if item.repo != global_repo {
                    config.projects.insert(
                        id.clone(),
                        ProjectRepoSettings {
                            mode: "custom".to_string(),
                            repo: item.repo.clone(),
                        },
                    );
                    config_changed = true;
                }
                result.synced.push(id.clone());
            }
            RemoteKind::Deleted => {
                store.delete_project_files_raw(id)?;
                clear_baseline(&root, id);
                clear_conflict(&root, id);
                if config.projects.remove(id).is_some() {
                    config_changed = true;
                }
                result.synced.push(id.clone());
            }
            RemoteKind::Conflict => {
                let kind = item
                    .conflict_type
                    .clone()
                    .unwrap_or_else(|| "both-modified".to_string());
                let meta = write_conflict(
                    &root,
                    id,
                    &item.name,
                    &item.repo,
                    &kind,
                    item.local.as_ref(),
                    item.remote.as_ref(),
                    item.commit.as_ref(),
                )?;
                if item.repo != global_repo && !config.projects.contains_key(id) {
                    config.projects.insert(
                        id.clone(),
                        ProjectRepoSettings {
                            mode: "custom".to_string(),
                            repo: item.repo.clone(),
                        },
                    );
                    config_changed = true;
                }
                result.conflicts.push(sync_item_from_conflict(&meta));
            }
        }
    }

    let mut seen = HashSet::new();
    for id in &request.uploads {
        if !seen.insert(id.clone()) {
            continue;
        }
        if !is_safe_id(id) {
            result.skipped.push(id.clone());
            continue;
        }
        let Some(item) = plan.local.iter().find(|item| &item.id == id) else {
            result.skipped.push(id.clone());
            continue;
        };
        let Some(cache) = fetched.caches.get(&item.repo) else {
            return Err(SyncError::internal(format!(
                "未找到仓库 {} 的本地缓存。",
                item.repo
            )));
        };
        let message = match item.kind {
            LocalKind::New => format!("dbManer: 新增项目 {} ({id})", item.name),
            LocalKind::Updated => format!("dbManer: 更新项目 {} ({id})", item.name),
            LocalKind::Deleted => format!("dbManer: 删除项目 {} ({id})", item.name),
        };
        let (intended, expected_base) = match item.kind {
            LocalKind::New => (item.local.clone(), None),
            LocalKind::Updated => (item.local.clone(), item.base.clone()),
            LocalKind::Deleted => (None, item.base.clone()),
        };
        let outcome = push_project_change(
            cache,
            &item.repo,
            id,
            intended.as_ref(),
            expected_base.as_ref(),
            &message,
        )?;
        match outcome {
            PushOutcome::Pushed => {
                match &intended {
                    Some(files) => write_baseline(&root, id, &item.repo, files)?,
                    None => clear_baseline(&root, id),
                }
                clear_conflict(&root, id);
                if item.repo != global_repo {
                    config.projects.insert(
                        id.clone(),
                        ProjectRepoSettings {
                            mode: "custom".to_string(),
                            repo: item.repo.clone(),
                        },
                    );
                    config_changed = true;
                }
                result.uploaded.push(id.clone());
            }
            PushOutcome::Unchanged { remote } => {
                match &remote {
                    Some(files) => write_baseline(&root, id, &item.repo, files)?,
                    None => clear_baseline(&root, id),
                }
                clear_conflict(&root, id);
                result.uploaded.push(id.clone());
            }
            PushOutcome::Conflict { remote } => {
                let kind = match (&intended, &remote) {
                    (None, _) => "local-deleted",
                    (_, None) => "remote-deleted",
                    _ => "both-modified",
                };
                let commit = if remote.is_some() {
                    commit_info(cache, id)
                } else {
                    None
                };
                let meta = write_conflict(
                    &root,
                    id,
                    &item.name,
                    &item.repo,
                    kind,
                    intended.as_ref(),
                    remote.as_ref(),
                    commit.as_ref(),
                )?;
                result.conflicts.push(sync_item_from_conflict(&meta));
            }
        }
    }

    if config_changed {
        write_config(&dir, &config)?;
    }
    store.reload_from_disk()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::conflict::*;
    use super::*;

    fn files(state: &str, model: &str) -> ProjectFiles {
        ProjectFiles {
            state: state.as_bytes().to_vec(),
            model: model.as_bytes().to_vec(),
        }
    }

    #[test]
    fn classification_matrix_matches_design() {
        let base = files(r#"{"a":1}"#, r#"{"name":"x"}"#);
        let local_changed = files(r#"{"a":2}"#, r#"{"name":"x"}"#);
        let remote_changed = files(r#"{"a":3}"#, r#"{"name":"x"}"#);

        assert!(matches!(
            classify(None, None, Some(&remote_changed)),
            Classification::RemoteNew
        ));
        assert!(matches!(
            classify(Some(&local_changed), Some(&base), Some(&base)),
            Classification::LocalUpdated
        ));
        assert!(matches!(
            classify(Some(&base), Some(&base), Some(&remote_changed)),
            Classification::RemoteUpdated
        ));
        assert!(matches!(
            classify(Some(&base), Some(&base), Some(&base)),
            Classification::Equal
        ));
        match classify(Some(&local_changed), Some(&base), Some(&remote_changed)) {
            Classification::Conflict(kind) => assert_eq!(kind, "both-modified"),
            _ => panic!("expected conflict"),
        }
        match classify(Some(&base), Some(&base), None) {
            Classification::RemoteDeleted => {}
            _ => panic!("expected remote deleted"),
        }
        match classify(Some(&local_changed), Some(&base), None) {
            Classification::Conflict(kind) => assert_eq!(kind, "remote-deleted"),
            _ => panic!("expected conflict"),
        }
        match classify(None, Some(&base), Some(&base)) {
            Classification::LocalDeleted => {}
            _ => panic!("expected local deleted"),
        }
        match classify(None, Some(&base), Some(&remote_changed)) {
            Classification::Conflict(kind) => assert_eq!(kind, "local-deleted"),
            _ => panic!("expected conflict"),
        }
        match classify(Some(&local_changed), None, Some(&remote_changed)) {
            Classification::Conflict(kind) => assert_eq!(kind, "no-base"),
            _ => panic!("expected no-base conflict"),
        }
    }

    #[test]
    fn custom_merge_applies_per_item_choices() {
        let local_state = r#"{
          "version": 1,
          "entry": {
            "id": "p-1",
            "fileName": "a.json",
            "importedAtMs": 1,
            "name": "本地名称",
            "description": "本地描述",
            "databases": [
              {"id": "d1", "name": "本地库", "engine": "MySQL", "engineKey": "mysql", "driver": "", "host": "h1", "port": 3306, "database": "db", "endpoint": "", "dbTypeId": ""}
            ],
            "schema": {
              "deletedTables": ["legacy_a"],
              "addedTables": [
                {"id": "t1", "key": "users", "name": "本地用户", "comment": "", "groupId": "g1", "fields": [
                  {"id": "f1", "key": "id", "name": "标识", "comment": "", "dataType": "bigint", "length": "", "scale": "", "primaryKey": true, "notNull": true, "autoIncrement": false, "defaultValue": ""}
                ]}
              ],
              "tableOverrides": [
                {"originalKey": "orders", "key": "orders", "name": "本地订单", "groupId": "g1", "deletedFields": ["f_old"], "fieldOverrides": [
                  {"originalKey": "status", "key": "status", "name": "状态", "comment": "本地备注", "dataType": null, "length": null, "scale": null, "primaryKey": false, "notNull": false, "autoIncrement": false, "defaultValue": ""}
                ], "addedFields": []}
              ],
              "addedGroups": [{"id": "g1", "name": "本地分组"}],
              "groupOverrides": [],
              "deletedRelations": [],
              "relationOverrides": [
                {"id": "r1", "relation": "1:n", "diagram": "默认关系图", "sourceTable": "orders", "sourceField": "local_src", "targetTable": "users", "targetField": "id"}
              ]
            }
          }
        }"#;
        let remote_state = r#"{
          "version": 1,
          "entry": {
            "id": "p-1",
            "fileName": "a.json",
            "importedAtMs": 1,
            "name": "远端名称",
            "description": "原始描述",
            "databases": [
              {"id": "d1", "name": "远端库", "engine": "MySQL", "engineKey": "mysql", "driver": "", "host": "h2", "port": 3306, "database": "db", "endpoint": "", "dbTypeId": ""}
            ],
            "schema": {
              "deletedTables": [],
              "addedTables": [
                {"id": "t1", "key": "users", "name": "远端用户", "comment": "", "groupId": "g1", "fields": [
                  {"id": "f1", "key": "id", "name": "标识", "comment": "远端字段备注", "dataType": "bigint", "length": "", "scale": "", "primaryKey": true, "notNull": true, "autoIncrement": false, "defaultValue": ""},
                  {"id": "f2", "key": "email", "name": "邮箱", "comment": "", "dataType": "varchar", "length": "128", "scale": "", "primaryKey": false, "notNull": false, "autoIncrement": false, "defaultValue": ""}
                ]}
              ],
              "tableOverrides": [
                {"originalKey": "orders", "key": "orders", "name": "远端订单", "groupId": "g1", "deletedFields": [], "fieldOverrides": [
                  {"originalKey": "status", "key": "status", "name": "状态", "comment": "远端备注", "dataType": null, "length": null, "scale": null, "primaryKey": false, "notNull": false, "autoIncrement": false, "defaultValue": ""}
                ], "addedFields": []}
              ],
              "addedGroups": [{"id": "g1", "name": "远端分组"}],
              "groupOverrides": [],
              "deletedRelations": [],
              "relationOverrides": [
                {"id": "r1", "relation": "1:n", "diagram": "默认关系图", "sourceTable": "orders", "sourceField": "remote_src", "targetTable": "users", "targetField": "id"}
              ]
            }
          }
        }"#;
        let local = files(local_state, r#"{"name":"orig"}"#);
        let remote = files(remote_state, r#"{"name":"orig"}"#);
        let items = build_conflict_items(Some(&local), Some(&remote));
        let keys: Vec<String> = items.iter().map(|item| item.key.clone()).collect();
        for expected in [
            "state:name",
            "state:description",
            "db:d1:name",
            "db:d1:host",
            "schema:addedTables:t1:name",
            "schema:addedTables:t1:field:f1:comment",
            "schema:addedTables:t1:field:f2",
            "schema:tableOverrides:orders:name",
            "schema:tableOverrides:orders:deletedField:f_old",
            "schema:tableOverrides:orders:fieldOverride:status:comment",
            "schema:addedGroups:g1:name",
            "schema:relationOverrides:r1:sourceField",
            "schema:deletedTables:legacy_a",
        ] {
            assert!(
                keys.iter().any(|key| key == expected),
                "missing key {expected} in {keys:?}"
            );
        }
        for coarse in [
            "db:d1",
            "schema:addedTables:t1",
            "schema:tableOverrides:orders",
            "schema:addedGroups:g1",
            "schema:relationOverrides:r1",
            "schema:deletedTables",
        ] {
            assert!(
                !keys.iter().any(|key| key == coarse),
                "unexpected coarse key {coarse}"
            );
        }
        assert!(
            !keys.iter().any(|key| key == "db:d1:port"),
            "identical db field should not conflict"
        );
        assert!(
            !keys.iter().any(|key| key.contains("endpoint")),
            "derived endpoint must not be compared as a separate conflict"
        );
        let choices: HashMap<String, String> = [
            ("state:name", "remote"),
            ("state:description", "local"),
            ("db:d1:name", "remote"),
            ("db:d1:host", "local"),
            ("schema:addedTables:t1:name", "local"),
            ("schema:addedTables:t1:field:f1:comment", "remote"),
            ("schema:addedTables:t1:field:f2", "remote"),
            ("schema:tableOverrides:orders:name", "remote"),
            ("schema:tableOverrides:orders:deletedField:f_old", "local"),
            (
                "schema:tableOverrides:orders:fieldOverride:status:comment",
                "remote",
            ),
            ("schema:addedGroups:g1:name", "remote"),
            ("schema:relationOverrides:r1:sourceField", "remote"),
            ("schema:deletedTables:legacy_a", "local"),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
        let merged = merge_conflict_files(Some(&local), Some(&remote), &choices)
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_slice(&merged.state).unwrap();
        let entry = &value["entry"];
        assert_eq!(entry["name"], "远端名称");
        assert_eq!(entry["description"], "本地描述");
        assert_eq!(entry["databases"][0]["name"], "远端库");
        assert_eq!(entry["databases"][0]["host"], "h1");
        assert_eq!(entry["databases"][0]["port"], 3306);
        assert_eq!(
            entry["databases"][0]["endpoint"], "h1:3306",
            "merged endpoint must be derived from merged host/port"
        );
        let table = &entry["schema"]["addedTables"][0];
        assert_eq!(table["name"], "本地用户");
        let table_fields = table["fields"].as_array().unwrap();
        assert_eq!(table_fields.len(), 2);
        assert_eq!(table_fields[0]["comment"], "远端字段备注");
        assert_eq!(table_fields[1]["id"], "f2");
        let override_item = &entry["schema"]["tableOverrides"][0];
        assert_eq!(override_item["name"], "远端订单");
        assert_eq!(override_item["deletedFields"], serde_json::json!(["f_old"]));
        assert_eq!(override_item["fieldOverrides"][0]["comment"], "远端备注");
        assert_eq!(entry["schema"]["addedGroups"][0]["name"], "远端分组");
        assert_eq!(
            entry["schema"]["relationOverrides"][0]["sourceField"],
            "remote_src"
        );
        assert_eq!(
            entry["schema"]["deletedTables"],
            serde_json::json!(["legacy_a"])
        );
        assert_eq!(
            String::from_utf8(merged.model).unwrap(),
            r#"{"name":"orig"}"#
        );
        let error = merge_conflict_files(Some(&local), Some(&remote), &HashMap::new()).unwrap_err();
        assert!(error.contains("请为冲突项"));
    }

    #[test]
    fn database_engine_conflicts_follow_engine_key() {
        let local = files(
            r#"{"version":1,"entry":{"id":"p-1","fileName":"a.json","importedAtMs":1,"name":"n","description":"","databases":[{"id":"d1","name":"库","engine":"MySQL","engineKey":"mysql","driver":"com.mysql.cj.jdbc.Driver","host":"h1","port":3306,"database":"db","endpoint":"h1:3306","dbTypeId":"mysql"}]}}"#,
            r#"{"name":"orig"}"#,
        );
        let remote = files(
            r#"{"version":1,"entry":{"id":"p-1","fileName":"a.json","importedAtMs":1,"name":"n","description":"","databases":[{"id":"d1","name":"库","engine":"Oracle","engineKey":"oracle","driver":"oracle.jdbc.OracleDriver","host":"h1","port":3306,"database":"db","endpoint":"h1:3306","dbTypeId":"oracle"}]}}"#,
            r#"{"name":"orig"}"#,
        );
        let items = build_conflict_items(Some(&local), Some(&remote));
        let keys: Vec<String> = items.iter().map(|item| item.key.clone()).collect();
        assert!(keys.iter().any(|key| key == "db:d1:engineKey"), "{keys:?}");
        assert!(keys.iter().any(|key| key == "db:d1:driver"), "{keys:?}");
        for derived in ["engine", "dbTypeId", "endpoint"] {
            for forbidden in [format!("db:d1:{derived}"), format!("db:d1:field:{derived}")] {
                assert!(
                    !keys.contains(&forbidden),
                    "derived field {derived} must not be compared: {keys:?}"
                );
            }
        }
        assert_eq!(keys.len(), 2, "{keys:?}");

        let choose = |engine_key: &str| -> Value {
            let choices: HashMap<String, String> = [
                ("db:d1:engineKey", engine_key),
                ("db:d1:driver", engine_key),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
            let merged = merge_conflict_files(Some(&local), Some(&remote), &choices)
                .unwrap()
                .unwrap();
            serde_json::from_slice::<Value>(&merged.state).unwrap()["entry"]["databases"][0].clone()
        };
        let remote_pick = choose("remote");
        assert_eq!(remote_pick["engineKey"], "oracle");
        assert_eq!(remote_pick["engine"], "Oracle");
        assert_eq!(remote_pick["dbTypeId"], "oracle");
        assert_eq!(remote_pick["endpoint"], "h1:3306");
        let local_pick = choose("local");
        assert_eq!(local_pick["engineKey"], "mysql");
        assert_eq!(local_pick["engine"], "MySQL");
        assert_eq!(local_pick["dbTypeId"], "mysql");
    }

    #[test]
    fn inherit_override_fields_are_normalized_before_diff_and_merge() {
        let model = r#"{
          "name": "基线项目",
          "entities": [
            {
              "id": "ent-orders",
              "defKey": "orders",
              "defName": "订单",
              "fields": [
                {"id": "f1", "defKey": "status", "defName": "状态", "type": "varchar", "len": "32"},
                {"id": "f2", "defKey": "amount", "defName": "金额", "type": "decimal", "len": "10", "scale": "2"}
              ]
            }
          ],
          "viewGroups": [
            {"defKey": "g1", "defName": "默认分组", "refEntities": ["ent-orders"]}
          ]
        }"#;
        let local = files(
            r#"{
              "version": 1,
              "entry": {
                "id": "p-1", "fileName": "a.json", "importedAtMs": 1, "name": "n", "description": "",
                "schema": {
                  "tableOverrides": [
                    {
                      "originalKey": "orders",
                      "key": "orders",
                      "name": "订单",
                      "groupId": "g1",
                      "deletedFields": [],
                      "fieldOverrides": [
                        {
                          "originalKey": "status", "key": "status", "name": "状态",
                          "comment": "本地备注", "dataType": null, "length": null, "scale": null,
                          "primaryKey": false, "notNull": false, "autoIncrement": false, "defaultValue": ""
                        }
                      ],
                      "addedFields": []
                    }
                  ]
                }
              }
            }"#,
            model,
        );
        let remote = files(
            r#"{
              "version": 1,
              "entry": {
                "id": "p-1", "fileName": "a.json", "importedAtMs": 1, "name": "n", "description": "",
                "schema": {
                  "tableOverrides": [
                    {
                      "originalKey": "orders",
                      "key": null,
                      "name": null,
                      "groupId": null,
                      "deletedFields": [],
                      "fieldOverrides": [
                        {
                          "originalKey": "status", "key": "", "name": "状态",
                          "comment": "远端备注", "dataType": "varchar", "length": "32", "scale": "",
                          "primaryKey": false, "notNull": false, "autoIncrement": false, "defaultValue": ""
                        }
                      ],
                      "addedFields": []
                    }
                  ]
                }
              }
            }"#,
            model,
        );
        let items = build_conflict_items(Some(&local), Some(&remote));
        let keys: Vec<String> = items.iter().map(|item| item.key.clone()).collect();
        assert_eq!(
            keys,
            vec!["schema:tableOverrides:orders:fieldOverride:status:comment".to_string()],
            "only the actually different field should conflict: {keys:?}"
        );
        let choices: HashMap<String, String> = [(
            "schema:tableOverrides:orders:fieldOverride:status:comment",
            "remote",
        )]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
        let merged = merge_conflict_files(Some(&local), Some(&remote), &choices)
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_slice(&merged.state).unwrap();
        let spec = &value["entry"]["schema"]["tableOverrides"][0];
        assert_eq!(spec["key"], "orders");
        assert_eq!(spec["name"], "订单");
        assert_eq!(spec["groupId"], "g1");
        let field = &spec["fieldOverrides"][0];
        assert_eq!(field["key"], "status");
        assert_eq!(field["comment"], "远端备注");
        assert_eq!(field["dataType"], "varchar");
        assert_eq!(field["length"], "32");
        assert_eq!(field["scale"], "");
    }

    #[test]
    fn canonical_equality_ignores_formatting_and_key_order() {
        let a = files(
            "{\n  \"b\": 2,\n  \"a\": 1\n}\n",
            r#"{"name":"x","desc":"y"}"#,
        );
        let b = files(r#"{"a":1,"b":2}"#, "{ \"desc\": \"y\", \"name\": \"x\" }");
        assert!(files_equal(&a, &b));
        assert_eq!(files_fingerprint(Some(&a)), files_fingerprint(Some(&b)));
    }

    #[test]
    fn model_data_conflicts_are_split_per_item_and_merged() {
        let local_state = r#"{
          "version": 1,
          "entry": {
            "id": "p-1", "fileName": "a.json", "importedAtMs": 1,
            "name": "n", "description": "",
            "dicts": [{"id": "d1", "defKey": "Order", "defName": "订单", "intro": "", "items": []}],
            "domains": [{"id": "dm1", "defKey": "D", "defName": "域", "applyFor": "", "len": "16", "scale": ""}],
            "dataTypes": [{"id": "dt1", "defKey": "string", "defName": "字串", "engineTypes": {"m1": "VARCHAR"}}],
            "views": [{"id": "v1", "defKey": "V1", "defName": "视图", "comment": "", "fields": []}],
            "schema": {
              "tableOverrides": [{
                "originalKey": "orders", "key": "orders", "name": "订单", "groupId": "g1",
                "comment": "本地注释", "properties": [{"key": "p", "value": "1"}],
                "deletedFields": [], "fieldOverrides": [], "addedFields": [],
                "deletedIndexes": [], "indexOverrides": [], "addedIndexes": []
              }]
            }
          }
        }"#;
        let remote_state = r#"{
          "version": 1,
          "entry": {
            "id": "p-1", "fileName": "a.json", "importedAtMs": 1,
            "name": "n", "description": "",
            "dicts": [{"id": "d1", "defKey": "Order", "defName": "订单(远)", "intro": "", "items": []}],
            "domains": [{"id": "dm1", "defKey": "D", "defName": "域", "applyFor": "", "len": "32", "scale": ""}],
            "dataTypes": [{"id": "dt1", "defKey": "string", "defName": "字串", "engineTypes": {"m1": "TEXT"}}],
            "views": [{"id": "v1", "defKey": "V1", "defName": "视图", "comment": "远端说明", "fields": []}],
            "schema": {
              "tableOverrides": [{
                "originalKey": "orders", "key": "orders", "name": "订单", "groupId": "g1",
                "comment": "远端注释", "properties": [{"key": "p", "value": "2"}],
                "deletedFields": [], "fieldOverrides": [], "addedFields": [],
                "deletedIndexes": [], "indexOverrides": [], "addedIndexes": []
              }]
            }
          }
        }"#;
        let local = files(local_state, r#"{"name":"orig"}"#);
        let remote = files(remote_state, r#"{"name":"orig"}"#);
        let items = build_conflict_items(Some(&local), Some(&remote));
        let keys: Vec<String> = items.iter().map(|item| item.key.clone()).collect();
        for expected in [
            "entry:dict:d1:defName",
            "entry:domain:dm1:len",
            "entry:dataType:dt1:engineTypes",
            "entry:view:v1:comment",
            "schema:tableOverrides:orders:comment",
            "schema:tableOverrides:orders:properties",
        ] {
            assert!(
                keys.iter().any(|key| key == expected),
                "missing key {expected} in {keys:?}"
            );
        }
        for coarse in [
            "entry:field:dicts",
            "entry:field:domains",
            "entry:field:dataTypes",
            "entry:field:views",
        ] {
            assert!(
                !keys.iter().any(|key| key == coarse),
                "unexpected coarse key {coarse} in {keys:?}"
            );
        }
        let choices: HashMap<String, String> = [
            ("entry:dict:d1:defName", "remote"),
            ("entry:domain:dm1:len", "remote"),
            ("entry:dataType:dt1:engineTypes", "remote"),
            ("entry:view:v1:comment", "local"),
            ("schema:tableOverrides:orders:comment", "remote"),
            ("schema:tableOverrides:orders:properties", "local"),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
        let merged = merge_conflict_files(Some(&local), Some(&remote), &choices)
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_slice(&merged.state).unwrap();
        let entry = &value["entry"];
        assert_eq!(entry["dicts"][0]["defName"], "订单(远)");
        assert_eq!(entry["domains"][0]["len"], "32");
        assert_eq!(entry["dataTypes"][0]["engineTypes"]["m1"], "TEXT");
        assert_eq!(entry["views"][0]["comment"], "");
        let spec = &entry["schema"]["tableOverrides"][0];
        assert_eq!(spec["comment"], "远端注释");
        assert_eq!(spec["properties"][0]["value"], "1");
    }
}

#[cfg(test)]
mod p1_tests {
    use super::*;

    #[test]
    fn repo_url_validation_blocks_option_injection_and_remote_helpers() {
        assert!(validate_repo_url("-uhttp://evil.example/repo.git").is_err());
        assert!(validate_repo_url("--upload-pack=sh").is_err());
        assert!(validate_repo_url("ext::sh -c whoami").is_err());
        assert!(validate_repo_url("ext::whoami").is_err());
        assert!(validate_repo_url("https://example.com/repo.git\n--foo").is_err());
        assert!(validate_repo_url("not a url").is_err());
        assert!(validate_repo_url("   ").is_err());
        assert_eq!(
            validate_repo_url("  https://example.com/repo.git  ").unwrap(),
            "https://example.com/repo.git"
        );
        assert!(validate_repo_url("git@github.com:org/repo.git").is_ok());
        assert!(validate_repo_url("ssh://git@example.com/org/repo.git").is_ok());
        assert!(validate_repo_url("file:///tmp/repo.git").is_ok());
    }

    #[test]
    fn unsafe_project_ids_are_rejected_before_touching_paths() {
        let root = std::env::temp_dir().join(format!(
            "dbmaner-sync-safeid-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let store = ProjectStore::open(root.join("store")).unwrap();
        for bad in ["../escape", "a/b", "a\\b", "", "x y"] {
            assert!(read_local_files(store.dir(), bad).is_none());
            assert!(read_conflict(&sync_root(store.dir()), bad).is_none());
            let err = compare_conflict(&store, bad).unwrap_err().to_string();
            assert!(
                err.contains("不合法"),
                "unexpected error for {bad:?}: {err}"
            );
            let err = resolve_conflict(&store, bad, "local", &[])
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("不合法"),
                "unexpected error for {bad:?}: {err}"
            );
        }
        assert!(!root.join("escape").exists());
        drop(store);
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod e2e_tests {
    use super::*;
    use crate::store::{FieldEdit, TableDetailsEdit};
    use std::process::Command;

    fn run_git_in(dir: &Path, args: &[&str]) {
        let output = Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .expect("git should be installed for sync tests");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn sample_source() -> String {
        fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdma.json"),
        )
        .expect("sample fixture should be readable")
    }

    fn configured_author() -> String {
        let output = Command::new("git")
            .current_dir(std::env::temp_dir())
            .args(["config", "--get", "user.name"])
            .output()
            .ok();
        output
            .filter(|item| item.status.success())
            .and_then(|item| String::from_utf8(item.stdout).ok())
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| "dbManer".to_string())
    }

    fn configure_repo(store: &ProjectStore, repo: &str) {
        update_settings(
            store,
            SettingsUpdate {
                target: Some("global".to_string()),
                project_id: None,
                mode: None,
                repo: repo.to_string(),
            },
        )
        .expect("global repo setting should be accepted");
    }

    #[test]
    fn push_pull_and_conflict_resolution_roundtrip() {
        let root = std::env::temp_dir().join(format!(
            "dbmaner-sync-e2e-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let remote = root.join("remote.git");
        fs::create_dir_all(&remote).unwrap();
        run_git_in(&remote, &["init", "--bare", "--quiet"]);
        let repo_url = remote.to_string_lossy().into_owned();

        // A creates a project and uploads it.
        let store_a = ProjectStore::open(root.join("store-a")).unwrap();
        let imported = store_a.import_str("端到端.json", &sample_source()).unwrap();
        let id = imported.view().id.clone();
        let name = imported.view().model.project.name.clone();
        configure_repo(&store_a, &repo_url);

        let plan = compare(&store_a).unwrap();
        assert!(plan.remote_changes.is_empty());
        assert!(
            plan.local_changes.iter().any(|item| item.project_id == id),
            "new local project should be listed for upload"
        );
        let uploaded = apply(
            &store_a,
            &ApplyRequest {
                sync: Vec::new(),
                uploads: vec![id.clone()],
            },
        )
        .unwrap();
        assert_eq!(uploaded.uploaded, vec![id.clone()]);
        let after_push = compare(&store_a).unwrap();
        assert!(after_push.local_changes.is_empty());
        assert!(after_push.remote_changes.is_empty());

        // B clones the same repo and pulls the project.
        let store_b = ProjectStore::open(root.join("store-b")).unwrap();
        configure_repo(&store_b, &repo_url);
        let b_plan = compare(&store_b).unwrap();
        assert_eq!(b_plan.remote_changes.len(), 1);
        assert_eq!(b_plan.remote_changes[0].project_id, id);
        assert_eq!(b_plan.remote_changes[0].kind, "new");
        let pulled = apply(
            &store_b,
            &ApplyRequest {
                sync: vec![id.clone()],
                uploads: Vec::new(),
            },
        )
        .unwrap();
        assert_eq!(pulled.synced, vec![id.clone()]);
        assert_eq!(store_b.get(&id).unwrap().model.project.name, name);

        // Divergent edits produce a conflict on A after B pushes.
        store_a.update_details(&id, "A 侧改名", None).unwrap();
        store_b.update_details(&id, "B 侧改名", None).unwrap();
        let b_upload = apply(
            &store_b,
            &ApplyRequest {
                sync: Vec::new(),
                uploads: vec![id.clone()],
            },
        )
        .unwrap();
        assert_eq!(b_upload.uploaded, vec![id.clone()]);

        let conflict_plan = compare(&store_a).unwrap();
        let remote_item = conflict_plan
            .remote_changes
            .iter()
            .find(|item| item.project_id == id)
            .expect("conflicting remote change should be reported");
        assert_eq!(remote_item.kind, "conflict");
        assert_eq!(remote_item.conflict_type.as_deref(), Some("both-modified"));

        let marked = apply(
            &store_a,
            &ApplyRequest {
                sync: vec![id.clone()],
                uploads: Vec::new(),
            },
        )
        .unwrap();
        assert_eq!(marked.conflicts.len(), 1);
        assert_eq!(marked.conflicts[0].project_id, id);
        assert_eq!(
            marked.conflicts[0].conflict_type.as_deref(),
            Some("both-modified")
        );
        let compare_view = compare_conflict(&store_a, &id).unwrap();
        assert!(compare_view.local_exists && compare_view.remote_exists);

        // Resolving with the remote version adopts B's name and clears the conflict.
        resolve_conflict(&store_a, &id, "remote", &[]).unwrap();
        let resolved = store_a.get(&id).unwrap();
        assert_eq!(resolved.model.project.name, "B 侧改名");
        assert!(list_conflicts(store_a.dir()).is_empty());
        let final_plan = compare(&store_a).unwrap();
        assert!(final_plan.remote_changes.is_empty());
        assert!(final_plan.local_changes.is_empty());

        drop(store_a);
        drop(store_b);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn history_reports_project_database_and_table_changes() {
        let root = std::env::temp_dir().join(format!(
            "dbmaner-sync-history-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let remote = root.join("remote.git");
        fs::create_dir_all(&remote).unwrap();
        run_git_in(&remote, &["init", "--bare", "--quiet"]);
        let repo_url = remote.to_string_lossy().into_owned();

        let store = ProjectStore::open(root.join("store")).unwrap();
        let imported = store.import_str("历史.json", &sample_source()).unwrap();
        let id = imported.view().id.clone();

        match project_history(&store, &id, false, false) {
            Err(SyncError::Invalid(message)) => assert!(message.contains("Git 仓库")),
            other => panic!("expected invalid repo error, got {other:?}"),
        }

        configure_repo(&store, &repo_url);
        let cold = project_history(&store, &id, true, false).unwrap();
        assert!(!cold.cache_available);
        assert!(cold.entries.is_empty());
        let upload = |store: &ProjectStore| {
            let result = apply(
                store,
                &ApplyRequest {
                    sync: Vec::new(),
                    uploads: vec![id.clone()],
                },
            )
            .unwrap();
            assert_eq!(result.uploaded, vec![id.clone()]);
        };

        let view = store.get(&id).unwrap();
        let db_a = view.model.databases[0].spec.id.clone();
        let db_b = view.model.databases[1].spec.id.clone();
        let db_a_name = view.model.databases[0].detail.summary.name.clone();
        let db_b_name = view.model.databases[1].detail.summary.name.clone();
        let target = view.model.databases[0]
            .detail
            .groups
            .iter()
            .flat_map(|group| group.tables.iter())
            .find(|table| table.key == "inspection_area")
            .expect("sample table should exist")
            .clone();
        let table_name = target.name.clone();
        let group_id = target.group_id.clone();

        // Commit 1: project creation.
        upload(&store);
        let project_result = project_history(&store, &id, false, false).unwrap();
        assert!(project_result.cache_available);
        assert!(!project_result.refresh_failed);
        let fetched_at = project_result.fetched_at;
        assert!(fetched_at.is_some());
        let project = project_result.entries;
        assert_eq!(project.len(), 1);
        assert_eq!(project[0].author, configured_author());
        assert!(!project[0].deleted);
        assert!(project[0]
            .databases
            .iter()
            .any(|db| db.id == db_a && db.name == db_a_name && db.exists));
        assert!(project[0]
            .databases
            .iter()
            .any(|db| db.id == db_b && db.name == db_b_name && db.exists));
        let db_history = database_history(&store, &id, &db_a, false, false)
            .unwrap()
            .entries;
        assert_eq!(db_history.len(), 1);
        assert_eq!(db_history[0].action, "added");
        let table_entries = table_history(&store, &id, &db_a, "inspection_area", false, false)
            .unwrap()
            .entries;
        assert_eq!(table_entries.len(), 1);
        assert!(table_entries[0].changes[0].contains("新增数据表"));

        // Cache-only reads reuse the local clone without contacting the remote.
        let cached = project_history(&store, &id, true, false).unwrap();
        assert!(cached.cache_available);
        assert_eq!(cached.entries.len(), 1);
        assert_eq!(cached.fetched_at, fetched_at);

        // A forced refresh contacts the remote again even inside the TTL window.
        let forced = project_history(&store, &id, false, true).unwrap();
        assert!(forced.cache_available);
        assert!(!forced.refresh_failed);
        assert!(forced.fetched_at.is_some());
        assert_eq!(forced.entries.len(), 1);

        // Commit 2: table comment + new field.
        store
            .update_table_details(
                &id,
                "inspection_area",
                &TableDetailsEdit {
                    key: "inspection_area".to_string(),
                    name: table_name,
                    group_id,
                    comment: Some("新的表注释".to_string()),
                    properties: None,
                },
            )
            .unwrap();
        store
            .add_field(
                &id,
                "inspection_area",
                &FieldEdit {
                    key: "audit_owner".to_string(),
                    name: "审计负责人".to_string(),
                    data_type: "VARCHAR".to_string(),
                    length: "64".to_string(),
                    ..Default::default()
                },
            )
            .unwrap();
        upload(&store);

        let project = project_history(&store, &id, false, false).unwrap().entries;
        assert_eq!(project.len(), 2);
        assert!(project[0]
            .databases
            .iter()
            .any(|db| db.id == db_a && db.name == db_a_name && db.exists));
        assert!(project[0]
            .databases
            .iter()
            .any(|db| db.id == db_b && db.name == db_b_name && db.exists));
        let db_entries = database_history(&store, &id, &db_a, false, false)
            .unwrap()
            .entries;
        assert_eq!(db_entries.len(), 2);
        assert_eq!(db_entries[0].action, "updated");
        assert!(db_entries[0].tables.iter().any(|table| {
            table.key == "inspection_area" && table.name.contains("inspection_area") && table.exists
        }));
        assert_eq!(db_entries[1].action, "added");
        let table_entries = table_history(&store, &id, &db_a, "inspection_area", false, false)
            .unwrap()
            .entries;
        assert_eq!(table_entries.len(), 2);
        assert!(table_entries[0]
            .changes
            .iter()
            .any(|line| line.contains("修改表注释") && line.contains("新的表注释")));
        assert!(table_entries[0]
            .changes
            .iter()
            .any(|line| line.contains("新增字段") && line.contains("audit_owner")));
        assert!(table_entries[1].changes[0].contains("新增数据表"));

        // Commit 3: database rename only affects that database.
        store.update_database(&id, &db_a, "主库改名").unwrap();
        upload(&store);
        let project = project_history(&store, &id, false, false).unwrap().entries;
        assert_eq!(project.len(), 3);
        let renamed = "主库改名".to_string();
        assert!(project[0]
            .databases
            .iter()
            .any(|db| db.id == db_a && db.name == renamed && db.exists));
        assert!(!project[0].databases.iter().any(|db| db.name == db_b_name));
        let db_entries = database_history(&store, &id, &db_a, false, false)
            .unwrap()
            .entries;
        assert_eq!(db_entries.len(), 3);
        assert_eq!(db_entries[0].action, "updated");
        assert!(db_entries[0].tables.is_empty());
        assert_eq!(db_entries[0].hash, project[0].hash);
        let other_db_entries = database_history(&store, &id, &db_b, false, false)
            .unwrap()
            .entries;
        assert_eq!(other_db_entries.len(), 2);
        assert_eq!(other_db_entries[0].hash, project[1].hash);

        // Commit 4: project rename does not show up as a database or table change.
        store.update_details(&id, "历史页项目改名", None).unwrap();
        upload(&store);
        let project = project_history(&store, &id, false, false).unwrap().entries;
        assert_eq!(project.len(), 4);
        assert!(project[0].databases.is_empty());
        assert!(!project[0].deleted);
        assert_eq!(
            database_history(&store, &id, &db_a, false, false)
                .unwrap()
                .entries
                .len(),
            3
        );
        assert_eq!(
            table_history(&store, &id, &db_a, "inspection_area", false, false)
                .unwrap()
                .entries
                .len(),
            2
        );

        // Commit 5: deleting a table and a database marks them non-navigable.
        store.remove_table(&id, "inspection_area").unwrap();
        store.remove_database(&id, &db_b).unwrap();
        upload(&store);

        let project = project_history(&store, &id, false, false).unwrap().entries;
        assert_eq!(project.len(), 5);
        assert!(project[0]
            .databases
            .iter()
            .any(|db| db.id == db_b && db.name == db_b_name && !db.exists));
        assert!(project[0]
            .databases
            .iter()
            .any(|db| db.id == db_a && db.exists));
        let db_entries = database_history(&store, &id, &db_a, false, false)
            .unwrap()
            .entries;
        assert!(db_entries[0]
            .tables
            .iter()
            .any(|table| table.key == "inspection_area" && !table.exists));
        let table_entries = table_history(&store, &id, &db_a, "inspection_area", false, false)
            .unwrap()
            .entries;
        assert!(table_entries[0].deleted);
        assert!(table_entries[0].changes[0].contains("删除数据表"));

        assert!(matches!(
            project_history(&store, "../bad", false, false),
            Err(SyncError::Invalid(_))
        ));
        assert!(matches!(
            table_history(&store, &id, &db_a, "  ", false, false),
            Err(SyncError::Invalid(_))
        ));

        drop(store);
        let _ = fs::remove_dir_all(&root);
    }
}

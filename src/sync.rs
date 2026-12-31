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

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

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

// ---------------------------------------------------------------------------
// Internal data types
// ---------------------------------------------------------------------------

#[derive(Clone)]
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

pub fn update_settings(store: &ProjectStore, update: SettingsUpdate) -> Result<SyncConfig, String> {
    let dir = store.dir();
    let mut config = read_config(dir);
    match update.target.as_deref().unwrap_or("global") {
        "global" => {
            let repo = update.repo.trim();
            if repo.is_empty() {
                return Err("请输入 Git 仓库地址。".to_string());
            }
            config.global_repo = repo.to_string();
        }
        "project" => {
            let id = update.project_id.unwrap_or_default();
            if !is_safe_id(id.trim()) {
                return Err("缺少有效的项目 ID。".to_string());
            }
            let id = id.trim().to_string();
            let mode = update.mode.unwrap_or_else(|| "global".to_string());
            if mode == "custom" {
                let repo = update.repo.trim();
                if repo.is_empty() {
                    return Err("请输入 Git 仓库地址。".to_string());
                }
                config.projects.insert(
                    id,
                    ProjectRepoSettings {
                        mode: "custom".to_string(),
                        repo: repo.to_string(),
                    },
                );
            } else {
                config.projects.remove(&id);
            }
        }
        _ => return Err("无效的设置类型。".to_string()),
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
    read_json::<BaselineMeta>(&baseline_dir(root, id).join("meta.json"))
}

fn read_baseline_files(root: &Path, id: &str) -> Option<ProjectFiles> {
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
// Git helpers
// ---------------------------------------------------------------------------

fn git_command() -> Command {
    let mut command = Command::new("git");
    command.env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn run_git(cwd: Option<&Path>, args: &[&str]) -> Result<Output, String> {
    let mut command = git_command();
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    command
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("无法执行 git（{err}），请确认已安装 Git 并加入 PATH。"))
}

fn stderr_text(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if text.is_empty() {
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    } else {
        text
    }
}

fn git_ok(cwd: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = run_git(Some(cwd), args)?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "git {} 失败：{}",
            args.join(" "),
            stderr_text(&output)
        ))
    }
}

fn git_succeeds(cwd: &Path, args: &[&str]) -> bool {
    run_git(Some(cwd), args)
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn has_remote_branch(cache: &Path, branch: &str) -> bool {
    git_succeeds(
        cache,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/remotes/origin/{branch}"),
        ],
    )
}

fn detect_branch(cache: &Path) -> String {
    if let Ok(output) = git_ok(
        cache,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ) {
        let name = String::from_utf8_lossy(&output).trim().to_string();
        if let Some(branch) = name.strip_prefix("origin/") {
            if !branch.is_empty() {
                return branch.to_string();
            }
        }
    }
    if has_remote_branch(cache, "main") {
        "main".to_string()
    } else if has_remote_branch(cache, "master") {
        "master".to_string()
    } else {
        "main".to_string()
    }
}

fn ensure_repo(store_dir: &Path, url: &str) -> Result<CacheRepo, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("未配置 Git 仓库地址。".to_string());
    }
    let cache_dir = sync_root(store_dir).join("repos").join(repo_key(url));
    if !cache_dir.join(".git").exists() {
        if cache_dir.exists() {
            let _ = fs::remove_dir_all(&cache_dir);
        }
        if let Some(parent) = cache_dir.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("无法创建同步目录：{err}"))?;
        }
        let cache_text = cache_dir.to_string_lossy().into_owned();
        let output = run_git(None, &["clone", "--quiet", url, &cache_text])?;
        if !output.status.success() {
            let _ = fs::remove_dir_all(&cache_dir);
            return Err(format!("无法克隆 Git 仓库 {url}：{}", stderr_text(&output)));
        }
    } else {
        let _ = run_git(Some(&cache_dir), &["remote", "set-url", "origin", url]);
        let output = run_git(Some(&cache_dir), &["fetch", "--quiet", "--prune", "origin"])?;
        if !output.status.success() {
            return Err(format!("无法拉取 Git 仓库 {url}：{}", stderr_text(&output)));
        }
    }
    let branch = detect_branch(&cache_dir);
    Ok(CacheRepo {
        path: cache_dir,
        branch,
    })
}

fn read_remote_files(cache: &Path, refspec: &str, id: &str) -> Option<ProjectFiles> {
    if !is_safe_id(id) {
        return None;
    }
    let state_ref = format!("{refspec}:projects/{id}/state.json");
    let model_ref = format!("{refspec}:models/{id}.json");
    let state = git_ok(cache, &["show", &state_ref]).ok()?;
    let model = git_ok(cache, &["show", &model_ref]).ok()?;
    Some(ProjectFiles { state, model })
}

fn read_remote_projects(
    cache: &Path,
    branch: &str,
) -> Result<HashMap<String, ProjectFiles>, String> {
    let mut map = HashMap::new();
    if !has_remote_branch(cache, branch) {
        return Ok(map);
    }
    let refspec = format!("origin/{branch}");
    let output = git_ok(cache, &["ls-tree", "-r", "--name-only", &refspec])?;
    let text = String::from_utf8_lossy(&output);
    let mut state_ids = HashSet::new();
    let mut model_ids = HashSet::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(id) = line
            .strip_prefix("projects/")
            .and_then(|rest| rest.strip_suffix("/state.json"))
        {
            if is_safe_id(id) {
                state_ids.insert(id.to_string());
            }
        } else if let Some(id) = line
            .strip_prefix("models/")
            .and_then(|rest| rest.strip_suffix(".json"))
        {
            if is_safe_id(id) {
                model_ids.insert(id.to_string());
            }
        }
    }
    for id in state_ids {
        if !model_ids.contains(&id) {
            continue;
        }
        if let Some(files) = read_remote_files(cache, &refspec, &id) {
            map.insert(id, files);
        }
    }
    Ok(map)
}

fn commit_info(cache: &CacheRepo, id: &str) -> Option<CommitInfo> {
    let refspec = format!("origin/{}", cache.branch);
    let project_path = format!("projects/{id}");
    let model_path = format!("models/{id}.json");
    let output = git_ok(
        &cache.path,
        &[
            "log",
            "-1",
            "--format=%H%x1f%an%x1f%aI%x1f%s",
            &refspec,
            "--",
            &project_path,
            &model_path,
        ],
    )
    .ok()?;
    let text = String::from_utf8_lossy(&output).trim().to_string();
    if text.is_empty() {
        return None;
    }
    let parts: Vec<&str> = text.split('\x1f').collect();
    if parts.len() < 4 {
        return None;
    }
    Some(CommitInfo {
        commit: parts[0].to_string(),
        author: parts[1].to_string(),
        time: parts[2].to_string(),
        message: parts[3].to_string(),
    })
}

fn fetch_all(store: &ProjectStore) -> Result<Fetched, String> {
    let dir = store.dir();
    let config = read_config(dir);
    let mut repos: Vec<String> = Vec::new();
    let mut push_unique = |value: &str| {
        let value = value.trim();
        if !value.is_empty() && !repos.iter().any(|item| item == value) {
            repos.push(value.to_string());
        }
    };
    push_unique(&config.global_repo);
    for settings in config.projects.values() {
        if settings.mode == "custom" {
            push_unique(&settings.repo);
        }
    }
    for meta in list_baseline_metas(&sync_root(dir)).values() {
        push_unique(&meta.repo);
    }
    if repos.is_empty() {
        return Err("请先在同步设置中填写 Git 仓库地址。".to_string());
    }
    let mut caches = HashMap::new();
    let mut remotes = HashMap::new();
    for repo in &repos {
        let cache = ensure_repo(dir, repo)?;
        let remote = read_remote_projects(&cache.path, &cache.branch)?;
        remotes.insert(repo.clone(), remote);
        caches.insert(repo.clone(), cache);
    }
    Ok(Fetched {
        config,
        caches,
        remotes,
    })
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

pub fn compare(store: &ProjectStore) -> Result<CompareResult, String> {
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
// Pushing to Git
// ---------------------------------------------------------------------------

fn prepare_cache_worktree(cache: &CacheRepo, branch: &str) -> Result<(), String> {
    let path = &cache.path;
    if has_remote_branch(path, branch) {
        let refspec = format!("origin/{branch}");
        git_ok(
            path,
            &["checkout", "-q", "-f", "-B", "dbmaner-sync", &refspec],
        )?;
        let _ = run_git(Some(path), &["clean", "-fdq"]);
    } else {
        let _ = run_git(Some(path), &["symbolic-ref", "HEAD", "refs/heads/main"]);
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                if entry.file_name() == ".git" {
                    continue;
                }
                let target = entry.path();
                if target.is_dir() {
                    let _ = fs::remove_dir_all(&target);
                } else {
                    let _ = fs::remove_file(&target);
                }
            }
        }
    }
    Ok(())
}

fn apply_project_to_worktree(
    cache_dir: &Path,
    id: &str,
    intended: Option<&ProjectFiles>,
) -> Result<(), String> {
    let state_path = cache_dir.join("projects").join(id).join("state.json");
    let model_path = cache_dir.join("models").join(format!("{id}.json"));
    match intended {
        Some(files) => {
            if let Some(parent) = state_path.parent() {
                fs::create_dir_all(parent).map_err(|err| format!("无法写入同步工作区：{err}"))?;
            }
            if let Some(parent) = model_path.parent() {
                fs::create_dir_all(parent).map_err(|err| format!("无法写入同步工作区：{err}"))?;
            }
            fs::write(&state_path, &files.state)
                .map_err(|err| format!("无法写入同步工作区：{err}"))?;
            fs::write(&model_path, &files.model)
                .map_err(|err| format!("无法写入同步工作区：{err}"))?;
        }
        None => {
            let _ = fs::remove_file(&state_path);
            let _ = fs::remove_file(&model_path);
            let project_dir = cache_dir.join("projects").join(id);
            if project_dir.exists() {
                let _ = fs::remove_dir(&project_dir);
            }
        }
    }
    Ok(())
}

fn refresh_repo(cache: &CacheRepo, repo_url: &str) -> Result<(), String> {
    let output = run_git(
        Some(&cache.path),
        &["fetch", "--quiet", "--prune", "origin"],
    )?;
    if !output.status.success() {
        return Err(format!(
            "无法拉取 Git 仓库 {repo_url}：{}",
            stderr_text(&output)
        ));
    }
    Ok(())
}

fn push_project_change(
    cache: &CacheRepo,
    repo_url: &str,
    id: &str,
    intended: Option<&ProjectFiles>,
    expected_base: Option<&ProjectFiles>,
    message: &str,
) -> Result<PushOutcome, String> {
    for attempt in 0..3 {
        refresh_repo(cache, repo_url)?;
        let branch = cache.branch.clone();
        let refspec = format!("origin/{branch}");
        let remote = read_remote_files(&cache.path, &refspec, id);
        // Verify the remote is still what the caller expected before writing.
        match expected_base {
            Some(base) => {
                if !opt_files_equal(remote.as_ref(), Some(base)) {
                    if let (Some(remote_files), Some(intended_files)) = (remote.as_ref(), intended)
                    {
                        if files_equal(remote_files, intended_files) {
                            return Ok(PushOutcome::Unchanged { remote });
                        }
                    }
                    if remote.is_none() && intended.is_none() {
                        return Ok(PushOutcome::Unchanged { remote });
                    }
                    return Ok(PushOutcome::Conflict { remote });
                }
            }
            None => {
                if let Some(ref remote_files) = remote {
                    if let Some(intended_files) = intended {
                        if files_equal(remote_files, intended_files) {
                            return Ok(PushOutcome::Unchanged { remote });
                        }
                    }
                    if intended.is_none() {
                        return Ok(PushOutcome::Unchanged { remote });
                    }
                    return Ok(PushOutcome::Conflict { remote });
                }
            }
        }
        prepare_cache_worktree(cache, &branch)?;
        apply_project_to_worktree(&cache.path, id, intended)?;
        let project_path = format!("projects/{id}");
        let model_path = format!("models/{id}.json");
        git_ok(
            &cache.path,
            &["add", "-A", "--", &project_path, &model_path],
        )?;
        let has_changes = !git_succeeds(&cache.path, &["diff", "--cached", "--quiet"]);
        if !has_changes {
            return Ok(PushOutcome::Unchanged { remote });
        }
        git_ok(
            &cache.path,
            &[
                "-c",
                "user.name=dbManer",
                "-c",
                "user.email=dbmaner@local",
                "commit",
                "-q",
                "-m",
                message,
            ],
        )?;
        let refspec_out = format!("HEAD:refs/heads/{branch}");
        let output = run_git(
            Some(&cache.path),
            &["push", "--quiet", "origin", &refspec_out],
        )?;
        if output.status.success() {
            return Ok(PushOutcome::Pushed);
        }
        if attempt == 2 {
            return Err(format!("推送失败：{}", stderr_text(&output)));
        }
    }
    Err("推送失败：远端持续更新，请稍后重试。".to_string())
}

// ---------------------------------------------------------------------------
// Apply (selective pull / upload / conflict marking)
// ---------------------------------------------------------------------------

pub fn apply(store: &ProjectStore, request: &ApplyRequest) -> Result<ApplyResult, String> {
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
            return Err(format!("未找到仓库 {} 的本地缓存。", item.repo));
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

// ---------------------------------------------------------------------------
// Conflict resolution
// ---------------------------------------------------------------------------

pub fn resolve_conflict(store: &ProjectStore, id: &str, choice: &str) -> Result<(), String> {
    let dir = store.dir().to_path_buf();
    let root = sync_root(&dir);
    let (meta, remote_snapshot) =
        read_conflict(&root, id).ok_or_else(|| "该项目没有待处理的同步冲突。".to_string())?;
    let repo = meta.repo.trim().to_string();
    if repo.is_empty() {
        return Err("冲突记录缺少 Git 仓库信息，无法处理。".to_string());
    }
    let cache = ensure_repo(&dir, &repo)?;
    let branch = cache.branch.clone();
    let refspec = format!("origin/{branch}");
    let current_remote = read_remote_files(&cache.path, &refspec, id);
    let snapshot_has_remote = meta.remote_hash != "absent";
    let remote_matches = if snapshot_has_remote {
        match (&current_remote, &remote_snapshot) {
            (Some(current), Some(snapshot)) => files_equal(current, snapshot),
            (None, None) => true,
            _ => false,
        }
    } else {
        current_remote.is_none()
    };

    if !remote_matches {
        let local = read_local_files(&dir, id);
        let commit = commit_info(&cache, id);
        let kind = conflict_kind(local.as_ref(), current_remote.as_ref());
        write_conflict(
            &root,
            id,
            &meta.name,
            &repo,
            kind,
            local.as_ref(),
            current_remote.as_ref(),
            commit.as_ref(),
        )?;
        return Err("远端内容已更新，冲突信息已刷新，请重新处理。".to_string());
    }

    match choice {
        "remote" => {
            match &current_remote {
                Some(files) => {
                    store.write_project_files_raw(id, &files.state, &files.model)?;
                    write_baseline(&root, id, &repo, files)?;
                }
                None => {
                    store.delete_project_files_raw(id)?;
                    clear_baseline(&root, id);
                }
            }
            clear_conflict(&root, id);
            store.reload_from_disk()?;
            Ok(())
        }
        "local" => {
            let local = read_local_files(&dir, id);
            let expected = if snapshot_has_remote {
                remote_snapshot.as_ref()
            } else {
                None
            };
            let message = format!("dbManer: 解决冲突，保留本地版本 {} ({id})", meta.name);
            let outcome =
                push_project_change(&cache, &repo, id, local.as_ref(), expected, &message)?;
            match outcome {
                PushOutcome::Pushed | PushOutcome::Unchanged { .. } => {
                    match &local {
                        Some(files) => write_baseline(&root, id, &repo, files)?,
                        None => clear_baseline(&root, id),
                    }
                    clear_conflict(&root, id);
                    store.reload_from_disk()?;
                    Ok(())
                }
                PushOutcome::Conflict { remote } => {
                    let kind = conflict_kind(local.as_ref(), remote.as_ref());
                    let commit = if remote.is_some() {
                        commit_info(&cache, id)
                    } else {
                        None
                    };
                    write_conflict(
                        &root,
                        id,
                        &meta.name,
                        &repo,
                        kind,
                        local.as_ref(),
                        remote.as_ref(),
                        commit.as_ref(),
                    )?;
                    Err("远端内容已更新，冲突信息已刷新，请重新处理。".to_string())
                }
            }
        }
        _ => Err("无效的冲突处理方式。".to_string()),
    }
}

fn conflict_kind(local: Option<&ProjectFiles>, remote: Option<&ProjectFiles>) -> &'static str {
    match (local, remote) {
        (None, Some(_)) => "local-deleted",
        (Some(_), None) => "remote-deleted",
        _ => "both-modified",
    }
}

#[cfg(test)]
mod tests {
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
    fn canonical_equality_ignores_formatting_and_key_order() {
        let a = files(
            "{\n  \"b\": 2,\n  \"a\": 1\n}\n",
            r#"{"name":"x","desc":"y"}"#,
        );
        let b = files(r#"{"a":1,"b":2}"#, "{ \"desc\": \"y\", \"name\": \"x\" }");
        assert!(files_equal(&a, &b));
        assert_eq!(files_fingerprint(Some(&a)), files_fingerprint(Some(&b)));
    }
}

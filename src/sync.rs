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
// Git helpers
// ---------------------------------------------------------------------------

fn git_command() -> Command {
    let mut command = Command::new("git");
    command.env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
        // When the app is launched from Git Bash / MSYS, HOME may use a
        // POSIX path (e.g. `/c/Users/name`).  Native git/ssh children cannot
        // resolve that form reliably, so hand them the Windows path instead.
        if let Some(home) = std::env::var_os("HOME") {
            let text = home.to_string_lossy();
            if let Some(windows_path) = msys_path_to_windows(&text) {
                command.env("HOME", windows_path);
            }
        }
    }
    command
}

/// Convert an MSYS/Git-Bash style path (`/c/Users/name`) into a Windows path
/// (`C:/Users/name`).  Returns `None` when the input is not such a path.
#[cfg(windows)]
fn msys_path_to_windows(path: &str) -> Option<String> {
    let trimmed = path.trim();
    let rest = trimmed
        .strip_prefix("/mnt/")
        .or_else(|| trimmed.strip_prefix('/'))?;
    let mut chars = rest.chars();
    let drive = chars.next()?;
    if !drive.is_ascii_alphabetic() {
        return None;
    }
    let tail = chars.as_str();
    if !(tail.is_empty() || tail.starts_with('/')) {
        return None;
    }
    let normalized = tail.replace('/', "\\");
    Some(format!("{}:{}", drive.to_ascii_uppercase(), normalized))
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
    let url = validate_repo_url(url)?;
    let cache_dir = sync_root(store_dir).join("repos").join(repo_key(&url));
    if !cache_dir.join(".git").exists() {
        if cache_dir.exists() {
            let _ = fs::remove_dir_all(&cache_dir);
        }
        if let Some(parent) = cache_dir.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("无法创建同步目录：{err}"))?;
        }
        let cache_text = cache_dir.to_string_lossy().into_owned();
        let output = run_git(None, &["clone", "--quiet", &url, &cache_text])?;
        if !output.status.success() {
            let _ = fs::remove_dir_all(&cache_dir);
            return Err(format!("无法克隆 Git 仓库 {url}：{}", stderr_text(&output)));
        }
    } else {
        let _ = run_git(Some(&cache_dir), &["remote", "set-url", "origin", &url]);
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
    if !is_safe_id(id) {
        return Err("项目 ID 不合法。".to_string());
    }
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

// ---------------------------------------------------------------------------
// Conflict comparison & custom merge (field-level granularity)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ConflictSelection {
    pub key: String,
    pub choice: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConflictItem {
    pub key: String,
    pub group: String,
    pub label: String,
    pub local_exists: bool,
    pub remote_exists: bool,
    pub local_text: String,
    pub remote_text: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConflictCompareResult {
    pub project_id: String,
    pub name: String,
    pub kind: String,
    pub remote_author: String,
    pub remote_time: String,
    pub remote_message: String,
    pub local_exists: bool,
    pub remote_exists: bool,
    pub items: Vec<ConflictItem>,
}

const ENTRY_SCALAR_FIELDS: [(&str, &str); 4] = [
    ("name", "项目名称"),
    ("description", "项目描述"),
    ("fileName", "来源文件名"),
    ("importedAtMs", "导入时间"),
];
const DB_FIELDS: [(&str, &str); 9] = [
    ("name", "名称"),
    ("engine", "引擎"),
    ("engineKey", "引擎标识"),
    ("driver", "驱动"),
    ("host", "主机"),
    ("port", "端口"),
    ("database", "数据库名"),
    ("endpoint", "连接地址"),
    ("dbTypeId", "数据库类型 ID"),
];
/// Fields compared for database conflicts.  `engine` (display label) and
/// `dbTypeId` are derived from `engineKey`, and `endpoint` is derived from
/// `host`/`port` (see store::update_database_info), so they are excluded from
/// the item list and recomputed after a merge instead.
const DB_CONFLICT_FIELDS: [(&str, &str); 6] = [
    ("name", "名称"),
    ("engineKey", "引擎标识"),
    ("driver", "驱动"),
    ("host", "主机"),
    ("port", "端口"),
    ("database", "数据库名"),
];
const ADDED_TABLE_FIELDS: [(&str, &str); 4] = [
    ("key", "表名"),
    ("name", "显示名称"),
    ("comment", "备注"),
    ("groupId", "所属分组"),
];
const FIELD_PROP_FIELDS: [(&str, &str); 12] = [
    ("key", "字段名"),
    ("name", "中文名称"),
    ("comment", "备注"),
    ("dataType", "数据类型"),
    ("length", "长度"),
    ("scale", "精度"),
    ("primaryKey", "主键"),
    ("notNull", "非空"),
    ("autoIncrement", "自增"),
    ("defaultValue", "默认值"),
    ("domain", "数据域"),
    ("dict", "数据字典"),
];
const TABLE_OVERRIDE_FIELDS: [(&str, &str); 8] = [
    ("key", "重命名"),
    ("name", "显示名称"),
    ("groupId", "所属分组"),
    ("comment", "表注释"),
    ("properties", "自定义属性"),
    ("deletedIndexes", "删除索引"),
    ("indexOverrides", "索引修改"),
    ("addedIndexes", "新增索引"),
];
const DICT_FIELDS: [(&str, &str); 4] = [
    ("defKey", "字典代码"),
    ("defName", "显示名称"),
    ("intro", "说明"),
    ("items", "字典条目"),
];
const DOMAIN_FIELDS: [(&str, &str); 5] = [
    ("defKey", "数据域代码"),
    ("defName", "显示名称"),
    ("applyFor", "数据类型"),
    ("len", "长度"),
    ("scale", "精度"),
];
const DATA_TYPE_FIELDS: [(&str, &str); 3] = [
    ("defKey", "类型代码"),
    ("defName", "显示名称"),
    ("engineTypes", "数据库映射"),
];
const VIEW_FIELDS: [(&str, &str); 4] = [
    ("defKey", "多表透视代码"),
    ("defName", "显示名称"),
    ("comment", "说明"),
    ("fields", "字段列表"),
];
const GROUP_FIELDS: [(&str, &str); 1] = [("name", "名称")];
const RELATION_FIELDS: [(&str, &str); 6] = [
    ("relation", "关联类型"),
    ("diagram", "关系图"),
    ("sourceTable", "源表"),
    ("sourceField", "源字段"),
    ("targetTable", "目标表"),
    ("targetField", "目标字段"),
];

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push('…');
    out
}

fn value_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "（无）".to_string(),
        Some(Value::String(text)) => {
            if text.is_empty() {
                "（空）".to_string()
            } else {
                truncate_chars(text, 500)
            }
        }
        Some(Value::Bool(flag)) => {
            if *flag {
                "是".to_string()
            } else {
                "否".to_string()
            }
        }
        Some(Value::Number(number)) => number.to_string(),
        Some(other) => truncate_chars(&serde_json::to_string(other).unwrap_or_default(), 500),
    }
}

fn field_str<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn element_id(value: &Value, id_field: &str) -> String {
    if let Some(id) = value.get(id_field).and_then(Value::as_str) {
        if !id.is_empty() {
            return id.to_string();
        }
    }
    for fallback in ["id", "originalKey", "key", "name"] {
        if let Some(id) = value.get(fallback).and_then(Value::as_str) {
            if !id.is_empty() {
                return id.to_string();
            }
        }
    }
    serde_json::to_string(value).unwrap_or_default()
}

fn union_ids(
    local_arr: Option<&Vec<Value>>,
    remote_arr: Option<&Vec<Value>>,
    id_field: &str,
) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for arr in [local_arr, remote_arr].into_iter().flatten() {
        for element in arr {
            let id = element_id(element, id_field);
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

fn find_element<'a>(arr: Option<&'a Vec<Value>>, id_field: &str, id: &str) -> Option<&'a Value> {
    arr.and_then(|items| {
        items
            .iter()
            .find(|element| element_id(element, id_field) == id)
    })
}

// ---- Display summaries -----------------------------------------------------

fn db_label(value: &Value) -> String {
    let name = field_str(value, "name");
    if !name.is_empty() {
        return name.to_string();
    }
    let id = field_str(value, "id");
    if !id.is_empty() {
        return id.to_string();
    }
    "未命名数据库".to_string()
}

fn db_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    for (field, label) in DB_FIELDS {
        let text = value_text(value.get(field));
        if text == "（空）" || text == "（无）" {
            continue;
        }
        parts.push(format!("{label}：{text}"));
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

fn added_field_display(value: &Value) -> String {
    let key = field_str(value, "key");
    if !key.is_empty() {
        return key.to_string();
    }
    let name = field_str(value, "name");
    if !name.is_empty() {
        return name.to_string();
    }
    field_str(value, "id").to_string()
}

fn field_override_display(value: &Value) -> String {
    let original = field_str(value, "originalKey");
    if !original.is_empty() {
        return original.to_string();
    }
    let key = field_str(value, "key");
    if !key.is_empty() {
        return key.to_string();
    }
    "未命名字段".to_string()
}

fn field_prop_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    let key = field_str(value, "key");
    if !key.is_empty() {
        parts.push(format!("字段名：{key}"));
    }
    let name = field_str(value, "name");
    if !name.is_empty() {
        parts.push(format!("中文名称：{name}"));
    }
    let data_type = field_str(value, "dataType");
    if !data_type.is_empty() {
        parts.push(format!("类型：{data_type}"));
    }
    for (field, label) in [
        ("primaryKey", "主键"),
        ("notNull", "非空"),
        ("autoIncrement", "自增"),
    ] {
        if value.get(field).and_then(Value::as_bool) == Some(true) {
            parts.push(label.to_string());
        }
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

fn added_table_name(value: &Value) -> String {
    let key = field_str(value, "key");
    if !key.is_empty() {
        return key.to_string();
    }
    let name = field_str(value, "name");
    if !name.is_empty() {
        return name.to_string();
    }
    field_str(value, "id").to_string()
}

fn added_table_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    let key = field_str(value, "key");
    if !key.is_empty() {
        parts.push(format!("表名：{key}"));
    }
    let name = field_str(value, "name");
    if !name.is_empty() {
        parts.push(format!("显示名称：{name}"));
    }
    if let Some(fields) = value.get("fields").and_then(Value::as_array) {
        parts.push(format!("字段：{} 个", fields.len()));
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

fn table_override_name(value: &Value) -> String {
    let original = field_str(value, "originalKey");
    if original.is_empty() {
        "未命名表".to_string()
    } else {
        original.to_string()
    }
}

fn table_override_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(key) = value.get("key").and_then(Value::as_str) {
        if !key.is_empty() && key != field_str(value, "originalKey") {
            parts.push(format!("重命名为：{key}"));
        }
    }
    if let Some(name) = value.get("name").and_then(Value::as_str) {
        if !name.is_empty() {
            parts.push(format!("显示名称：{name}"));
        }
    }
    if let Some(group) = value.get("groupId").and_then(Value::as_str) {
        if !group.is_empty() {
            parts.push(format!("所属分组：{group}"));
        }
    }
    for (field, label) in [
        ("deletedFields", "删除字段"),
        ("fieldOverrides", "字段修改"),
        ("addedFields", "新增字段"),
    ] {
        if let Some(fields) = value.get(field).and_then(Value::as_array) {
            if !fields.is_empty() {
                parts.push(format!("{label}：{} 个", fields.len()));
            }
        }
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

fn dict_name(value: &Value) -> String {
    let key = field_str(value, "defKey").trim();
    let name = field_str(value, "defName").trim();
    if name.is_empty() || name == key {
        if key.is_empty() {
            "未命名字典".to_string()
        } else {
            key.to_string()
        }
    } else if key.is_empty() {
        name.to_string()
    } else {
        format!("{key}({name})")
    }
}

fn dict_summary(value: &Value) -> String {
    let count = value
        .get("items")
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    format!("{count} 个条目")
}

fn domain_name(value: &Value) -> String {
    let key = field_str(value, "defKey").trim();
    let name = field_str(value, "defName").trim();
    if name.is_empty() || name == key {
        if key.is_empty() {
            "未命名数据域".to_string()
        } else {
            key.to_string()
        }
    } else if key.is_empty() {
        name.to_string()
    } else {
        format!("{key}({name})")
    }
}

fn domain_summary(value: &Value) -> String {
    let len = field_str(value, "len").trim();
    let scale = field_str(value, "scale").trim();
    if scale.is_empty() {
        format!("长度 {len}")
    } else {
        format!("长度 {len}, 精度 {scale}")
    }
}

fn data_type_name(value: &Value) -> String {
    let key = field_str(value, "defKey").trim();
    let name = field_str(value, "defName").trim();
    if name.is_empty() || name == key {
        if key.is_empty() {
            "未命名类型".to_string()
        } else {
            key.to_string()
        }
    } else if key.is_empty() {
        name.to_string()
    } else {
        format!("{key}({name})")
    }
}

fn data_type_summary(value: &Value) -> String {
    let count = value
        .as_object()
        .map(|obj| {
            obj.keys()
                .filter(|key| !matches!(key.as_str(), "id" | "defKey" | "defName"))
                .count()
        })
        .unwrap_or(0);
    format!("{count} 个数据库映射")
}

fn view_name(value: &Value) -> String {
    let key = field_str(value, "defKey").trim();
    let name = field_str(value, "defName").trim();
    if name.is_empty() || name == key {
        if key.is_empty() {
            "未命名多表透视".to_string()
        } else {
            key.to_string()
        }
    } else if key.is_empty() {
        name.to_string()
    } else {
        format!("{key}({name})")
    }
}

fn view_summary(value: &Value) -> String {
    let count = value
        .get("fields")
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    format!("{count} 个字段")
}

fn group_name(value: &Value) -> String {
    let name = field_str(value, "name");
    if !name.is_empty() {
        return name.to_string();
    }
    field_str(value, "id").to_string()
}

fn group_summary(value: &Value) -> String {
    let id = field_str(value, "id");
    let name = field_str(value, "name");
    if id.is_empty() {
        format!("名称：{name}")
    } else {
        format!("ID：{id}；名称：{name}")
    }
}

fn relation_name(value: &Value) -> String {
    let relation = field_str(value, "relation");
    if !relation.is_empty() {
        return relation.to_string();
    }
    let id = field_str(value, "id");
    if !id.is_empty() {
        return id.to_string();
    }
    "关联关系".to_string()
}

fn relation_summary(value: &Value) -> String {
    let mut parts = Vec::new();
    let relation = field_str(value, "relation");
    if !relation.is_empty() {
        parts.push(format!("类型：{relation}"));
    }
    let source_table = field_str(value, "sourceTable");
    let source_field = field_str(value, "sourceField");
    let target_table = field_str(value, "targetTable");
    let target_field = field_str(value, "targetField");
    if !source_table.is_empty() || !target_table.is_empty() {
        parts.push(format!(
            "关联：{source_table}.{source_field} → {target_table}.{target_field}"
        ));
    }
    let diagram = field_str(value, "diagram");
    if !diagram.is_empty() {
        parts.push(format!("关系图：{diagram}"));
    }
    if parts.is_empty() {
        value_text(Some(value))
    } else {
        parts.join("；")
    }
}

// ---- Item collectors -------------------------------------------------------

fn collect_scalar_item(
    local_obj: Option<&Map<String, Value>>,
    remote_obj: Option<&Map<String, Value>>,
    field: &str,
    key: String,
    group: &str,
    label: &str,
    items: &mut Vec<ConflictItem>,
) {
    let local_value = local_obj.and_then(|obj| obj.get(field));
    let remote_value = remote_obj.and_then(|obj| obj.get(field));
    if local_value == remote_value {
        return;
    }
    items.push(ConflictItem {
        key,
        group: group.to_string(),
        label: label.to_string(),
        local_exists: local_value.is_some(),
        remote_exists: remote_value.is_some(),
        local_text: value_text(local_value),
        remote_text: value_text(remote_value),
    });
}

fn collect_object_field_items(
    local: Option<&Map<String, Value>>,
    remote: Option<&Map<String, Value>>,
    fields: &[(&'static str, &'static str)],
    key_prefix: &str,
    group: &str,
    label_prefix: &str,
    items: &mut Vec<ConflictItem>,
) {
    for (field, label) in fields {
        let local_value = local.and_then(|obj| obj.get(*field));
        let remote_value = remote.and_then(|obj| obj.get(*field));
        if local_value == remote_value {
            continue;
        }
        items.push(ConflictItem {
            key: format!("{key_prefix}:{field}"),
            group: group.to_string(),
            label: format!("{label_prefix} · {label}"),
            local_exists: local_value.is_some(),
            remote_exists: remote_value.is_some(),
            local_text: value_text(local_value),
            remote_text: value_text(remote_value),
        });
    }
}

fn collect_unknown_object_fields(
    local: Option<&Map<String, Value>>,
    remote: Option<&Map<String, Value>>,
    known: &[&str],
    key_prefix: &str,
    group: &str,
    label_prefix: &str,
    items: &mut Vec<ConflictItem>,
) {
    let mut keys: Vec<String> = Vec::new();
    for key in local
        .into_iter()
        .flat_map(|obj| obj.keys())
        .chain(remote.into_iter().flat_map(|obj| obj.keys()))
    {
        if !known.contains(&key.as_str()) && !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    for key in keys {
        let local_value = local.and_then(|obj| obj.get(&key));
        let remote_value = remote.and_then(|obj| obj.get(&key));
        if local_value == remote_value {
            continue;
        }
        items.push(ConflictItem {
            key: format!("{key_prefix}:field:{key}"),
            group: group.to_string(),
            label: format!("{label_prefix} · {key}"),
            local_exists: local_value.is_some(),
            remote_exists: remote_value.is_some(),
            local_text: value_text(local_value),
            remote_text: value_text(remote_value),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_keyed_object_items(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    id_field: &str,
    entity_prefix: &str,
    group: &str,
    label_prefix: &str,
    name_fn: fn(&Value) -> String,
    summary_fn: fn(&Value) -> String,
    fields: &[(&'static str, &'static str)],
    known_fields: &[(&'static str, &'static str)],
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    for id in union_ids(local_arr, remote_arr, id_field) {
        let local_element = find_element(local_arr, id_field, &id);
        let remote_element = find_element(remote_arr, id_field, &id);
        if local_element == remote_element {
            continue;
        }
        let base_key = format!("{entity_prefix}{id}");
        match (local_element, remote_element) {
            (Some(local_el), Some(remote_el)) => {
                let display = name_fn(local_el);
                let label_base = format!("{label_prefix}「{display}」");
                collect_object_field_items(
                    local_el.as_object(),
                    remote_el.as_object(),
                    fields,
                    &base_key,
                    group,
                    &label_base,
                    items,
                );
                let unknown_known: Vec<&str> =
                    known_fields.iter().map(|(field, _)| *field).collect();
                collect_unknown_object_fields(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &unknown_known,
                    &base_key,
                    group,
                    &label_base,
                    items,
                );
            }
            (Some(local_el), None) => {
                let display = name_fn(local_el);
                items.push(ConflictItem {
                    key: base_key,
                    group: group.to_string(),
                    label: format!("{label_prefix}「{display}」"),
                    local_exists: true,
                    remote_exists: false,
                    local_text: format!("存在（{}）", summary_fn(local_el)),
                    remote_text: "不存在".to_string(),
                });
            }
            (None, Some(remote_el)) => {
                let display = name_fn(remote_el);
                items.push(ConflictItem {
                    key: base_key,
                    group: group.to_string(),
                    label: format!("{label_prefix}「{display}」"),
                    local_exists: false,
                    remote_exists: true,
                    local_text: "不存在".to_string(),
                    remote_text: format!("存在（{}）", summary_fn(remote_el)),
                });
            }
            (None, None) => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_nested_objects(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    id_field: &str,
    parent_prefix: &str,
    parent_label: &str,
    token: &str,
    entity_label: &str,
    name_fn: fn(&Value) -> String,
    summary_fn: fn(&Value) -> String,
    fields: &[(&'static str, &'static str)],
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let entity_label_text = if entity_label.is_empty() {
        "字段".to_string()
    } else {
        entity_label.to_string()
    };
    for id in union_ids(local_arr, remote_arr, id_field) {
        let local_element = find_element(local_arr, id_field, &id);
        let remote_element = find_element(remote_arr, id_field, &id);
        if local_element == remote_element {
            continue;
        }
        let base_key = format!("{parent_prefix}:{token}:{id}");
        match (local_element, remote_element) {
            (Some(local_el), Some(remote_el)) => {
                let display = name_fn(local_el);
                let label_base = format!("{parent_label} · {entity_label_text}「{display}」");
                collect_object_field_items(
                    local_el.as_object(),
                    remote_el.as_object(),
                    fields,
                    &base_key,
                    "字段",
                    &label_base,
                    items,
                );
                let unknown_known: Vec<&str> = fields.iter().map(|(field, _)| *field).collect();
                collect_unknown_object_fields(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &unknown_known,
                    &base_key,
                    "字段",
                    &label_base,
                    items,
                );
            }
            (Some(local_el), None) => {
                let display = name_fn(local_el);
                items.push(ConflictItem {
                    key: base_key,
                    group: "字段".to_string(),
                    label: format!("{parent_label} · {entity_label_text}「{display}」"),
                    local_exists: true,
                    remote_exists: false,
                    local_text: format!("存在（{}）", summary_fn(local_el)),
                    remote_text: "不存在".to_string(),
                });
            }
            (None, Some(remote_el)) => {
                let display = name_fn(remote_el);
                items.push(ConflictItem {
                    key: base_key,
                    group: "字段".to_string(),
                    label: format!("{parent_label} · {entity_label_text}「{display}」"),
                    local_exists: false,
                    remote_exists: true,
                    local_text: "不存在".to_string(),
                    remote_text: format!("存在（{}）", summary_fn(remote_el)),
                });
            }
            (None, None) => {}
        }
    }
}

fn collect_membership_items(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    key_prefix: &str,
    group: &str,
    label_prefix: &str,
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut keys: Vec<String> = Vec::new();
    let mut add_key = |element: &Value| {
        let key = element
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| serde_json::to_string(element).unwrap_or_default());
        if !keys.contains(&key) {
            keys.push(key);
        }
    };
    for element in local_arr.into_iter().flatten() {
        add_key(element);
    }
    for element in remote_arr.into_iter().flatten() {
        add_key(element);
    }
    for key in keys {
        let in_local = local_arr.is_some_and(|arr| {
            arr.iter().any(|el| {
                el.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| serde_json::to_string(el).unwrap_or_default())
                    == key
            })
        });
        let in_remote = remote_arr.is_some_and(|arr| {
            arr.iter().any(|el| {
                el.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| serde_json::to_string(el).unwrap_or_default())
                    == key
            })
        });
        if in_local == in_remote {
            continue;
        }
        items.push(ConflictItem {
            key: format!("{key_prefix}:{key}"),
            group: group.to_string(),
            label: format!("{label_prefix}「{key}」"),
            local_exists: in_local,
            remote_exists: in_remote,
            local_text: if in_local {
                "已删除".to_string()
            } else {
                "未删除（保留）".to_string()
            },
            remote_text: if in_remote {
                "已删除".to_string()
            } else {
                "未删除（保留）".to_string()
            },
        });
    }
}

fn collect_added_table_items(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    for id in union_ids(local_arr, remote_arr, "id") {
        let local_element = find_element(local_arr, "id", &id);
        let remote_element = find_element(remote_arr, "id", &id);
        if local_element == remote_element {
            continue;
        }
        let base_key = format!("schema:addedTables:{id}");
        match (local_element, remote_element) {
            (Some(local_el), Some(remote_el)) => {
                let display = added_table_name(local_el);
                let label_base = format!("新增数据表「{display}」");
                collect_object_field_items(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &ADDED_TABLE_FIELDS,
                    &base_key,
                    "数据表",
                    &label_base,
                    items,
                );
                collect_nested_objects(
                    local_el.get("fields"),
                    remote_el.get("fields"),
                    "id",
                    &base_key,
                    &label_base,
                    "field",
                    "字段",
                    added_field_display,
                    field_prop_summary,
                    &FIELD_PROP_FIELDS,
                    items,
                );
                let mut known: Vec<&str> =
                    ADDED_TABLE_FIELDS.iter().map(|(field, _)| *field).collect();
                known.push("fields");
                collect_unknown_object_fields(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &known,
                    &base_key,
                    "数据表",
                    &label_base,
                    items,
                );
            }
            (Some(local_el), None) => {
                items.push(ConflictItem {
                    key: base_key,
                    group: "数据表".to_string(),
                    label: format!("新增数据表「{}」", added_table_name(local_el)),
                    local_exists: true,
                    remote_exists: false,
                    local_text: format!("存在（{}）", added_table_summary(local_el)),
                    remote_text: "不存在".to_string(),
                });
            }
            (None, Some(remote_el)) => {
                items.push(ConflictItem {
                    key: base_key,
                    group: "数据表".to_string(),
                    label: format!("新增数据表「{}」", added_table_name(remote_el)),
                    local_exists: false,
                    remote_exists: true,
                    local_text: "不存在".to_string(),
                    remote_text: format!("存在（{}）", added_table_summary(remote_el)),
                });
            }
            (None, None) => {}
        }
    }
}

fn collect_table_override_items(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    items: &mut Vec<ConflictItem>,
) {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    for id in union_ids(local_arr, remote_arr, "originalKey") {
        let local_element = find_element(local_arr, "originalKey", &id);
        let remote_element = find_element(remote_arr, "originalKey", &id);
        if local_element == remote_element {
            continue;
        }
        let base_key = format!("schema:tableOverrides:{id}");
        match (local_element, remote_element) {
            (Some(local_el), Some(remote_el)) => {
                let label_base = format!("数据表修改「{id}」");
                collect_object_field_items(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &TABLE_OVERRIDE_FIELDS,
                    &base_key,
                    "数据表",
                    &label_base,
                    items,
                );
                collect_membership_items(
                    local_el.get("deletedFields"),
                    remote_el.get("deletedFields"),
                    &format!("{base_key}:deletedField"),
                    "数据表",
                    &format!("{label_base} · 删除字段"),
                    items,
                );
                collect_nested_objects(
                    local_el.get("fieldOverrides"),
                    remote_el.get("fieldOverrides"),
                    "originalKey",
                    &base_key,
                    &label_base,
                    "fieldOverride",
                    "字段修改",
                    field_override_display,
                    field_prop_summary,
                    &FIELD_PROP_FIELDS,
                    items,
                );
                collect_nested_objects(
                    local_el.get("addedFields"),
                    remote_el.get("addedFields"),
                    "id",
                    &base_key,
                    &label_base,
                    "addedField",
                    "新增字段",
                    added_field_display,
                    field_prop_summary,
                    &FIELD_PROP_FIELDS,
                    items,
                );
                let mut known: Vec<&str> = TABLE_OVERRIDE_FIELDS
                    .iter()
                    .map(|(field, _)| *field)
                    .collect();
                known.extend(["deletedFields", "fieldOverrides", "addedFields"]);
                collect_unknown_object_fields(
                    local_el.as_object(),
                    remote_el.as_object(),
                    &known,
                    &base_key,
                    "数据表",
                    &label_base,
                    items,
                );
            }
            (Some(local_el), None) => {
                items.push(ConflictItem {
                    key: base_key,
                    group: "数据表".to_string(),
                    label: format!("数据表修改「{}」", table_override_name(local_el)),
                    local_exists: true,
                    remote_exists: false,
                    local_text: format!("存在（{}）", table_override_summary(local_el)),
                    remote_text: "不存在".to_string(),
                });
            }
            (None, Some(remote_el)) => {
                items.push(ConflictItem {
                    key: base_key,
                    group: "数据表".to_string(),
                    label: format!("数据表修改「{}」", table_override_name(remote_el)),
                    local_exists: false,
                    remote_exists: true,
                    local_text: "不存在".to_string(),
                    remote_text: format!("存在（{}）", table_override_summary(remote_el)),
                });
            }
            (None, None) => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Semantic normalisation of inherit-style overrides
// ---------------------------------------------------------------------------
//
// `TableOverrideSpec` stores `key`/`name`/`groupId` as `Option` and
// `FieldOverrideSpec` stores `data_type`/`length`/`scale` as `Option` (plus an
// empty `key` meaning "not renamed"): `None`/empty means "inherit the raw
// value".  The store writes explicit values once a table/field is edited, so
// the same effective content can be encoded differently on two clients.  We
// resolve both sides to effective values before diffing/merging so unchanged
// attributes never show up as conflicts.

struct BaselineTable {
    name: String,
    group_id: String,
}

struct BaselineField {
    data_type: String,
    length: String,
    scale: String,
}

#[derive(Default)]
struct ConflictBaseline {
    tables: HashMap<String, BaselineTable>,
    fields: HashMap<(String, String), BaselineField>,
}

/// Build the "no overrides" baseline from the raw model so inherit-style
/// override fields can be resolved to their effective values.
fn conflict_baseline(files: Option<&ProjectFiles>) -> Option<ConflictBaseline> {
    let files = files?;
    let source = std::str::from_utf8(&files.model).ok()?;
    let model = model::build_model(source, "").ok()?;
    let mut baseline = ConflictBaseline::default();
    for database in &model.databases {
        for group in &database.detail.groups {
            for table in &group.tables {
                baseline
                    .tables
                    .entry(table.key.clone())
                    .or_insert_with(|| BaselineTable {
                        name: table.name.clone(),
                        group_id: group.id.clone(),
                    });
                for field in &table.fields {
                    baseline
                        .fields
                        .entry((table.key.clone(), field.key.clone()))
                        .or_insert_with(|| BaselineField {
                            data_type: field.base_type.clone(),
                            length: field.length.clone(),
                            scale: field.scale.clone(),
                        });
                }
            }
        }
    }
    Some(baseline)
}

fn inherit_or(obj: &Map<String, Value>, field: &str, fallback: &str) -> String {
    obj.get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback.to_string())
}

/// Replace a missing/null override field with the inherited baseline value.
fn fill_inherited(obj: &mut Map<String, Value>, field: &str, fallback: &str) {
    if matches!(obj.get(field), None | Some(Value::Null)) {
        obj.insert(field.to_string(), Value::String(fallback.to_string()));
    }
}

fn normalize_table_overrides(state: &mut Value, baseline: Option<&ConflictBaseline>) {
    let Some(overrides) = state
        .get_mut("entry")
        .and_then(|entry| entry.get_mut("schema"))
        .and_then(|schema| schema.get_mut("tableOverrides"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for spec in overrides.iter_mut() {
        let Some(obj) = spec.as_object_mut() else {
            continue;
        };
        let original_key = obj
            .get("originalKey")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if original_key.is_empty() {
            continue;
        }
        // `key` empty/missing means "not renamed" → effective table name.
        let effective_key = inherit_or(obj, "key", &original_key);
        obj.insert("key".to_string(), Value::String(effective_key));
        if let Some(base) = baseline.and_then(|b| b.tables.get(&original_key)) {
            fill_inherited(obj, "name", &base.name);
            fill_inherited(obj, "groupId", &base.group_id);
        }
        if obj
            .get("groupId")
            .and_then(Value::as_str)
            .is_some_and(|group| group.trim().is_empty())
        {
            if let Some(base) = baseline.and_then(|b| b.tables.get(&original_key)) {
                obj.insert("groupId".to_string(), Value::String(base.group_id.clone()));
            }
        }
        let Some(field_overrides) = obj.get_mut("fieldOverrides").and_then(Value::as_array_mut)
        else {
            continue;
        };
        for field in field_overrides.iter_mut() {
            let Some(fobj) = field.as_object_mut() else {
                continue;
            };
            let original_field = fobj
                .get("originalKey")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if original_field.is_empty() {
                continue;
            }
            let effective_field = inherit_or(fobj, "key", &original_field);
            fobj.insert("key".to_string(), Value::String(effective_field));
            if let Some(base) = baseline.and_then(|b| {
                b.fields
                    .get(&(original_key.clone(), original_field.clone()))
            }) {
                fill_inherited(fobj, "dataType", &base.data_type);
                fill_inherited(fobj, "length", &base.length);
                fill_inherited(fobj, "scale", &base.scale);
            }
        }
    }
}

fn parsed_conflict_states(
    local: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
) -> (Option<Value>, Option<Value>) {
    let baseline = conflict_baseline(local.or(remote));
    let parse = |files: Option<&ProjectFiles>| -> Option<Value> {
        let files = files?;
        let mut value = serde_json::from_slice::<Value>(&files.state).ok()?;
        normalize_table_overrides(&mut value, baseline.as_ref());
        Some(value)
    };
    (parse(local), parse(remote))
}

fn whole_project_item(local: bool, remote: bool) -> ConflictItem {
    ConflictItem {
        key: "project".to_string(),
        group: "项目".to_string(),
        label: "项目整体内容".to_string(),
        local_exists: local,
        remote_exists: remote,
        local_text: if local {
            "使用本地项目内容（状态与模型）".to_string()
        } else {
            "已删除".to_string()
        },
        remote_text: if remote {
            "使用远端项目内容（状态与模型）".to_string()
        } else {
            "已删除".to_string()
        },
    }
}

fn build_conflict_items(
    local: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
) -> Vec<ConflictItem> {
    match (local, remote) {
        (None, None) => Vec::new(),
        (None, Some(_)) => vec![whole_project_item(false, true)],
        (Some(_), None) => vec![whole_project_item(true, false)],
        (Some(local_files), Some(remote_files)) => {
            let (local_state, remote_state) =
                parsed_conflict_states(Some(local_files), Some(remote_files));
            let mut items = Vec::new();
            if let (Some(local_state), Some(remote_state)) = (&local_state, &remote_state) {
                let local_entry = local_state.get("entry").and_then(Value::as_object);
                let remote_entry = remote_state.get("entry").and_then(Value::as_object);
                if let (Some(local_entry), Some(remote_entry)) = (local_entry, remote_entry) {
                    for (field, label) in ENTRY_SCALAR_FIELDS {
                        collect_scalar_item(
                            Some(local_entry),
                            Some(remote_entry),
                            field,
                            format!("state:{field}"),
                            "项目信息",
                            label,
                            &mut items,
                        );
                    }
                    collect_keyed_object_items(
                        local_entry.get("databases"),
                        remote_entry.get("databases"),
                        "id",
                        "db:",
                        "数据库",
                        "数据库",
                        db_label,
                        db_summary,
                        &DB_CONFLICT_FIELDS,
                        &DB_FIELDS,
                        &mut items,
                    );
                    let local_schema = local_entry.get("schema").and_then(Value::as_object);
                    let remote_schema = remote_entry.get("schema").and_then(Value::as_object);
                    collect_added_table_items(
                        local_schema.and_then(|obj| obj.get("addedTables")),
                        remote_schema.and_then(|obj| obj.get("addedTables")),
                        &mut items,
                    );
                    collect_table_override_items(
                        local_schema.and_then(|obj| obj.get("tableOverrides")),
                        remote_schema.and_then(|obj| obj.get("tableOverrides")),
                        &mut items,
                    );
                    collect_keyed_object_items(
                        local_schema.and_then(|obj| obj.get("addedGroups")),
                        remote_schema.and_then(|obj| obj.get("addedGroups")),
                        "id",
                        "schema:addedGroups:",
                        "分组",
                        "新增分组",
                        group_name,
                        group_summary,
                        &GROUP_FIELDS,
                        &GROUP_FIELDS,
                        &mut items,
                    );
                    collect_keyed_object_items(
                        local_schema.and_then(|obj| obj.get("groupOverrides")),
                        remote_schema.and_then(|obj| obj.get("groupOverrides")),
                        "id",
                        "schema:groupOverrides:",
                        "分组",
                        "分组修改",
                        group_name,
                        group_summary,
                        &GROUP_FIELDS,
                        &GROUP_FIELDS,
                        &mut items,
                    );
                    collect_keyed_object_items(
                        local_schema.and_then(|obj| obj.get("relationOverrides")),
                        remote_schema.and_then(|obj| obj.get("relationOverrides")),
                        "id",
                        "schema:relationOverrides:",
                        "关联关系",
                        "关联关系",
                        relation_name,
                        relation_summary,
                        &RELATION_FIELDS,
                        &RELATION_FIELDS,
                        &mut items,
                    );
                    collect_membership_items(
                        local_schema.and_then(|obj| obj.get("deletedTables")),
                        remote_schema.and_then(|obj| obj.get("deletedTables")),
                        "schema:deletedTables",
                        "数据表",
                        "已删除的数据表",
                        &mut items,
                    );
                    collect_membership_items(
                        local_schema.and_then(|obj| obj.get("deletedRelations")),
                        remote_schema.and_then(|obj| obj.get("deletedRelations")),
                        "schema:deletedRelations",
                        "关联关系",
                        "已删除的关联关系",
                        &mut items,
                    );
                    for (field, prefix, group, label, name_fn, summary_fn, fields) in [
                        (
                            "dicts",
                            "entry:dict:",
                            "数据字典",
                            "数据字典",
                            dict_name as fn(&Value) -> String,
                            dict_summary as fn(&Value) -> String,
                            &DICT_FIELDS[..],
                        ),
                        (
                            "domains",
                            "entry:domain:",
                            "数据域",
                            "数据域",
                            domain_name as fn(&Value) -> String,
                            domain_summary as fn(&Value) -> String,
                            &DOMAIN_FIELDS[..],
                        ),
                        (
                            "dataTypes",
                            "entry:dataType:",
                            "基础数据类型",
                            "基础数据类型",
                            data_type_name as fn(&Value) -> String,
                            data_type_summary as fn(&Value) -> String,
                            &DATA_TYPE_FIELDS[..],
                        ),
                        (
                            "views",
                            "entry:view:",
                            "多表透视",
                            "多表透视",
                            view_name as fn(&Value) -> String,
                            view_summary as fn(&Value) -> String,
                            &VIEW_FIELDS[..],
                        ),
                    ] {
                        collect_keyed_object_items(
                            local_entry.get(field),
                            remote_entry.get(field),
                            "id",
                            prefix,
                            group,
                            label,
                            name_fn,
                            summary_fn,
                            fields,
                            fields,
                            &mut items,
                        );
                    }
                    let mut entry_known: Vec<&str> = ENTRY_SCALAR_FIELDS
                        .iter()
                        .map(|(field, _)| *field)
                        .collect();
                    entry_known.extend([
                        "databases",
                        "schema",
                        "dicts",
                        "domains",
                        "dataTypes",
                        "views",
                    ]);
                    collect_unknown_object_fields(
                        Some(local_entry),
                        Some(remote_entry),
                        &entry_known,
                        "entry",
                        "其他",
                        "项目信息",
                        &mut items,
                    );
                    let mut schema_known: Vec<&str> = vec![
                        "deletedTables",
                        "addedTables",
                        "tableOverrides",
                        "addedGroups",
                        "groupOverrides",
                        "deletedRelations",
                        "relationOverrides",
                    ];
                    schema_known.sort_unstable();
                    collect_unknown_object_fields(
                        local_schema,
                        remote_schema,
                        &schema_known,
                        "schema",
                        "其他",
                        "表结构配置",
                        &mut items,
                    );
                } else {
                    items.push(whole_project_item(true, true));
                }
            } else {
                items.push(whole_project_item(true, true));
            }
            if canonical(&local_files.model) != canonical(&remote_files.model) {
                items.push(ConflictItem {
                    key: "model".to_string(),
                    group: "模型文件".to_string(),
                    label: "原始模型文件".to_string(),
                    local_exists: true,
                    remote_exists: true,
                    local_text: format!("本地模型文件（{} 字节）", local_files.model.len()),
                    remote_text: format!("远端模型文件（{} 字节）", remote_files.model.len()),
                });
            }
            if items.is_empty() {
                items.push(whole_project_item(true, true));
            }
            items
        }
    }
}

pub fn compare_conflict(
    store: &ProjectStore,
    id: &str,
) -> Result<ConflictCompareResult, SyncError> {
    if !is_safe_id(id) {
        return Err(SyncError::invalid("项目 ID 不合法。"));
    }
    let root = sync_root(store.dir());
    let (meta, remote_snapshot) = read_conflict(&root, id)
        .ok_or_else(|| SyncError::invalid("该项目没有待处理的同步冲突。"))?;
    let local = read_local_files(store.dir(), id);
    let items = build_conflict_items(local.as_ref(), remote_snapshot.as_ref());
    Ok(ConflictCompareResult {
        project_id: meta.project_id,
        name: meta.name,
        kind: meta.kind,
        remote_author: meta.remote_author,
        remote_time: meta.remote_time,
        remote_message: meta.remote_message,
        local_exists: local.is_some(),
        remote_exists: remote_snapshot.is_some(),
        items,
    })
}

// ---- Merge helpers ---------------------------------------------------------

fn apply_plain_choice(
    merged: &mut Map<String, Value>,
    local: Option<&Map<String, Value>>,
    remote: Option<&Map<String, Value>>,
    field: &str,
    key: &str,
    choices: &HashMap<String, String>,
) {
    let Some(choice) = choices.get(key).map(String::as_str) else {
        return;
    };
    let chosen = if choice == "remote" {
        remote.and_then(|obj| obj.get(field))
    } else {
        local.and_then(|obj| obj.get(field))
    };
    match chosen {
        Some(value) => {
            merged.insert(field.to_string(), value.clone());
        }
        None => {
            merged.remove(field);
        }
    }
}

fn apply_field_choices(
    merged: &mut Map<String, Value>,
    local: &Map<String, Value>,
    remote: &Map<String, Value>,
    fields: &[(&'static str, &'static str)],
    key_prefix: &str,
    choices: &HashMap<String, String>,
) {
    for (field, _) in fields {
        apply_plain_choice(
            merged,
            Some(local),
            Some(remote),
            field,
            &format!("{key_prefix}:{field}"),
            choices,
        );
    }
    let mut extra: Vec<String> = Vec::new();
    for key in local.keys().chain(remote.keys()) {
        if !fields.iter().any(|(field, _)| field == key) && !extra.contains(key) {
            extra.push(key.clone());
        }
    }
    for key in extra {
        apply_plain_choice(
            merged,
            Some(local),
            Some(remote),
            &key,
            &format!("{key_prefix}:field:{key}"),
            choices,
        );
    }
}

/// Recompute the derived `endpoint` field from the merged `host`/`port`.
fn derive_db_endpoint(merged: &mut Map<String, Value>) {
    let host = merged
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let endpoint = if host.is_empty() {
        String::new()
    } else {
        match merged.get("port").and_then(Value::as_u64) {
            Some(port) => format!("{host}:{port}"),
            None => host,
        }
    };
    merged.insert("endpoint".to_string(), Value::String(endpoint));
}

/// Recompute all derived database fields after a per-field merge:
/// `engine` / `dbTypeId` follow the chosen `engineKey`, and `endpoint` is
/// re-derived from the merged `host` / `port`.
fn finalize_merged_database(
    merged: &mut Map<String, Value>,
    local: &Map<String, Value>,
    remote: &Map<String, Value>,
    entity_key: &str,
    choices: &HashMap<String, String>,
) {
    let use_remote = choices
        .get(&format!("{entity_key}:engineKey"))
        .is_some_and(|choice| choice == "remote");
    let source = if use_remote { remote } else { local };
    for field in ["engineKey", "engine", "dbTypeId"] {
        match source.get(field) {
            Some(value) => {
                merged.insert(field.to_string(), value.clone());
            }
            None => {
                merged.remove(field);
            }
        }
    }
    derive_db_endpoint(merged);
}

fn merge_keyed_objects_simple(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    id_field: &str,
    entity_prefix: &str,
    fields: &[(&'static str, &'static str)],
    choices: &HashMap<String, String>,
    derive_endpoint: bool,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut out = Vec::new();
    for id in union_ids(local_arr, remote_arr, id_field) {
        let local_element = find_element(local_arr, id_field, &id);
        let remote_element = find_element(remote_arr, id_field, &id);
        let entity_key = format!("{entity_prefix}{id}");
        if let (Some(local_el), Some(remote_el)) = (local_element, remote_element) {
            if local_el == remote_el {
                out.push(local_el.clone());
                continue;
            }
            let mut merged = local_el.clone();
            if let (Some(merged_obj), Some(local_obj), Some(remote_obj)) = (
                merged.as_object_mut(),
                local_el.as_object(),
                remote_el.as_object(),
            ) {
                apply_field_choices(
                    merged_obj,
                    local_obj,
                    remote_obj,
                    fields,
                    &entity_key,
                    choices,
                );
                if derive_endpoint {
                    finalize_merged_database(
                        merged_obj,
                        local_obj,
                        remote_obj,
                        &entity_key,
                        choices,
                    );
                }
            }
            out.push(merged);
        } else {
            let choice = choices
                .get(&entity_key)
                .map(String::as_str)
                .unwrap_or("local");
            let chosen = if choice == "remote" {
                remote_element
            } else {
                local_element
            };
            if let Some(element) = chosen {
                out.push(element.clone());
            }
        }
    }
    Value::Array(out)
}

fn merge_nested_objects(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    id_field: &str,
    parent_prefix: &str,
    token: &str,
    fields: &[(&'static str, &'static str)],
    choices: &HashMap<String, String>,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut out = Vec::new();
    for id in union_ids(local_arr, remote_arr, id_field) {
        let local_element = find_element(local_arr, id_field, &id);
        let remote_element = find_element(remote_arr, id_field, &id);
        let entity_key = format!("{parent_prefix}:{token}:{id}");
        if let (Some(local_el), Some(remote_el)) = (local_element, remote_element) {
            if local_el == remote_el {
                out.push(local_el.clone());
                continue;
            }
            let mut merged = local_el.clone();
            if let (Some(merged_obj), Some(local_obj), Some(remote_obj)) = (
                merged.as_object_mut(),
                local_el.as_object(),
                remote_el.as_object(),
            ) {
                apply_field_choices(
                    merged_obj,
                    local_obj,
                    remote_obj,
                    fields,
                    &entity_key,
                    choices,
                );
            }
            out.push(merged);
        } else {
            let choice = choices
                .get(&entity_key)
                .map(String::as_str)
                .unwrap_or("local");
            let chosen = if choice == "remote" {
                remote_element
            } else {
                local_element
            };
            if let Some(element) = chosen {
                out.push(element.clone());
            }
        }
    }
    Value::Array(out)
}

fn merge_membership_array(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    key_prefix: &str,
    choices: &HashMap<String, String>,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut keys: Vec<String> = Vec::new();
    let mut value_for: HashMap<String, Value> = HashMap::new();
    for element in local_arr.into_iter().chain(remote_arr).flatten() {
        let key = element
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| serde_json::to_string(element).unwrap_or_default());
        if !keys.contains(&key) {
            keys.push(key.clone());
        }
        value_for.entry(key).or_insert_with(|| element.clone());
    }
    let contains = |arr: Option<&Vec<Value>>, key: &str| -> bool {
        arr.is_some_and(|items| {
            items.iter().any(|el| {
                el.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| serde_json::to_string(el).unwrap_or_default())
                    == key
            })
        })
    };
    let mut out = Vec::new();
    for key in keys {
        let in_local = contains(local_arr, &key);
        let in_remote = contains(remote_arr, &key);
        let include = if in_local == in_remote {
            in_local
        } else {
            let choice = choices
                .get(&format!("{key_prefix}:{key}"))
                .map(String::as_str)
                .unwrap_or("local");
            if choice == "remote" {
                in_remote
            } else {
                in_local
            }
        };
        if include {
            if let Some(value) = value_for.get(&key) {
                out.push(value.clone());
            }
        }
    }
    Value::Array(out)
}

fn merge_added_tables(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    choices: &HashMap<String, String>,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut out = Vec::new();
    for id in union_ids(local_arr, remote_arr, "id") {
        let local_element = find_element(local_arr, "id", &id);
        let remote_element = find_element(remote_arr, "id", &id);
        let base_key = format!("schema:addedTables:{id}");
        if let (Some(local_el), Some(remote_el)) = (local_element, remote_element) {
            if local_el == remote_el {
                out.push(local_el.clone());
                continue;
            }
            let mut merged = local_el.clone();
            if let (Some(merged_obj), Some(local_obj), Some(remote_obj)) = (
                merged.as_object_mut(),
                local_el.as_object(),
                remote_el.as_object(),
            ) {
                apply_field_choices(
                    merged_obj,
                    local_obj,
                    remote_obj,
                    &ADDED_TABLE_FIELDS,
                    &base_key,
                    choices,
                );
                if local_el.get("fields").is_some() || remote_el.get("fields").is_some() {
                    let fields = merge_nested_objects(
                        local_el.get("fields"),
                        remote_el.get("fields"),
                        "id",
                        &base_key,
                        "field",
                        &FIELD_PROP_FIELDS,
                        choices,
                    );
                    merged_obj.insert("fields".to_string(), fields);
                }
                let mut known: Vec<&str> =
                    ADDED_TABLE_FIELDS.iter().map(|(field, _)| *field).collect();
                known.push("fields");
                let mut extra: Vec<String> = Vec::new();
                for key in local_obj.keys().chain(remote_obj.keys()) {
                    if !known.contains(&key.as_str()) && !extra.contains(key) {
                        extra.push(key.clone());
                    }
                }
                for key in extra {
                    apply_plain_choice(
                        merged_obj,
                        Some(local_obj),
                        Some(remote_obj),
                        &key,
                        &format!("{base_key}:field:{key}"),
                        choices,
                    );
                }
            }
            out.push(merged);
        } else {
            let choice = choices
                .get(&base_key)
                .map(String::as_str)
                .unwrap_or("local");
            let chosen = if choice == "remote" {
                remote_element
            } else {
                local_element
            };
            if let Some(element) = chosen {
                out.push(element.clone());
            }
        }
    }
    Value::Array(out)
}

fn merge_table_overrides(
    local_value: Option<&Value>,
    remote_value: Option<&Value>,
    choices: &HashMap<String, String>,
) -> Value {
    let local_arr = local_value.and_then(Value::as_array);
    let remote_arr = remote_value.and_then(Value::as_array);
    let mut out = Vec::new();
    for id in union_ids(local_arr, remote_arr, "originalKey") {
        let local_element = find_element(local_arr, "originalKey", &id);
        let remote_element = find_element(remote_arr, "originalKey", &id);
        let base_key = format!("schema:tableOverrides:{id}");
        if let (Some(local_el), Some(remote_el)) = (local_element, remote_element) {
            if local_el == remote_el {
                out.push(local_el.clone());
                continue;
            }
            let mut merged = local_el.clone();
            if let (Some(merged_obj), Some(local_obj), Some(remote_obj)) = (
                merged.as_object_mut(),
                local_el.as_object(),
                remote_el.as_object(),
            ) {
                apply_field_choices(
                    merged_obj,
                    local_obj,
                    remote_obj,
                    &TABLE_OVERRIDE_FIELDS,
                    &base_key,
                    choices,
                );
                if local_el.get("deletedFields").is_some()
                    || remote_el.get("deletedFields").is_some()
                {
                    let deleted = merge_membership_array(
                        local_el.get("deletedFields"),
                        remote_el.get("deletedFields"),
                        &format!("{base_key}:deletedField"),
                        choices,
                    );
                    merged_obj.insert("deletedFields".to_string(), deleted);
                }
                if local_el.get("fieldOverrides").is_some()
                    || remote_el.get("fieldOverrides").is_some()
                {
                    let field_overrides = merge_nested_objects(
                        local_el.get("fieldOverrides"),
                        remote_el.get("fieldOverrides"),
                        "originalKey",
                        &base_key,
                        "fieldOverride",
                        &FIELD_PROP_FIELDS,
                        choices,
                    );
                    merged_obj.insert("fieldOverrides".to_string(), field_overrides);
                }
                if local_el.get("addedFields").is_some() || remote_el.get("addedFields").is_some() {
                    let added_fields = merge_nested_objects(
                        local_el.get("addedFields"),
                        remote_el.get("addedFields"),
                        "id",
                        &base_key,
                        "addedField",
                        &FIELD_PROP_FIELDS,
                        choices,
                    );
                    merged_obj.insert("addedFields".to_string(), added_fields);
                }
                let mut known: Vec<&str> = TABLE_OVERRIDE_FIELDS
                    .iter()
                    .map(|(field, _)| *field)
                    .collect();
                known.extend(["deletedFields", "fieldOverrides", "addedFields"]);
                let mut extra: Vec<String> = Vec::new();
                for key in local_obj.keys().chain(remote_obj.keys()) {
                    if !known.contains(&key.as_str()) && !extra.contains(key) {
                        extra.push(key.clone());
                    }
                }
                for key in extra {
                    apply_plain_choice(
                        merged_obj,
                        Some(local_obj),
                        Some(remote_obj),
                        &key,
                        &format!("{base_key}:field:{key}"),
                        choices,
                    );
                }
            }
            out.push(merged);
        } else {
            let choice = choices
                .get(&base_key)
                .map(String::as_str)
                .unwrap_or("local");
            let chosen = if choice == "remote" {
                remote_element
            } else {
                local_element
            };
            if let Some(element) = chosen {
                out.push(element.clone());
            }
        }
    }
    Value::Array(out)
}

fn merge_state_values(
    merged: &mut Value,
    local_state: &Value,
    remote_state: &Value,
    choices: &HashMap<String, String>,
) {
    let (Some(merged_root), Some(local_root), Some(remote_root)) = (
        merged.as_object_mut(),
        local_state.as_object(),
        remote_state.as_object(),
    ) else {
        return;
    };
    let (Some(merged_entry), Some(local_entry), Some(remote_entry)) = (
        merged_root.get_mut("entry").and_then(Value::as_object_mut),
        local_root.get("entry").and_then(Value::as_object),
        remote_root.get("entry").and_then(Value::as_object),
    ) else {
        return;
    };

    for (field, _) in ENTRY_SCALAR_FIELDS {
        apply_plain_choice(
            merged_entry,
            Some(local_entry),
            Some(remote_entry),
            field,
            &format!("state:{field}"),
            choices,
        );
    }
    if local_entry.get("databases") != remote_entry.get("databases")
        && (local_entry.get("databases").is_some() || remote_entry.get("databases").is_some())
    {
        let databases = merge_keyed_objects_simple(
            local_entry.get("databases"),
            remote_entry.get("databases"),
            "id",
            "db:",
            &DB_FIELDS,
            choices,
            true,
        );
        merged_entry.insert("databases".to_string(), databases);
    }
    let mut entry_known: Vec<&str> = ENTRY_SCALAR_FIELDS
        .iter()
        .map(|(field, _)| *field)
        .collect();
    entry_known.extend([
        "databases",
        "schema",
        "dicts",
        "domains",
        "dataTypes",
        "views",
    ]);
    for (field, prefix, fields) in [
        ("dicts", "entry:dict:", &DICT_FIELDS[..]),
        ("domains", "entry:domain:", &DOMAIN_FIELDS[..]),
        ("dataTypes", "entry:dataType:", &DATA_TYPE_FIELDS[..]),
        ("views", "entry:view:", &VIEW_FIELDS[..]),
    ] {
        let local_value = local_entry.get(field);
        let remote_value = remote_entry.get(field);
        if local_value != remote_value && (local_value.is_some() || remote_value.is_some()) {
            let merged = merge_keyed_objects_simple(
                local_value,
                remote_value,
                "id",
                prefix,
                fields,
                choices,
                false,
            );
            merged_entry.insert(field.to_string(), merged);
        }
    }
    let mut extra_entry_keys: Vec<String> = Vec::new();
    for key in local_entry.keys().chain(remote_entry.keys()) {
        if !entry_known.contains(&key.as_str()) && !extra_entry_keys.contains(key) {
            extra_entry_keys.push(key.clone());
        }
    }
    for key in extra_entry_keys {
        apply_plain_choice(
            merged_entry,
            Some(local_entry),
            Some(remote_entry),
            &key,
            &format!("entry:field:{key}"),
            choices,
        );
    }

    let local_schema = local_entry.get("schema").and_then(Value::as_object);
    let remote_schema = remote_entry.get("schema").and_then(Value::as_object);
    let mut merged_schema = local_schema.cloned().unwrap_or_default();
    if local_schema.and_then(|obj| obj.get("addedTables"))
        != remote_schema.and_then(|obj| obj.get("addedTables"))
        && (local_schema
            .and_then(|obj| obj.get("addedTables"))
            .is_some()
            || remote_schema
                .and_then(|obj| obj.get("addedTables"))
                .is_some())
    {
        let value = merge_added_tables(
            local_schema.and_then(|obj| obj.get("addedTables")),
            remote_schema.and_then(|obj| obj.get("addedTables")),
            choices,
        );
        merged_schema.insert("addedTables".to_string(), value);
    }
    if local_schema.and_then(|obj| obj.get("tableOverrides"))
        != remote_schema.and_then(|obj| obj.get("tableOverrides"))
        && (local_schema
            .and_then(|obj| obj.get("tableOverrides"))
            .is_some()
            || remote_schema
                .and_then(|obj| obj.get("tableOverrides"))
                .is_some())
    {
        let value = merge_table_overrides(
            local_schema.and_then(|obj| obj.get("tableOverrides")),
            remote_schema.and_then(|obj| obj.get("tableOverrides")),
            choices,
        );
        merged_schema.insert("tableOverrides".to_string(), value);
    }
    for (field, prefix) in [
        ("addedGroups", "schema:addedGroups:"),
        ("groupOverrides", "schema:groupOverrides:"),
    ] {
        if local_schema.and_then(|obj| obj.get(field))
            != remote_schema.and_then(|obj| obj.get(field))
            && (local_schema.and_then(|obj| obj.get(field)).is_some()
                || remote_schema.and_then(|obj| obj.get(field)).is_some())
        {
            let value = merge_keyed_objects_simple(
                local_schema.and_then(|obj| obj.get(field)),
                remote_schema.and_then(|obj| obj.get(field)),
                "id",
                prefix,
                &GROUP_FIELDS,
                choices,
                false,
            );
            merged_schema.insert(field.to_string(), value);
        }
    }
    if local_schema.and_then(|obj| obj.get("relationOverrides"))
        != remote_schema.and_then(|obj| obj.get("relationOverrides"))
        && (local_schema
            .and_then(|obj| obj.get("relationOverrides"))
            .is_some()
            || remote_schema
                .and_then(|obj| obj.get("relationOverrides"))
                .is_some())
    {
        let value = merge_keyed_objects_simple(
            local_schema.and_then(|obj| obj.get("relationOverrides")),
            remote_schema.and_then(|obj| obj.get("relationOverrides")),
            "id",
            "schema:relationOverrides:",
            &RELATION_FIELDS,
            choices,
            false,
        );
        merged_schema.insert("relationOverrides".to_string(), value);
    }
    for (field, prefix) in [
        ("deletedTables", "schema:deletedTables"),
        ("deletedRelations", "schema:deletedRelations"),
    ] {
        if local_schema.and_then(|obj| obj.get(field))
            != remote_schema.and_then(|obj| obj.get(field))
        {
            let value = merge_membership_array(
                local_schema.and_then(|obj| obj.get(field)),
                remote_schema.and_then(|obj| obj.get(field)),
                prefix,
                choices,
            );
            merged_schema.insert(field.to_string(), value);
        }
    }
    let mut schema_known: Vec<&str> = vec![
        "deletedTables",
        "addedTables",
        "tableOverrides",
        "addedGroups",
        "groupOverrides",
        "deletedRelations",
        "relationOverrides",
    ];
    schema_known.sort_unstable();
    let mut extra_schema_keys: Vec<String> = Vec::new();
    for key in local_schema
        .into_iter()
        .flat_map(|obj| obj.keys())
        .chain(remote_schema.into_iter().flat_map(|obj| obj.keys()))
    {
        if !schema_known.contains(&key.as_str()) && !extra_schema_keys.contains(key) {
            extra_schema_keys.push(key.clone());
        }
    }
    for key in extra_schema_keys {
        apply_plain_choice(
            &mut merged_schema,
            local_schema,
            remote_schema,
            &key,
            &format!("schema:field:{key}"),
            choices,
        );
    }
    if merged_schema.is_empty() {
        merged_entry.remove("schema");
    } else {
        merged_entry.insert("schema".to_string(), Value::Object(merged_schema));
    }
}

fn merge_conflict_files(
    local: Option<&ProjectFiles>,
    remote: Option<&ProjectFiles>,
    choices: &HashMap<String, String>,
) -> Result<Option<ProjectFiles>, String> {
    let items = build_conflict_items(local, remote);
    for item in &items {
        let Some(choice) = choices.get(&item.key) else {
            return Err(format!(
                "请为冲突项「{}」选择使用本地还是远端。",
                item.label
            ));
        };
        if choice != "local" && choice != "remote" {
            return Err(format!("冲突项「{}」的处理方式无效。", item.label));
        }
    }
    match (local, remote) {
        (None, Some(remote_files)) => {
            let choice = choices
                .get("project")
                .map(String::as_str)
                .unwrap_or("local");
            Ok(if choice == "remote" {
                Some(remote_files.clone())
            } else {
                None
            })
        }
        (Some(local_files), None) => {
            let choice = choices
                .get("project")
                .map(String::as_str)
                .unwrap_or("local");
            Ok(if choice == "remote" {
                None
            } else {
                Some(local_files.clone())
            })
        }
        (Some(local_files), Some(remote_files)) => {
            if items.len() == 1 && items[0].key == "project" {
                let choice = choices
                    .get("project")
                    .map(String::as_str)
                    .unwrap_or("local");
                return Ok(Some(if choice == "remote" {
                    remote_files.clone()
                } else {
                    local_files.clone()
                }));
            }
            let (local_parsed, remote_parsed) =
                parsed_conflict_states(Some(local_files), Some(remote_files));
            let (Some(local_state), Some(remote_state)) = (local_parsed, remote_parsed) else {
                let choice = choices
                    .get("project")
                    .map(String::as_str)
                    .unwrap_or("local");
                return Ok(Some(if choice == "remote" {
                    remote_files.clone()
                } else {
                    local_files.clone()
                }));
            };
            let model_choice = choices.get("model").map(String::as_str).unwrap_or("local");
            let model = if model_choice == "remote" {
                remote_files.model.clone()
            } else {
                local_files.model.clone()
            };
            let mut merged_value = local_state.clone();
            merge_state_values(&mut merged_value, &local_state, &remote_state, choices);
            let mut state_bytes =
                serde_json::to_vec_pretty(&merged_value).map_err(|err| err.to_string())?;
            state_bytes.push(b'\n');
            Ok(Some(ProjectFiles {
                state: state_bytes,
                model,
            }))
        }
        (None, None) => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Conflict resolution
// ---------------------------------------------------------------------------

pub fn resolve_conflict(
    store: &ProjectStore,
    id: &str,
    choice: &str,
    selections: &[ConflictSelection],
) -> Result<(), SyncError> {
    if !is_safe_id(id) {
        return Err(SyncError::invalid("项目 ID 不合法。"));
    }
    let dir = store.dir().to_path_buf();
    let root = sync_root(&dir);
    let (meta, remote_snapshot) = read_conflict(&root, id)
        .ok_or_else(|| SyncError::invalid("该项目没有待处理的同步冲突。"))?;
    let repo = meta.repo.trim().to_string();
    if repo.is_empty() {
        return Err(SyncError::internal("冲突记录缺少 Git 仓库信息，无法处理。"));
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
        return Err(SyncError::invalid(
            "远端内容已更新，冲突信息已刷新，请重新处理。",
        ));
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
                    Err(SyncError::invalid(
                        "远端内容已更新，冲突信息已刷新，请重新处理。",
                    ))
                }
            }
        }
        "custom" => {
            let local = read_local_files(&dir, id);
            let choices: HashMap<String, String> = selections
                .iter()
                .map(|item| (item.key.clone(), item.choice.trim().to_string()))
                .collect();
            let merged = merge_conflict_files(local.as_ref(), remote_snapshot.as_ref(), &choices)?;
            let matches_remote = opt_files_equal(merged.as_ref(), current_remote.as_ref());
            if matches_remote {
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
                return Ok(());
            }
            let matches_local = opt_files_equal(merged.as_ref(), local.as_ref());
            let expected = if snapshot_has_remote {
                remote_snapshot.as_ref()
            } else {
                None
            };
            let message = if matches_local {
                format!("dbManer: 解决冲突，保留本地版本 {} ({id})", meta.name)
            } else {
                format!("dbManer: 解决冲突（自定义合并） {} ({id})", meta.name)
            };
            let outcome =
                push_project_change(&cache, &repo, id, merged.as_ref(), expected, &message)?;
            match outcome {
                PushOutcome::Pushed | PushOutcome::Unchanged { .. } => {
                    match &merged {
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
                    Err(SyncError::invalid(
                        "远端内容已更新，冲突信息已刷新，请重新处理。",
                    ))
                }
            }
        }
        _ => Err(SyncError::invalid("无效的冲突处理方式。")),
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
}

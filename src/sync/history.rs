//! Git change history for projects, databases and tables.
//!
//! The sync repository stores one snapshot per commit (`models/<id>.json` and
//! `projects/<id>/state.json`).  History is rebuilt by loading the effective
//! project at each commit and diffing consecutive snapshots, so the result
//! reflects semantic changes (tables, fields, indexes, relations) instead of
//! raw JSON paths.

use super::*;
use crate::model::{
    DatabaseDetail, DatabaseRecord, DatabaseSummary, Field, Index, Property, Relation, Table,
};
use crate::store::ProjectView;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Maximum number of commits returned by one history request.
const HISTORY_LIMIT: usize = 60;

/// How long a successful fetch (history view or sync button) is reused before
/// contacting the remote repository again.  Within this window history reads
/// only run local `git log` / `git show` commands.
const HISTORY_FETCH_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy)]
struct FetchMark {
    /// Monotonic timestamp used for TTL comparisons.
    monotonic: Instant,
    /// Wall-clock epoch milliseconds shown in the history dialog.
    wall_ms: u64,
}

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn fetch_marks() -> &'static Mutex<HashMap<PathBuf, FetchMark>> {
    static MARKS: OnceLock<Mutex<HashMap<PathBuf, FetchMark>>> = OnceLock::new();
    MARKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_fresh(marked: Instant, now: Instant) -> bool {
    now.saturating_duration_since(marked) < HISTORY_FETCH_TTL
}

fn recently_fetched(cache_dir: &Path) -> bool {
    let Ok(marks) = fetch_marks().lock() else {
        return false;
    };
    marks
        .get(cache_dir)
        .is_some_and(|mark| is_fresh(mark.monotonic, Instant::now()))
}

/// Records that this cache clone now contains the latest remote state.
/// Called after successful `fetch` / `clone` (including sync button pulls) and
/// after a successful push (which updates `refs/remotes/origin/<branch>`).
pub(super) fn mark_fetched(cache_dir: &Path) {
    if let Ok(mut marks) = fetch_marks().lock() {
        marks.insert(
            cache_dir.to_path_buf(),
            FetchMark {
                monotonic: Instant::now(),
                wall_ms: now_epoch_ms(),
            },
        );
    }
}

/// Last fetch time in epoch milliseconds: the in-process mark when available,
/// otherwise the cache's `.git/FETCH_HEAD` modification time so the value
/// survives restarts.
fn last_fetch_time(cache_dir: &Path) -> Option<u64> {
    if let Ok(marks) = fetch_marks().lock() {
        if let Some(mark) = marks.get(cache_dir) {
            return Some(mark.wall_ms);
        }
    }
    let git_dir = cache_dir.join(".git");
    let modified = fs::metadata(git_dir.join("FETCH_HEAD"))
        .and_then(|meta| meta.modified())
        .or_else(|_| fs::metadata(&git_dir).and_then(|meta| meta.modified()))
        .ok()?;
    modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
}

/// Database referenced by a history entry.  `exists` is false for databases
/// removed in that commit (such records are not navigable).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDatabaseRef {
    pub id: String,
    pub name: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectHistoryEntry {
    pub hash: String,
    pub author: String,
    pub time: String,
    pub message: String,
    /// Databases changed in this commit, with ids for navigation.
    pub databases: Vec<HistoryDatabaseRef>,
    /// True when the commit removed the project from the repository.
    pub deleted: bool,
}

/// Table referenced by a database history entry.  `exists` is false for
/// tables removed in that commit (such records are not navigable).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryTableRef {
    pub key: String,
    pub name: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseHistoryEntry {
    pub hash: String,
    pub author: String,
    pub time: String,
    pub message: String,
    /// `updated` | `added` | `deleted`
    pub action: String,
    /// Tables changed in this commit, with keys for navigation.
    pub tables: Vec<HistoryTableRef>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableHistoryEntry {
    pub hash: String,
    pub author: String,
    pub time: String,
    pub message: String,
    /// Fine-grained, human readable change descriptions.
    pub changes: Vec<String>,
    pub deleted: bool,
}

#[derive(Debug, Clone)]
struct HistoryCommit {
    hash: String,
    author: String,
    time: String,
    message: String,
}

/// Result wrapper that distinguishes "local cache exists but has no matching
/// commits" from "no local cache yet" for cache-first history requests.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntries<T> {
    pub entries: Vec<T>,
    pub cache_available: bool,
    /// Epoch milliseconds of the latest successful fetch for this cache.
    pub fetched_at: Option<u64>,
    /// True when a remote fetch failed and cached data had to be served.
    pub refresh_failed: bool,
    /// Maximum number of commits returned by one history request.
    pub limit: usize,
}

impl<T> HistoryEntries<T> {
    fn empty() -> Self {
        Self {
            entries: Vec::new(),
            cache_available: false,
            fetched_at: None,
            refresh_failed: false,
            limit: HISTORY_LIMIT,
        }
    }

    fn cached(entries: Vec<T>, fetched_at: Option<u64>, refresh_failed: bool) -> Self {
        Self {
            entries,
            cache_available: true,
            fetched_at,
            refresh_failed,
            limit: HISTORY_LIMIT,
        }
    }
}

fn history_error(err: String) -> SyncError {
    SyncError::internal(err)
}

struct HistoryWindow {
    cache: CacheRepo,
    commits: Vec<HistoryCommit>,
    skip_first: bool,
    fetched_at: Option<u64>,
    refresh_failed: bool,
}

/// Resolves the repository for `id` and lists commits touching that project.
///
/// * `cache_only`: reads the local clone only; returns `Ok(None)` when no cache
///   exists and never contacts the remote repository.
/// * `force`: bypasses the fetch TTL and contacts the remote even when fresh.
/// * Otherwise a fetch (or sync pull) within [`HISTORY_FETCH_TTL`] is reused;
///   when stale the repository is fetched, and failures fall back to the
///   existing local cache with `refresh_failed = true`.
fn history_window(
    store: &ProjectStore,
    id: &str,
    cache_only: bool,
    force: bool,
) -> Result<Option<HistoryWindow>, SyncError> {
    let dir = store.dir();
    let config = read_config(dir);
    let root = sync_root(dir);
    let baseline = read_baseline_meta(&root, id);
    let repo = resolve_repo(id, &config, baseline.as_ref())
        .trim()
        .to_string();
    if repo.is_empty() {
        return Err(SyncError::invalid("尚未配置 Git 仓库，无法查看改动历史。"));
    }
    let cache_dir = root.join("repos").join(repo_key(&repo));
    let has_cache = cache_dir.join(".git").exists();
    let mut refresh_failed = false;
    let cache = if cache_only {
        if !has_cache {
            return Ok(None);
        }
        let branch = detect_branch(&cache_dir);
        CacheRepo {
            path: cache_dir,
            branch,
        }
    } else if !force && has_cache && recently_fetched(&cache_dir) {
        let branch = detect_branch(&cache_dir);
        CacheRepo {
            path: cache_dir,
            branch,
        }
    } else {
        match ensure_repo(dir, &repo) {
            Ok(cache) => cache,
            Err(err) => {
                if has_cache {
                    refresh_failed = true;
                    let branch = detect_branch(&cache_dir);
                    CacheRepo {
                        path: cache_dir,
                        branch,
                    }
                } else {
                    return Err(history_error(err));
                }
            }
        }
    };
    let commits = list_project_commits(&cache, id)?;
    let skip_first = commits.len() > HISTORY_LIMIT;
    let fetched_at = last_fetch_time(&cache.path);
    Ok(Some(HistoryWindow {
        cache,
        commits,
        skip_first,
        fetched_at,
        refresh_failed,
    }))
}

fn list_project_commits(cache: &CacheRepo, id: &str) -> Result<Vec<HistoryCommit>, SyncError> {
    if !has_remote_branch(&cache.path, &cache.branch) {
        return Ok(Vec::new());
    }
    let refspec = format!("origin/{}", cache.branch);
    let limit = format!("-n{}", HISTORY_LIMIT + 1);
    let state_path = format!("projects/{id}/state.json");
    let model_path = format!("models/{id}.json");
    let output = run_git(
        Some(&cache.path),
        &[
            "log",
            &limit,
            "--format=%H%x1f%an%x1f%aI%x1f%s",
            &refspec,
            "--",
            &state_path,
            &model_path,
        ],
    )?;
    if !output.status.success() {
        return Err(history_error(format!(
            "读取 Git 改动历史失败：{}",
            stderr_text(&output)
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut commits = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() < 4 {
            continue;
        }
        commits.push(HistoryCommit {
            hash: parts[0].to_string(),
            author: parts[1].to_string(),
            time: parts[2].to_string(),
            message: parts[3].to_string(),
        });
    }
    commits.reverse();
    Ok(commits)
}

fn snapshot_at(cache: &CacheRepo, hash: &str, id: &str) -> Option<ProjectView> {
    let state_spec = format!("{hash}:projects/{id}/state.json");
    let model_spec = format!("{hash}:models/{id}.json");
    let state = git_ok(&cache.path, &["show", &state_spec]).ok()?;
    let model = git_ok(&cache.path, &["show", &model_spec]).ok()?;
    crate::store::project_view_from_snapshot(id, &model, &state)
}

fn entry_base(commit: &HistoryCommit) -> (String, String, String, String) {
    (
        commit.hash.clone(),
        commit.author.clone(),
        commit.time.clone(),
        commit.message.clone(),
    )
}

pub fn project_history(
    store: &ProjectStore,
    id: &str,
    cache_only: bool,
    force: bool,
) -> Result<HistoryEntries<ProjectHistoryEntry>, SyncError> {
    if !is_safe_id(id) {
        return Err(SyncError::invalid("项目 ID 不合法。"));
    }
    let Some(window) = history_window(store, id, cache_only, force)? else {
        return Ok(HistoryEntries::empty());
    };
    let HistoryWindow {
        cache,
        commits,
        skip_first,
        fetched_at,
        refresh_failed,
    } = window;
    let mut entries = Vec::new();
    let mut previous: Option<ProjectView> = None;
    for (index, commit) in commits.iter().enumerate() {
        let current = snapshot_at(&cache, &commit.hash, id);
        if skip_first && index == 0 {
            previous = current;
            continue;
        }
        let old = previous.as_ref();
        let new = current.as_ref();
        let deleted = old.is_some() && new.is_none();
        let databases = if deleted {
            Vec::new()
        } else {
            project_changed_databases(old, new)
        };
        let (hash, author, time, message) = entry_base(commit);
        entries.push(ProjectHistoryEntry {
            hash,
            author,
            time,
            message,
            databases,
            deleted,
        });
        previous = current;
    }
    entries.reverse();
    Ok(HistoryEntries::cached(entries, fetched_at, refresh_failed))
}

pub fn database_history(
    store: &ProjectStore,
    id: &str,
    db_id: &str,
    cache_only: bool,
    force: bool,
) -> Result<HistoryEntries<DatabaseHistoryEntry>, SyncError> {
    if !is_safe_id(id) {
        return Err(SyncError::invalid("项目 ID 不合法。"));
    }
    if db_id.trim().is_empty() {
        return Err(SyncError::invalid("数据库 ID 不合法。"));
    }
    let Some(window) = history_window(store, id, cache_only, force)? else {
        return Ok(HistoryEntries::empty());
    };
    let HistoryWindow {
        cache,
        commits,
        skip_first,
        fetched_at,
        refresh_failed,
    } = window;
    let mut entries = Vec::new();
    let mut previous: Option<ProjectView> = None;
    for (index, commit) in commits.iter().enumerate() {
        let current = snapshot_at(&cache, &commit.hash, id);
        if skip_first && index == 0 {
            previous = current;
            continue;
        }
        let old_db = previous.as_ref().and_then(|view| find_db(view, db_id));
        let new_db = current.as_ref().and_then(|view| find_db(view, db_id));
        let (action, tables) = match (old_db, new_db) {
            (None, None) => {
                previous = current;
                continue;
            }
            (None, Some(_)) => ("added", Vec::new()),
            (Some(_), None) => ("deleted", Vec::new()),
            (Some(old), Some(new)) => {
                let tables = changed_tables(old, new);
                if tables.is_empty() && !database_meta_changed(old, new) {
                    previous = current;
                    continue;
                }
                ("updated", tables)
            }
        };
        let (hash, author, time, message) = entry_base(commit);
        entries.push(DatabaseHistoryEntry {
            hash,
            author,
            time,
            message,
            action: action.to_string(),
            tables,
        });
        previous = current;
    }
    entries.reverse();
    Ok(HistoryEntries::cached(entries, fetched_at, refresh_failed))
}

pub fn table_history(
    store: &ProjectStore,
    id: &str,
    db_id: &str,
    table_key: &str,
    cache_only: bool,
    force: bool,
) -> Result<HistoryEntries<TableHistoryEntry>, SyncError> {
    if !is_safe_id(id) {
        return Err(SyncError::invalid("项目 ID 不合法。"));
    }
    if db_id.trim().is_empty() || table_key.trim().is_empty() {
        return Err(SyncError::invalid("数据库或数据表标识不合法。"));
    }
    let Some(window) = history_window(store, id, cache_only, force)? else {
        return Ok(HistoryEntries::empty());
    };
    let HistoryWindow {
        cache,
        commits,
        skip_first,
        fetched_at,
        refresh_failed,
    } = window;
    let target_id = store
        .get(id)
        .and_then(|view| find_table(&view, db_id, "", table_key).map(|table| table.id.clone()))
        .unwrap_or_default();
    let mut entries = Vec::new();
    let mut previous: Option<ProjectView> = None;
    for (index, commit) in commits.iter().enumerate() {
        let current = snapshot_at(&cache, &commit.hash, id);
        if skip_first && index == 0 {
            previous = current;
            continue;
        }
        let old_view = previous.as_ref();
        let new_view = current.as_ref();
        let old_table = old_view.and_then(|view| find_table(view, db_id, &target_id, table_key));
        let new_table = new_view.and_then(|view| find_table(view, db_id, &target_id, table_key));
        let (changes, deleted) = match (old_table, new_table) {
            (None, None) => (Vec::new(), false),
            (None, Some(table)) => (
                vec![format!(
                    "新增数据表{}（{} 个字段）",
                    quoted(&table_label(table)),
                    table.fields.len()
                )],
                false,
            ),
            (Some(table), None) => (
                vec![format!("删除数据表{}", quoted(&table_label(table)))],
                true,
            ),
            (Some(old), Some(new)) => {
                let mut changes = fine_table_changes(old, new);
                let old_db = old_view.and_then(|view| find_db(view, db_id));
                let new_db = new_view.and_then(|view| find_db(view, db_id));
                diff_table_relations(old_db, new_db, &[&old.key, &new.key], &mut changes);
                (changes, false)
            }
        };
        if changes.is_empty() {
            previous = current;
            continue;
        }
        let (hash, author, time, message) = entry_base(commit);
        entries.push(TableHistoryEntry {
            hash,
            author,
            time,
            message,
            changes,
            deleted,
        });
        previous = current;
    }
    entries.reverse();
    Ok(HistoryEntries::cached(entries, fetched_at, refresh_failed))
}

// ---------------------------------------------------------------------------
// Snapshot lookups
// ---------------------------------------------------------------------------

fn db_name(db: &DatabaseDetail) -> String {
    let name = db.summary.name.trim();
    if name.is_empty() {
        db.summary.id.clone()
    } else {
        name.to_string()
    }
}

fn table_label(table: &Table) -> String {
    let name = table.name.trim();
    if !name.is_empty() && name != table.key.trim() {
        format!("{name}（{}）", table.key.trim())
    } else if !name.is_empty() {
        name.to_string()
    } else {
        table.key.clone()
    }
}

fn find_db<'a>(view: &'a ProjectView, db_id: &str) -> Option<&'a DatabaseDetail> {
    view.model
        .databases
        .iter()
        .find(|db| db.spec.id == db_id)
        .map(|db| &db.detail)
}

fn find_table<'a>(
    view: &'a ProjectView,
    db_id: &str,
    table_id: &str,
    table_key: &str,
) -> Option<&'a Table> {
    let db = view.model.databases.iter().find(|db| db.spec.id == db_id)?;
    let mut key_fallback = None;
    for group in &db.detail.groups {
        for table in &group.tables {
            if !table_id.is_empty() && !table.id.trim().is_empty() {
                if table.id == table_id {
                    return Some(table);
                }
            } else if table.key == table_key {
                key_fallback = Some(table);
            }
        }
    }
    key_fallback
}

fn all_tables(detail: &DatabaseDetail) -> Vec<&Table> {
    detail
        .groups
        .iter()
        .flat_map(|group| group.tables.iter())
        .collect()
}

fn table_identity(table: &Table) -> String {
    let id = table.id.trim();
    if id.is_empty() {
        format!("key:{}", table.key)
    } else {
        format!("id:{id}")
    }
}

fn serde_equal<T: Serialize>(left: &T, right: &T) -> bool {
    match (serde_json::to_value(left), serde_json::to_value(right)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Project-level diff
// ---------------------------------------------------------------------------

fn database_ref(db: &DatabaseRecord, exists: bool) -> HistoryDatabaseRef {
    HistoryDatabaseRef {
        id: db.spec.id.clone(),
        name: db_name(&db.detail),
        exists,
    }
}

fn push_database_ref(list: &mut Vec<HistoryDatabaseRef>, item: HistoryDatabaseRef) {
    if !item.id.is_empty()
        && !list
            .iter()
            .any(|existing| existing.id == item.id && existing.exists == item.exists)
    {
        list.push(item);
    }
}

fn project_changed_databases(
    old: Option<&ProjectView>,
    new: Option<&ProjectView>,
) -> Vec<HistoryDatabaseRef> {
    match (old, new) {
        (None, Some(new)) => new
            .model
            .databases
            .iter()
            .map(|db| database_ref(db, true))
            .collect(),
        (Some(old), Some(new)) => {
            let mut changed = Vec::new();
            for db in &new.model.databases {
                match old
                    .model
                    .databases
                    .iter()
                    .find(|item| item.spec.id == db.spec.id)
                {
                    None => push_database_ref(&mut changed, database_ref(db, true)),
                    Some(previous) => {
                        if !serde_equal(&previous.detail, &db.detail) {
                            push_database_ref(&mut changed, database_ref(db, true));
                        }
                    }
                }
            }
            for db in &old.model.databases {
                if !new
                    .model
                    .databases
                    .iter()
                    .any(|item| item.spec.id == db.spec.id)
                {
                    push_database_ref(&mut changed, database_ref(db, false));
                }
            }
            changed
        }
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Database-level diff
// ---------------------------------------------------------------------------

fn summary_meta_changed(old: &DatabaseSummary, new: &DatabaseSummary) -> bool {
    old.name != new.name
        || old.engine != new.engine
        || old.engine_key != new.engine_key
        || old.driver != new.driver
        || old.host != new.host
        || old.port != new.port
        || old.database != new.database
        || old.endpoint != new.endpoint
}

fn database_meta_changed(old: &DatabaseDetail, new: &DatabaseDetail) -> bool {
    summary_meta_changed(&old.summary, &new.summary)
}

fn table_ref(table: &Table, exists: bool) -> HistoryTableRef {
    HistoryTableRef {
        key: table.key.clone(),
        name: table_label(table),
        exists,
    }
}

fn push_table_ref(list: &mut Vec<HistoryTableRef>, item: HistoryTableRef) {
    if !item.key.is_empty()
        && !list.iter().any(|existing| {
            existing.key == item.key && existing.name == item.name && existing.exists == item.exists
        })
    {
        list.push(item);
    }
}

fn changed_tables(old: &DatabaseDetail, new: &DatabaseDetail) -> Vec<HistoryTableRef> {
    let old_tables = all_tables(old);
    let new_tables = all_tables(new);
    let old_map: HashMap<String, &Table> = old_tables
        .iter()
        .map(|table| (table_identity(table), *table))
        .collect();
    let new_ids: HashSet<String> = new_tables
        .iter()
        .map(|table| table_identity(table))
        .collect();
    let mut changed = Vec::new();
    for table in &new_tables {
        let identity = table_identity(table);
        match old_map.get(&identity) {
            None => push_table_ref(&mut changed, table_ref(table, true)),
            Some(previous) => {
                if !serde_equal(*previous, *table) {
                    push_table_ref(&mut changed, table_ref(table, true));
                }
            }
        }
    }
    for table in &old_tables {
        if !new_ids.contains(&table_identity(table)) {
            push_table_ref(&mut changed, table_ref(table, false));
        }
    }
    changed
}

// ---------------------------------------------------------------------------
// Table-level fine-grained diff
// ---------------------------------------------------------------------------

fn quoted(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        "（空）".to_string()
    } else {
        format!("「{text}」")
    }
}

fn binding_text(name: &str, key: &str, id: &str) -> String {
    let candidates = [name.trim(), key.trim(), id.trim()];
    for candidate in candidates {
        if !candidate.is_empty() {
            return format!("「{candidate}」");
        }
    }
    "（未绑定）".to_string()
}

fn field_type_label(field: &Field) -> String {
    let display = field.display_type.trim();
    if !display.is_empty() {
        return display.to_string();
    }
    let base = field.base_type.trim();
    if base.is_empty() {
        return "（未知类型）".to_string();
    }
    let length = field.length.trim();
    let scale = field.scale.trim();
    if length.is_empty() {
        base.to_string()
    } else if scale.is_empty() {
        format!("{base}({length})")
    } else {
        format!("{base}({length},{scale})")
    }
}

fn fine_table_changes(old: &Table, new: &Table) -> Vec<String> {
    let mut changes = Vec::new();
    if old.key != new.key {
        changes.push(format!(
            "修改表名：{} → {}",
            quoted(&old.key),
            quoted(&new.key)
        ));
    }
    if old.name != new.name {
        changes.push(format!(
            "修改显示名称：{} → {}",
            quoted(&old.name),
            quoted(&new.name)
        ));
    }
    if old.comment != new.comment {
        changes.push(format!(
            "修改表注释：{} → {}",
            quoted(&old.comment),
            quoted(&new.comment)
        ));
    }
    if old.group_id != new.group_id || old.group_name != new.group_name {
        changes.push(format!(
            "修改所属分组：{} → {}",
            quoted(&old.group_name),
            quoted(&new.group_name)
        ));
    }
    diff_properties(&old.properties, &new.properties, &mut changes);
    diff_fields(&old.fields, &new.fields, &mut changes);
    diff_indexes(&old.indexes, &new.indexes, &mut changes);
    changes
}

fn diff_properties(old: &[Property], new: &[Property], changes: &mut Vec<String>) {
    let old_map: HashMap<&str, &str> = old
        .iter()
        .map(|item| (item.key.as_str(), item.value.as_str()))
        .collect();
    let new_keys: HashSet<&str> = new.iter().map(|item| item.key.as_str()).collect();
    for item in new {
        match old_map.get(item.key.as_str()) {
            None => changes.push(format!("新增属性「{}」= {}", item.key, quoted(&item.value))),
            Some(previous) if *previous != item.value.as_str() => changes.push(format!(
                "修改属性「{}」：{} → {}",
                item.key,
                quoted(previous),
                quoted(&item.value)
            )),
            _ => {}
        }
    }
    for item in old {
        if !new_keys.contains(item.key.as_str()) {
            changes.push(format!("删除属性「{}」", item.key));
        }
    }
}

fn diff_fields(old: &[Field], new: &[Field], changes: &mut Vec<String>) {
    let mut matched = vec![false; old.len()];
    for field in new {
        let mut previous_index = None;
        if !field.id.trim().is_empty() {
            previous_index = old
                .iter()
                .position(|item| !item.id.trim().is_empty() && item.id == field.id);
        }
        if previous_index.is_none() {
            previous_index = old
                .iter()
                .enumerate()
                .position(|(index, item)| !matched[index] && item.key == field.key);
        }
        match previous_index {
            None => changes.push(format!(
                "新增字段{}（{}）",
                quoted(&field.key),
                field_type_label(field)
            )),
            Some(index) => {
                matched[index] = true;
                diff_field(&old[index], field, changes);
            }
        }
    }
    for (index, field) in old.iter().enumerate() {
        if !matched[index] {
            changes.push(format!(
                "删除字段{}（{}）",
                quoted(&field.key),
                field_type_label(field)
            ));
        }
    }
}

fn diff_field(old: &Field, new: &Field, changes: &mut Vec<String>) {
    if old.key != new.key {
        changes.push(format!(
            "重命名字段：{} → {}",
            quoted(&old.key),
            quoted(&new.key)
        ));
    }
    let label = quoted(&new.key);
    if old.name != new.name {
        changes.push(format!(
            "修改字段{label}的名称：{} → {}",
            quoted(&old.name),
            quoted(&new.name)
        ));
    }
    let old_type = field_type_label(old);
    let new_type = field_type_label(new);
    if old_type != new_type {
        changes.push(format!(
            "修改字段{label}的数据类型：{old_type} → {new_type}"
        ));
    }
    if old.primary_key != new.primary_key {
        changes.push(format!(
            "字段{label}{}",
            if new.primary_key {
                "设为主键"
            } else {
                "取消主键"
            }
        ));
    }
    if old.not_null != new.not_null {
        changes.push(format!(
            "字段{label}{}",
            if new.not_null {
                "设为非空"
            } else {
                "取消非空"
            }
        ));
    }
    if old.auto_increment != new.auto_increment {
        changes.push(format!(
            "字段{label}{}",
            if new.auto_increment {
                "设为自增"
            } else {
                "取消自增"
            }
        ));
    }
    if old.default_value != new.default_value {
        changes.push(format!(
            "修改字段{label}的默认值：{} → {}",
            quoted(&old.default_value),
            quoted(&new.default_value)
        ));
    }
    if old.comment != new.comment {
        changes.push(format!(
            "修改字段{label}的备注：{} → {}",
            quoted(&old.comment),
            quoted(&new.comment)
        ));
    }
    let old_domain = binding_text(&old.domain_name, &old.domain_key, &old.domain_id);
    let new_domain = binding_text(&new.domain_name, &new.domain_key, &new.domain_id);
    if old_domain != new_domain {
        changes.push(format!(
            "修改字段{label}的数据域：{old_domain} → {new_domain}"
        ));
    }
    let old_dict = binding_text(&old.dict_name, &old.dict_key, &old.dict_id);
    let new_dict = binding_text(&new.dict_name, &new.dict_key, &new.dict_id);
    if old_dict != new_dict {
        changes.push(format!("修改字段{label}的字典：{old_dict} → {new_dict}"));
    }
}

fn index_fields_label(index: &Index) -> String {
    let fields: Vec<String> = index
        .fields
        .iter()
        .map(|item| {
            let key = item.key.trim();
            if item.order.trim() == "D" {
                format!("{key} DESC")
            } else {
                key.to_string()
            }
        })
        .collect();
    format!("（{}）", fields.join(", "))
}

fn index_meta_label(index: &Index) -> String {
    format!(
        "{}{}",
        index_fields_label(index),
        if index.unique { "，唯一索引" } else { "" }
    )
}

fn diff_indexes(old: &[Index], new: &[Index], changes: &mut Vec<String>) {
    let old_map: HashMap<&str, &Index> = old.iter().map(|item| (item.key.as_str(), item)).collect();
    let new_keys: HashSet<&str> = new.iter().map(|item| item.key.as_str()).collect();
    for index in new {
        match old_map.get(index.key.as_str()) {
            None => changes.push(format!(
                "新增索引「{}」{}",
                index.key,
                index_meta_label(index)
            )),
            Some(previous) => {
                let label = quoted(&index.key);
                if index_fields_label(previous) != index_fields_label(index) {
                    changes.push(format!(
                        "修改索引{label}的字段：{} → {}",
                        index_fields_label(previous),
                        index_fields_label(index)
                    ));
                }
                if previous.unique != index.unique {
                    changes.push(format!(
                        "索引{label}{}",
                        if index.unique {
                            "设为唯一索引"
                        } else {
                            "取消唯一索引"
                        }
                    ));
                }
                if previous.caption != index.caption {
                    changes.push(format!(
                        "修改索引{label}的显示名称：{} → {}",
                        quoted(&previous.caption),
                        quoted(&index.caption)
                    ));
                }
                if previous.comment != index.comment {
                    changes.push(format!(
                        "修改索引{label}的备注：{} → {}",
                        quoted(&previous.comment),
                        quoted(&index.comment)
                    ));
                }
            }
        }
    }
    for index in old {
        if !new_keys.contains(index.key.as_str()) {
            changes.push(format!("删除索引「{}」", index.key));
        }
    }
}

fn relation_label(relation: &Relation) -> String {
    format!(
        "{}.{} → {}.{}",
        relation.source_table, relation.source_field, relation.target_table, relation.target_field
    )
}

fn relation_identity(relation: &Relation) -> String {
    let id = relation.id.trim();
    if !id.is_empty() {
        format!("id:{id}")
    } else {
        format!("sig:{}", relation_label(relation))
    }
}

fn relation_involves(relation: &Relation, table_keys: &[&str]) -> bool {
    table_keys
        .iter()
        .any(|key| relation.source_table == *key || relation.target_table == *key)
}

fn diff_table_relations(
    old_db: Option<&DatabaseDetail>,
    new_db: Option<&DatabaseDetail>,
    table_keys: &[&str],
    changes: &mut Vec<String>,
) {
    let old_relations: &[Relation] = old_db.map(|db| db.relations.as_slice()).unwrap_or(&[]);
    let new_relations: &[Relation] = new_db.map(|db| db.relations.as_slice()).unwrap_or(&[]);
    let old_map: HashMap<String, &Relation> = old_relations
        .iter()
        .map(|item| (relation_identity(item), item))
        .collect();
    let new_ids: HashSet<String> = new_relations.iter().map(relation_identity).collect();
    for relation in new_relations {
        let identity = relation_identity(relation);
        match old_map.get(&identity) {
            None => {
                if relation_involves(relation, table_keys) {
                    changes.push(format!("新增关联「{}」", relation_label(relation)));
                }
            }
            Some(previous) => {
                if serde_equal(*previous, relation) {
                    continue;
                }
                if !relation_involves(previous, table_keys)
                    && !relation_involves(relation, table_keys)
                {
                    continue;
                }
                let label = quoted(&relation_label(relation));
                if previous.relation != relation.relation {
                    changes.push(format!(
                        "修改关联{label}的关联类型：{} → {}",
                        quoted(&previous.relation),
                        quoted(&relation.relation)
                    ));
                }
                if previous.diagram != relation.diagram {
                    changes.push(format!(
                        "修改关联{label}的关系图：{} → {}",
                        quoted(&previous.diagram),
                        quoted(&relation.diagram)
                    ));
                }
                if relation_label(previous) != relation_label(relation) {
                    changes.push(format!(
                        "修改关联：{} → {}",
                        quoted(&relation_label(previous)),
                        quoted(&relation_label(relation))
                    ));
                }
            }
        }
    }
    for relation in old_relations {
        if !new_ids.contains(&relation_identity(relation))
            && relation_involves(relation, table_keys)
        {
            changes.push(format!("删除关联「{}」", relation_label(relation)));
        }
    }
}

#[cfg(test)]
mod ttl_tests {
    use super::*;

    #[test]
    fn fetch_ttl_window_and_invalidation() {
        let base = Instant::now();
        assert!(is_fresh(base, base));
        assert!(is_fresh(
            base,
            base + HISTORY_FETCH_TTL - Duration::from_millis(1)
        ));
        assert!(!is_fresh(base, base + HISTORY_FETCH_TTL));

        assert_eq!(HISTORY_FETCH_TTL, Duration::from_secs(300));

        let dir = std::env::temp_dir().join(format!(
            "dbmaner-history-ttl-{}-{}",
            std::process::id(),
            now_ms()
        ));
        assert!(!recently_fetched(&dir));
        mark_fetched(&dir);
        assert!(recently_fetched(&dir));
        // A mark older than the TTL is treated as stale.
        if let Ok(mut marks) = fetch_marks().lock() {
            let mark = marks.get_mut(&dir).unwrap();
            mark.monotonic = Instant::now() - HISTORY_FETCH_TTL - Duration::from_secs(1);
        }
        assert!(!recently_fetched(&dir));
        if let Ok(mut marks) = fetch_marks().lock() {
            marks.remove(&dir);
        }
    }
}

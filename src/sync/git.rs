//! Git subprocess helpers, repository caches, fetching and pushing.

use super::*;

// ---------------------------------------------------------------------------
// Git helpers
// ---------------------------------------------------------------------------

pub(super) fn git_command() -> Command {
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
pub(super) fn msys_path_to_windows(path: &str) -> Option<String> {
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

pub(super) fn run_git(cwd: Option<&Path>, args: &[&str]) -> Result<Output, String> {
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

pub(super) fn stderr_text(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if text.is_empty() {
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    } else {
        text
    }
}

pub(super) fn git_ok(cwd: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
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

pub(super) fn git_succeeds(cwd: &Path, args: &[&str]) -> bool {
    run_git(Some(cwd), args)
        .map(|output| output.status.success())
        .unwrap_or(false)
}

pub(super) fn has_remote_branch(cache: &Path, branch: &str) -> bool {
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

pub(super) fn detect_branch(cache: &Path) -> String {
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

pub(super) fn ensure_repo(store_dir: &Path, url: &str) -> Result<CacheRepo, String> {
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
    // Any successful clone or fetch makes the local cache fresh for history
    // views (including the sync button flow).
    super::history::mark_fetched(&cache_dir);
    let branch = detect_branch(&cache_dir);
    Ok(CacheRepo {
        path: cache_dir,
        branch,
    })
}

pub(super) fn read_remote_files(cache: &Path, refspec: &str, id: &str) -> Option<ProjectFiles> {
    if !is_safe_id(id) {
        return None;
    }
    let state_ref = format!("{refspec}:projects/{id}/state.json");
    let model_ref = format!("{refspec}:models/{id}.json");
    let state = git_ok(cache, &["show", &state_ref]).ok()?;
    let model = git_ok(cache, &["show", &model_ref]).ok()?;
    Some(ProjectFiles { state, model })
}

pub(super) fn read_remote_projects(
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

pub(super) fn commit_info(cache: &CacheRepo, id: &str) -> Option<CommitInfo> {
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

pub(super) fn fetch_all(store: &ProjectStore) -> Result<Fetched, String> {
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
// Pushing to Git
// ---------------------------------------------------------------------------

pub(super) fn prepare_cache_worktree(cache: &CacheRepo, branch: &str) -> Result<(), String> {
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

pub(super) fn apply_project_to_worktree(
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

pub(super) fn refresh_repo(cache: &CacheRepo, repo_url: &str) -> Result<(), String> {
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

/// Commit author identity: use the user's Git configuration when available so
/// history attributes changes to the actual person, falling back to dbManer
/// on machines without a configured identity.
pub(super) fn commit_identity(cache: &Path) -> (String, String) {
    let read = |key: &str| -> Option<String> {
        let bytes = git_ok(cache, &["config", "--get", key]).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        let cleaned: String = text
            .chars()
            .filter(|ch| !ch.is_control() || *ch == ' ')
            .collect();
        let value = cleaned.trim().to_string();
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    };
    (
        read("user.name").unwrap_or_else(|| "dbManer".to_string()),
        read("user.email").unwrap_or_else(|| "dbmaner@local".to_string()),
    )
}

pub(super) fn push_project_change(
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
        let (name, email) = commit_identity(&cache.path);
        let name_arg = format!("user.name={name}");
        let email_arg = format!("user.email={email}");
        git_ok(
            &cache.path,
            &[
                "-c", &name_arg, "-c", &email_arg, "commit", "-q", "-m", message,
            ],
        )?;
        let refspec_out = format!("HEAD:refs/heads/{branch}");
        let output = run_git(
            Some(&cache.path),
            &["push", "--quiet", "origin", &refspec_out],
        )?;
        if output.status.success() {
            // `git push` updates refs/remotes/origin/<branch>, so the cache is
            // fresh for the next history view within the TTL window.
            super::history::mark_fetched(&cache.path);
            return Ok(PushOutcome::Pushed);
        }
        if attempt == 2 {
            return Err(format!("推送失败：{}", stderr_text(&output)));
        }
    }
    Err("推送失败：远端持续更新，请稍后重试。".to_string())
}

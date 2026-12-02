//! Tauri commands: thin glue between the frontend and [`crate::git`].

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::git::blame::{Blame, FileCommit};
use crate::git::commit::{Outcome, ResetMode};
use crate::git::conflict::{ConflictFile, Resolution};
use crate::git::diff::{DiffSide, FileDiff};
use crate::git::index::PatchAction;
use crate::git::log::{CommitDetail, LogFilter, LogPage, LogWalk, Refs, SearchField};
use crate::git::merge::{FfMode, MergeOutcome, OpAction};
use crate::git::rebase::{Step, TodoItem};
use crate::git::reflog::{Identity, ReflogEntry, Undo};
use crate::git::remote::{PullMode, Remote};
use crate::git::stash::{Stash, StashAction};
use crate::git::status::Status;
use crate::git::worktree::{Submodule, Worktree};
use crate::git::{self, GitError, Result};

/// The repository currently open. The frontend never passes a repo path to
/// other commands, so it can only act on what `open_repo` validated.
#[derive(Default)]
pub struct AppState {
    repo: Mutex<Option<PathBuf>>,
    /// History walk feeding the graph, page by page.
    walk: Arc<Mutex<LogWalk>>,
    /// Set by `cancel_operation`; checked by the running network operation.
    cancel: Arc<AtomicBool>,
    /// Only one network operation at a time.
    net_busy: Arc<AtomicBool>,
    /// Watches the open repository; replaced when another one is opened.
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// Credential prompts waiting for the user.
    pub askpass: crate::askpass::Pending,
}

/// Commits per graph page.
const PAGE: usize = 500;

fn poisoned() -> GitError {
    GitError::Io(std::io::Error::other("state lock poisoned"))
}

impl AppState {
    fn repo(&self) -> Result<PathBuf> {
        self.repo
            .lock()
            .map_err(|_| poisoned())?
            .clone()
            .ok_or(GitError::NoRepo)
    }
}

/// Runs blocking git work off the async runtime's worker threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| GitError::Io(std::io::Error::other(e.to_string())))?
}

#[tauri::command]
pub async fn git_version() -> Result<String> {
    blocking(git::runner::check_version).await
}

#[tauri::command]
pub async fn open_repo(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<String> {
    let root = blocking(move || git::open(&path)).await?;
    let shown = root.to_string_lossy().into_owned();
    *state.repo.lock().map_err(|_| poisoned())? = Some(root);
    *state.walk.lock().map_err(|_| poisoned())? = LogWalk::default();
    // Without a watcher the UI still refreshes on focus, so a failure isn't fatal.
    let watcher = crate::watcher::watch(app, PathBuf::from(&shown))
        .map_err(|e| log_error(&e))
        .ok();
    *state.watcher.lock().map_err(|_| poisoned())? = watcher;
    Ok(shown)
}

#[tauri::command]
pub async fn status(state: State<'_, AppState>) -> Result<Status> {
    let repo = state.repo()?;
    blocking(move || git::status::status(&repo)).await
}

#[tauri::command]
pub async fn diff_file(
    state: State<'_, AppState>,
    path: String,
    orig_path: Option<String>,
    side: DiffSide,
) -> Result<FileDiff> {
    let repo = state.repo()?;
    blocking(move || git::diff::diff_file(&repo, &path, orig_path.as_deref(), side)).await
}

#[tauri::command]
pub async fn stage(state: State<'_, AppState>, paths: Vec<String>) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::index::stage(&repo, &paths)).await
}

#[tauri::command]
pub async fn unstage(state: State<'_, AppState>, paths: Vec<String>) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::index::unstage(&repo, &paths)).await
}

#[tauri::command]
pub async fn commit(state: State<'_, AppState>, message: String, amend: bool) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::commit::commit(&repo, &message, amend)).await
}

#[tauri::command]
pub async fn head_message(state: State<'_, AppState>) -> Result<String> {
    let repo = state.repo()?;
    blocking(move || git::commit::head_message(&repo)).await
}

/// Next page of history; `reset` restarts from the newest commit (after refs changed).
#[tauri::command]
pub async fn log_page(
    state: State<'_, AppState>,
    reset: bool,
    filter: Option<LogFilter>,
) -> Result<LogPage> {
    let repo = state.repo()?;
    let walk = state.walk.clone();
    blocking(move || {
        let mut walk = walk.lock().map_err(|_| poisoned())?;
        if reset {
            *walk = LogWalk::with_filter(&repo, filter.unwrap_or_default())?;
        }
        walk.next_page(&repo, PAGE)
    })
    .await
}

#[tauri::command]
pub async fn refs(state: State<'_, AppState>) -> Result<Refs> {
    let repo = state.repo()?;
    blocking(move || git::log::refs(&repo)).await
}

#[tauri::command]
pub async fn commit_detail(state: State<'_, AppState>, hash: String) -> Result<CommitDetail> {
    let repo = state.repo()?;
    blocking(move || git::log::commit_detail(&repo, &hash)).await
}

#[tauri::command]
pub async fn commit_file_diff(
    state: State<'_, AppState>,
    hash: String,
    path: String,
    orig_path: Option<String>,
) -> Result<FileDiff> {
    let repo = state.repo()?;
    blocking(move || git::log::commit_file_diff(&repo, &hash, &path, orig_path.as_deref())).await
}

#[tauri::command]
pub async fn compare(
    state: State<'_, AppState>,
    from: String,
    to: Option<String>,
) -> Result<Vec<git::log::ChangedFile>> {
    let repo = state.repo()?;
    blocking(move || git::log::compare(&repo, &from, to.as_deref())).await
}

#[tauri::command]
pub async fn compare_file_diff(
    state: State<'_, AppState>,
    from: String,
    to: Option<String>,
    path: String,
    orig_path: Option<String>,
) -> Result<FileDiff> {
    let repo = state.repo()?;
    blocking(move || {
        git::log::compare_file_diff(&repo, &from, to.as_deref(), &path, orig_path.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    field: SearchField,
    query: String,
) -> Result<Vec<String>> {
    let repo = state.repo()?;
    blocking(move || git::log::search(&repo, field, &query, 1000)).await
}

#[tauri::command]
pub async fn create_branch(
    state: State<'_, AppState>,
    name: String,
    start: Option<String>,
    checkout: bool,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::branch::create(&repo, &name, start.as_deref(), checkout)).await
}

#[tauri::command]
pub async fn checkout_branch(state: State<'_, AppState>, name: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::branch::checkout(&repo, &name)).await
}

#[tauri::command]
pub async fn checkout_remote_branch(
    state: State<'_, AppState>,
    remote: String,
    branch: String,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::branch::checkout_remote(&repo, &remote, &branch)).await
}

#[tauri::command]
pub async fn checkout_commit(state: State<'_, AppState>, hash: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::branch::checkout_commit(&repo, &hash)).await
}

#[tauri::command]
pub async fn rename_branch(state: State<'_, AppState>, old: String, new: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::branch::rename(&repo, &old, &new)).await
}

#[tauri::command]
pub async fn delete_branch(state: State<'_, AppState>, name: String, force: bool) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::branch::delete(&repo, &name, force)).await
}

#[tauri::command]
pub async fn merge(state: State<'_, AppState>, rev: String, mode: FfMode) -> Result<MergeOutcome> {
    let repo = state.repo()?;
    blocking(move || git::merge::merge(&repo, &rev, mode)).await
}

#[tauri::command]
pub async fn gitflow_config(state: State<'_, AppState>) -> Result<git::gitflow::Flow> {
    let repo = state.repo()?;
    blocking(move || git::gitflow::config(&repo)).await
}

#[tauri::command]
pub async fn gitflow_init(state: State<'_, AppState>) -> Result<git::gitflow::Flow> {
    let repo = state.repo()?;
    blocking(move || git::gitflow::init(&repo)).await
}

#[tauri::command]
pub async fn gitflow_start(
    state: State<'_, AppState>,
    kind: git::gitflow::Kind,
    name: String,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::gitflow::start(&repo, kind, &name)).await
}

#[tauri::command]
pub async fn gitflow_finish(
    state: State<'_, AppState>,
    kind: git::gitflow::Kind,
    name: String,
) -> Result<MergeOutcome> {
    let repo = state.repo()?;
    blocking(move || git::gitflow::finish(&repo, kind, &name)).await
}

#[tauri::command]
pub async fn control_operation(state: State<'_, AppState>, action: OpAction) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::merge::control(&repo, action)).await
}

#[tauri::command]
pub async fn remotes(state: State<'_, AppState>) -> Result<Vec<Remote>> {
    let repo = state.repo()?;
    blocking(move || git::remote::list(&repo)).await
}

#[tauri::command]
pub async fn add_remote(state: State<'_, AppState>, name: String, url: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::remote::add(&repo, &name, &url)).await
}

#[tauri::command]
pub async fn remove_remote(state: State<'_, AppState>, name: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::remote::remove(&repo, &name)).await
}

#[tauri::command]
pub async fn rename_remote(state: State<'_, AppState>, old: String, new: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::remote::rename(&repo, &old, &new)).await
}

/// A progress line from a running network operation, sent as the `git-progress` event.
#[derive(Clone, Serialize)]
struct Progress {
    line: String,
    percent: Option<u8>,
}

/// Runs a network operation: one at a time, cancellable, streaming progress events.
async fn network<F>(app: AppHandle, state: &AppState, op: F) -> Result<()>
where
    F: FnOnce(&std::path::Path, &AtomicBool, &mut dyn FnMut(&str)) -> Result<()> + Send + 'static,
{
    let repo = state.repo()?;
    if state.net_busy.swap(true, Ordering::SeqCst) {
        return Err(GitError::Busy);
    }
    state.cancel.store(false, Ordering::SeqCst);
    let (cancel, busy) = (state.cancel.clone(), state.net_busy.clone());
    let result = blocking(move || {
        let mut emit = |line: &str| {
            let p = Progress {
                line: line.to_string(),
                percent: git::runner::progress_percent(line),
            };
            let _ = app.emit("git-progress", p); // a closed window just misses progress
        };
        op(&repo, &cancel, &mut emit)
    })
    .await;
    busy.store(false, Ordering::SeqCst);
    result
}

#[tauri::command]
pub async fn fetch(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    network(app, &state, |repo, cancel, emit| {
        git::remote::fetch(repo, cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn pull(app: AppHandle, state: State<'_, AppState>, mode: PullMode) -> Result<()> {
    network(app, &state, move |repo, cancel, emit| {
        git::remote::pull(repo, mode, cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn push(app: AppHandle, state: State<'_, AppState>, force: bool) -> Result<()> {
    network(app, &state, move |repo, cancel, emit| {
        git::remote::push(repo, force, cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn delete_remote_branch(
    app: AppHandle,
    state: State<'_, AppState>,
    remote: String,
    branch: String,
) -> Result<()> {
    network(app, &state, move |repo, cancel, emit| {
        git::remote::delete_branch(repo, &remote, &branch, cancel, emit)
    })
    .await
}

/// Asks the running network operation to stop.
#[tauri::command]
pub fn cancel_operation(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn discard(state: State<'_, AppState>, paths: Vec<String>) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::index::discard(&repo, &paths)).await
}

#[tauri::command]
pub async fn delete_untracked(state: State<'_, AppState>, paths: Vec<String>) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::index::delete_untracked(&repo, &paths)).await
}

#[tauri::command]
pub async fn apply_selection(
    state: State<'_, AppState>,
    path: String,
    action: PatchAction,
    hunk: usize,
    header: String,
    lines: Option<Vec<usize>>,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || {
        git::index::apply_selection(&repo, &path, action, hunk, &header, lines.as_deref())
    })
    .await
}

/// Creates a repository and returns its path (the frontend then opens it).
#[tauri::command]
pub async fn init_repo(path: String) -> Result<String> {
    blocking(move || git::repo::init(&path).map(|p| p.to_string_lossy().into_owned())).await
}

#[tauri::command]
pub fn clone_name(url: String) -> String {
    git::repo::name_from_url(&url)
}

/// Clones a repository with progress events; returns its path.
#[tauri::command]
pub async fn clone_repo(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    parent: String,
    name: String,
) -> Result<String> {
    if state.net_busy.swap(true, Ordering::SeqCst) {
        return Err(GitError::Busy);
    }
    state.cancel.store(false, Ordering::SeqCst);
    let (cancel, busy) = (state.cancel.clone(), state.net_busy.clone());
    let result = blocking(move || {
        let emit = |line: &str| {
            let p = Progress {
                line: line.to_string(),
                percent: git::runner::progress_percent(line),
            };
            let _ = app.emit("git-progress", p);
        };
        git::repo::clone(&url, &parent, &name, &cancel, emit)
    })
    .await;
    busy.store(false, Ordering::SeqCst);
    result.map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn stashes(state: State<'_, AppState>) -> Result<Vec<Stash>> {
    let repo = state.repo()?;
    blocking(move || git::stash::list(&repo)).await
}

#[tauri::command]
pub async fn stash_push(
    state: State<'_, AppState>,
    message: String,
    include_untracked: bool,
    paths: Vec<String>,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::stash::push(&repo, &message, include_untracked, &paths)).await
}

#[tauri::command]
pub async fn stash_act(
    state: State<'_, AppState>,
    index: usize,
    hash: String,
    action: StashAction,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::stash::act(&repo, index, &hash, action)).await
}

#[tauri::command]
pub async fn create_tag(
    state: State<'_, AppState>,
    name: String,
    hash: String,
    message: String,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::tag::create(&repo, &name, &hash, &message)).await
}

#[tauri::command]
pub async fn delete_tag(state: State<'_, AppState>, name: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::tag::delete(&repo, &name)).await
}

#[tauri::command]
pub async fn push_tag(
    app: AppHandle,
    state: State<'_, AppState>,
    remote: String,
    name: Option<String>,
) -> Result<()> {
    network(app, &state, move |repo, cancel, emit| {
        git::tag::push(repo, &remote, name.as_deref(), cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn delete_remote_tag(
    app: AppHandle,
    state: State<'_, AppState>,
    remote: String,
    name: String,
) -> Result<()> {
    network(app, &state, move |repo, cancel, emit| {
        git::tag::delete_remote(repo, &remote, &name, cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn cherry_pick(state: State<'_, AppState>, hashes: Vec<String>) -> Result<Outcome> {
    let repo = state.repo()?;
    blocking(move || git::commit::cherry_pick(&repo, &hashes)).await
}

#[tauri::command]
pub async fn revert(state: State<'_, AppState>, hashes: Vec<String>) -> Result<Outcome> {
    let repo = state.repo()?;
    blocking(move || git::commit::revert(&repo, &hashes)).await
}

#[tauri::command]
pub async fn reset(state: State<'_, AppState>, hash: String, mode: ResetMode) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::commit::reset(&repo, &hash, mode)).await
}

#[tauri::command]
pub async fn rebase_onto(state: State<'_, AppState>, rev: String) -> Result<Outcome> {
    let repo = state.repo()?;
    blocking(move || git::rebase::rebase_onto(&repo, &rev)).await
}

#[tauri::command]
pub async fn rebase_todo(state: State<'_, AppState>, base: String) -> Result<Vec<TodoItem>> {
    let repo = state.repo()?;
    blocking(move || git::rebase::todo(&repo, &base)).await
}

#[tauri::command]
pub async fn rebase_interactive(
    state: State<'_, AppState>,
    base: String,
    steps: Vec<Step>,
) -> Result<Outcome> {
    let repo = state.repo()?;
    blocking(move || git::rebase::interactive(&repo, &base, &steps)).await
}

#[tauri::command]
pub async fn blame(state: State<'_, AppState>, path: String, rev: Option<String>) -> Result<Blame> {
    let repo = state.repo()?;
    blocking(move || git::blame::blame(&repo, &path, rev.as_deref())).await
}

#[tauri::command]
pub async fn file_history(state: State<'_, AppState>, path: String) -> Result<Vec<FileCommit>> {
    let repo = state.repo()?;
    blocking(move || git::blame::file_history(&repo, &path)).await
}

#[tauri::command]
pub async fn submodules(state: State<'_, AppState>) -> Result<Vec<Submodule>> {
    let repo = state.repo()?;
    blocking(move || git::worktree::submodules(&repo)).await
}

#[tauri::command]
pub async fn update_submodules(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    network(app, &state, |repo, cancel, emit| {
        git::worktree::update_submodules(repo, cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn read_text_file(state: State<'_, AppState>, path: String) -> Result<String> {
    let repo = state.repo()?;
    blocking(move || git::blob::read_worktree_text(&repo, &path)).await
}

#[tauri::command]
pub async fn write_file(state: State<'_, AppState>, path: String, content: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::blob::write_worktree(&repo, &path, &content)).await
}

#[tauri::command]
pub async fn lfs_status(state: State<'_, AppState>) -> Result<git::lfs::Lfs> {
    let repo = state.repo()?;
    blocking(move || git::lfs::status(&repo)).await
}

#[tauri::command]
pub async fn lfs_track(state: State<'_, AppState>, pattern: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::lfs::track(&repo, &pattern)).await
}

#[tauri::command]
pub async fn lfs_pull(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    network(app, &state, |repo, cancel, emit| {
        git::lfs::pull(repo, cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn worktrees(state: State<'_, AppState>) -> Result<Vec<Worktree>> {
    let repo = state.repo()?;
    blocking(move || git::worktree::worktrees(&repo)).await
}

#[tauri::command]
pub async fn add_worktree(
    state: State<'_, AppState>,
    path: String,
    branch: Option<String>,
    new_branch: Option<String>,
    start: Option<String>,
) -> Result<String> {
    let repo = state.repo()?;
    blocking(move || {
        git::worktree::add(
            &repo,
            &path,
            branch.as_deref(),
            new_branch.as_deref(),
            start.as_deref(),
        )
        .map(|p| p.to_string_lossy().into_owned())
    })
    .await
}

#[tauri::command]
pub async fn remove_worktree(state: State<'_, AppState>, path: String, force: bool) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::worktree::remove(&repo, &path, force)).await
}

#[tauri::command]
pub async fn conflict_file(state: State<'_, AppState>, path: String) -> Result<ConflictFile> {
    let repo = state.repo()?;
    blocking(move || git::conflict::load(&repo, &path)).await
}

#[tauri::command]
pub async fn resolve_conflict(
    state: State<'_, AppState>,
    path: String,
    how: Resolution,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::conflict::resolve(&repo, &path, how)).await
}

#[tauri::command]
pub async fn open_mergetool(state: State<'_, AppState>, path: String) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::conflict::mergetool(&repo, &path)).await
}

fn log_error(e: &dyn std::fmt::Display) {
    eprintln!("gitsauro: file watcher unavailable: {e}");
}

#[tauri::command]
pub fn askpass_reply(state: State<'_, AppState>, id: u64, answer: Option<String>) {
    state.askpass.reply(id, answer);
}

#[tauri::command]
pub fn system_info() -> git::runner::SystemInfo {
    git::runner::system_info()
}

#[tauri::command]
pub async fn install_apple_tools() -> Result<()> {
    blocking(git::runner::install_apple_tools).await
}

#[tauri::command]
pub async fn set_git_path(path: Option<String>) -> Result<String> {
    blocking(move || {
        git::runner::set_git_path(path.filter(|p| !p.trim().is_empty()).map(PathBuf::from))
    })
    .await
}

#[tauri::command]
pub async fn reflog(state: State<'_, AppState>) -> Result<Vec<ReflogEntry>> {
    let repo = state.repo()?;
    blocking(move || git::reflog::reflog(&repo, 300)).await
}

#[tauri::command]
pub async fn last_action(state: State<'_, AppState>) -> Result<Option<Undo>> {
    let repo = state.repo()?;
    blocking(move || git::reflog::last_action(&repo)).await
}

#[tauri::command]
pub async fn undo(state: State<'_, AppState>, expected: Undo) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::reflog::undo(&repo, &expected)).await
}

#[tauri::command]
pub async fn identity(state: State<'_, AppState>) -> Result<Identity> {
    let repo = state.repo()?;
    blocking(move || git::reflog::identity(&repo)).await
}

#[tauri::command]
pub async fn set_identity(
    state: State<'_, AppState>,
    name: String,
    email: String,
    global: bool,
) -> Result<()> {
    let repo = state.repo()?;
    blocking(move || git::reflog::set_identity(&repo, &name, &email, global)).await
}

#[tauri::command]
pub async fn read_blob(
    state: State<'_, AppState>,
    path: String,
    source: git::blob::Source,
) -> Result<Option<String>> {
    let repo = state.repo()?;
    blocking(move || git::blob::read(&repo, &path, source)).await
}

#[tauri::command]
pub fn set_timeouts(local: u64, network: u64) {
    git::runner::set_timeouts(local, network);
}

#[tauri::command]
pub async fn push_branch(
    app: AppHandle,
    state: State<'_, AppState>,
    branch: String,
    force: bool,
) -> Result<()> {
    network(app, &state, move |repo, cancel, emit| {
        git::remote::push_branch(repo, &branch, force, cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn update_branch(
    app: AppHandle,
    state: State<'_, AppState>,
    branch: String,
) -> Result<()> {
    network(app, &state, move |repo, cancel, emit| {
        git::remote::update_branch(repo, &branch, cancel, emit)
    })
    .await
}

#[tauri::command]
pub async fn fetch_remote(
    app: AppHandle,
    state: State<'_, AppState>,
    remote: String,
) -> Result<()> {
    network(app, &state, move |repo, cancel, emit| {
        git::remote::fetch_remote(repo, &remote, cancel, emit)
    })
    .await
}

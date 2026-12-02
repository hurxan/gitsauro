//! GitSauro backend: all Git logic lives here; the frontend only sends intents.

pub mod askpass;
pub mod commands;
pub mod git;
pub mod graph;
pub mod watcher;

/// Starts the Tauri application.
/// Apps started from Finder/Dock get launchd's minimal PATH, so git can't find tools
/// installed with Homebrew (git-lfs, gpg, credential helpers). Add the usual locations.
#[cfg(target_os = "macos")]
fn extend_path() {
    let cur = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(&cur).collect();
    for extra in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
        let p = std::path::PathBuf::from(extra);
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    if let Ok(joined) = std::env::join_paths(dirs) {
        // Runs before any thread is started.
        std::env::set_var("PATH", joined);
    }
}

pub fn run() {
    #[cfg(target_os = "macos")]
    extend_path();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::AppState::default())
        .setup(|app| {
            use tauri::Manager;
            let pending = app.state::<commands::AppState>().askpass.clone();
            // Without it git falls back to credential helpers only.
            if let Err(e) = askpass::start(app.handle().clone(), pending) {
                eprintln!("gitsauro: credential prompts unavailable: {e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::git_version,
            commands::system_info,
            commands::install_apple_tools,
            commands::open_repo,
            commands::status,
            commands::diff_file,
            commands::stage,
            commands::unstage,
            commands::commit,
            commands::head_message,
            commands::log_page,
            commands::refs,
            commands::commit_detail,
            commands::commit_file_diff,
            commands::compare,
            commands::lfs_status,
            commands::write_file,
            commands::read_text_file,
            commands::lfs_track,
            commands::lfs_pull,
            commands::gitflow_config,
            commands::gitflow_init,
            commands::gitflow_start,
            commands::gitflow_finish,
            commands::compare_file_diff,
            commands::search,
            commands::create_branch,
            commands::checkout_branch,
            commands::checkout_remote_branch,
            commands::checkout_commit,
            commands::rename_branch,
            commands::delete_branch,
            commands::merge,
            commands::control_operation,
            commands::remotes,
            commands::add_remote,
            commands::remove_remote,
            commands::rename_remote,
            commands::fetch,
            commands::pull,
            commands::push,
            commands::delete_remote_branch,
            commands::cancel_operation,
            commands::discard,
            commands::delete_untracked,
            commands::apply_selection,
            commands::init_repo,
            commands::clone_name,
            commands::clone_repo,
            commands::stashes,
            commands::stash_push,
            commands::stash_act,
            commands::create_tag,
            commands::delete_tag,
            commands::push_tag,
            commands::delete_remote_tag,
            commands::cherry_pick,
            commands::revert,
            commands::reset,
            commands::rebase_onto,
            commands::rebase_todo,
            commands::rebase_interactive,
            commands::blame,
            commands::file_history,
            commands::submodules,
            commands::update_submodules,
            commands::worktrees,
            commands::add_worktree,
            commands::remove_worktree,
            commands::conflict_file,
            commands::resolve_conflict,
            commands::open_mergetool,
            commands::askpass_reply,
            commands::set_git_path,
            commands::reflog,
            commands::last_action,
            commands::undo,
            commands::identity,
            commands::set_identity,
            commands::read_blob,
            commands::set_timeouts,
            commands::push_branch,
            commands::update_branch,
            commands::fetch_remote,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("gitsauro: failed to start: {e}");
        std::process::exit(1);
    }
}

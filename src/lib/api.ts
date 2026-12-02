// The only place that calls invoke(). Every command maps 1:1 to src-tauri/src/commands.
import { invoke } from "@tauri-apps/api/core";
import type {
  ChangedFile, CommitDetail, DiffSide, Outcome, ResetMode, Stash, Step, TodoItem, FfMode, FileDiff, GitError, LogPage, MergeOutcome, OpAction, PullMode, Refs, Remote, SearchField, Status, Blame, FileCommit, Submodule, Worktree, ConflictFile, Resolution, BlobSource, ReflogEntry, Undo, Identity, LogFilter, Flow, FlowKind, Lfs, SystemInfo } from "./types";

export const api = {
  gitVersion: () => invoke<string>("git_version"),
  openRepo: (path: string) => invoke<string>("open_repo", { path }),
  status: () => invoke<Status>("status"),
  diffFile: (path: string, origPath: string | null, side: DiffSide) =>
    invoke<FileDiff>("diff_file", { path, origPath, side }),
  stage: (paths: string[]) => invoke<void>("stage", { paths }),
  unstage: (paths: string[]) => invoke<void>("unstage", { paths }),
  commit: (message: string, amend: boolean) => invoke<void>("commit", { message, amend }),
  headMessage: () => invoke<string>("head_message"),
  logPage: (reset: boolean, filter: LogFilter | null = null) => invoke<LogPage>("log_page", { reset, filter }),
  refs: () => invoke<Refs>("refs"),
  commitDetail: (hash: string) => invoke<CommitDetail>("commit_detail", { hash }),
  commitFileDiff: (hash: string, path: string, origPath: string | null) =>
    invoke<FileDiff>("commit_file_diff", { hash, path, origPath }),
  compare: (from: string, to: string | null) => invoke<ChangedFile[]>("compare", { from, to }),
  compareFileDiff: (from: string, to: string | null, path: string, origPath: string | null) =>
    invoke<FileDiff>("compare_file_diff", { from, to, path, origPath }),
  search: (field: SearchField, query: string) => invoke<string[]>("search", { field, query }),
  createBranch: (name: string, start: string | null, checkout: boolean) =>
    invoke<void>("create_branch", { name, start, checkout }),
  checkoutBranch: (name: string) => invoke<void>("checkout_branch", { name }),
  checkoutRemoteBranch: (remote: string, branch: string) => invoke<void>("checkout_remote_branch", { remote, branch }),
  checkoutCommit: (hash: string) => invoke<void>("checkout_commit", { hash }),
  renameBranch: (old: string, name: string) => invoke<void>("rename_branch", { old, new: name }),
  deleteBranch: (name: string, force: boolean) => invoke<void>("delete_branch", { name, force }),
  merge: (rev: string, mode: FfMode) => invoke<MergeOutcome>("merge", { rev, mode }),
  controlOperation: (action: OpAction) => invoke<void>("control_operation", { action }),
  remotes: () => invoke<Remote[]>("remotes"),
  addRemote: (name: string, url: string) => invoke<void>("add_remote", { name, url }),
  removeRemote: (name: string) => invoke<void>("remove_remote", { name }),
  renameRemote: (old: string, name: string) => invoke<void>("rename_remote", { old, new: name }),
  fetch: () => invoke<void>("fetch"),
  pull: (mode: PullMode) => invoke<void>("pull", { mode }),
  push: (force: boolean) => invoke<void>("push", { force }),
  pushBranch: (branch: string, force: boolean) => invoke<void>("push_branch", { branch, force }),
  updateBranch: (branch: string) => invoke<void>("update_branch", { branch }),
  fetchRemote: (remote: string) => invoke<void>("fetch_remote", { remote }),
  deleteRemoteBranch: (remote: string, branch: string) => invoke<void>("delete_remote_branch", { remote, branch }),
  cancelOperation: () => invoke<void>("cancel_operation"),
  discard: (paths: string[]) => invoke<void>("discard", { paths }),
  deleteUntracked: (paths: string[]) => invoke<void>("delete_untracked", { paths }),
  applySelection: (path: string, action: "stage" | "unstage" | "discard", hunk: number, header: string, lines: number[] | null) =>
    invoke<void>("apply_selection", { path, action, hunk, header, lines }),
  initRepo: (path: string) => invoke<string>("init_repo", { path }),
  cloneName: (url: string) => invoke<string>("clone_name", { url }),
  cloneRepo: (url: string, parent: string, name: string) => invoke<string>("clone_repo", { url, parent, name }),
  stashes: () => invoke<Stash[]>("stashes"),
  stashPush: (message: string, includeUntracked: boolean, paths: string[]) =>
    invoke<void>("stash_push", { message, includeUntracked, paths }),
  stashAct: (index: number, hash: string, action: "apply" | "pop" | "drop") => invoke<void>("stash_act", { index, hash, action }),
  createTag: (name: string, hash: string, message: string) => invoke<void>("create_tag", { name, hash, message }),
  deleteTag: (name: string) => invoke<void>("delete_tag", { name }),
  pushTag: (remote: string, name: string | null) => invoke<void>("push_tag", { remote, name }),
  deleteRemoteTag: (remote: string, name: string) => invoke<void>("delete_remote_tag", { remote, name }),
  cherryPick: (hashes: string[]) => invoke<Outcome>("cherry_pick", { hashes }),
  revert: (hashes: string[]) => invoke<Outcome>("revert", { hashes }),
  reset: (hash: string, mode: ResetMode) => invoke<void>("reset", { hash, mode }),
  rebaseOnto: (rev: string) => invoke<Outcome>("rebase_onto", { rev }),
  rebaseTodo: (base: string) => invoke<TodoItem[]>("rebase_todo", { base }),
  rebaseInteractive: (base: string, steps: Step[]) => invoke<Outcome>("rebase_interactive", { base, steps }),
  blame: (path: string, rev: string | null) => invoke<Blame>("blame", { path, rev }),
  fileHistory: (path: string) => invoke<FileCommit[]>("file_history", { path }),
  submodules: () => invoke<Submodule[]>("submodules"),
  updateSubmodules: () => invoke<void>("update_submodules"),
  worktrees: () => invoke<Worktree[]>("worktrees"),
  addWorktree: (path: string, branch: string | null, newBranch: string | null) =>
    invoke<string>("add_worktree", { path, branch, newBranch, start: null }),
  conflictFile: (path: string) => invoke<ConflictFile>("conflict_file", { path }),
  resolveConflict: (path: string, how: Resolution) => invoke<void>("resolve_conflict", { path, how }),
  openMergetool: (path: string) => invoke<void>("open_mergetool", { path }),
  askpassReply: (id: number, answer: string | null) => invoke<void>("askpass_reply", { id, answer }),
  setGitPath: (path: string | null) => invoke<string>("set_git_path", { path }),
  reflog: () => invoke<ReflogEntry[]>("reflog"),
  lastAction: () => invoke<Undo | null>("last_action"),
  undo: (expected: Undo) => invoke<void>("undo", { expected }),
  readTextFile: (path: string) => invoke<string>("read_text_file", { path }),
  writeFile: (path: string, content: string) => invoke<void>("write_file", { path, content }),
  systemInfo: () => invoke<SystemInfo>("system_info"),
  installAppleTools: () => invoke<void>("install_apple_tools"),
  lfsStatus: () => invoke<Lfs>("lfs_status"),
  lfsTrack: (pattern: string) => invoke<void>("lfs_track", { pattern }),
  lfsPull: () => invoke<void>("lfs_pull"),
  gitflowConfig: () => invoke<Flow>("gitflow_config"),
  gitflowInit: () => invoke<Flow>("gitflow_init"),
  gitflowStart: (kind: FlowKind, name: string) => invoke<void>("gitflow_start", { kind, name }),
  gitflowFinish: (kind: FlowKind, name: string) => invoke<MergeOutcome>("gitflow_finish", { kind, name }),
  identity: () => invoke<Identity>("identity"),
  setIdentity: (name: string, email: string, global: boolean) => invoke<void>("set_identity", { name, email, global }),
  readBlob: (path: string, source: BlobSource) => invoke<string | null>("read_blob", { path, source }),
  setTimeouts: (local: number, network: number) => invoke<void>("set_timeouts", { local, network }),
  removeWorktree: (path: string, force: boolean) => invoke<void>("remove_worktree", { path, force }),
};

/** Normalizes anything thrown by invoke() into a GitError. */
export function toGitError(e: unknown): GitError {
  if (e && typeof e === "object" && "kind" in e) return e as GitError;
  return { kind: "io", message: String(e), stderr: "" };
}

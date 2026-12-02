// Mirrors of the Rust structs serialized by src-tauri/src/git/*.rs.

export interface BranchInfo {
  head: string | null; // null = detached HEAD
  oid: string | null; // null = no commits yet
  upstream: string | null;
  ahead: number;
  behind: number;
}

export type EntryKind = "changed" | "renamed" | "unmerged" | "untracked";

export interface FileStatus {
  path: string;
  origPath: string | null;
  index: string; // git XY code, "." = unchanged
  worktree: string;
  kind: EntryKind;
}

export type Operation = "merge" | "rebase" | "cherryPick" | "revert";

export interface Status {
  branch: BranchInfo;
  files: FileStatus[];
  operation: Operation | null;
}

export type DiffSide = "unstaged" | "staged" | "untracked";
export type LineKind = "context" | "add" | "del";

export interface DiffLine {
  kind: LineKind;
  oldLine: number | null;
  newLine: number | null;
  text: string;
  noNewline: boolean;
}

export interface Hunk {
  header: string;
  oldStart: number;
  oldLines: number;
  newStart: number;
  newLines: number;
  lines: DiffLine[];
}

export interface FileDiff {
  binary: boolean;
  hunks: Hunk[];
}

export type GitErrorKind =
  | "notInstalled"
  | "tooOld"
  | "notARepo"
  | "noRepo"
  | "failed"
  | "cancelled"
  | "timeout"
  | "localChanges"
  | "busy"
  | "divergent"
  | "pushRejected"
  | "notMerged"
  | "hookFailed"
  | "stashConflicts"
  | "noRemote"
  | "invalidInput"
  | "parse"
  | "io";

export interface GitError {
  kind: GitErrorKind;
  message: string;
  stderr: string;
}

export interface GraphRow {
  col: number;
  color: number;
  /** [lane, color] pairs */
  pass: [number, number][];
  into: [number, number][];
  out: [number, number][];
}

export interface Commit {
  hash: string;
  parents: string[];
  author: string;
  email: string;
  time: number; // seconds since epoch
  subject: string;
  graph: GraphRow;
}

export interface LogPage {
  commits: Commit[];
  done: boolean;
}

export type RefKind = "local" | "remote" | "tag";

export interface RefInfo {
  name: string;
  kind: RefKind;
  target: string;
  upstream: string | null;
  ahead: number;
  behind: number;
  gone: boolean;
}

export interface Refs {
  head: string | null;
  headBranch: string | null;
  refs: RefInfo[];
}

export interface ChangedFile {
  path: string;
  origPath: string | null;
  status: string;
}

export interface CommitDetail {
  hash: string;
  parents: string[];
  author: string;
  email: string;
  authorTime: number;
  committer: string;
  committerEmail: string;
  commitTime: number;
  message: string;
  /** `%G?`: G good, B bad, U untrusted, X/Y expired, R revoked, E unverifiable, N unsigned. */
  signature: string;
  signer: string;
  files: ChangedFile[];
}

export type SearchField = "message" | "author" | "hash" | "file" | "content";

export interface Remote {
  name: string;
  fetchUrl: string;
  pushUrl: string;
}

export type FfMode = "auto" | "noFf" | "ffOnly";
export type PullMode = "config" | "merge" | "rebase";
export type OpAction = "continue" | "skip" | "abort";
export type MergeOutcome = "done" | "conflicts";

export interface Progress {
  line: string;
  percent: number | null;
}

export interface Stash {
  index: number;
  hash: string;
  time: number;
  message: string;
}

export type Outcome = "done" | "conflicts" | "stopped";
export type ResetMode = "soft" | "mixed" | "hard";
export type TodoAction = "pick" | "reword" | "edit" | "squash" | "fixup" | "drop";

export interface TodoItem {
  hash: string;
  subject: string;
  message: string;
}

export interface Step {
  action: TodoAction;
  hash: string;
  message: string | null;
}

export interface BlameCommit {
  author: string;
  time: number;
  summary: string;
}

export interface Blame {
  lines: { hash: string; line: number; text: string }[];
  commits: Record<string, BlameCommit>;
}

export interface FileCommit {
  hash: string;
  author: string;
  time: number;
  subject: string;
  path: string;
  origPath: string | null;
  status: string;
}

export interface Submodule {
  path: string;
  hash: string;
  state: "ok" | "notInitialized" | "modified" | "conflict";
}

export interface Worktree {
  path: string;
  head: string | null;
  branch: string | null;
  bare: boolean;
  locked: boolean;
  prunable: boolean;
}

export interface ConflictFile {
  base: string | null;
  ours: string | null;
  theirs: string | null;
  merged: string | null;
  binary: boolean;
}

export type Resolution = { kind: "text"; content: string } | { kind: "ours" } | { kind: "theirs" } | { kind: "delete" };

export type BlobSource = { kind: "commit"; hash: string } | { kind: "index" } | { kind: "worktree" };

export interface ReflogEntry {
  hash: string;
  selector: string;
  subject: string;
  time: number;
}

export type Undo =
  | { kind: "checkout"; description: string; to: string }
  | { kind: "reset"; description: string; branch: string; target: string; soft: boolean };

export interface Identity {
  name: string | null;
  email: string | null;
}

export interface LogFilter {
  solo: string[];
  hidden: string[];
}

export type FlowKind = "feature" | "release" | "hotfix";
export interface Flow {
  initialized: boolean;
  main: string;
  develop: string;
  feature: string;
  release: string;
  hotfix: string;
}

export interface Lfs {
  installed: boolean;
  patterns: string[];
  files: { path: string; downloaded: boolean }[];
}

export interface SystemInfo {
  os: string;
  distro: string[];
}

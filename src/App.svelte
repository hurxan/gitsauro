<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { listen } from "@tauri-apps/api/event";
  import { api, toGitError } from "./lib/api";
  import { t } from "./lib/i18n";
  import { serial } from "./lib/serial";
  import type {
    Commit, CommitDetail as Detail, DiffSide, FileDiff, FileStatus, GitError, Progress, Refs, Remote, SearchField, Stash, Status,
    Step, Submodule, TodoItem, Worktree, Undo, LogFilter, Flow, Lfs, ReflogEntry,
  } from "./lib/types";
  import { createActions } from "./lib/actions";
  import { ask, dialog, menu, openMenu, progress } from "./lib/ui.svelte";
  import type { HunkAction } from "./components/Diff/DiffView.svelte";
  import Sidebar from "./components/Sidebar/Sidebar.svelte";
  import Dialog from "./components/Dialog.svelte";
  import ContextMenu from "./components/ContextMenu.svelte";
  import ProgressToast from "./components/ProgressToast.svelte";
  import OperationBanner from "./components/OperationBanner.svelte";
  import RebaseEditor from "./components/RebaseEditor/RebaseEditor.svelte";
  import GraphView from "./components/Graph/GraphView.svelte";
  import DiffView from "./components/Diff/DiffView.svelte";
  import FileEditor from "./components/Editor/FileEditor.svelte";
  import GitSetup from "./components/GitSetup.svelte";
  import Settings from "./components/Settings.svelte";
  import CommandPalette, { type Command } from "./components/CommandPalette.svelte";
  import { settings, applySettings, look } from "./lib/settings.svelte";
  import ReflogView from "./components/Reflog/ReflogView.svelte";
  import type { ImageSides } from "./components/Diff/ImageDiff.svelte";
  import MergeEditor from "./components/MergeEditor/MergeEditor.svelte";
  import FileView from "./components/FileView/FileView.svelte";
  import StagingPanel from "./components/Staging/StagingPanel.svelte";
  import CommitDetail from "./components/Detail/CommitDetail.svelte";
  import FileList from "./components/Staging/FileList.svelte";
  import ErrorBanner from "./components/ErrorBanner.svelte";

  const RECENT_KEY = "gitsauro.recent";

  let fatal = $state<GitError | null>(null); // git missing or too old
  let error = $state<GitError | null>(null);
  let repo = $state<string | null>(null);
  /** Saved JSON, or `fallback` when missing or corrupt (a bad value must not blank the app). */
  function stored<T>(key: string, fallback: T): T {
    try {
      return JSON.parse(localStorage.getItem(key) ?? "null") ?? fallback;
    } catch {
      return fallback;
    }
  }
  let recent = $state<string[]>(stored(RECENT_KEY, []));

  const TABS_KEY = "gitsauro.tabs";
  const ACTIVE_KEY = "gitsauro.activeTab";
  let tabs = $state<string[]>(stored(TABS_KEY, []));
  let showSettings = $state(false);
  let showReflog = $state(false);
  let lastAction = $state<Undo | null>(null);
  let graphFilter = $state<LogFilter>({ solo: [], hidden: [] });
  const filtered = $derived(graphFilter.solo.length + graphFilter.hidden.length);

  // Panel widths, adjustable by dragging their inner edges.
  const WIDTHS_KEY = "gitsauro.panels";
  let widths = $state<{ left: number; right: number }>({ left: 220, right: 380, ...stored(WIDTHS_KEY, {}) });
  function resize(e: PointerEvent, side: "left" | "right") {
    e.preventDefault();
    const startX = e.clientX, start = widths[side];
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      const d = (ev.clientX - startX) * (side === "left" ? 1 : -1);
      widths[side] = Math.round(Math.min(side === "left" ? 480 : 760, Math.max(side === "left" ? 150 : 260, start + d)));
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      localStorage.setItem(WIDTHS_KEY, JSON.stringify(widths));
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up, { once: true });
  }
  function resizeKey(e: KeyboardEvent, side: "left" | "right") {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    const grow = (e.key === "ArrowRight") === (side === "left");
    widths[side] = Math.min(side === "left" ? 480 : 760, Math.max(side === "left" ? 150 : 260, widths[side] + (grow ? 20 : -20)));
    localStorage.setItem(WIDTHS_KEY, JSON.stringify(widths));
  }
  let showPalette = $state(false);
  const isMac = navigator.userAgent.includes("Mac");
  const MOD = isMac ? "⌘" : "Ctrl+";

  let status = $state<Status | null>(null);
  let refs = $state<Refs | null>(null);
  let remotes = $state<Remote[]>([]);
  let submodules = $state<Submodule[]>([]);
  let worktrees = $state<Worktree[]>([]);
  /** File shown in the history/blame view. */
  let fileView = $state<{ path: string; rev: string | null; mode: "history" | "blame" } | null>(null);
  let stashes = $state<Stash[]>([]);
  let multi = $state(new Set<string>());
  let rebasePlan = $state<{ base: string; items: TodoItem[] } | null>(null);
  let commits = $state<Commit[]>([]);
  let done = $state(false);
  let gen = 0; // bumps on every graph reload so stale pages are dropped
  let pending: Promise<void> | null = null;

  /** "wip" (working tree) or a commit hash. */
  let view = $state<string>("wip");
  let detail = $state<Detail | null>(null);
  type DiffTarget =
    | { kind: "wip"; file: FileStatus; side: DiffSide }
    | { kind: "commit"; hash: string; file: FileStatus }
    | { kind: "compare"; file: FileStatus };
  /** Two-point comparison shown in the right panel; `to` null means the working tree. */
  let flow = $state<Flow | null>(null);
  /** Working-tree file open in the editor. */
  let editing = $state<string | null>(null);
  let editorDirty = $state(false);
  let lfs = $state<Lfs | null>(null);
  let cmp = $state<{ from: string; to: string | null; files: FileStatus[] } | null>(null);

  async function compare(from: string, to: string | null) {
    const at = repo;
    const files = await attempt(() => api.compare(from, to));
    if (!files || repo !== at) return;
    diffTarget = null;
    diff = null;
    cmp = { from, to, files: files.map((f) => ({ path: f.path, origPath: f.origPath, index: f.status, worktree: ".", kind: "changed" })) };
  }

  async function openCompareDiff(file: FileStatus) {
    if (!cmp) return;
    const c = cmp;
    diffTarget = { kind: "compare", file };
    diff = null;
    const d = await attempt(() => api.compareFileDiff(c.from, c.to, file.path, file.origPath));
    if (cmp === c && diffTarget?.kind === "compare" && diffTarget.file.path === file.path) diff = d ?? null;
  }
  let diffTarget = $state<DiffTarget | null>(null);
  let diff = $state<FileDiff | null>(null);
  let busy = $state(false);

  let query = $state("");
  let field = $state<SearchField>("message");
  let results = $state<string[] | null>(null);
  let hit = $state(0);
  const highlight = $derived(new Set(results ?? []));

  let graph = $state<GraphView>();

  const files = $derived(status?.files ?? []);
  const conflictCount = $derived(files.filter((f) => f.kind === "unmerged").length);
  const headName = $derived(refs?.headBranch ?? "HEAD");

  const actions = createActions({
    refresh: () => refresh(),
    fail: (e) => (error = e),
    remotes: () => remotes,
  });

  function toggleMulti(hash: string) {
    const next = new Set(multi);
    if (next.size === 0 && view !== "wip") next.add(view);
    if (next.has(hash)) next.delete(hash);
    else next.add(hash);
    multi = next;
  }

  async function startRebase(base: string) {
    const items = await actions.rebaseTodo(base);
    if (items?.length) {
      diffTarget = null;
      rebasePlan = { base, items };
    }
  }

  async function runRebase(steps: Step[]) {
    const plan = rebasePlan;
    rebasePlan = null;
    if (plan) await actions.rebaseInteractive(plan.base, steps);
  }

  function commitMenu(c: Commit, e: MouseEvent) {
    const branches = (refs?.refs ?? []).filter((r) => r.target === c.hash && r.kind !== "tag");
    const isHead = c.hash === refs?.head;
    // Several commits picked: only the operations that make sense for many.
    if (multi.size > 1 && multi.has(c.hash)) {
      const picked = commits.filter((x) => multi.has(x.hash)).map((x) => x.hash); // graph order, newest first
      openMenu(e, [
        { label: t.cherryPick(picked.length), action: () => actions.cherryPick(picked).then(() => (multi = new Set())) },
        { label: t.revert(picked.length), action: () => actions.revert(picked).then(() => (multi = new Set())) },
        ...(picked.length === 2 ? [{ label: t.compareTwo, action: () => compare(picked[1], picked[0]) }] : []),
      ]);
      return;
    }
    const branch = refs?.headBranch;
    const prev = view; // the selection before this right-click moves it
    openMenu(e, [
      ...branches
        .filter((b) => b.name !== refs?.headBranch)
        .map((b) => ({
          label: `${t.checkout} ${b.name}`,
          action: () => (b.kind === "local" ? actions.checkout(b.name) : actions.checkoutRemote(b.name)),
        })),
      { label: t.checkoutCommit, action: () => actions.checkoutCommit(c.hash), disabled: isHead },
      { label: t.compareWorktree, action: () => compare(c.hash, null) },
      ...(prev !== "wip" && prev !== c.hash ? [{ label: t.compareSelected, action: () => compare(c.hash, prev) }] : []),
      { label: t.createBranchHere, action: () => actions.newBranch(c.hash) },
      {
        label: t.mergeInto(branches[0]?.name ?? c.hash.slice(0, 7), headName),
        action: () => actions.merge(branches[0]?.name ?? c.hash, branches[0]?.name ?? c.hash.slice(0, 7), headName),
        disabled: isHead,
      },
      { label: t.rebaseOnto(headName, branches[0]?.name ?? c.hash.slice(0, 7)), action: () => actions.rebaseOnto(branches[0]?.name ?? c.hash), disabled: isHead || !branch },
      { label: t.interactiveRebase, action: () => startRebase(c.hash), disabled: isHead || !branch },
      "separator",
      { label: t.cherryPick(1), action: () => actions.cherryPick([c.hash]), disabled: isHead },
      { label: t.revert(1), action: () => actions.revert([c.hash]) },
      { label: `${t.resetTo(headName)} · ${t.resetSoft}`, action: () => actions.reset(c.hash, "soft", headName), disabled: isHead },
      { label: `${t.resetTo(headName)} · ${t.resetMixed}`, action: () => actions.reset(c.hash, "mixed", headName), disabled: isHead },
      { label: `${t.resetTo(headName)} · ${t.resetHard}`, action: () => actions.reset(c.hash, "hard", headName), danger: true },
      "separator",
      { label: t.createTag, action: () => actions.createTag(c.hash) },
      { label: t.copyHash, action: () => actions.copy(c.hash) },
    ]);
  }
  const repoName = $derived(repo?.split(/[\\/]/).pop() ?? "");

  /** Runs a backend call, routing failures to the error banner. */
  async function attempt<T>(fn: () => Promise<T>): Promise<T | undefined> {
    try {
      return await fn();
    } catch (e) {
      error = toGitError(e);
      return undefined;
    }
  }

  /** What each open tab was showing, restored when the user comes back to it. */
  type TabState = { view: string; graphFilter: LogFilter; fileView: typeof fileView; showReflog: boolean; query: string; field: SearchField; diff: DiffTarget | null };
  const tabState = new Map<string, TabState>();

  /** Closes the file editor, asking first when it has unsaved changes; false = the user kept editing. */
  async function leaveEditor(): Promise<boolean> {
    if (editing && editorDirty && !(await ask({ title: t.editUnsaved, message: t.editUnsavedMessage(editing), confirm: t.editDiscard, danger: true }))) return false;
    editing = null;
    editorDirty = false;
    return true;
  }

  async function openRepo(path: string) {
    if (!(await leaveEditor())) return;
    if (repo && tabs.includes(repo)) {
      tabState.set(repo, {
        view, graphFilter, fileView, showReflog, query, field,
        diff: diffTarget,
      });
    }
    const root = await attempt(() => api.openRepo(path));
    if (!root) return;
    repo = root;
    error = null;
    status = null;
    refs = null;
    remotes = [];
    submodules = [];
    worktrees = [];
    graphFilter = { solo: [], hidden: [] };
    showReflog = false;
    lastAction = null;
    fileView = null;
    stashes = [];
    multi = new Set();
    rebasePlan = null;
    commits = [];
    done = false;
    view = "wip";
    detail = null;
    diffTarget = null;
    results = null;
    query = "";
    cmp = null;
    diff = null;
    flow = null;
    lfs = null;
    recent = [root, ...recent.filter((r) => r !== root)].slice(0, 10);
    if (!tabs.includes(root)) tabs = [...tabs, root];
    localStorage.setItem(TABS_KEY, JSON.stringify(tabs));
    localStorage.setItem(RECENT_KEY, JSON.stringify(recent));
    localStorage.setItem(ACTIVE_KEY, root);
    const saved = tabState.get(root);
    if (saved) graphFilter = saved.graphFilter;
    await refresh();
    if (saved && repo === root) await restoreTab(saved);
  }

  async function restoreTab(s: TabState) {
    showReflog = s.showReflog;
    fileView = s.fileView;
    field = s.field;
    query = s.query;
    if (query.trim()) await search();
    if (s.view !== "wip") await selectView(s.view);
    if (s.view !== "wip") graph?.reveal(s.view);
    const d = s.diff;
    if (d?.kind === "wip") {
      const f = files.find((x) => x.path === d.file.path);
      if (f) await openWipDiff(f, d.side);
    } else if (d?.kind === "commit" && detail?.hash === d.hash) {
      await openCommitDiff(d.file);
    }
  }

  async function chooseRepo() {
    const dir = await open({ directory: true, title: t.chooseRepo });
    if (typeof dir === "string") await openRepo(dir);
  }

  /** Reloads status and refs; the graph reloads only when refs or HEAD moved. */
  async function refresh() {
    if (!repo) return;
    // A tab switch can land between call and answer: drop answers for another repo.
    const at = repo;
    const [st, rf, rm, sh] = await Promise.all([attempt(api.status), attempt(api.refs), attempt(api.remotes), attempt(api.stashes)]);
    if (repo !== at) return;
    if (st) status = st;
    if (rm) remotes = rm;
    if (sh) stashes = sh;
    // Rarely change; failures (e.g. a broken .gitmodules) shouldn't block the rest.
    const keep = <T,>(p: Promise<T>, set: (v: T | null) => void) =>
      p.then((v) => repo === at && set(v), () => repo === at && set(null));
    keep(api.submodules(), (s) => (submodules = s ?? []));
    keep(api.worktrees(), (w) => (worktrees = w ?? []));
    keep(api.lastAction(), (u) => (lastAction = u));
    keep(api.gitflowConfig(), (f) => (flow = f));
    keep(api.lfsStatus(), (l) => (lfs = l));
    if (rf && JSON.stringify(rf) !== JSON.stringify(refs)) {
      refs = rf;
      await reloadGraph();
      if (results && query.trim()) await refreshSearch();
    }
    if (diffTarget?.kind === "wip") {
      const { file, side } = diffTarget;
      const still = files.find((f) => f.path === file.path);
      // After staging/unstaging the open file, follow it to the side that still has changes.
      const next = !still ? side
        : side === "staged" && still.index === "." ? (still.kind === "untracked" ? "untracked" : "unstaged")
        : side !== "staged" && still.worktree === "." && still.index !== "." ? "staged"
        : side;
      if (still) await openWipDiff(still, next);
      else diffTarget = null;
    }
  }

  // One history request at a time: a reset reaching the backend before an older page
  // request would let that stale request eat a page of the new walk (a gap in the graph).
  const logPage = serial(api.logPage);

  async function reloadGraph() {
    const my = ++gen;
    const page = await attempt(() => logPage(true, graphFilter));
    if (!page || my !== gen) return;
    commits = page.commits;
    done = page.done;
    pending = null;
  }

  function loadMore(): Promise<void> {
    if (done) return Promise.resolve();
    if (pending) return pending;
    const my = gen;
    let p: Promise<void> | undefined = undefined;
    p = (async () => {
      const page = await attempt(() => logPage(false));
      if (my === gen) {
        if (page) {
          commits = commits.concat(page.commits);
          done = page.done;
        } else done = true; // stop retrying after an error
      }
      // Always release, even when a reload superseded this page, or paging would stall for good.
      if (pending === p) pending = null;
    })();
    pending = p;
    return p;
  }

  async function selectView(id: string) {
    view = id;
    cmp = null;
    multi = new Set();
    diffTarget = null;
    if (id === "wip") return;
    const d = await attempt(() => api.commitDetail(id));
    if (d && view === id) detail = d;
  }

  async function openWipDiff(file: FileStatus, side: DiffSide) {
    diffTarget = { kind: "wip", file, side };
    if (file.kind === "unmerged") {
      diff = null;
      return;
    }
    const at = repo;
    const d = await attempt(() => api.diffFile(file.path, side === "staged" ? file.origPath : null, side));
    if (repo === at && diffTarget?.kind === "wip" && diffTarget.file.path === file.path && diffTarget.side === side) diff = d ?? null;
  }

  async function openCommitDiff(file: FileStatus) {
    if (!detail) return;
    const hash = detail.hash;
    diffTarget = { kind: "commit", hash, file };
    diff = null;
    const d = await attempt(() => api.commitFileDiff(hash, file.path, file.origPath));
    if (diffTarget?.kind === "commit" && diffTarget.hash === hash && diffTarget.file.path === file.path) diff = d ?? null;
  }

  async function run(fn: () => Promise<unknown>) {
    busy = true;
    const ok = (await attempt(async () => (await fn(), true))) ?? false;
    busy = false;
    await refresh();
    return ok;
  }

  // A staged rename needs its source path unstaged too, or the deletion half stays in the index.
  const pathsOf = (fs: FileStatus[]) => fs.flatMap((f) => (f.origPath ? [f.path, f.origPath] : [f.path]));
  const stage = (fs: FileStatus[]) => run(() => api.stage(fs.map((f) => f.path)));
  const unstage = (fs: FileStatus[]) => run(() => api.unstage(pathsOf(fs)));
  async function commit(message: string, amend: boolean) {
    // Without an identity git refuses to commit; ask once instead of showing its error.
    const id = await attempt(api.identity);
    if (id && (!id.name || !id.email)) {
      const r = await ask({
        title: t.identityTitle,
        message: t.identityMessage,
        input: { label: t.identityName, value: id.name ?? "" },
        input2: { label: t.identityEmail, value: id.email ?? "", placeholder: t.emailPlaceholder },
        check: { label: t.identityGlobal, value: true },
        confirm: t.continue,
      });
      if (!r || !(await run(() => api.setIdentity(r.value, r.value2, r.checked)))) return false;
      actions.rememberProfile(r.value.trim(), r.value2.trim());
    }
    return run(() => api.commit(message, amend));
  }

  async function undoLast() {
    const u = lastAction;
    if (!u) return;
    const message =
      u.kind === "checkout" ? t.undoConfirmCheckout(u.to)
      : u.soft ? t.undoConfirmSoft(u.branch, u.target.slice(0, 7))
      : t.undoConfirmKeep(u.branch, u.target.slice(0, 7));
    if (await ask({ title: t.undoTitle(u.description), message, confirm: t.undoConfirm })) await run(() => api.undo(u));
  }

  function setFilter(action: "hide" | "show" | "solo", ref: string) {
    const hidden = graphFilter.hidden.filter((r) => r !== ref);
    graphFilter = action === "solo" ? { solo: [ref], hidden: [] } : { solo: [], hidden: action === "hide" ? [...hidden, ref] : hidden };
    reloadGraph();
  }

  function clearFilter() {
    graphFilter = { solo: [], hidden: [] };
    reloadGraph();
  }

  function reflogMenu(e: MouseEvent, r: ReflogEntry) {
    openMenu(e, [
      { label: t.checkoutCommit, action: () => actions.checkoutCommit(r.hash) },
      { label: t.createBranchHere, action: () => actions.newBranch(r.hash) },
      { label: t.copy + " hash", action: () => actions.copy(r.hash) },
      "separator",
      { label: t.resetHardHere, action: () => actions.reset(r.hash, "hard", headName), danger: true, disabled: !refs?.headBranch },
    ]);
  }

  /** Both versions of the binary file on screen, for image previews. */
  const imageSides = $derived.by((): ImageSides | null => {
    const d = diffTarget;
    if (!d) return null;
    const f = d.file;
    const oldPath = f.origPath ?? f.path;
    if (d.kind === "commit") {
      const parent = detail?.hash === d.hash ? detail.parents[0] : undefined;
      return {
        old: parent && f.index !== "A" ? { path: oldPath, source: { kind: "commit", hash: parent } } : null,
        new: f.index !== "D" ? { path: f.path, source: { kind: "commit", hash: d.hash } } : null,
      };
    }
    if (d.kind === "compare") return null; // shortcut: no image preview in comparisons, add if asked
    if (d.side === "untracked") return { old: null, new: { path: f.path, source: { kind: "worktree" } } };
    if (d.side === "staged") {
      const head = status?.branch.oid;
      return {
        old: head && f.index !== "A" ? { path: oldPath, source: { kind: "commit", hash: head } } : null,
        new: f.index !== "D" ? { path: f.path, source: { kind: "index" } } : null,
      };
    }
    return {
      old: { path: f.path, source: { kind: "index" } },
      new: f.worktree !== "D" ? { path: f.path, source: { kind: "worktree" } } : null,
    };
  });
  const loadHeadMessage = async () => (await attempt(api.headMessage)) ?? null;

  async function discardFiles(fs: FileStatus[]) {
    const untracked = fs.filter((f) => f.kind === "untracked").map((f) => f.path);
    const tracked = fs.filter((f) => f.kind !== "untracked").map((f) => f.path);
    const label = fs.length === 1 ? fs[0].path : t.nFiles(fs.length);
    const msg = untracked.length && !tracked.length ? t.confirmDeleteFile(label) : t.confirmDiscard(label);
    if (!(await ask({ title: t.discard, message: msg, confirm: t.discard, danger: true }))) return;
    await run(async () => {
      if (tracked.length) await api.discard(tracked);
      if (untracked.length) await api.deleteUntracked(untracked);
    });
  }

  function fileViewItems(path: string, rev: string | null) {
    return [
      { label: t.fileHistory, action: () => (fileView = { path, rev, mode: "history" }) },
      { label: t.blame, action: () => (fileView = { path, rev, mode: "blame" }) },
    ];
  }

  function commitFileMenu(f: FileStatus, e: MouseEvent) {
    if (!detail) return;
    openMenu(e, [...fileViewItems(f.path, detail.hash), "separator", { label: t.copyPath, action: () => actions.copy(f.path) }]);
  }

  function fileMenu(f: FileStatus, isStaged: boolean, e: MouseEvent) {
    openMenu(e, [
      isStaged ? { label: t.unstage, action: () => unstage([f]) } : { label: t.stage, action: () => stage([f]) },
      ...(!isStaged && f.worktree !== "."
        ? [{ label: f.kind === "untracked" ? t.deleteFile : t.discardFile, action: () => discardFiles([f]), danger: true }]
        : []),
      ...(f.worktree !== "D" ? [{ label: t.editFile, action: () => (editing = f.path) }] : []),
      ...(f.kind !== "untracked" ? [{ label: t.stashFile, action: () => actions.stash(pathsOf([f])) }] : []),
      ...(f.kind !== "untracked" ? ["separator" as const, ...fileViewItems(f.path, null)] : []),
      "separator",
      { label: t.copyPath, action: () => actions.copy(f.path) },
    ]);
  }

  /** Hunk/line buttons for the working-tree diff on screen. */
  const hunkActions = $derived.by((): HunkAction[] => {
    if (diffTarget?.kind !== "wip") return [];
    const f = diffTarget.file;
    if (f.kind !== "changed" || diffTarget.side === "untracked") return [];
    if (diffTarget.side === "staged") return [{ id: "unstage", label: t.unstageHunk, linesLabel: t.unstageLines }];
    return [
      { id: "stage", label: t.stageHunk, linesLabel: t.stageLines },
      { id: "discard", label: t.discardHunk, linesLabel: t.discardLines, danger: true },
    ];
  });

  async function applyHunk(action: HunkAction["id"], hunk: number, header: string, lines: number[] | null) {
    if (diffTarget?.kind !== "wip") return;
    const path = diffTarget.file.path;
    if (action === "discard" && !(await ask({ title: t.discard, message: t.confirmDiscardHunk, confirm: t.discard, danger: true }))) return;
    await run(() => api.applySelection(path, action, hunk, header, lines));
  }

  async function newRepo() {
    const dir = await open({ directory: true, title: t.chooseNewRepo });
    if (typeof dir !== "string") return;
    const root = await attempt(() => api.initRepo(dir));
    if (root) await openRepo(root);
  }

  async function cloneRepo() {
    const first = await ask({ title: t.cloneRepo, input: { label: t.cloneUrl, placeholder: t.clonePlaceholder }, confirm: t.continue });
    if (!first) return;
    const parent = await open({ directory: true, title: t.chooseCloneParent });
    if (typeof parent !== "string") return;
    const suggested = (await attempt(() => api.cloneName(first.value))) ?? "";
    const second = await ask({ title: t.cloneRepo, message: `${parent}`, input: { label: t.cloneFolder, value: suggested }, confirm: t.clone });
    if (!second) return;
    progress.op = "clone";
    progress.line = "";
    progress.percent = null;
    try {
      const root = await api.cloneRepo(first.value, parent, second.value);
      progress.op = null;
      await openRepo(root);
    } catch (e) {
      const err = toGitError(e);
      if (err.kind !== "cancelled") error = err;
    } finally {
      progress.op = null;
    }
  }

  async function search() {
    const q = query.trim();
    if (!q) return clearSearch();
    const at = repo;
    const r = await attempt(() => api.search(field, q));
    // Drop answers for text the user has changed since.
    if (!r || repo !== at || query.trim() !== q) return;
    results = r;
    hit = 0;
    if (r.length) await goto(0);
  }

  /** Re-runs the open search after history changed, keeping the current hit when possible. */
  async function refreshSearch() {
    const at = repo, q = query.trim(), cur = results?.[hit];
    const r = await attempt(() => api.search(field, q));
    if (!r || repo !== at || query.trim() !== q || !results) return;
    results = r;
    hit = Math.max(0, cur ? r.indexOf(cur) : 0);
  }

  /** Selects search result `i`, loading history pages until it is in the list. */
  async function goto(i: number) {
    if (!results?.length) return;
    hit = (i + results.length) % results.length;
    await gotoCommit(results[hit]);
  }

  /** Selects a commit, loading history pages until it is in the list, and scrolls to it. */
  async function gotoCommit(hash: string) {
    const at = repo;
    while (!commits.some((c) => c.hash === hash) && !done && repo === at) await loadMore();
    if (repo !== at) return;
    await selectView(hash);
    requestAnimationFrame(() => graph?.reveal(hash));
  }

  function clearSearch() {
    results = null;
    query = "";
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      if (results && query.trim()) goto(hit + (e.shiftKey ? -1 : 1));
      else search();
    } else if (e.key === "Escape") clearSearch();
  }

  const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

  async function closeTab(path: string) {
    if (path === repo && !(await leaveEditor())) return;
    tabState.delete(path);
    const i = tabs.indexOf(path);
    tabs = tabs.filter((p) => p !== path);
    localStorage.setItem(TABS_KEY, JSON.stringify(tabs));
    if (path !== repo) return;
    const next = tabs[Math.min(i, tabs.length - 1)];
    if (next) openRepo(next);
    else repo = null;
  }

  function cycleTab(delta: number) {
    if (tabs.length < 2 || !repo) return;
    const i = tabs.indexOf(repo);
    openRepo(tabs[(i + delta + tabs.length) % tabs.length]);
  }

  function toggleTheme() {
    settings.theme = look.dark ? "light" : "dark";
    applySettings();
  }

  const searchInput = () => document.querySelector<HTMLInputElement>(".search input");

  /** Everything the palette offers; shortcuts listed here are handled in onWindowKey. */
  const commands = $derived.by((): Command[] => {
    const inRepo = !!repo;
    const busyNet = !!progress.op;
    const list: Command[] = [
      { label: t.openRepo, keys: `${MOD}O`, run: chooseRepo },
      { label: t.newTab, keys: `${MOD}T`, run: chooseRepo },
      { label: t.newRepo, hint: "git init", run: newRepo },
      { label: t.cloneRepo, hint: "git clone", run: cloneRepo },
      { label: t.settings, keys: `${MOD},`, run: () => (showSettings = true) },
      { label: t.toggleTheme, run: toggleTheme },
      ...(["feature", "release", "hotfix"] as const).map((k) => ({ label: t.flowStart[k], hint: "git-flow", run: () => actions.flowStart(k), disabled: !inRepo })),
      { label: t.lfsTrack, hint: "git lfs track", run: () => actions.lfsTrack(), disabled: !inRepo || !lfs?.installed },
      { label: t.lfsPull, hint: "git lfs pull", run: () => actions.lfsPull(), disabled: !inRepo || !lfs?.installed || busyNet },
      { label: t.identityProfiles, hint: "git config user.*", run: () => actions.chooseIdentity(), disabled: !inRepo },
      { label: t.refresh, keys: `${MOD}R`, run: refresh, disabled: !inRepo },
      { label: t.fetch, hint: "git fetch", keys: `${MOD}⇧F`, run: () => actions.fetch(), disabled: !inRepo || busyNet },
      { label: t.pull, hint: "git pull", keys: `${MOD}⇧L`, run: () => actions.pull(), disabled: !inRepo || busyNet },
      { label: t.pullRebase, hint: "git pull --rebase", run: () => actions.pull("rebase"), disabled: !inRepo || busyNet },
      { label: t.push, hint: "git push", keys: `${MOD}⇧P`, run: () => actions.push(), disabled: !inRepo || busyNet || !refs?.headBranch },
      { label: t.forcePush, run: () => actions.push(true), disabled: !inRepo || busyNet || !refs?.headBranch },
      { label: t.newBranch, hint: "git branch", keys: `${MOD}B`, run: () => actions.newBranch(null), disabled: !status?.branch.oid },
      { label: t.stash, hint: "git stash", run: () => actions.stash(), disabled: !files.length || !status?.branch.oid },
      { label: t.popStash, hint: "git stash pop", run: () => stashes[0] && actions.stashPop(stashes[0]), disabled: !stashes.length },
      { label: t.undo, hint: lastAction?.description, keys: `${MOD}Z`, run: undoLast, disabled: !lastAction },
      { label: t.reflog, hint: "git reflog", run: () => (showReflog = true), disabled: !inRepo },
      { label: t.showAllBranches, run: clearFilter, disabled: !filtered },
      { label: t.goToWip, keys: `${MOD}0`, run: () => selectView("wip"), disabled: !inRepo },
      { label: t.focusSearch, keys: `${MOD}F`, run: () => searchInput()?.focus(), disabled: !inRepo },
      { label: t.addWorktree.replace("…", ""), hint: "git worktree add", run: () => actions.addWorktree((refs?.refs ?? []).filter((r) => r.kind === "local").map((r) => r.name)), disabled: !inRepo },
      { label: t.updateSubmodules, hint: "git submodule update", run: () => actions.updateSubmodules(), disabled: !submodules.length || busyNet },
      { label: t.closeTab, keys: `${MOD}W`, run: () => repo && closeTab(repo), disabled: !inRepo },
      { label: t.nextTab, keys: "Ctrl+Tab", run: () => cycleTab(1), disabled: tabs.length < 2 },
      { label: t.prevTab, keys: "Ctrl+⇧Tab", run: () => cycleTab(-1), disabled: tabs.length < 2 },
    ];
    if (status?.operation) {
      for (const a of ["continue", "skip", "abort"] as const) list.push({ label: `${t[a]} (${status.operation})`, run: () => actions.control(a, status!.operation!) });
    }
    for (const r of refs?.refs ?? []) {
      if (r.kind === "local" && r.name !== refs?.headBranch) list.push({ label: t.checkoutCmd(r.name), hint: "git switch", run: () => actions.checkout(r.name) });
    }
    tabs.forEach((p, i) => p !== repo && list.push({ label: t.switchTab(baseName(p)), hint: p, keys: i < 9 ? `${MOD}${i + 1}` : undefined, run: () => openRepo(p) }));
    for (const p of recent) if (!tabs.includes(p)) list.push({ label: t.openRecentCmd(baseName(p)), hint: p, run: () => openRepo(p) });
    return list;
  });

  function onWindowKey(e: KeyboardEvent) {
    const mod = isMac ? e.metaKey : e.ctrlKey;
    // A modal owns the keyboard: shortcuts underneath would act behind the user's back.
    if (dialog.req || showSettings) return;
    // The palette owns the keyboard too, except Cmd/Ctrl+K which closes it.
    if (showPalette && !(mod && e.key.toLowerCase() === "k")) return;
    // While typing, keys belong to the field: only the palette and zoom stay global.
    const el = e.target;
    const inField = el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement || (el instanceof HTMLElement && el.isContentEditable);
    if (inField && !(mod && !e.altKey && ["k", "=", "+", "-"].includes(e.key.toLowerCase()))) return;
    if (e.ctrlKey && e.key === "Tab") {
      e.preventDefault();
      cycleTab(e.shiftKey ? -1 : 1);
      return;
    }
    if (mod && !e.altKey) {
      const k = e.key.toLowerCase();
      // Zoom: "=" is the unshifted "+" key on most layouts.
      const zoom = k === "=" || k === "+" ? 1 : k === "-" ? -1 : 0;
      if (zoom) {
        e.preventDefault();
        settings.fontSize = Math.min(20, Math.max(10, (settings.fontSize || 13) + zoom));
        applySettings();
        return;
      }
      const byKey: Record<string, () => void> = e.shiftKey
        ? { f: () => repo && actions.fetch(), l: () => repo && actions.pull(), p: () => repo && refs?.headBranch && actions.push() }
        : {
            k: () => (showPalette = !showPalette),
            ",": () => (showSettings = true),
            o: chooseRepo,
            t: chooseRepo,
            w: () => repo && closeTab(repo),
            r: refresh,
            b: () => status?.branch.oid && actions.newBranch(null),
            f: () => searchInput()?.focus(),
            "0": () => repo && selectView("wip"),
          };
      if (k === "z" && !e.shiftKey && lastAction) {
        e.preventDefault();
        undoLast();
        return;
      }
      const tabN = !e.shiftKey && /^[1-9]$/.test(k) ? tabs[Number(k) - 1] : undefined;
      if (tabN) {
        e.preventDefault();
        if (tabN !== repo) openRepo(tabN);
        return;
      }
      const fn = byKey[k];
      if (fn && !(progress.op && e.shiftKey)) {
        e.preventDefault();
        fn();
        return;
      }
    }

    if (e.key === "Escape" && diffTarget) {
      diffTarget = null;
    }
  }

  /** Reopens the tabs of the last session, starting from the one that was active. */
  function restoreSession() {
    const last = localStorage.getItem(ACTIVE_KEY);
    const start = last && tabs.includes(last) ? last : tabs[0];
    if (start) openRepo(start).then(() => {
      if (repo !== start) closeTab(start); // moved or deleted since last time
    });
  }

  onMount(() => {
    applySettings();
    api.setTimeouts(settings.timeoutLocal || 300, settings.timeoutNetwork || 300).catch(() => {});
    // A custom git path must be in place before the version check.
    const gitReady = settings.gitPath ? api.setGitPath(settings.gitPath).catch(() => undefined) : Promise.resolve();
    gitReady.then(() => attempt(api.gitVersion)).then((v) => {
      if (v === undefined) {
        fatal = error;
        error = null;
        return;
      }
      restoreSession();
    });
    const onFocus = () => refresh(); // the watcher misses changes in a linked worktree's git dir
    window.addEventListener("focus", onFocus);
    const unlisten = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "drop" && e.payload.paths.length > 0) openRepo(e.payload.paths[0]);
    });
    const unlistenProgress = listen<Progress>("git-progress", (e) => {
      progress.line = e.payload.line;
      if (e.payload.percent !== null) progress.percent = e.payload.percent;
    });
    const unlistenChanged = listen("repo-changed", () => refresh());
    const unlistenAskpass = listen<{ id: number; prompt: string }>("askpass", async (e) => {
      const p = e.payload.prompt;
      const secret = /password|passphrase|token|pin/i.test(p);
      const r = await ask({ title: t.askpassTitle, message: p, input: { label: t.askpassAnswer, secret }, confirm: t.continue });
      api.askpassReply(e.payload.id, r ? r.value : null);
    });
    return () => {
      unlistenChanged.then((f) => f());
      unlistenAskpass.then((f) => f());
      window.removeEventListener("focus", onFocus);
      unlisten.then((f) => f());
      unlistenProgress.then((f) => f());
    };
  });
</script>

<svelte:window onkeydown={onWindowKey} />

{#if dialog.req}{#key dialog.req}<Dialog />{/key}{/if}
{#if menu.items.length}<ContextMenu />{/if}
{#if progress.op}<ProgressToast />{/if}
{#if showSettings}<Settings onclose={() => (showSettings = false)} />{/if}
{#if showPalette}<CommandPalette {commands} onclose={() => (showPalette = false)} />{/if}

{#if fatal}
  <GitSetup error={fatal} onready={() => { fatal = null; restoreSession(); }} />
{:else if !repo}
  <main class="center">
    <h1>{t.appName}</h1>
    <button class="primary big" onclick={chooseRepo}>{t.openRepo}</button>
    <div class="row-btns">
      <button onclick={newRepo}>{t.newRepo}</button>
      <button onclick={cloneRepo}>{t.cloneRepo}</button>
    </div>
    <p class="hint">{t.openRepoHint}</p>
    {#if error}<ErrorBanner {error} onclose={() => (error = null)} />{/if}
    {#if recent.length}
      <section class="recent">
        <h2>{t.recent}</h2>
        <ul>
          {#each recent as r}
            <li><button class="ghost" onclick={() => openRepo(r)}><strong>{r.split(/[\\/]/).pop()}</strong> <span class="mono">{r}</span></button></li>
          {/each}
        </ul>
      </section>
    {/if}
  </main>
{:else}
  <div class="app" style:--left-w="{widths.left}px" style:--right-w="{widths.right}px">
    {#if tabs.length}
      <div class="tabs" role="tablist">
        {#each tabs as p, i (p)}
          <div class="tab" class:on={p === repo} role="tab" aria-selected={p === repo} title={p}>
            <button class="tab-name" onclick={() => p !== repo && openRepo(p)} onauxclick={(e) => e.button === 1 && closeTab(p)}>
              {baseName(p)}{#if i < 9}<kbd>{MOD}{i + 1}</kbd>{/if}
            </button>
            <button class="tab-x" onclick={() => closeTab(p)} aria-label="{t.closeTab} {baseName(p)}">✕</button>
          </div>
        {/each}
        <button class="ghost tab-add" onclick={chooseRepo} title={t.newTab} aria-label={t.newTab}>+</button>
      </div>
    {/if}
    <header class="bar">
      <button class="ghost repo" onclick={chooseRepo} title={t.openRepo}><strong>{repoName}</strong></button>
      {#if status}
        <span class="branch mono">
          <span class="branch-name">{status.branch.head ?? t.detached}</span>
          {#if !status.branch.oid}<em>· {t.noCommits}</em>{/if}
          {#if status.branch.ahead}<span title={t.aheadTitle}>↑{status.branch.ahead}</span>{/if}
          {#if status.branch.behind}<span title={t.behindTitle}>↓{status.branch.behind}</span>{/if}
        </span>
      {/if}
      <div class="toolbar">
        <button class="tool" aria-label={t.fetch} onclick={() => actions.fetch()} disabled={!!progress.op} title="git fetch --all --prune">⤓<span class="lbl"> {t.fetch}</span></button>
        <button class="tool" aria-label={t.pull} onclick={() => actions.pull()} disabled={!!progress.op}
          oncontextmenu={(e) => openMenu(e, [
            { label: t.pullConfig, action: () => actions.pull("config") },
            { label: t.pullMerge, action: () => actions.pull("merge") },
            { label: t.pullRebase, action: () => actions.pull("rebase") },
          ])} title={t.pullConfig}>↓<span class="lbl"> {t.pull}</span>{#if status?.branch.behind}<span class="badge">{status.branch.behind}</span>{/if}</button>
        <button class="tool" aria-label={t.push} title={t.push} onclick={() => actions.push()} disabled={!!progress.op || !refs?.headBranch}
          oncontextmenu={(e) => openMenu(e, [
            { label: t.push, action: () => actions.push() },
            { label: t.forcePush, action: () => actions.push(true), danger: true },
          ])}>↑<span class="lbl"> {t.push}</span>{#if status?.branch.ahead}<span class="badge">{status.branch.ahead}</span>{/if}</button>
        <button class="tool" onclick={undoLast} disabled={!lastAction} title={lastAction ? t.undoTitle(lastAction.description) : t.undoNothing}>↶<span class="lbl"> {t.undo}</span></button>
        <button class="tool" aria-label={t.newBranch} title={t.newBranch} onclick={() => actions.newBranch(null)} disabled={!status?.branch.oid}>⎇<span class="lbl"> {t.newBranch}</span></button>
        <button class="tool" aria-label={t.stash} title={t.stash} onclick={() => actions.stash()} disabled={!files.length || !status?.branch.oid}>≡<span class="lbl"> {t.stash}</span></button>
        <button class="tool" aria-label={t.popStash} title={t.popStash} onclick={() => stashes[0] && actions.stashPop(stashes[0])} disabled={!stashes.length}>⇡<span class="lbl"> {t.popStash}</span></button>
      </div>
      <span class="spacer"></span>
      <div class="search" role="search">
        <select bind:value={field} aria-label={t.search} onchange={() => query.trim() && search()}>
          {#each Object.entries(t.searchFields) as [k, label]}<option value={k}>{label}</option>{/each}
        </select>
        <input type="search" bind:value={query} oninput={() => (results = null)} placeholder={t.searchPlaceholder} aria-label={t.searchPlaceholder} onkeydown={onSearchKey} spellcheck="false" />
        {#if results}
          <span class="count">{results.length ? `${hit + 1}/${results.length}` : t.noResults}</span>
          <button class="ghost" onclick={() => goto(hit - 1)} disabled={!results.length} aria-label={t.prev}>↑</button>
          <button class="ghost" onclick={() => goto(hit + 1)} disabled={!results.length} aria-label={t.next}>↓</button>
          <button class="ghost" onclick={clearSearch} aria-label={t.close}>✕</button>
        {/if}
      </div>
      <button class="ghost icon" onclick={refresh} title={t.refresh} aria-label={t.refresh}>⟳</button>
      <button class="ghost icon" onclick={() => (showPalette = true)} title="{t.commandPalette} ({MOD}K)" aria-label={t.commandPalette}>⌘</button>
      <button class="ghost icon" onclick={() => (showSettings = true)} title="{t.settings} ({MOD},)" aria-label={t.settings}>⚙</button>
    </header>

    <aside class="left">
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div class="splitter right-edge" role="separator" aria-orientation="vertical" aria-label={t.resizeSidebar} tabindex="0"
        onpointerdown={(e) => resize(e, "left")} onkeydown={(e) => resizeKey(e, "left")}></div>
      <Sidebar {refs} {flow} {lfs} {remotes} {stashes} {actions} onreveal={gotoCommit} onselectstash={selectView} {submodules} {worktrees} hidden={graphFilter.hidden} onfilter={setFilter}
        onopenrepo={(p) => openRepo(/^([A-Za-z]:)?[\\/]/.test(p) ? p : `${repo}/${p}`)} />
    </aside>

    <main class="center-pane">
      {#if status?.operation}<OperationBanner operation={status.operation} conflicts={conflictCount} {actions} />{/if}
      {#if error}<div class="err"><ErrorBanner {error} onclose={() => (error = null)} /></div>{/if}
      {#if rebasePlan}
        <RebaseEditor branch={headName} items={rebasePlan.items} onstart={runRebase} oncancel={() => (rebasePlan = null)} />
      {:else if showReflog}
        <ReflogView onclose={() => (showReflog = false)} oncontext={reflogMenu} onerror={(e) => (error = e)}
          onselect={(h) => selectView(h)} />
      {:else if editing}
        <FileEditor path={editing} bind:dirty={editorDirty} onclose={() => { editing = null; refresh(); }} onerror={(e) => (error = e)} />
      {:else if fileView}
        <FileView path={fileView.path} rev={fileView.rev} bind:mode={fileView.mode} onclose={() => (fileView = null)}
          onselectcommit={(h) => { fileView = null; gotoCommit(h); }} onerror={(e) => (error = e)} />
      {:else if diffTarget?.kind === "wip" && diffTarget.file.kind === "unmerged"}
        <MergeEditor path={diffTarget.file.path} onclose={() => (diffTarget = null)} onerror={(e) => (error = e)}
          onresolved={() => { diffTarget = null; refresh(); }} />
      {:else if diffTarget}
        <DiffView path={diffTarget.file.path} {diff} conflict={diffTarget.file.kind === "unmerged"} onclose={() => (diffTarget = null)}
          onedit={diffTarget.kind === "wip" && diffTarget.file.worktree !== "D" ? () => (editing = diffTarget!.file.path) : undefined}
          {hunkActions} onapply={applyHunk} image={imageSides} />
      {:else}
        {#if filtered}
          <div class="filterbar">
            <span>{t.graphFiltered(filtered)}: {[...graphFilter.solo.map((r) => "◎ " + r.replace(/^refs\/(heads|remotes|tags)\//, "")), ...graphFilter.hidden.map((r) => "⊘ " + r.replace(/^refs\/(heads|remotes|tags)\//, ""))].join(", ")}</span>
            <button class="ghost" onclick={clearFilter}>{t.showAllBranches}</button>
          </div>
        {/if}
        <GraphView bind:this={graph} {commits} {refs} wipCount={files.length} selected={view} {highlight} {done}
          onselect={selectView} onneedmore={loadMore} oncontext={commitMenu} {multi} onmulti={toggleMulti} />
      {/if}
    </main>

    <aside class="right">
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div class="splitter left-edge" role="separator" aria-orientation="vertical" aria-label={t.resizeDetails} tabindex="0"
        onpointerdown={(e) => resize(e, "right")} onkeydown={(e) => resizeKey(e, "right")}></div>
      {#if cmp}
        <div class="compare">
          <div class="cmp-head">
            <strong>{t.comparison}</strong>
            <span class="mono">{cmp.from.slice(0, 7)} → {cmp.to ? cmp.to.slice(0, 7) : t.worktree}</span>
            <button class="ghost" onclick={() => { cmp = null; diffTarget = null; diff = null; }} aria-label={t.close}>✕</button>
          </div>
          {#if cmp.files.length}
            <FileList title={t.filesChanged} files={cmp.files} code={(f) => f.index} selected={diffTarget?.kind === "compare" ? diffTarget.file.path : null} onselect={openCompareDiff} />
          {:else}
            <p class="loading">{t.noDifferences}</p>
          {/if}
        </div>
      {:else if view === "wip"}
        {#key repo}<StagingPanel {files} {busy} canAmend={!!status?.branch.oid} {loadHeadMessage}
          selected={diffTarget?.kind === "wip" ? { path: diffTarget.file.path, side: diffTarget.side } : null}
          onselect={openWipDiff} onstage={stage} onunstage={unstage} oncommit={commit} oncontext={fileMenu} onidentity={() => actions.chooseIdentity()} />{/key}
      {:else if detail && detail.hash === view}
        <CommitDetail {detail} selectedFile={diffTarget?.kind === "commit" ? diffTarget.file.path : null}
          onselectfile={openCommitDiff} onselectcommit={gotoCommit} onfilecontext={commitFileMenu} />
      {:else}
        <p class="loading">{t.loading}</p>
      {/if}
    </aside>
  </div>
{/if}

<style>
  .center { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: 24px; }
  h1 { margin: 0 0 8px; font-size: 28px; letter-spacing: -0.02em; }
  .big { font-size: 15px; padding: 8px 20px; }
  .hint { color: var(--fg-2); margin: 0; }
  .row-btns { display: flex; gap: 8px; }
  .recent { width: min(560px, 100%); margin-top: 16px; }
  .recent h2 { font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--fg-2); }
  .recent ul { list-style: none; padding: 0; margin: 0; }
  .recent button { width: 100%; text-align: left; display: flex; gap: 8px; align-items: baseline; overflow: hidden; }
  .recent .mono { color: var(--fg-2); font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .app { height: 100%; display: grid; grid-template: "tabs tabs tabs" auto "bar bar bar" auto "left center right" 1fr / var(--left-w, 220px) 1fr var(--right-w, 380px); }
  .splitter { position: absolute; top: 0; bottom: 0; width: 6px; cursor: col-resize; z-index: 5; }
  .splitter:hover, .splitter:focus-visible { background: var(--accent); opacity: 0.4; outline: none; }
  .right-edge { right: 0; }
  .left-edge { left: 0; }
  .filterbar { display: flex; align-items: center; gap: 10px; padding: 4px 12px; font-size: 12px; background: var(--selected); border-bottom: 1px solid var(--border); }
  .filterbar span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tabs { grid-area: tabs; display: flex; align-items: stretch; gap: 1px; background: var(--bg-3); border-bottom: 1px solid var(--border); overflow-x: auto; }
  .tab { display: flex; align-items: center; max-width: 220px; background: var(--bg-3); }
  .tab.on { background: var(--bg-2); box-shadow: inset 0 2px 0 var(--accent); }
  .tab-name { background: none; border: none; border-radius: 0; padding: 5px 4px 5px 12px; font-size: 12px; display: flex; gap: 8px; align-items: center; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .tab.on .tab-name { font-weight: 600; }
  .tab-name kbd { font-family: var(--font-mono); font-size: 10px; color: var(--fg-2); font-weight: 400; }
  .tab-x { background: none; border: none; padding: 2px 8px; font-size: 10px; color: var(--fg-2); opacity: 0; }
  .tab:hover .tab-x, .tab.on .tab-x, .tab-x:focus-visible { opacity: 1; }
  .tab-add { padding: 0 10px; }
  .left { grid-area: left; position: relative; min-height: 0; border-right: 1px solid var(--border); background: var(--bg-2); }
  .toolbar { display: flex; gap: 2px; margin-left: 8px; }
  .tool { background: none; border-color: transparent; display: inline-flex; align-items: center; gap: 4px; padding: 4px 9px; }
  .tool:hover:not(:disabled) { background: var(--hover); border-color: transparent; }
  .badge { background: var(--accent); color: var(--accent-fg); border-radius: 8px; font-size: 10px; padding: 0 5px; line-height: 15px; }
  .bar { grid-area: bar; display: flex; align-items: center; gap: 12px; padding: 6px 10px; border-bottom: 1px solid var(--border); background: var(--bg-2); }
  .repo { font-size: 14px; }
  .branch { color: var(--fg-2); font-size: 12px; display: flex; gap: 8px; align-items: center; }
  .branch-name { color: var(--fg); background: var(--bg-3); padding: 1px 8px; border-radius: 10px; }
  .spacer { flex: 1; }
  .icon { font-size: 17px; line-height: 1; padding: 3px 8px; }
  .search { display: flex; align-items: center; gap: 4px; }
  .search select, .search input {
    font: inherit; color: inherit; background: var(--bg); border: 1px solid var(--border);
    border-radius: var(--radius); padding: 4px 8px; height: 28px;
  }
  .search input { width: 240px; }
  .search input:focus, .search select:focus { border-color: var(--accent); outline: none; }
  .count { color: var(--fg-2); font-size: 12px; min-width: 48px; text-align: center; }
  .center-pane { grid-area: center; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .center-pane > :global(*:last-child) { flex: 1; min-height: 0; }
  .err { flex: none; }
  .right { grid-area: right; position: relative; min-height: 0; border-left: 1px solid var(--border); background: var(--bg-2); overflow: hidden; }
  .loading { color: var(--fg-2); text-align: center; margin-top: 40px; }
  .tool, .branch { white-space: nowrap; }
  /* Narrow windows: icons only (names stay in title/aria-label). */
  @media (max-width: 1440px) { .tool .lbl { display: none; } .tool { min-width: 30px; } }
  .compare { display: flex; flex-direction: column; min-height: 0; overflow: auto; }
  .cmp-head { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--border); }
  .cmp-head .mono { flex: 1; color: var(--muted); }
</style>

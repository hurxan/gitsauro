<script lang="ts">
  import type { DiffSide, FileStatus } from "../../lib/types";
  import { t } from "../../lib/i18n";
  import FileList from "./FileList.svelte";
  import CommitPanel from "../CommitPanel/CommitPanel.svelte";

  let {
    files,
    selected,
    canAmend,
    busy,
    onselect,
    onstage,
    onunstage,
    oncommit,
    onidentity,
    loadHeadMessage,
    oncontext,
  }: {
    files: FileStatus[];
    selected: { path: string; side: DiffSide } | null;
    canAmend: boolean;
    busy: boolean;
    onselect: (f: FileStatus, side: DiffSide) => void;
    onstage: (fs: FileStatus[]) => void;
    onunstage: (fs: FileStatus[]) => void;
    oncommit: (message: string, amend: boolean) => Promise<boolean>;
    onidentity?: () => void;
    loadHeadMessage: () => Promise<string | null>;
    oncontext: (f: FileStatus, staged: boolean, e: MouseEvent) => void;
  } = $props();

  const conflicts = $derived(files.filter((f) => f.kind === "unmerged"));
  const staged = $derived(files.filter((f) => f.kind !== "unmerged" && f.kind !== "untracked" && f.index !== "."));
  const unstaged = $derived(files.filter((f) => f.kind !== "unmerged" && f.worktree !== "."));
  const sideOf = (f: FileStatus): DiffSide => (f.kind === "untracked" ? "untracked" : "unstaged");
  const sel = (staged: boolean) => (selected && (selected.side === "staged") === staged ? selected.path : null);
</script>

<div class="staging">
  <div class="lists">
    {#if conflicts.length}
      <FileList title={t.conflicts} files={conflicts} code={() => "U"} selected={sel(false)}
        actionLabel={t.stage} actionIcon="+" onaction={onstage} onselect={(f) => onselect(f, "unstaged")} />
    {/if}
    <FileList title={t.unstaged} files={unstaged} code={(f) => f.worktree} selected={sel(false)}
      actionLabel={t.stage} actionIcon="+" bulkLabel={t.stageAll} onaction={onstage} onselect={(f) => onselect(f, sideOf(f))} oncontext={(f, e) => oncontext(f, false, e)} />
    <FileList title={t.staged} files={staged} code={(f) => f.index} selected={sel(true)}
      actionLabel={t.unstage} actionIcon="−" bulkLabel={t.unstageAll} onaction={onunstage} onselect={(f) => onselect(f, "staged")} oncontext={(f, e) => oncontext(f, true, e)} />
  </div>
  <CommitPanel stagedCount={staged.length} {canAmend} {busy} {loadHeadMessage} {oncommit} {onidentity} />
</div>

<style>
  .staging { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .lists { flex: 1; overflow-y: auto; min-height: 0; }
</style>

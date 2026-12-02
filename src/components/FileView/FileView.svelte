<script lang="ts">
  import type { Blame, FileCommit, FileDiff } from "../../lib/types";
  import { api, toGitError } from "../../lib/api";
  import { t } from "../../lib/i18n";
  import { relativeTime, fullDate, shortHash, authorColor } from "../../lib/format";
  import DiffView from "../Diff/DiffView.svelte";

  let {
    path,
    rev,
    mode = $bindable(),
    onclose,
    onselectcommit,
    onerror,
  }: {
    path: string;
    /** Commit to blame at; null = working tree. */
    rev: string | null;
    mode: "history" | "blame";
    onclose: () => void;
    onselectcommit: (hash: string) => void;
    onerror: (e: ReturnType<typeof toGitError>) => void;
  } = $props();

  let history = $state<FileCommit[] | null>(null);
  let blame = $state<Blame | null>(null);
  let picked = $state<FileCommit | null>(null);
  let diff = $state<FileDiff | null>(null);

  async function load<T>(fn: () => Promise<T>): Promise<T | null> {
    try {
      return await fn();
    } catch (e) {
      onerror(toGitError(e));
      return null;
    }
  }

  $effect(() => {
    const p = path, r = rev, m = mode;
    // A reply for a path or mode left meanwhile must not land here.
    let stale = false;
    if (m === "history") {
      history = null;
      picked = null;
      load(() => api.fileHistory(p)).then((h) => !stale && (history = h ?? []));
    } else {
      blame = null;
      load(() => api.blame(p, r)).then((b) => !stale && (blame = b));
    }
    return () => (stale = true);
  });

  async function pick(c: FileCommit) {
    picked = c;
    diff = null;
    const d = await load(() => api.commitFileDiff(c.hash, c.path, c.origPath));
    if (picked === c) diff = d;
  }

  /** Index of lines that start a new blame group (show the commit only there). */
  const starts = $derived(blame ? blame.lines.map((l, i) => i === 0 || blame!.lines[i - 1].hash !== l.hash) : []);
  const ZERO = /^0+$/;
</script>

<div class="fv">
  <header>
    <div class="tabs" role="tablist">
      <button role="tab" aria-selected={mode === "history"} class:on={mode === "history"} onclick={() => (mode = "history")}>{t.history}</button>
      <button role="tab" aria-selected={mode === "blame"} class:on={mode === "blame"} onclick={() => (mode = "blame")}>{t.blame}</button>
    </div>
    <span class="path mono" title={path}>{path}{rev && mode === "blame" ? ` @ ${shortHash(rev)}` : ""}</span>
    <button class="ghost" onclick={onclose} aria-label={t.cancel}>✕</button>
  </header>

  {#if mode === "history"}
    {#if history === null}
      <p class="muted">{t.loading}</p>
    {:else if history.length === 0}
      <p class="muted">{t.noHistory}</p>
    {:else}
      <ul class="hist" class:split={picked}>
        {#each history as c (c.hash)}
          <li>
            <button class="row" class:sel={picked?.hash === c.hash} onclick={() => pick(c)} ondblclick={() => onselectcommit(c.hash)}>
              <span class="mono hash">{shortHash(c.hash)}</span>
              <span class="subj">{c.subject}{#if c.origPath}<em> · {t.renamedFrom(c.origPath)}</em>{/if}</span>
              <span class="who">{c.author}</span>
              <span class="when" title={fullDate(c.time)}>{relativeTime(c.time)}</span>
            </button>
          </li>
        {/each}
      </ul>
      {#if picked}
        <div class="diff"><DiffView path={picked.path} {diff} onclose={() => (picked = null)} /></div>
      {/if}
    {/if}
  {:else if blame === null}
    <p class="muted">{t.loading}</p>
  {:else}
    <div class="blame mono">
      {#each blame.lines as l, i (l.line)}
        {@const c = blame.commits[l.hash]}
        <div class="bl" class:start={starts[i]}>
          {#if starts[i]}
            {#if ZERO.test(l.hash)}
              <span class="gut uncommitted">—</span>
            {:else}
              <button class="gut" onclick={() => onselectcommit(l.hash)} title="{c?.summary}&#10;{c?.author} · {c ? fullDate(c.time) : ''}">
                <span class="dot" style:background={authorColor(c?.author ?? "")}></span>
                <span class="ba">{c?.author}</span><span class="bt">{c ? relativeTime(c.time) : ""}</span>
              </button>
            {/if}
          {:else}
            <span class="gut"></span>
          {/if}
          <span class="ln">{l.line}</span>
          <span class="code">{l.text}</span>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .fv { height: 100%; display: flex; flex-direction: column; min-height: 0; }
  header { display: flex; align-items: center; gap: 10px; padding: 6px 10px; border-bottom: 1px solid var(--border); }
  .tabs { display: flex; gap: 2px; background: var(--bg-2); border-radius: var(--radius); padding: 2px; }
  .tabs button { background: none; border: none; padding: 3px 10px; border-radius: 4px; font-size: 12px; }
  .tabs button.on { background: var(--bg); box-shadow: 0 1px 2px rgb(0 0 0 / 0.12); }
  .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--fg-2); }
  .muted { color: var(--fg-2); padding: 16px; }
  .hist { list-style: none; margin: 0; padding: 4px; overflow-y: auto; flex: 1; min-height: 0; }
  .hist.split { flex: 0 0 35%; border-bottom: 1px solid var(--border); }
  .row { width: 100%; display: flex; gap: 10px; align-items: baseline; background: none; border: none; border-radius: 5px; padding: 4px 8px; text-align: left; font-size: 12.5px; }
  .row:hover { background: var(--hover); }
  .row.sel { background: var(--selected, var(--hover)); }
  .hash { color: var(--fg-2); font-size: 11.5px; }
  .subj { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .subj em { color: var(--fg-2); }
  .who, .when { color: var(--fg-2); font-size: 11.5px; white-space: nowrap; }
  .diff { flex: 1; min-height: 0; }
  .blame { flex: 1; overflow: auto; font-size: 12px; line-height: 19px; }
  .bl { display: flex; white-space: pre; }
  .bl.start { border-top: 1px solid var(--border); }
  .gut { flex: none; width: 220px; display: flex; gap: 6px; align-items: center; padding: 0 8px; background: var(--bg-2); border: none; font: inherit; font-size: 11px; color: var(--fg-2); text-align: left; overflow: hidden; }
  button.gut:hover { color: var(--fg); }
  .uncommitted { font-style: italic; }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
  .ba { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .ln { flex: none; width: 48px; text-align: right; padding-right: 10px; color: var(--fg-2); user-select: none; }
  .code { flex: 1; }
</style>

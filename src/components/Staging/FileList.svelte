<script lang="ts">
  import type { FileStatus } from "../../lib/types";
  import { t } from "../../lib/i18n";
  import { treeRows } from "../../lib/tree";
  import { fileListPrefs } from "./prefs.svelte";

  let {
    title,
    files,
    code,
    selected,
    actionLabel,
    actionIcon = "",
    bulkLabel,
    onselect,
    onaction,
    oncontext,
  }: {
    title: string;
    files: FileStatus[];
    /** Which XY column to show for this list. */
    code: (f: FileStatus) => string;
    selected: string | null;
    actionLabel?: string;
    actionIcon?: string;
    bulkLabel?: string;
    onselect: (f: FileStatus) => void;
    onaction?: (files: FileStatus[]) => void;
    oncontext?: (f: FileStatus, e: MouseEvent) => void;
  } = $props();

  let collapsed = $state(new Set<string>());
  const rows = $derived(fileListPrefs.tree ? treeRows(files, (f) => f.path, collapsed) : null);
  function toggleDir(path: string) {
    const next = new Set(collapsed);
    if (!next.delete(path)) next.add(path);
    collapsed = next;
  }

  function split(path: string) {
    const i = path.lastIndexOf("/");
    return { dir: i < 0 ? "" : path.slice(0, i + 1), name: path.slice(i + 1) };
  }
</script>

{#snippet item(f: FileStatus, name: string, dir: string, indent: number)}
  {@const c = code(f)}
  <li role="option" aria-selected={selected === f.path} class:selected={selected === f.path} style:padding-left="{indent}px">
    <button class="row" onclick={() => onselect(f)} oncontextmenu={(e) => oncontext?.(f, e)} title={f.origPath ? `${f.origPath} → ${f.path}` : f.path}>
      <span class="badge s-{c === '?' ? 'N' : c}" title={t.status[c] ?? c}>{c === "?" ? "N" : c}</span>
      <span class="name">{name}</span>
      <span class="dir">{dir}</span>
    </button>
    {#if onaction && actionLabel}
      <button class="ghost act" aria-label="{actionLabel}: {f.path}" title={actionLabel} onclick={() => onaction([f])}>{actionIcon}</button>
    {/if}
  </li>
{/snippet}

<section>
  <header>
    <h2>{title} <span class="count">{files.length}</span></h2>
    <button class="ghost small mode" onclick={() => (fileListPrefs.tree = !fileListPrefs.tree)}
      title={fileListPrefs.tree ? t.listView : t.treeView} aria-label={fileListPrefs.tree ? t.listView : t.treeView}>{fileListPrefs.tree ? "☰" : "⊞"}</button>
    {#if onaction && bulkLabel && files.length > 0}
      <button class="ghost small" onclick={() => onaction(files)}>{bulkLabel}</button>
    {/if}
  </header>
  {#if files.length === 0}
    <p class="empty">{t.noChanges}</p>
  {:else}
    <ul role="listbox" aria-label={title}>
      {#if rows}
        {#each rows as r (r.kind === "dir" ? "d:" + r.path : r.file.path)}
          {#if r.kind === "dir"}
            <li class="dir-row" style:padding-left="{r.depth * 14}px">
              <button class="row" onclick={() => toggleDir(r.path)} aria-expanded={!collapsed.has(r.path)}>
                <span class="chev" class:closed={collapsed.has(r.path)}>▾</span>
                <span class="name">{r.name}</span><span class="dir">{r.files.length}</span>
              </button>
              {#if onaction && actionLabel}
                <button class="ghost act" aria-label="{actionLabel}: {r.path}" title={actionLabel} onclick={() => onaction(r.files)}>{actionIcon}</button>
              {/if}
            </li>
          {:else}
            {@render item(r.file, r.name, "", r.depth * 14 + 14)}
          {/if}
        {/each}
      {:else}
        {#each files as f (f.path)}
          {@const p = split(f.path)}
          {@render item(f, p.name, p.dir, 0)}
        {/each}
      {/if}
    </ul>
  {/if}
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; }
  header { display: flex; align-items: center; justify-content: space-between; padding: 8px 12px 4px; }
  h2 { margin: 0; font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--fg-2); font-weight: 600; }
  .count { background: var(--bg-3); border-radius: 8px; padding: 0 6px; margin-left: 4px; }
  .small { font-size: 11px; padding: 2px 6px; }
  .empty { margin: 4px 12px 8px; color: var(--fg-2); font-size: 12px; }
  ul { list-style: none; margin: 0; padding: 0 4px 6px; overflow-y: auto; }
  li { display: flex; align-items: center; border-radius: var(--radius); }
  li:hover { background: var(--hover); }
  li.selected { background: var(--selected); }
  .row { flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; background: none; border: none; padding: 3px 8px; text-align: left; }
  .name { white-space: pre; }
  .dir { color: var(--fg-2); white-space: pre; overflow: hidden; text-overflow: ellipsis; direction: rtl; text-align: left; flex: 1; min-width: 0; }
  .badge { font: 600 10px/16px var(--font-mono); width: 16px; text-align: center; border-radius: 3px; flex: none; color: #fff; }
  .s-M, .s-T { background: #c58a00; }
  .s-A, .s-N, .s-C { background: #2e9e4f; }
  .s-D { background: #d64545; }
  .s-R { background: #2f6fed; }
  .s-U { background: #a347d6; }
  .mode { margin-left: auto; margin-right: 4px; }
  .chev { display: inline-block; width: 10px; font-size: 10px; color: var(--fg-2); transition: transform var(--dur); }
  .chev.closed { transform: rotate(-90deg); }
  .dir-row .name { font-weight: 500; }
  .act { opacity: 0; padding: 0 8px; font-size: 15px; transition: opacity var(--dur); }
  li:hover .act, li.selected .act, .act:focus-visible { opacity: 1; }
</style>

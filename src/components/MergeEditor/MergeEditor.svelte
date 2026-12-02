<script lang="ts">
  import type { ConflictFile, GitError } from "../../lib/types";
  import { api, toGitError } from "../../lib/api";
  import { t } from "../../lib/i18n";
  import { ask } from "../../lib/ui.svelte";
  import { compose, hasMarkers, parseConflicts, type Choice, type Segment } from "../../lib/conflict";

  let { path, onresolved, onclose, onerror }: {
    path: string;
    onresolved: () => void;
    onclose: () => void;
    onerror: (e: GitError) => void;
  } = $props();

  let file = $state<ConflictFile | null>(null);
  let segs = $state<Segment[]>([]);
  let choices = $state<(Choice | null)[]>([]);
  let result = $state("");
  let edited = $state(false);
  let busy = $state(false);

  const blocks = $derived(segs.filter((s) => s.kind === "conflict") as Extract<Segment, { kind: "conflict" }>[]);
  const textual = $derived(!!file && !file.binary && file.merged !== null && blocks.length > 0);
  const unresolved = $derived(hasMarkers(result));

  $effect(() => {
    const p = path;
    file = null;
    api.conflictFile(p).then(
      (f) => {
        if (p !== path) return;
        file = f;
        segs = f.merged ? parseConflicts(f.merged) : [];
        choices = segs.filter((s) => s.kind === "conflict").map(() => null);
        result = f.merged ?? "";
        edited = false;
      },
      (e) => onerror(toGitError(e)),
    );
  });

  async function choose(i: number, c: Choice) {
    if (edited && !(await ask({ title: t.mergeEditor, message: t.discardManualEdits, confirm: t.continue }))) return;
    choices[i] = choices[i] === c ? null : c;
    result = compose(segs, choices);
    edited = false;
  }

  async function chooseAll(c: Choice) {
    if (edited && !(await ask({ title: t.mergeEditor, message: t.discardManualEdits, confirm: t.continue }))) return;
    choices = choices.map(() => c);
    result = compose(segs, choices);
    edited = false;
  }

  async function act(fn: () => Promise<unknown>) {
    busy = true;
    try {
      await fn();
      onresolved();
    } catch (e) {
      onerror(toGitError(e));
    } finally {
      busy = false;
    }
  }

  const resolveText = () => act(() => api.resolveConflict(path, { kind: "text", content: result }));
  async function resolveSide(kind: "ours" | "theirs" | "delete") {
    const deletes = kind === "delete" || (kind === "ours" ? file?.ours == null : file?.theirs == null);
    if (deletes && !(await ask({ title: t.mergeEditor, message: t.confirmResolveDelete(path), confirm: t.deleteFile, danger: true }))) return;
    await act(() => api.resolveConflict(path, { kind }));
  }
  const mergetool = () => act(() => api.openMergetool(path));

  const OPTIONS: { c: Choice; label: string }[] = [
    { c: "ours", label: t.takeOurs },
    { c: "theirs", label: t.takeTheirs },
    { c: "both", label: t.takeBoth },
    { c: "bothTheirsFirst", label: t.takeBothTheirsFirst },
  ];
</script>

<div class="me">
  <header>
    <h2 class="mono" title={path}>{path}</h2>
    {#if textual}<span class="count">{t.conflictsLeft(choices.filter((c) => c === null).length, blocks.length)}</span>{/if}
    <span class="spacer"></span>
    {#if textual}
      <button onclick={() => chooseAll("ours")} disabled={busy}>{t.allOurs}</button>
      <button onclick={() => chooseAll("theirs")} disabled={busy}>{t.allTheirs}</button>
    {/if}
    <button onclick={mergetool} disabled={busy} title={t.mergetoolHint}>{t.openMergetool}</button>
    <button class="ghost" onclick={onclose} aria-label={t.cancel}>✕</button>
  </header>

  {#if !file}
    <p class="muted">{t.loading}</p>
  {:else if textual}
    <div class="blocks">
      {#each blocks as b, i}
        <section class="block" class:done={choices[i] !== null}>
          <div class="bar">
            <span class="n">#{i + 1}</span>
            {#each OPTIONS as o}
              <button class:on={choices[i] === o.c} onclick={() => choose(i, o.c)} aria-pressed={choices[i] === o.c}>{o.label}</button>
            {/each}
            {#if b.base !== null}
              <button class:on={choices[i] === "base"} onclick={() => choose(i, "base")} aria-pressed={choices[i] === "base"}>{t.takeBase}</button>
            {/if}
          </div>
          <div class="cols" class:three={b.base !== null}>
            <div class="col ours"><div class="lbl">{t.ours} · {b.oursLabel}</div><pre>{b.ours}</pre></div>
            {#if b.base !== null}<div class="col base"><div class="lbl">{t.base}</div><pre>{b.base}</pre></div>{/if}
            <div class="col theirs"><div class="lbl">{t.theirs} · {b.theirsLabel}</div><pre>{b.theirs}</pre></div>
          </div>
        </section>
      {/each}
    </div>
    <div class="result">
      <div class="lbl">{t.result}{edited ? ` · ${t.editedByHand}` : ""}</div>
      <textarea class="mono" bind:value={result} oninput={() => (edited = true)} spellcheck="false" aria-label={t.result}></textarea>
    </div>
    <footer>
      {#if unresolved}<span class="warn">{t.markersLeft}</span>{/if}
      <span class="spacer"></span>
      <button class="primary" onclick={resolveText} disabled={busy || unresolved}>{t.markResolved}</button>
    </footer>
  {:else}
    <div class="whole">
      <p>{file.binary ? t.binaryConflict : file.ours === null ? t.deletedByUs : file.theirs === null ? t.deletedByThem : t.wholeFileConflict}</p>
      <div class="cols">
        <div class="col ours"><div class="lbl">{t.ours}</div><pre>{file.ours ?? (file.binary ? "" : t.fileDeleted)}</pre></div>
        <div class="col theirs"><div class="lbl">{t.theirs}</div><pre>{file.theirs ?? (file.binary ? "" : t.fileDeleted)}</pre></div>
      </div>
      <div class="actions">
        <button onclick={() => resolveSide("ours")} disabled={busy}>{t.useOursFile}</button>
        <button onclick={() => resolveSide("theirs")} disabled={busy}>{t.useTheirsFile}</button>
        <button class="danger" onclick={() => resolveSide("delete")} disabled={busy}>{t.deleteFile}</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .me { height: 100%; display: flex; flex-direction: column; min-height: 0; }
  header, footer { display: flex; align-items: center; gap: 8px; padding: 6px 10px; border-bottom: 1px solid var(--border); }
  footer { border-top: 1px solid var(--border); border-bottom: none; }
  h2 { margin: 0; font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count { color: var(--fg-2); font-size: 12px; }
  .spacer { flex: 1; }
  .muted { color: var(--fg-2); padding: 16px; }
  .blocks { flex: 1 1 55%; overflow-y: auto; min-height: 0; padding: 8px; display: flex; flex-direction: column; gap: 8px; }
  .block { border: 1px solid var(--border); border-radius: var(--radius); border-left: 3px solid var(--warn); }
  .block.done { border-left-color: var(--add-fg); }
  .bar { display: flex; gap: 4px; align-items: center; padding: 4px 6px; background: var(--bg-2); flex-wrap: wrap; }
  .bar button { font-size: 11.5px; padding: 2px 8px; }
  .bar button.on { background: var(--accent); color: white; border-color: var(--accent); }
  .n { color: var(--fg-2); font-size: 11px; margin-right: 4px; }
  .cols { display: grid; grid-template-columns: 1fr 1fr; min-height: 0; }
  .cols.three { grid-template-columns: 1fr 1fr 1fr; }
  .col { min-width: 0; border-right: 1px solid var(--border); }
  .col:last-child { border-right: none; }
  .lbl { font-size: 11px; color: var(--fg-2); padding: 3px 8px; border-bottom: 1px solid var(--border); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  pre { margin: 0; padding: 4px 8px; font-family: var(--font-mono); font-size: 12px; overflow-x: auto; max-height: 240px; }
  .ours pre { background: var(--del-bg, transparent); }
  .theirs pre { background: var(--add-bg, transparent); }
  .result { flex: 1 1 45%; display: flex; flex-direction: column; min-height: 0; border-top: 1px solid var(--border); }
  textarea { flex: 1; resize: none; border: none; border-radius: 0; font-size: 12px; padding: 6px 10px; white-space: pre; }
  .warn { color: var(--warn); font-size: 12px; }
  .whole { padding: 16px; display: flex; flex-direction: column; gap: 12px; overflow: auto; }
  .whole .cols { border: 1px solid var(--border); border-radius: var(--radius); }
  .actions { display: flex; gap: 8px; }
</style>

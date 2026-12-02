<script lang="ts">
  import type { DiffLine, FileDiff, Hunk } from "../../lib/types";
  import { t } from "../../lib/i18n";
  import { intraline, segments, splitRows } from "../../lib/diffview";
  import ImageDiff, { imageMime, type ImageSides } from "./ImageDiff.svelte";

  export type HunkAction = { id: "stage" | "unstage" | "discard"; label: string; linesLabel: (n: number) => string; danger?: boolean };

  let {
    path,
    diff,
    conflict = false,
    onclose,
    onedit,
    hunkActions = [],
    onapply,
    image = null,
  }: {
    /** Where to load both versions from, for image previews of binary diffs. */
    image?: ImageSides | null;
    path: string | null;
    diff: FileDiff | null;
    conflict?: boolean;
    onclose?: () => void;
    onedit?: () => void;
    /** Buttons shown on each hunk (working-tree diffs only). */
    hunkActions?: HunkAction[];
    onapply?: (action: HunkAction["id"], hunk: number, header: string, lines: number[] | null) => void;
  } = $props();

  const MODE_KEY = "gitsauro.diffMode";
  let mode = $state<"unified" | "split">((localStorage.getItem(MODE_KEY) as "split") ?? "unified");
  $effect(() => localStorage.setItem(MODE_KEY, mode));

  // Selected line indices per hunk; reset whenever the diff changes.
  let selection = $state<Record<number, number[]>>({});
  let anchor: { hunk: number; line: number } | null = null;
  $effect(() => {
    void diff;
    selection = {};
    anchor = null;
  });

  const selectable = $derived(hunkActions.length > 0);

  // Virtualized: every row (hunk header or line) is ROW px high, so only visible rows are in the DOM.
  const ROW = 20;
  const OVERSCAN = 30;
  type Row = { hi: number; li: number } | { hi: number; split: number } | { hi: number; header: true };
  let body = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let viewH = $state(600);
  $effect(() => {
    void diff;
    if (body) body.scrollTop = body.scrollLeft = 0;
    scrollTop = 0;
  });
  const intras = $derived(diff?.hunks.map((h) => intraline(h.lines)) ?? []);
  const splits = $derived(mode === "split" ? (diff?.hunks.map((h) => splitRows(h.lines)) ?? []) : []);
  const rows = $derived.by((): Row[] => {
    const out: Row[] = [];
    diff?.hunks.forEach((h, hi) => {
      out.push({ hi, header: true });
      if (mode === "unified") h.lines.forEach((_, li) => out.push({ hi, li }));
      else (splits[hi] ?? []).forEach((_, split) => out.push({ hi, split }));
    });
    return out;
  });
  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
  const visible = $derived(rows.slice(first, Math.ceil((scrollTop + viewH) / ROW) + OVERSCAN));

  function toggle(hunk: number, line: number, e: MouseEvent) {
    const h = diff!.hunks[hunk];
    if (h.lines[line].kind === "context") return;
    const cur = new Set(selection[hunk] ?? []);
    if (e.shiftKey && anchor?.hunk === hunk) {
      const [a, b] = [Math.min(anchor.line, line), Math.max(anchor.line, line)];
      for (let i = a; i <= b; i++) if (h.lines[i].kind !== "context") cur.add(i);
    } else if (cur.has(line)) cur.delete(line);
    else cur.add(line);
    anchor = { hunk, line };
    selection = { ...selection, [hunk]: [...cur].sort((x, y) => x - y) };
  }

  function apply(a: HunkAction, hi: number, h: Hunk) {
    const sel = selection[hi];
    onapply?.(a.id, hi, h.header, sel?.length ? sel : null);
  }

  const sign = (l: DiffLine) => (l.kind === "add" ? "+" : l.kind === "del" ? "−" : " ");
</script>

{#snippet text(l: DiffLine, hi: number, li: number)}
  {@const [a, b, c] = segments(l.text, intras[hi]?.get(li))}
  <span class="text selectable">{a}{#if b}<mark>{b}</mark>{/if}{c}{#if l.noNewline}<span class="eol" title={t.noNewlineEof}>⏎̸</span>{/if}</span>
{/snippet}

{#snippet gutter(l: DiffLine, hi: number, li: number, n: number | null)}
  {#if selectable && l.kind !== "context"}
    <button class="no sel" class:on={selection[hi]?.includes(li)} onclick={(e) => toggle(hi, li, e)}
      aria-pressed={selection[hi]?.includes(li) ?? false} aria-label={t.selectLine(String(n ?? ""))}>{n ?? ""}</button>
  {:else}
    <span class="no">{n ?? ""}</span>
  {/if}
{/snippet}

<div class="diff">
  {#if !path}
    <p class="placeholder">{t.selectFile}</p>
  {:else}
    <header>
      {#if onclose}<button class="ghost back" onclick={onclose} title="Esc">← {t.backToGraph}</button>{/if}
      <span class="mono path">{path}</span>
      <span class="spacer"></span>
      {#if onedit}<button class="ghost edit" onclick={onedit} title={t.editFile} aria-label={t.editFile}>✎</button>{/if}
      <div class="seg" role="group" aria-label={t.view}>
        <button class:active={mode === "unified"} onclick={() => (mode = "unified")}>{t.unified}</button>
        <button class:active={mode === "split"} onclick={() => (mode = "split")}>{t.split}</button>
      </div>
    </header>
    {#if conflict}
      <p class="placeholder">{t.conflictFile}</p>
    {:else if diff?.binary && image && imageMime(path)}
      <ImageDiff sides={image} />
    {:else if diff?.binary}
      <p class="placeholder">{t.binary}</p>
    {:else if diff && diff.hunks.length === 0}
      <p class="placeholder">{t.noDiff}</p>
    {:else if diff}
      {#if selectable}<p class="tip">{t.lineSelectTip}</p>{/if}
      <div class="body mono" bind:this={body} bind:clientHeight={viewH} onscroll={() => (scrollTop = body?.scrollTop ?? 0)}>
        <div class="spacer-rows" style:height="{rows.length * ROW}px">
          <div class="window" style:transform="translateY({first * ROW}px)">
            {#each visible as r (r.hi + ("header" in r ? ":h" : "li" in r ? ":" + r.li : ":s" + r.split))}
              {@const h = diff.hunks[r.hi]}
              {@const hi = r.hi}
              {#if "header" in r}
                <div class="hunk">
                  <span class="hh">{h.header}</span>
                  {#each hunkActions as a}
                    {@const n = selection[hi]?.length ?? 0}
                    <button class="hbtn" class:danger={a.danger} onclick={() => apply(a, hi, h)}>{n ? a.linesLabel(n) : a.label}</button>
                  {/each}
                </div>
              {:else if "li" in r}
                {@const l = h.lines[r.li]}
                <div class="line {l.kind}" class:picked={selection[hi]?.includes(r.li)}>
                  {@render gutter(l, hi, r.li, l.oldLine)}
                  {@render gutter(l, hi, r.li, l.newLine)}
                  <span class="sign">{sign(l)}</span>
                  {@render text(l, hi, r.li)}
                </div>
              {:else}
                {@const row = splits[hi][r.split]}
                <div class="srow">
                  {#each [row.left, row.right] as li, side}
                    {#if li === null}
                      <div class="half empty"></div>
                    {:else}
                      {@const l = h.lines[li]}
                      <div class="half {l.kind}" class:picked={selection[hi]?.includes(li)}>
                        {@render gutter(l, hi, li, side === 0 ? l.oldLine : l.newLine)}
                        <span class="sign">{sign(l)}</span>
                        {@render text(l, hi, li)}
                      </div>
                    {/if}
                  {/each}
                </div>
              {/if}
            {/each}
          </div>
        </div>
      </div>
    {/if}
  {/if}
</div>

<style>
  .diff { height: 100%; display: flex; flex-direction: column; min-width: 0; }
  header { display: flex; align-items: center; gap: 10px; padding: 6px 12px; border-bottom: 1px solid var(--border); font-size: 12px; background: var(--bg-2); min-height: 37px; }
  .path { white-space: pre; overflow: hidden; text-overflow: ellipsis; }
  .back, .edit { flex: none; white-space: nowrap; }
  .spacer { flex: 1; }
  .seg { display: flex; border: 1px solid var(--border); border-radius: var(--radius); overflow: hidden; flex: none; }
  .seg button { border: none; border-radius: 0; background: none; padding: 2px 10px; font-size: 12px; }
  .seg button.active { background: var(--selected); color: var(--accent); }
  .tip { margin: 0; padding: 4px 12px; font-size: 11px; color: var(--fg-2); border-bottom: 1px solid var(--border); }
  .placeholder { margin: auto; color: var(--fg-2); padding: 24px; text-align: center; }
  .body { overflow: auto; flex: 1; font-size: 12px; line-height: 20px; }
  .spacer-rows { position: relative; min-width: max-content; }
  .window { position: absolute; top: 0; left: 0; min-width: 100%; will-change: transform; }
  .hunk { display: flex; align-items: center; gap: 6px; color: var(--fg-2); background: var(--bg-3); padding: 0 12px; height: 20px; position: sticky; left: 0; white-space: pre; min-width: max-content; }
  .hh { flex: 1; }
  .hbtn { font: 11px var(--font-ui); padding: 0 8px; line-height: 16px; }
  .hbtn.danger:hover:not(:disabled) { border-color: var(--del-fg); color: var(--del-fg); }
  .line { display: flex; white-space: pre; min-width: max-content; height: 20px; }
  .srow { display: grid; grid-template-columns: 1fr 1fr; min-width: max-content; height: 20px; }
  .half { display: flex; white-space: pre; overflow: hidden; border-right: 1px solid var(--border); }
  .half.empty { background: repeating-linear-gradient(-45deg, transparent 0 4px, var(--hover) 4px 8px); }
  .no { width: 48px; flex: none; text-align: right; padding: 0 8px 0 0; color: var(--fg-2); opacity: 0.7; user-select: none; font: inherit; }
  .sel { background: none; border: none; border-radius: 0; cursor: default; line-height: 20px; }
  .sel:hover { opacity: 1; background: var(--hover); }
  .sel.on { opacity: 1; background: var(--accent); color: var(--accent-fg); }
  .sign { width: 20px; flex: none; text-align: center; user-select: none; }
  .text { padding-right: 16px; }
  .add { background: var(--add-bg); }
  .add .sign { color: var(--add-fg); }
  .del { background: var(--del-bg); }
  .del .sign { color: var(--del-fg); }
  .add mark { background: color-mix(in srgb, var(--add-fg) 30%, transparent); color: inherit; border-radius: 2px; }
  .del mark { background: color-mix(in srgb, var(--del-fg) 30%, transparent); color: inherit; border-radius: 2px; }
  .picked { box-shadow: inset 3px 0 0 var(--accent); }
  .eol { color: var(--del-fg); margin-left: 4px; }
</style>

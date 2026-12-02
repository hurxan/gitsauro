<script lang="ts">
  import { look } from "../../lib/settings.svelte";
  import type { Commit, RefInfo, Refs } from "../../lib/types";
  import { t } from "../../lib/i18n";
  import { authorColor, initials, laneColor, relativeTime, shortHash } from "../../lib/format";

  let {
    commits,
    refs,
    wipCount,
    selected,
    highlight,
    done,
    onselect,
    onneedmore,
    oncontext,
    multi = new Set<string>(),
    onmulti,
  }: {
    commits: Commit[];
    refs: Refs | null;
    wipCount: number;
    /** "wip" or a commit hash. */
    selected: string | null;
    highlight: Set<string>;
    done: boolean;
    onselect: (id: string) => void;
    onneedmore: () => void;
    oncontext?: (c: Commit, e: MouseEvent) => void;
    /** Extra commits picked with Cmd/Ctrl-click (for cherry-pick or revert of several). */
    multi?: Set<string>;
    onmulti?: (hash: string) => void;
  } = $props();

  const ROW = 30;
  const LANE = 20;
  const PAD = 8;
  const MAX_LANES = 16; // shortcut: wider graphs are clipped; add horizontal graph scrolling if users hit it.
  const OVERSCAN = 8;

  let scroller: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let scrollTop = $state(0);
  let viewH = $state(600);

  const wip = $derived(wipCount > 0);
  const offset = $derived(wip ? 1 : 0);
  const total = $derived(commits.length + offset);

  const lanes = $derived.by(() => {
    let max = 1;
    for (const c of commits) {
      const g = c.graph;
      max = Math.max(max, g.col + 1);
      for (const [l] of g.pass) max = Math.max(max, l + 1);
      for (const [l] of g.out) max = Math.max(max, l + 1);
    }
    return Math.min(max, MAX_LANES);
  });
  const graphW = $derived(lanes * LANE + PAD * 2);

  /** Labels grouped by commit; a local branch absorbs remote branches of the same name. */
  const labels = $derived.by(() => {
    const map = new Map<string, { text: string; kind: RefInfo["kind"]; head: boolean; remotes: string[] }[]>();
    if (!refs) return map;
    const byTarget = new Map<string, RefInfo[]>();
    for (const r of refs.refs) byTarget.set(r.target, [...(byTarget.get(r.target) ?? []), r]);
    for (const [target, rs] of byTarget) {
      const locals = rs.filter((r) => r.kind === "local");
      const used = new Set<string>();
      const out = locals.map((l) => {
        const remotes = rs.filter((r) => r.kind === "remote" && r.name.endsWith("/" + l.name) && !r.name.slice(0, -l.name.length - 1).includes("/"));
        remotes.forEach((r) => used.add(r.name));
        return {
          text: l.name,
          kind: l.kind,
          head: l.name === refs.headBranch,
          remotes: remotes.map((r) => r.name.slice(0, -l.name.length - 1)),
        };
      });
      for (const r of rs) if (r.kind !== "local" && !used.has(r.name)) out.push({ text: r.name, kind: r.kind, head: false, remotes: [] });
      out.sort((a, b) => Number(b.head) - Number(a.head));
      map.set(target, out);
    }
    return map;
  });

  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
  const last = $derived(Math.min(total, Math.ceil((scrollTop + viewH) / ROW) + OVERSCAN));
  const visible = $derived(Array.from({ length: Math.max(0, last - first) }, (_, k) => first + k));

  const commitAt = (i: number) => commits[i - offset];
  const idOf = (i: number) => (wip && i === 0 ? "wip" : commitAt(i)?.hash);
  const x = (lane: number) => PAD + lane * LANE + LANE / 2;

  function onScroll() {
    scrollTop = scroller.scrollTop;
    if (!done && last > total - 120) onneedmore();
  }

  // Redraw whenever what's on screen changes.
  $effect(() => {
    void [scrollTop, viewH, commits, selected, graphW, wip, highlight, look.version];
    draw();
  });

  // Ask for more right away if the first page doesn't fill the view.
  $effect(() => {
    if (!done && commits.length > 0 && total * ROW < viewH + ROW * 120) onneedmore();
  });

  function draw() {
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = graphW * dpr;
    canvas.height = viewH * dpr;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, graphW, viewH);
    ctx.lineWidth = 2;
    ctx.lineCap = "round";
    const from = Math.max(0, Math.floor(scrollTop / ROW) - 1);
    const to = Math.min(total, Math.ceil((scrollTop + viewH) / ROW) + 1);

    const curve = (x1: number, y1: number, x2: number, y2: number, color: number) => {
      ctx.strokeStyle = laneColor(color);
      ctx.beginPath();
      ctx.moveTo(x1, y1);
      if (x1 === x2) ctx.lineTo(x2, y2);
      else {
        const my = (y1 + y2) / 2;
        ctx.bezierCurveTo(x1, my, x2, my, x2, y2);
      }
      ctx.stroke();
    };

    // Lines first, nodes on top.
    for (let i = from; i < to; i++) {
      const c = commitAt(i);
      if (!c) continue;
      const g = c.graph;
      const y0 = i * ROW - scrollTop;
      const mid = y0 + ROW / 2;
      for (const [l, col] of g.pass) curve(x(l), y0, x(l), y0 + ROW, col);
      for (const [l, col] of g.into) curve(x(l), y0, x(g.col), mid, col);
      for (const [l, col] of g.out) curve(x(g.col), mid, x(l), y0 + ROW, col);
    }
    if (wip && from === 0) {
      const head = commits[0];
      const hx = x(head && head.hash === refs?.head ? head.graph.col : 0);
      ctx.setLineDash([3, 3]);
      ctx.strokeStyle = "rgba(128,128,128,0.8)";
      if (head && head.hash === refs?.head) {
        ctx.beginPath();
        ctx.moveTo(hx, ROW / 2 - scrollTop);
        ctx.lineTo(hx, ROW * 1.5 - scrollTop);
        ctx.stroke();
      }
      ctx.beginPath();
      ctx.arc(hx, ROW / 2 - scrollTop, 7, 0, Math.PI * 2);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.font = "600 8.5px system-ui, sans-serif";
    const ring = getComputedStyle(canvas).getPropertyValue("--fg").trim() || "#fff";
    for (let i = from; i < to; i++) {
      const c = commitAt(i);
      if (!c) continue;
      const cx = x(c.graph.col);
      const cy = i * ROW - scrollTop + ROW / 2;
      const color = laneColor(c.graph.color);
      ctx.beginPath();
      if (c.parents.length > 1) {
        ctx.fillStyle = color;
        ctx.arc(cx, cy, 4.5, 0, Math.PI * 2);
        ctx.fill();
        continue;
      }
      ctx.arc(cx, cy, 9, 0, Math.PI * 2);
      ctx.fillStyle = color;
      ctx.fill();
      if (c.hash === selected || c.hash === refs?.head) {
        ctx.lineWidth = 2;
        ctx.strokeStyle = ring;
        ctx.stroke();
      }
      ctx.fillStyle = "#fff";
      ctx.fillText(initials(c.author), cx, cy + 0.5);
    }
  }

  /** Scrolls row `id` into view if it is loaded. Returns false otherwise. */
  export function reveal(id: string): boolean {
    const i = id === "wip" ? (wip ? 0 : -1) : commits.findIndex((c) => c.hash === id);
    if (i < 0) return false;
    const idx = id === "wip" ? 0 : i + offset;
    const top = idx * ROW;
    if (top < scroller.scrollTop || top + ROW > scroller.scrollTop + viewH) {
      scroller.scrollTop = Math.max(0, top - viewH / 2);
    }
    return true;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const cur = selected === "wip" ? 0 : commits.findIndex((c) => c.hash === selected) + offset;
    const next = Math.min(total - 1, Math.max(0, cur + (e.key === "ArrowDown" ? 1 : -1)));
    const id = idOf(next);
    if (id) {
      onselect(id);
      reveal(id);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
{#snippet computer()}
  <svg class="ico" viewBox="0 0 16 16" aria-hidden="true"><rect x="2.5" y="3" width="11" height="7.5" rx="1" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M1 13h14" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>
{/snippet}
{#snippet cloud()}
  <svg class="ico" viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 12.5h7a3 3 0 0 0 .4-6 4 4 0 0 0-7.7.9 2.6 2.6 0 0 0 .3 5.1z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>
{/snippet}

<div class="graph" bind:this={scroller} bind:clientHeight={viewH} onscroll={onScroll} tabindex="0" {onkeydown} role="listbox" aria-label="Commit">
  <div class="spacer" style:height="{Math.max(total * ROW, 1)}px">
    <canvas bind:this={canvas} style:width="{graphW}px" style:height="{viewH}px"></canvas>
    {#each visible as i (idOf(i))}
      {@const c = commitAt(i)}
      {#if wip && i === 0}
        <div class="row wip" class:selected={selected === "wip"} style:top="0px" style:padding-left="{graphW}px"
          role="option" aria-selected={selected === "wip"} tabindex="-1" onclick={() => onselect("wip")} onkeydown={() => {}}>
          <span class="subject"><em>{t.wip}</em></span>
          <span class="meta">{t.wipN(wipCount)}</span>
        </div>
      {:else if c}
        <div class="row" class:selected={selected === c.hash} class:hit={highlight.has(c.hash)} class:dim={highlight.size > 0 && !highlight.has(c.hash)}
          style:top="{i * ROW}px" style:padding-left="{graphW}px"
          role="option" aria-selected={selected === c.hash} tabindex="-1" onclick={(e) => (e.metaKey || e.ctrlKey) && onmulti ? onmulti(c.hash) : onselect(c.hash)} onkeydown={() => {}}
          oncontextmenu={(e) => { oncontext?.(c, e); if (!multi.has(c.hash)) onselect(c.hash); }}
          class:multi={multi.has(c.hash)}>
          {#each labels.get(c.hash) ?? [] as l}
            <span class="ref {l.kind}" class:head={l.head} style:--c={laneColor(c.graph.color)} title={[l.text, ...l.remotes.map((r) => `${r}/${l.text}`)].join(", ")}>
              {#if l.head}<span class="check" aria-hidden="true">✓</span>{/if}
              {#if l.kind === "tag"}<span aria-hidden="true">◆</span>{/if}
              {#if l.kind === "local"}{@render computer()}{:else if l.kind === "remote"}{@render cloud()}{/if}
              {l.text}
              {#each l.remotes as r}<span class="remote-mark">{@render cloud()}{r}</span>{/each}
            </span>
          {/each}
          <span class="subject" title={c.subject}>{c.subject}</span>
          <span class="author" title={c.email}><span class="dot" style:background={authorColor(c.email)}></span>{c.author}</span>
          <span class="date">{relativeTime(c.time)}</span>
          <span class="hash mono">{shortHash(c.hash)}</span>
        </div>
      {/if}
    {/each}
    {#if total === 0}
      <p class="empty">{done ? t.emptyHistory : t.loading}</p>
    {/if}
  </div>
</div>

<style>
  .graph { height: 100%; overflow: auto; position: relative; outline: none; container-type: inline-size; }
  .spacer { position: relative; min-width: 100%; }
  canvas { position: sticky; top: 0; left: 0; display: block; z-index: 1; pointer-events: none; }
  .row {
    position: absolute; left: 0; right: 0; height: 30px;
    display: flex; align-items: center; gap: 8px; padding-right: 12px;
    white-space: nowrap; cursor: default; border-radius: 4px;
  }
  .row:hover { background: var(--hover); }
  .row.selected { background: var(--selected); }
  .row.multi { background: var(--selected); box-shadow: inset 3px 0 0 var(--accent); }
  .row.hit .subject { color: var(--accent); font-weight: 600; }
  .row.dim { opacity: 0.45; }
  .wip em { color: var(--fg-2); }
  .subject { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .meta, .date { color: var(--fg-2); font-size: 12px; }
  .author { width: 150px; flex: none; color: var(--fg-2); overflow: hidden; text-overflow: ellipsis; display: flex; align-items: center; gap: 6px; font-size: 12px; }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
  .date { width: 100px; flex: none; text-align: right; }
  .hash { width: 60px; flex: none; color: var(--fg-2); font-size: 11.5px; text-align: right; }
  .ref {
    flex: none; display: inline-flex; align-items: center; gap: 4px;
    font-size: 11px; line-height: 18px; padding: 0 7px; border-radius: 9px;
    max-width: 220px; overflow: hidden; text-overflow: ellipsis;
  }
  .ref.local { background: var(--c); color: #fff; font-weight: 500; }
  .ref.head { font-weight: 700; box-shadow: 0 0 0 1.5px var(--fg) inset; }
  .ref.remote { border: 1px solid var(--c); color: var(--fg); }
  .ref.tag { background: var(--bg-3); color: var(--fg); border: 1px solid var(--border); }
  .remote-mark { display: inline-flex; align-items: center; gap: 3px; font-size: 10px; opacity: 0.85; padding-left: 4px; border-left: 1px solid rgba(255, 255, 255, 0.5); }
  .ico { width: 12px; height: 12px; flex: none; }
  .check { font-size: 10px; }
  .empty { position: absolute; inset: 40px 0 auto; text-align: center; color: var(--fg-2); }
  /* Narrow graph pane: the subject matters most, the detail panel shows the rest. */
  @container (max-width: 560px) { .author, .date, .hash { display: none; } }
</style>

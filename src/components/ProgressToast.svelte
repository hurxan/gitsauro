<script lang="ts">
  import { api } from "../lib/api";
  import { t } from "../lib/i18n";
  import { progress } from "../lib/ui.svelte";
</script>

<div class="toast" role="status" aria-live="polite">
  <div class="top">
    <strong>{t.netOp[progress.op ?? ""] ?? progress.op}…</strong>
    <button class="ghost" onclick={() => api.cancelOperation()}>{t.cancel}</button>
  </div>
  <div class="bar" class:indeterminate={progress.percent === null}>
    <span style:width="{progress.percent ?? 30}%"></span>
  </div>
  <div class="line mono" title={progress.line}>{progress.line || "…"}</div>
</div>

<style>
  .toast {
    position: fixed; right: 16px; bottom: 16px; width: 340px; z-index: 30; background: var(--bg);
    border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.25);
    display: flex; flex-direction: column; gap: 6px; animation: rise 120ms ease-out;
  }
  .top { display: flex; justify-content: space-between; align-items: center; }
  .bar { height: 4px; background: var(--bg-3); border-radius: 2px; overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--accent); transition: width 120ms linear; }
  .indeterminate span { animation: slide 1.1s ease-in-out infinite; }
  .line { font-size: 11px; color: var(--fg-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  @keyframes slide { from { transform: translateX(-100%); } to { transform: translateX(340%); } }
  @keyframes rise { from { transform: translateY(8px); opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .indeterminate span, .toast { animation: none; } }
</style>

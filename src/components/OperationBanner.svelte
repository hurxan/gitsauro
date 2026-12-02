<script lang="ts">
  import type { Operation } from "../lib/types";
  import type { Actions } from "../lib/actions";
  import { t } from "../lib/i18n";

  let { operation, conflicts, actions }: { operation: Operation; conflicts: number; actions: Actions } = $props();
  const label = $derived(t.operation[operation]);
</script>

<div class="banner" role="status">
  <div class="text">
    <strong>{label}</strong>
    <span>{conflicts ? t.opHintConflicts : t.opHintReady}</span>
  </div>
  <button class="primary" disabled={conflicts > 0} onclick={() => actions.control("continue", label)}>{t.continue}</button>
  {#if operation !== "merge"}<button onclick={() => actions.control("skip", label)}>{t.skip}</button>{/if}
  <button onclick={() => actions.control("abort", label)}>{t.abort}</button>
</div>

<style>
  .banner {
    display: flex; align-items: center; gap: 8px; padding: 8px 12px; border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--warn) 14%, var(--bg-2));
  }
  .text { flex: 1; display: flex; gap: 10px; align-items: baseline; flex-wrap: wrap; }
  .text span { color: var(--fg-2); font-size: 12px; }
</style>

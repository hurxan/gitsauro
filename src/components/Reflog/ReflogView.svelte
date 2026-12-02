<script lang="ts">
  import type { GitError, ReflogEntry } from "../../lib/types";
  import { api, toGitError } from "../../lib/api";
  import { t } from "../../lib/i18n";
  import { fullDate, relativeTime, shortHash } from "../../lib/format";

  let { onclose, onselect, oncontext, onerror }: {
    onclose: () => void;
    onselect: (hash: string) => void;
    oncontext: (e: MouseEvent, entry: ReflogEntry) => void;
    onerror: (e: GitError) => void;
  } = $props();

  let entries = $state<ReflogEntry[] | null>(null);
  let filter = $state("");
  const shown = $derived((entries ?? []).filter((e) => !filter || e.subject.toLowerCase().includes(filter.toLowerCase())));

  api.reflog().then((r) => (entries = r), (e) => onerror(toGitError(e)));

  /** "commit: fix x" → ["commit", "fix x"]. */
  const split = (s: string): [string, string] => {
    const i = s.indexOf(": ");
    return i < 0 ? [s, ""] : [s.slice(0, i), s.slice(i + 2)];
  };
</script>

<div class="rv">
  <header>
    <h2>{t.reflog}</h2>
    <span class="hint">{t.reflogHint}</span>
    <span class="spacer"></span>
    <input type="search" bind:value={filter} placeholder={t.filterPlaceholder} aria-label={t.filterPlaceholder} spellcheck="false" />
    <button class="ghost" onclick={onclose} aria-label={t.close}>✕</button>
  </header>
  {#if entries === null}
    <p class="muted">{t.loading}</p>
  {:else if shown.length === 0}
    <p class="muted">{t.noResults}</p>
  {:else}
    <ul>
      {#each shown as e (e.selector)}
        {@const [action, rest] = split(e.subject)}
        <li>
          <button onclick={() => onselect(e.hash)} oncontextmenu={(ev) => oncontext(ev, e)}>
            <span class="sel mono">{e.selector}</span>
            <span class="hash mono">{shortHash(e.hash)}</span>
            <span class="action">{action}</span>
            <span class="rest">{rest}</span>
            <span class="when" title={fullDate(e.time)}>{relativeTime(e.time)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .rv { height: 100%; display: flex; flex-direction: column; min-height: 0; }
  header { display: flex; align-items: center; gap: 10px; padding: 8px 12px; border-bottom: 1px solid var(--border); }
  h2 { margin: 0; font-size: 14px; }
  .hint { color: var(--fg-2); font-size: 12px; }
  .spacer { flex: 1; }
  input { font: inherit; font-size: 12px; color: inherit; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 3px 8px; }
  ul { list-style: none; margin: 0; padding: 4px; overflow-y: auto; flex: 1; }
  li button { width: 100%; display: flex; gap: 10px; align-items: baseline; background: none; border: none; border-radius: 5px; padding: 4px 8px; text-align: left; font-size: 12.5px; }
  li button:hover { background: var(--hover); }
  .sel { color: var(--fg-2); font-size: 11px; width: 78px; flex: none; }
  .hash { color: var(--accent); font-size: 11.5px; flex: none; }
  .action { font-weight: 600; flex: none; }
  .rest { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .when { color: var(--fg-2); font-size: 11.5px; white-space: nowrap; }
  .muted { color: var(--fg-2); padding: 16px; }
</style>

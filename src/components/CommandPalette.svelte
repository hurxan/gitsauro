<script lang="ts" module>
  export interface Command {
    label: string;
    /** Extra words to match (e.g. the git command). */
    hint?: string;
    keys?: string;
    run: () => void;
    disabled?: boolean;
  }

  /** Every word of the query must appear in label or hint. */
  export function matches(c: Command, q: string): boolean {
    const hay = `${c.label} ${c.hint ?? ""}`.toLowerCase();
    return q.toLowerCase().split(/\s+/).every((w) => hay.includes(w));
  }
</script>

<script lang="ts">
  import { t } from "../lib/i18n";

  let { commands, onclose }: { commands: Command[]; onclose: () => void } = $props();

  let q = $state("");
  let sel = $state(0);
  let list: HTMLUListElement;
  let input: HTMLInputElement;
  // `autofocus` is unreliable on elements added after load (WebKit); focus explicitly.
  $effect(() => input?.focus());
  const shown = $derived(commands.filter((c) => !c.disabled && matches(c, q)).slice(0, 60));

  $effect(() => {
    void q;
    sel = 0;
  });

  function run(c: Command | undefined) {
    if (!c) return;
    onclose();
    c.run();
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      sel = (sel + (e.key === "ArrowDown" ? 1 : -1) + shown.length) % Math.max(1, shown.length);
      requestAnimationFrame(() => list?.children[sel]?.scrollIntoView({ block: "nearest" }));
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(shown[sel]);
    }
  }
</script>

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="palette" role="dialog" aria-modal="true" aria-label={t.commandPalette}>
    <input bind:this={input} bind:value={q} onkeydown={onkey} placeholder={t.paletteHint} spellcheck="false" aria-label={t.commandPalette}
      role="combobox" aria-expanded="true" aria-controls="palette-list" aria-activedescendant="pc-{sel}" />
    <ul id="palette-list" role="listbox" bind:this={list}>
      {#each shown as c, i}
        <li id="pc-{i}" role="option" aria-selected={i === sel}>
          <button class:sel={i === sel} onmousemove={() => (sel = i)} onclick={() => run(c)} tabindex="-1">
            <span class="label">{c.label}</span>
            {#if c.hint}<span class="hint">{c.hint}</span>{/if}
            {#if c.keys}<kbd>{c.keys}</kbd>{/if}
          </button>
        </li>
      {:else}
        <li class="empty">{t.noResults}</li>
      {/each}
    </ul>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.25); z-index: 60; display: flex; justify-content: center; align-items: flex-start; padding-top: 12vh; }
  .palette { width: min(600px, 92vw); background: var(--bg); border: 1px solid var(--border); border-radius: 10px; box-shadow: 0 16px 48px rgb(0 0 0 / 0.35); overflow: hidden; display: flex; flex-direction: column; max-height: 60vh; }
  input { font: inherit; font-size: 15px; padding: 12px 14px; border: none; border-bottom: 1px solid var(--border); background: transparent; color: var(--fg); outline: none; }
  ul { list-style: none; margin: 0; padding: 4px; overflow-y: auto; }
  button { width: 100%; display: flex; align-items: center; gap: 10px; background: none; border: none; border-radius: 6px; padding: 7px 10px; text-align: left; }
  button.sel { background: var(--selected); }
  .label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hint { color: var(--fg-2); font-size: 11.5px; font-family: var(--font-mono); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 40%; }
  kbd { font-family: var(--font-mono); font-size: 11px; color: var(--fg-2); border: 1px solid var(--border); border-radius: 4px; padding: 1px 5px; background: var(--bg-2); }
  .empty { padding: 12px; color: var(--fg-2); }
</style>

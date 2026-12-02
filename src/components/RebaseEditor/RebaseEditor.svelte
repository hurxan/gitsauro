<script lang="ts">
  import type { Step, TodoAction, TodoItem } from "../../lib/types";
  import { t } from "../../lib/i18n";
  import { shortHash } from "../../lib/format";

  let {
    branch,
    items,
    onstart,
    oncancel,
  }: {
    branch: string;
    /** Oldest first. */
    items: TodoItem[];
    onstart: (steps: Step[]) => void;
    oncancel: () => void;
  } = $props();

  const ACTIONS: TodoAction[] = ["pick", "reword", "edit", "squash", "fixup", "drop"];
  type Row = TodoItem & { action: TodoAction; newMessage: string };
  // svelte-ignore state_referenced_locally
  let rows = $state<Row[]>(items.map((i) => ({ ...i, action: "pick", newMessage: i.message })));
  let dragging = $state<number | null>(null);
  let over = $state<number | null>(null);

  const firstKept = $derived(rows.find((r) => r.action !== "drop"));
  const problem = $derived(
    firstKept && (firstKept.action === "squash" || firstKept.action === "fixup")
      ? t.rebaseFirstSquash
      : rows.some((r) => r.action === "reword" && !r.newMessage.trim())
        ? t.rebaseEmptyReword
        : null,
  );
  const unchanged = $derived(rows.every((r, i) => r.action === "pick" && r.hash === items[i].hash));

  function move(from: number, to: number) {
    if (to < 0 || to >= rows.length || from === to) return;
    const next = [...rows];
    const [r] = next.splice(from, 1);
    next.splice(to, 0, r);
    rows = next;
  }

  function onkey(e: KeyboardEvent, i: number) {
    // Inside the select or the reword box the arrows belong to that control.
    if (e.target !== e.currentTarget || !e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    const to = i + (e.key === "ArrowUp" ? -1 : 1);
    move(i, to);
    requestAnimationFrame(() => (document.querySelectorAll<HTMLElement>(".rb-row")[to])?.focus());
  }

  function start() {
    onstart(rows.map((r) => ({ action: r.action, hash: r.hash, message: r.action === "reword" ? r.newMessage : null })));
  }
</script>

<div class="editor">
  <header>
    <h2>{t.rebaseTitle(branch)}</h2>
    <p>{t.rebaseHelp}</p>
  </header>
  <ol class="list">
    {#each rows as r, i (r.hash)}
      <!-- Focusable so rows can be reordered with Alt+arrows, not only by dragging. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <li class="rb-row {r.action}" class:dragging={dragging === i} class:over={over === i && dragging !== i}
        draggable="true" tabindex="0" aria-label="{r.subject}, {t.todoActions[r.action]}"
        ondragstart={(e) => { dragging = i; e.dataTransfer?.setData("text/plain", String(i)); }}
        ondragover={(e) => { e.preventDefault(); over = i; }}
        ondragleave={() => (over = over === i ? null : over)}
        ondrop={(e) => { e.preventDefault(); if (dragging !== null) move(dragging, i); dragging = over = null; }}
        ondragend={() => (dragging = over = null)}
        onkeydown={(e) => onkey(e, i)}>
        <span class="grip" aria-hidden="true">⋮⋮</span>
        <select bind:value={r.action} aria-label={t.todoAction}>
          {#each ACTIONS as a}<option value={a}>{t.todoActions[a]}</option>{/each}
        </select>
        <span class="hash mono">{shortHash(r.hash)}</span>
        {#if r.action === "reword"}
          <textarea bind:value={r.newMessage} rows="2" aria-label={t.newMessage}></textarea>
        {:else}
          <span class="subject">{r.subject}</span>
        {/if}
      </li>
    {/each}
  </ol>
  <footer>
    {#if problem}<span class="problem">{problem}</span>{/if}
    <span class="spacer"></span>
    <button onclick={oncancel}>{t.cancel}</button>
    <button class="primary" onclick={start} disabled={!!problem || unchanged}>{t.startRebase}</button>
  </footer>
</div>

<style>
  .editor { height: 100%; display: flex; flex-direction: column; min-height: 0; }
  header { padding: 14px 16px 8px; border-bottom: 1px solid var(--border); }
  h2 { margin: 0 0 4px; font-size: 15px; }
  header p { margin: 0; color: var(--fg-2); font-size: 12px; }
  .list { list-style: none; margin: 0; padding: 8px; overflow-y: auto; flex: 1; display: flex; flex-direction: column; gap: 4px; }
  .rb-row {
    display: flex; align-items: center; gap: 10px; padding: 6px 10px; border: 1px solid var(--border);
    border-radius: var(--radius); background: var(--bg-2); cursor: grab; transition: background var(--dur), opacity var(--dur);
  }
  .rb-row:focus-visible { outline: 2px solid var(--accent); }
  .rb-row.dragging { opacity: 0.4; }
  .rb-row.over { box-shadow: inset 0 2px 0 var(--accent); }
  .rb-row.drop { opacity: 0.55; }
  .rb-row.drop .subject { text-decoration: line-through; }
  .rb-row.squash, .rb-row.fixup { margin-left: 24px; }
  .grip { color: var(--fg-2); letter-spacing: -2px; user-select: none; }
  select {
    font: inherit; font-size: 12px; color: inherit; background: var(--bg); border: 1px solid var(--border);
    border-radius: var(--radius); padding: 3px 6px; width: 220px; flex: none;
  }
  .hash { color: var(--fg-2); font-size: 12px; flex: none; }
  .subject { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  textarea { flex: 1; font-size: 12.5px; }
  footer { display: flex; align-items: center; gap: 8px; padding: 10px 16px; border-top: 1px solid var(--border); }
  .spacer { flex: 1; }
  .problem { color: var(--del-fg); font-size: 12px; }
</style>

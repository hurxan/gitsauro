<script lang="ts">
  import { closeDialog, dialog } from "../lib/ui.svelte";
  import { t } from "../lib/i18n";

  // App re-creates this component per request ({#key}), so reading it once is enough.
  const req = dialog.req!;
  let value = $state(req.input?.value ?? "");
  let value2 = $state(req.input2?.value ?? "");
  let choice = $state(req.choices?.[0]?.value ?? "");
  let checked = $state(req.check?.value ?? false);
  let box: HTMLFormElement;

  const ready = $derived((!req.input || value.trim() !== "") && (!req.input2 || req.input2.optional || value2.trim() !== ""));

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (ready) closeDialog({ value: value.trim(), value2: value2.trim(), choice, checked });
  }

  $effect(() => {
    (box.querySelector("input:not([type=radio]):not([type=checkbox])") as HTMLInputElement | null)?.select();
    (box.querySelector("input, button.primary") as HTMLElement | null)?.focus();
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => closeDialog(null)} onkeydown={(e) => e.key === "Escape" && closeDialog(null)}>
  <div role="dialog" aria-modal="true" aria-labelledby="dlg-title" tabindex="-1" onclick={(e) => e.stopPropagation()}>
  <form bind:this={box} class="dialog" onsubmit={submit}>
    <h2 id="dlg-title">{req.title}</h2>
    {#if req.message}<p class="msg">{req.message}</p>{/if}
    {#if req.input}
      <label>{req.input.label}<input bind:value type={req.input.secret ? "password" : "text"} placeholder={req.input.placeholder} spellcheck="false" autocomplete="off" /></label>
    {/if}
    {#if req.input2}
      <label>{req.input2.label}<input bind:value={value2} placeholder={req.input2.placeholder} spellcheck="false" autocomplete="off" /></label>
    {/if}
    {#if req.choices}
      <fieldset>
        {#each req.choices as c}
          <label class="choice">
            <input type="radio" bind:group={choice} value={c.value} />
            <span><strong>{c.label}</strong>{#if c.hint}<br /><small>{c.hint}</small>{/if}</span>
          </label>
        {/each}
      </fieldset>
    {/if}
    {#if req.check}
      <label class="choice"><input type="checkbox" bind:checked /> {req.check.label}</label>
    {/if}
    <div class="actions">
      <button type="button" onclick={() => closeDialog(null)}>{t.cancel}</button>
      <button type="submit" class="primary" class:danger={req.danger} disabled={!ready}>{req.confirm}</button>
    </div>
  </form>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.35); display: grid; place-items: center; z-index: 50; animation: fade 100ms ease-out; }
  .dialog {
    width: min(440px, calc(100vw - 32px)); background: var(--bg); border: 1px solid var(--border);
    border-radius: 10px; padding: 18px; display: flex; flex-direction: column; gap: 12px;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.3);
  }
  h2 { margin: 0; font-size: 15px; }
  .msg { margin: 0; color: var(--fg-2); white-space: pre-wrap; word-break: break-word; }
  label { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--fg-2); }
  input:not([type]) {
    font: inherit; font-size: 13px; color: var(--fg); background: var(--bg-2); border: 1px solid var(--border);
    border-radius: var(--radius); padding: 6px 8px;
  }
  input:not([type]):focus { border-color: var(--accent); outline: none; }
  fieldset { border: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 8px; }
  .choice { flex-direction: row; align-items: flex-start; gap: 8px; color: var(--fg); font-size: 13px; }
  small { color: var(--fg-2); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 4px; }
  .danger { background: var(--del-fg); border-color: var(--del-fg); color: #fff; }
  @keyframes fade { from { opacity: 0; } }
</style>

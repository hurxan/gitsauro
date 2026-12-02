<script lang="ts">
  import { t } from "../../lib/i18n";

  let {
    stagedCount,
    canAmend,
    onidentity,
    busy,
    loadHeadMessage,
    oncommit,
  }: {
    stagedCount: number;
    canAmend: boolean;
    busy: boolean;
    loadHeadMessage: () => Promise<string | null>;
    oncommit: (message: string, amend: boolean) => Promise<boolean>;
    onidentity?: () => void;
  } = $props();

  let message = $state("");
  let amend = $state(false);
  // A second Cmd+Enter while the first commit is still on its way must not commit again.
  let submitting = $state(false);
  const ready = $derived(message.trim() !== "" && (stagedCount > 0 || amend) && !busy && !submitting);

  async function toggleAmend() {
    if (!amend || message.trim() !== "") return;
    const head = (await loadHeadMessage()) ?? "";
    // Typed meanwhile, or amend unticked: keep what the user has.
    if (amend && message.trim() === "") message = head;
  }

  async function submit() {
    if (!ready) return;
    submitting = true;
    try {
      if (await oncommit(message, amend)) {
        message = "";
        amend = false;
      }
    } finally {
      submitting = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      submit();
    }
  }
</script>

<form class="commit" onsubmit={(e) => { e.preventDefault(); submit(); }}>
  <textarea bind:value={message} {onkeydown} rows="4" placeholder={t.commitPlaceholder} aria-label={t.commitPlaceholder} spellcheck="true"></textarea>
  <div class="row">
    <label class:disabled={!canAmend}>
      <input type="checkbox" bind:checked={amend} onchange={toggleAmend} disabled={!canAmend} />
      {t.amend}
    </label>
    {#if onidentity}<button type="button" class="ghost who" onclick={onidentity} title={t.identityProfiles} aria-label={t.identityProfiles}>👤</button>{/if}
    <button class="primary" type="submit" disabled={!ready} title={t.commitShortcut}>
      {amend ? t.amendBtn : stagedCount > 0 ? t.commitN(stagedCount) : t.commit}
    </button>
  </div>
</form>

<style>
  .commit { display: flex; flex-direction: column; gap: 8px; padding: 12px; border-top: 1px solid var(--border); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  label { display: flex; align-items: center; gap: 6px; color: var(--fg-2); font-size: 12px; }
  label.disabled { opacity: 0.5; }
  .who { margin-left: auto; }
</style>

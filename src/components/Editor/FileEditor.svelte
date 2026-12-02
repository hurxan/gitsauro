<script lang="ts">
  import { api, toGitError } from "../../lib/api";
  import { explainRefusal, t } from "../../lib/i18n";
  import { ask } from "../../lib/ui.svelte";
  import type { GitError } from "../../lib/types";

  let { path, onclose, onerror, dirty = $bindable(false) }: { path: string; onclose: () => void; onerror: (e: GitError) => void; dirty?: boolean } = $props();

  let text = $state<string | null>(null);
  let saved = $state("");
  let problem = $state<string | null>(null);
  let saving = $state(false);
  // Textareas turn CRLF into LF; remember the file's style and write it back the same way.
  let crlf = false;
  let area = $state<HTMLTextAreaElement>();
  // Bound by App, which asks before a tab switch or close would drop unsaved text.
  $effect(() => { dirty = text !== null && text !== saved; });

  $effect(() => {
    const p = path;
    api.readTextFile(p).then(
      (s) => {
        if (p !== path) return;
        crlf = s.includes("\r\n");
        text = saved = s.replace(/\r\n/g, "\n");
      },
      (e) => { if (p === path) problem = explainRefusal(toGitError(e).message) || t.editBinary; },
    );
  });

  $effect(() => { if (text !== null) area?.focus(); });

  async function save() {
    if (text === null || saving) return;
    saving = true;
    try {
      await api.writeFile(path, crlf ? text.replace(/\r?\n/g, "\r\n") : text);
      saved = text;
    } catch (e) {
      onerror(toGitError(e));
    } finally {
      saving = false;
    }
  }

  async function close() {
    if (dirty && !(await ask({ title: t.editUnsaved, message: t.editUnsavedMessage(path), confirm: t.editDiscard, danger: true }))) return;
    onclose();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "s" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); save(); }
    else if (e.key === "Escape") { e.preventDefault(); close(); }
    else if (e.key === "Tab" && area) {
      // Insert a tab instead of moving focus; Esc then Tab still leaves the editor.
      e.preventDefault();
      area.setRangeText("\t", area.selectionStart, area.selectionEnd, "end");
      text = area.value;
    }
  }
</script>

<div class="editor">
  <header>
    <button class="ghost" onclick={close} title="Esc">← {t.backToGraph}</button>
    <span class="mono path">{path}{dirty ? " •" : ""}</span>
    <span class="spacer"></span>
    <button class="primary" onclick={save} disabled={!dirty || saving} title="Ctrl/Cmd + S">{t.save}</button>
  </header>
  {#if problem}
    <p class="placeholder">{problem}</p>
  {:else if text === null}
    <p class="placeholder">{t.loading}</p>
  {:else}
    <textarea class="mono" bind:this={area} bind:value={text} {onkeydown} spellcheck="false" aria-label={path}></textarea>
  {/if}
</div>

<style>
  .editor { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  header { display: flex; align-items: center; gap: 10px; padding: 6px 12px; border-bottom: 1px solid var(--border); font-size: 12px; background: var(--bg-2); min-height: 37px; }
  .spacer { flex: 1; }
  .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  textarea { flex: 1; resize: none; border: 0; outline: none; padding: 10px 14px; background: var(--bg); color: var(--fg); font-size: 12.5px; line-height: 1.55; tab-size: 4; white-space: pre; overflow: auto; }
  .placeholder { padding: 24px; color: var(--fg-2); }
</style>

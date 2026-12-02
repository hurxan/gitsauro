<script lang="ts">
  import type { GitError } from "../lib/types";
  import { explainRefusal, t } from "../lib/i18n";

  let { error, onclose }: { error: GitError; onclose?: () => void } = $props();
  const details = $derived([error.message, error.stderr].filter(Boolean).join("\n\n"));
  /** Git's own explanation: its error/fatal lines plus any indented file list after them. */
  const gitSays = $derived.by(() => {
    // GitSauro's own refusals carry the reason in the message, not in stderr.
    if (error.kind === "invalidInput") return explainRefusal(error.message);
    const lines = error.stderr.split("\n");
    const i = lines.findIndex((l) => /^(error|fatal|hint):/.test(l));
    if (i < 0) return "";
    const out = [lines[i]];
    for (const l of lines.slice(i + 1, i + 6)) if (/^\s/.test(l)) out.push(l); else break;
    return out.join("\n").replace(/^(error|fatal): /, "");
  });
</script>

<div class="banner" role="alert">
  <div class="top">
    <strong>{t.errors[error.kind]}</strong>
    {#if onclose}<button class="ghost" onclick={onclose} aria-label={t.close}>✕</button>{/if}
  </div>
  {#if gitSays}<pre class="says mono selectable">{gitSays}</pre>{/if}
  {#if details}
    <details>
      <summary>{t.details}</summary>
      <pre class="mono selectable">{details}</pre>
    </details>
  {/if}
</div>

<style>
  .banner { border: 1px solid var(--del-fg); background: var(--del-bg); border-radius: var(--radius); padding: 8px 12px; margin: 8px; }
  .top { display: flex; justify-content: space-between; align-items: center; gap: 8px; }
  .says { margin: 6px 0 0; font-size: 11.5px; white-space: pre-wrap; color: var(--fg); }
  summary { cursor: default; color: var(--fg-2); font-size: 12px; margin-top: 4px; }
  pre { white-space: pre-wrap; font-size: 11px; max-height: 200px; overflow: auto; margin: 6px 0 0; user-select: text; }
</style>

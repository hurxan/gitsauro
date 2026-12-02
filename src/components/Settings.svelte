<script lang="ts">
  import { api, toGitError } from "../lib/api";
  import { t } from "../lib/i18n";
  import { settings, applySettings, type Theme } from "../lib/settings.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let gitPath = $state(settings.gitPath);
  let gitInfo = $state<{ ok: boolean; text: string } | null>(null);
  let box: HTMLDivElement;

  $effect(() => {
    void [settings.theme, settings.fontSize, settings.monoFont];
    applySettings();
  });

  $effect(() => {
    api.setTimeouts(settings.timeoutLocal || 300, settings.timeoutNetwork || 300).catch(() => {});
    applySettings();
  });

  $effect(() => box?.querySelector<HTMLElement>("select")?.focus());

  async function checkGit() {
    try {
      const v = await api.setGitPath(gitPath.trim() || null);
      settings.gitPath = gitPath.trim();
      applySettings();
      gitInfo = { ok: true, text: v };
    } catch (e) {
      gitInfo = { ok: false, text: toGitError(e).message };
    }
  }

  const THEMES: { v: Theme; label: string }[] = [
    { v: "auto", label: t.themeAuto },
    { v: "light", label: t.themeLight },
    { v: "dark", label: t.themeDark },
  ];
</script>

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="box" role="dialog" aria-modal="true" aria-label={t.settings} tabindex="-1" bind:this={box}
    onkeydown={(e) => e.key === "Escape" && onclose()}>
    <h2>{t.settings}</h2>
    <label>{t.language}
      <select bind:value={settings.language} onchange={() => { applySettings(); location.reload(); }}>
        <option value="it">Italiano</option>
        <option value="en">English</option>
      </select>
    </label>
    <label>{t.theme}
      <select bind:value={settings.theme}>{#each THEMES as th}<option value={th.v}>{th.label}</option>{/each}</select>
    </label>
    <label>{t.textSize}
      <span class="row">
        <input type="range" min="10" max="20" step="1" bind:value={settings.fontSize} />
        <span class="mono">{Math.round((settings.fontSize / 13) * 100)}%</span>
      </span>
    </label>
    <label>{t.monoFont}
      <input bind:value={settings.monoFont} placeholder="JetBrains Mono, Fira Code…" spellcheck="false" />
      <span class="preview mono">a1b2c3d  const x = 42;</span>
    </label>
    <label>{t.gitPath}
      <span class="row">
        <input bind:value={gitPath} placeholder={t.gitPathPlaceholder} spellcheck="false" />
        <button onclick={checkGit}>{t.checkAndUse}</button>
      </span>
      {#if gitInfo}<span class:ok={gitInfo.ok} class:bad={!gitInfo.ok}>{gitInfo.text}</span>{/if}
    </label>
    <fieldset>
      <legend>{t.timeouts}</legend>
      <label>{t.timeoutLocal}<input type="number" min="5" max="86400" bind:value={settings.timeoutLocal} /></label>
      <label>{t.timeoutNetwork}<input type="number" min="5" max="86400" bind:value={settings.timeoutNetwork} /></label>
    </fieldset>
    <fieldset>
      <legend>{t.profiles}</legend>
      {#each settings.profiles as p, i (p.name + p.email)}
        <div class="profile">
          <span>{p.name} <span class="muted">&lt;{p.email}&gt;</span></span>
          <button class="ghost" onclick={() => { settings.profiles = settings.profiles.filter((_, j) => j !== i); applySettings(); }}
            aria-label="{t.delete} {p.name}">✕</button>
        </div>
      {:else}
        <p class="muted">{t.noProfiles}</p>
      {/each}
    </fieldset>
    <footer><button class="primary" onclick={onclose}>{t.close}</button></footer>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.35); display: grid; place-items: center; z-index: 50; }
  .box { background: var(--bg); border: 1px solid var(--border); border-radius: 10px; padding: 18px 20px; width: min(460px, 92vw); display: flex; flex-direction: column; gap: 14px; box-shadow: 0 12px 40px rgb(0 0 0 / 0.3); }
  h2 { margin: 0; font-size: 16px; }
  label { display: flex; flex-direction: column; gap: 5px; font-size: 12px; color: var(--fg-2); }
  .row { display: flex; gap: 8px; align-items: center; }
  .row input { flex: 1; }
  select, input:not([type=range]) { font: inherit; font-size: 13px; color: var(--fg); background: var(--bg-2); border: 1px solid var(--border); border-radius: var(--radius); padding: 5px 8px; }
  .preview { color: var(--fg); font-size: 12px; }
  .ok { color: var(--add-fg); }
  .bad { color: var(--del-fg); }
  fieldset { border: 1px solid var(--border); border-radius: var(--radius); display: flex; gap: 12px; padding: 8px 10px; }
  legend { font-size: 12px; color: var(--fg-2); padding: 0 4px; }
  fieldset label { flex: 1; }
  footer { display: flex; justify-content: flex-end; }
  .profile { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .muted { color: var(--fg-2); }
</style>

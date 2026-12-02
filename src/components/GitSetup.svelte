<script lang="ts">
  import { api, toGitError } from "../lib/api";
  import { t } from "../lib/i18n";
  import { settings, applySettings } from "../lib/settings.svelte";
  import type { GitError, SystemInfo } from "../lib/types";

  let { error, onready }: { error: GitError; onready: () => void } = $props();

  let sys = $state<SystemInfo | null>(null);
  // svelte-ignore state_referenced_locally
  let problem = $state<GitError>(error); // starts from the startup error, then follows retries
  let checking = $state(false);
  let copied = $state("");
  let path = $state(settings.gitPath);
  let started = $state(false);
  let failed = $state(false); // a retry failed: say so, even with the same error as at startup

  api.systemInfo().then((s) => (sys = s), () => (sys = { os: "linux", distro: [] }));

  const old = $derived(problem.kind === "tooOld");

  /** The package-manager command for this Linux family. */
  const linuxCmd = $derived.by(() => {
    const d = sys?.distro ?? [];
    const has = (...ids: string[]) => ids.some((i) => d.includes(i));
    if (has("debian", "ubuntu")) return "sudo apt install git";
    if (has("fedora", "rhel", "centos")) return "sudo dnf install git";
    if (has("arch")) return "sudo pacman -S git";
    if (has("suse", "opensuse")) return "sudo zypper install git";
    if (has("alpine")) return "sudo apk add git";
    return null;
  });

  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    copied = text;
    setTimeout(() => (copied = ""), 1500);
  }

  async function installApple() {
    try {
      await api.installAppleTools();
      started = true;
    } catch (e) {
      problem = toGitError(e);
      failed = true;
    }
  }

  /** Re-checks git, with the custom path if one was typed. */
  async function retry() {
    checking = true;
    try {
      await api.setGitPath(path.trim() || null);
      settings.gitPath = path.trim();
      applySettings();
      onready();
    } catch (e) {
      problem = toGitError(e);
      failed = true;
    } finally {
      checking = false;
    }
  }
</script>

{#snippet cmd(text: string)}
  <div class="cmd">
    <code class="mono">{text}</code>
    <button class="ghost" onclick={() => copy(text)}>{copied === text ? t.copied : t.copy}</button>
  </div>
{/snippet}

<main class="setup">
  <h1>{t.appName}</h1>
  <section class="card">
    <h2>{old ? t.gitTooOldTitle : t.gitMissingTitle}</h2>
    <p>{old ? t.gitTooOldText : t.gitMissingText}</p>

    {#if sys?.os === "macos"}
      {#if !old}
        <p>{t.gitMacTools}</p>
        <button class="primary" onclick={installApple} disabled={started}>{started ? t.gitMacStarted : t.gitMacInstall}</button>
        <p class="muted">{t.gitMacBrew}</p>
      {:else}
        <p>{t.gitMacBrewUpdate}</p>
      {/if}
      {@render cmd("brew install git")}
    {:else if sys?.os === "windows"}
      <p>{t.gitWinText}</p>
      {@render cmd("winget install --id Git.Git -e --source winget")}
      <p class="muted">{t.gitWinSite}</p>
      {@render cmd("https://git-scm.com/download/win")}
    {:else if sys}
      <p>{linuxCmd ? t.gitLinuxText : t.gitLinuxOther}</p>
      {#if linuxCmd}{@render cmd(linuxCmd)}{/if}
    {/if}

    <details>
      <summary>{t.gitCustomPath}</summary>
      <input class="mono" bind:value={path} placeholder={sys?.os === "windows" ? "C:\\Program Files\\Git\\cmd\\git.exe" : "/usr/local/bin/git"} aria-label={t.gitCustomPath} />
    </details>

    <div class="actions">
      <button class="primary" onclick={retry} disabled={checking}>{checking ? t.loading : t.gitRetry}</button>
    </div>
    {#if failed}
      <p class="err" role="alert">{t.gitStillMissing(path.trim())} {problem.kind === "notInstalled" ? "" : t.errors[problem.kind]}</p>
    {/if}
  </section>
</main>

<style>
  .setup { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px; padding: 24px; }
  .card { width: min(560px, 100%); background: var(--bg-2); border: 1px solid var(--border); border-radius: 10px; padding: 20px 22px; display: flex; flex-direction: column; gap: 10px; }
  h2 { margin: 0; font-size: 16px; }
  p { margin: 0; line-height: 1.5; }
  .muted { color: var(--fg-2); font-size: 12px; }
  .cmd { display: flex; align-items: center; gap: 8px; background: var(--bg); border: 1px solid var(--border); border-radius: 6px; padding: 6px 6px 6px 10px; }
  .cmd code { flex: 1; overflow-x: auto; white-space: nowrap; user-select: all; }
  details input { width: 100%; margin-top: 6px; }
  .actions { display: flex; justify-content: flex-end; margin-top: 6px; }
  .err { color: var(--del-fg); font-size: 12px; }
  .primary { align-self: flex-start; }
</style>

<script lang="ts">
  import type { CommitDetail, FileStatus } from "../../lib/types";
  import { t } from "../../lib/i18n";
  import { authorColor, fullDate, initials, shortHash } from "../../lib/format";
  import FileList from "../Staging/FileList.svelte";

  let {
    detail,
    selectedFile,
    onselectfile,
    onselectcommit,
    onfilecontext,
  }: {
    detail: CommitDetail;
    selectedFile: string | null;
    onselectfile: (f: FileStatus) => void;
    onselectcommit: (hash: string) => void;
    onfilecontext?: (f: FileStatus, e: MouseEvent) => void;
  } = $props();

  const subject = $derived(detail.message.split("\n")[0]);
  const body = $derived(detail.message.split("\n").slice(1).join("\n").trim());
  // FileList shows working-tree entries; a commit's files fit the same shape.
  const files = $derived<FileStatus[]>(
    detail.files.map((f) => ({ path: f.path, origPath: f.origPath, index: f.status, worktree: ".", kind: "changed" })),
  );
  const sameCommitter = $derived(detail.committerEmail === detail.email && detail.committer === detail.author);

  let copied = $state(false);
  async function copyHash() {
    await navigator.clipboard.writeText(detail.hash);
    copied = true;
    setTimeout(() => (copied = false), 1200);
  }
</script>

<div class="detail">
  <div class="head">
    <h2 class="selectable">{subject}</h2>
    {#if body}<p class="body selectable">{body}</p>{/if}
    <div class="person">
      <span class="avatar" style:background={authorColor(detail.email)}>{initials(detail.author)}</span>
      <div>
        <div><strong>{detail.author}</strong> <span class="muted">&lt;{detail.email}&gt;</span></div>
        <div class="muted small">{fullDate(detail.authorTime)}</div>
      </div>
    </div>
    {#if detail.signature && detail.signature !== "N"}
      <div class="small sig" class:good={detail.signature === "G"} class:bad={"BR".includes(detail.signature)}
        title={detail.signer}>{t.signature[detail.signature] ?? detail.signature}{detail.signer ? ` · ${detail.signer}` : ""}</div>
    {/if}
    {#if !sameCommitter}
      <div class="muted small">{t.committer}: {detail.committer} · {fullDate(detail.commitTime)}</div>
    {/if}
    <div class="ids small">
      <button class="ghost mono" onclick={copyHash} title={t.copy}>{shortHash(detail.hash)} {copied ? `· ${t.copied}` : "⧉"}</button>
      {#if detail.parents.length}
        <span class="muted">{t.parents}:</span>
        {#each detail.parents as p}
          <button class="ghost mono link" onclick={() => onselectcommit(p)}>{shortHash(p)}</button>
        {/each}
      {/if}
    </div>
  </div>
  <div class="files">
    <FileList title={t.filesChanged} {files} code={(f) => f.index} selected={selectedFile} onselect={onselectfile} oncontext={onfilecontext} />
  </div>
</div>

<style>
  .detail { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .head { padding: 14px 14px 10px; border-bottom: 1px solid var(--border); display: flex; flex-direction: column; gap: 10px; }
  h2 { margin: 0; font-size: 15px; line-height: 1.35; word-break: break-word; user-select: text; }
  .body { margin: 0; white-space: pre-wrap; color: var(--fg); font-size: 12.5px; max-height: 220px; overflow: auto; user-select: text; word-break: break-word; }
  .person { display: flex; gap: 10px; align-items: center; }
  .avatar { width: 30px; height: 30px; border-radius: 50%; color: #fff; display: grid; place-items: center; font-weight: 600; font-size: 12px; flex: none; }
  .muted { color: var(--fg-2); }
  .small { font-size: 12px; }
  .ids { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
  .ids button { padding: 1px 6px; font-size: 12px; }
  .link { color: var(--accent); }
  .files { flex: 1; min-height: 0; overflow: auto; }
  .sig { color: var(--muted); }
  .sig.good { color: var(--add-fg); }
  .sig.bad { color: var(--del-fg); }
</style>

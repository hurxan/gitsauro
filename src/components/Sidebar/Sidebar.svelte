<script lang="ts">
  import type { Flow, FlowKind, Lfs, RefInfo, Refs, Remote, Stash, Submodule, Worktree } from "../../lib/types";
  import { relativeTime } from "../../lib/format";
  import type { Actions } from "../../lib/actions";
  import { t } from "../../lib/i18n";
  import { openMenu } from "../../lib/ui.svelte";

  let {
    refs,
    remotes,
    actions,
    onreveal,
    stashes,
    onselectstash,
    submodules,
    flow = null,
    lfs = null,
    worktrees,
    onopenrepo,
    hidden = [],
    onfilter,
  }: {
    /** Full ref names hidden from the graph. */
    hidden?: string[];
    onfilter: (action: "hide" | "show" | "solo", ref: string) => void;
    submodules: Submodule[];
    flow?: Flow | null;
    lfs?: Lfs | null;
    worktrees: Worktree[];
    onopenrepo: (path: string) => void;
    refs: Refs | null;
    remotes: Remote[];
    stashes: Stash[];
    onselectstash: (hash: string) => void;
    actions: Actions;
    /** Selects the commit a ref points to. */
    onreveal: (hash: string) => void;
  } = $props();

  let filter = $state("");
  let collapsed = $state<Record<string, boolean>>({});

  const match = (r: RefInfo) => !filter || r.name.toLowerCase().includes(filter.toLowerCase());
  const all = $derived(refs?.refs ?? []);
  const locals = $derived(all.filter((r) => r.kind === "local" && match(r)));
  const tags = $derived(all.filter((r) => r.kind === "tag" && match(r)).reverse());
  const byRemote = $derived(
    remotes.map((rm) => ({
      remote: rm,
      branches: all.filter((r) => r.kind === "remote" && r.name.startsWith(rm.name + "/") && match(r)),
    })),
  );
  const head = $derived(refs?.headBranch ?? null);
  const into = $derived(head ?? "HEAD");

  /** The git-flow kind and short name of a branch like "feature/login". */
  function flowOf(name: string): [FlowKind, string] | null {
    if (!flow?.initialized) return null;
    for (const k of ["feature", "release", "hotfix"] as const) {
      if (name.startsWith(flow[k]) && name.length > flow[k].length) return [k, name.slice(flow[k].length)];
    }
    return null;
  }

  function localMenu(e: MouseEvent, r: RefInfo) {
    const current = r.name === head;
    const fl = flowOf(r.name);
    openMenu(e, [
      { label: t.checkout, action: () => actions.checkout(r.name), disabled: current },
      { label: t.mergeInto(r.name, into), action: () => actions.merge(r.name, r.name, into), disabled: current },
      "separator",
      { label: t.push, action: () => (current ? actions.push() : actions.pushBranch(r.name)) },
      { label: t.updateFromRemote, action: () => actions.updateBranch(r.name), disabled: current },
      ...(fl && flow ? ["separator" as const, { label: t.flowFinish[fl[0]], action: () => actions.flowFinish(fl[0], fl[1], flow!) }] : []),
      "separator",
      { label: t.createBranchHere, action: () => actions.newBranch(r.target) },
      { label: t.renameBranch, action: () => actions.renameBranch(r.name) },
      { label: t.copyName, action: () => actions.copy(r.name) },
      "separator",
      ...filterItems(r),
      "separator",
      { label: t.deleteBranch, action: () => actions.deleteBranch(r.name), danger: true, disabled: current },
    ]);
  }

  function remoteBranchMenu(e: MouseEvent, r: RefInfo) {
    openMenu(e, [
      { label: t.checkout, action: () => actions.checkoutRemote(r.name) },
      { label: t.mergeInto(r.name, into), action: () => actions.merge(r.name, r.name, into) },
      "separator",
      { label: t.createBranchHere, action: () => actions.newBranch(r.target) },
      { label: t.copyName, action: () => actions.copy(r.name) },
      "separator",
      ...filterItems(r),
      "separator",
      { label: t.deleteRemoteBranch, action: () => actions.deleteRemoteBranch(r.name), danger: true },
    ]);
  }

  function remoteMenu(e: MouseEvent, rm: Remote) {
    openMenu(e, [
      { label: t.fetch, action: () => actions.fetchRemote(rm.name) },
      { label: t.copyName + " (URL)", action: () => actions.copy(rm.fetchUrl) },
      "separator",
      { label: t.renameRemote, action: () => actions.renameRemote(rm.name) },
      { label: t.removeRemote, action: () => actions.removeRemote(rm.name), danger: true },
    ]);
  }

  function tagMenu(e: MouseEvent, r: RefInfo) {
    openMenu(e, [
      { label: t.checkoutCommit, action: () => actions.checkoutCommit(r.target) },
      { label: t.createBranchHere, action: () => actions.newBranch(r.target) },
      { label: t.copyName, action: () => actions.copy(r.name) },
      "separator",
      { label: t.pushTag, action: () => actions.pushTag(r.name) },
      { label: t.pushAllTags, action: () => actions.pushTag(null) },
      "separator",
      { label: t.deleteTag, action: () => actions.deleteTag(r.name), danger: true },
      { label: t.deleteRemoteTag, action: () => actions.deleteRemoteTag(r.name), danger: true },
    ]);
  }

  function stashMenu(e: MouseEvent, s: Stash) {
    openMenu(e, [
      { label: t.applyStash, action: () => actions.stashApply(s) },
      { label: t.popStashItem, action: () => actions.stashPop(s) },
      "separator",
      { label: t.dropStash, action: () => actions.stashDrop(s), danger: true },
    ]);
  }

  function worktreeMenu(e: MouseEvent, w: Worktree, main: boolean) {
    openMenu(e, [
      { label: t.openWorktree, action: () => onopenrepo(w.path), disabled: w.prunable },
      { label: t.copyPath, action: () => actions.copy(w.path) },
      "separator",
      { label: t.removeWorktree, action: () => actions.removeWorktree(w), danger: true, disabled: main },
    ]);
  }

  const fullName = (r: RefInfo) => (r.kind === "local" ? "refs/heads/" : r.kind === "remote" ? "refs/remotes/" : "refs/tags/") + r.name;
  const isHidden = (r: RefInfo) => hidden.includes(fullName(r));
  const filterItems = (r: RefInfo) => [
    isHidden(r)
      ? { label: t.showInGraph, action: () => onfilter("show", fullName(r)) }
      : { label: t.hideInGraph, action: () => onfilter("hide", fullName(r)) },
    { label: t.soloInGraph, action: () => onfilter("solo", fullName(r)) },
  ];

  // Drag a branch onto the current one to merge it or rebase onto it.
  let dragged = $state<string | null>(null);
  let dropOn = $state<string | null>(null);
  function onDrop(e: DragEvent, target: RefInfo) {
    e.preventDefault();
    const src = dragged;
    dragged = dropOn = null;
    if (!src || src === target.name || target.name !== head) return;
    openMenu(e, [
      { label: t.dropMerge(src, head), action: () => actions.merge(src, src, head) },
      { label: t.dropRebase(head, src), action: () => actions.rebaseOnto(src) },
    ]);
  }

  const toggle = (k: string) => (collapsed[k] = !collapsed[k]);
</script>

<nav class="sidebar" aria-label="Branch">
  <input class="filter" type="search" bind:value={filter} placeholder={t.filterPlaceholder} aria-label={t.filterRefs} spellcheck="false" />

  <section>
    <button class="section" onclick={() => toggle("local")} aria-expanded={!collapsed.local}>
      <span class="chev" class:closed={collapsed.local}>▾</span>{t.localBranches}<span class="n">{locals.length}</span>
    </button>
    {#if !collapsed.local}
      <ul>
        {#each locals as r (r.name)}
          <li draggable="true" ondragstart={(e) => { dragged = r.name; e.dataTransfer?.setData("text/plain", r.name); }}
            ondragend={() => (dragged = dropOn = null)}
            ondragover={(e) => { if (dragged && dragged !== r.name && r.name === head) { e.preventDefault(); dropOn = r.name; } }}
            ondragleave={() => (dropOn = dropOn === r.name ? null : dropOn)}
            ondrop={(e) => onDrop(e, r)}>
            <button class="item" class:current={r.name === head} class:hidden-ref={isHidden(r)} class:drop={dropOn === r.name}
              title={r.upstream ? `${r.name} → ${r.upstream}` : r.name}
              onclick={() => onreveal(r.target)} ondblclick={() => r.name !== head && actions.checkout(r.name)}
              oncontextmenu={(e) => localMenu(e, r)}>
              <span class="mark">{r.name === head ? "✓" : ""}</span>
              <span class="name">{r.name}</span>
              {#if r.gone}<span class="gone" title={t.upstreamGone}>⊘</span>{/if}
              {#if r.ahead}<span class="ab" title={t.aheadTitle}>↑{r.ahead}</span>{/if}
              {#if r.behind}<span class="ab" title={t.behindTitle}>↓{r.behind}</span>{/if}
              <span class="eye" role="button" tabindex="-1" title={isHidden(r) ? t.showInGraph : t.hideInGraph}
                onclick={(e) => { e.stopPropagation(); onfilter(isHidden(r) ? "show" : "hide", fullName(r)); }}
                onkeydown={() => {}}>{isHidden(r) ? "◌" : "◉"}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section>
    <div class="section-row">
      <button class="section" onclick={() => toggle("remotes")} aria-expanded={!collapsed.remotes}>
        <span class="chev" class:closed={collapsed.remotes}>▾</span>{t.remotes}<span class="n">{remotes.length}</span>
      </button>
      <button class="ghost add" onclick={() => actions.addRemote()} title={t.addRemote} aria-label={t.addRemote}>+</button>
    </div>
    {#if !collapsed.remotes}
      {#each byRemote as { remote, branches } (remote.name)}
        <button class="item remote" onclick={() => toggle("r:" + remote.name)} oncontextmenu={(e) => remoteMenu(e, remote)} title={remote.fetchUrl}>
          <span class="chev" class:closed={collapsed["r:" + remote.name]}>▾</span>
          <span class="name">{remote.name}</span>
        </button>
        {#if !collapsed["r:" + remote.name]}
          <ul class="nested">
            {#each branches as r (r.name)}
              <li>
                <button class="item" class:hidden-ref={isHidden(r)} onclick={() => onreveal(r.target)} ondblclick={() => actions.checkoutRemote(r.name)}
                  oncontextmenu={(e) => remoteBranchMenu(e, r)} title={r.name}>
                  <span class="name">{r.name.slice(remote.name.length + 1)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {/each}
    {/if}
  </section>

  <section>
    <button class="section" onclick={() => toggle("tags")} aria-expanded={!collapsed.tags}>
      <span class="chev" class:closed={collapsed.tags}>▾</span>{t.tags}<span class="n">{tags.length}</span>
    </button>
    {#if !collapsed.tags}
      <ul>
        {#each tags as r (r.name)}
          <li>
            <button class="item" onclick={() => onreveal(r.target)} oncontextmenu={(e) => tagMenu(e, r)} title={r.name}>
              <span class="mark">◆</span><span class="name">{r.name}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
  <section>
    <button class="section" onclick={() => toggle("stash")} aria-expanded={!collapsed.stash}>
      <span class="chev" class:closed={collapsed.stash}>▾</span>{t.stashes}<span class="n">{stashes.length}</span>
    </button>
    {#if !collapsed.stash}
      <ul>
        {#each stashes as s (s.hash)}
          <li>
            <button class="item" onclick={() => onselectstash(s.hash)} ondblclick={() => actions.stashApply(s)}
              oncontextmenu={(e) => stashMenu(e, s)} title="{s.message} · {relativeTime(s.time)}">
              <span class="mark">≡</span><span class="name">{s.message.replace(/^(WIP )?[Oo]n [^:]+: /, "")}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
  {#if lfs?.installed && (lfs.patterns.length || lfs.files.length)}
    <section>
      <div class="section-row">
        <button class="section" onclick={() => toggle("lfs")} aria-expanded={!collapsed.lfs}>
          <span class="chev" class:closed={collapsed.lfs}>▾</span>LFS<span class="n">{lfs.files.length}</span>
        </button>
        <button class="ghost add" onclick={() => actions.lfsTrack()} title={t.lfsTrack} aria-label={t.lfsTrack}>+</button>
        <button class="ghost add" onclick={() => actions.lfsPull()} title={t.lfsPull} aria-label={t.lfsPull}>⤓</button>
      </div>
      {#if !collapsed.lfs}
        <ul>
          {#each lfs.patterns as p (p)}
            <li><span class="item static" title={t.lfsPattern}><span class="mark">✱</span><span class="name">{p}</span></span></li>
          {/each}
          {#each lfs.files as f (f.path)}
            <li><span class="item static" title={f.downloaded ? f.path : `${f.path} · ${t.lfsNotDownloaded}`}>
              <span class="mark" class:warn={!f.downloaded}>{f.downloaded ? "◆" : "◇"}</span><span class="name">{f.path}</span></span></li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
  {#if submodules.length}
    <section>
      <div class="section-row">
        <button class="section" onclick={() => toggle("subs")} aria-expanded={!collapsed.subs}>
          <span class="chev" class:closed={collapsed.subs}>▾</span>{t.submodules}<span class="n">{submodules.length}</span>
        </button>
        <button class="ghost add" onclick={() => actions.updateSubmodules()} title={t.updateSubmodules} aria-label={t.updateSubmodules}>⟳</button>
      </div>
      {#if !collapsed.subs}
        <ul>
          {#each submodules as s (s.path)}
            <li>
              <button class="item" title="{s.path} · {t.submoduleState[s.state]}" onclick={() => onopenrepo(s.path)}
                disabled={s.state === "notInitialized"}>
                <span class="mark" class:warn={s.state !== "ok"}>{s.state === "ok" ? "▣" : "!"}</span><span class="name">{s.path}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
  <section>
    <div class="section-row">
      <button class="section" onclick={() => toggle("wts")} aria-expanded={!collapsed.wts}>
        <span class="chev" class:closed={collapsed.wts}>▾</span>{t.worktrees}<span class="n">{worktrees.length}</span>
      </button>
      <button class="ghost add" onclick={() => actions.addWorktree(all.filter((r) => r.kind === "local").map((r) => r.name))}
        title={t.addWorktree} aria-label={t.addWorktree}>+</button>
    </div>
    {#if !collapsed.wts}
      <ul>
        {#each worktrees as w, i (w.path)}
          <li>
            <button class="item" title={w.path} ondblclick={() => i > 0 && onopenrepo(w.path)} oncontextmenu={(e) => worktreeMenu(e, w, i === 0)}>
              <span class="mark" class:warn={w.prunable}>{i === 0 ? "⌂" : w.prunable ? "⊘" : "⎇"}</span>
              <span class="name">{w.branch ?? w.head?.slice(0, 7) ?? w.path}</span>
              {#if w.locked}<span class="ab">🔒</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</nav>

<style>
  .sidebar { height: 100%; overflow-y: auto; padding: 8px 6px; display: flex; flex-direction: column; gap: 6px; }
  .filter {
    font: inherit; font-size: 12px; color: inherit; background: var(--bg); border: 1px solid var(--border);
    border-radius: var(--radius); padding: 4px 8px; margin: 0 4px 2px;
  }
  .filter:focus { border-color: var(--accent); outline: none; }
  ul { list-style: none; margin: 0; padding: 0; }
  .nested { padding-left: 14px; }
  .section-row { display: flex; align-items: center; }
  .section {
    flex: 1; display: flex; align-items: center; gap: 4px; background: none; border: none; padding: 4px 6px;
    font-size: 11px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.06em; color: var(--fg-2); text-align: left;
  }
  .n { margin-left: auto; font-weight: 500; }
  .add { padding: 0 8px; font-size: 15px; }
  .chev { display: inline-block; width: 12px; transition: transform var(--dur); font-size: 10px; }
  .chev.closed { transform: rotate(-90deg); }
  .item {
    width: 100%; display: flex; align-items: center; gap: 6px; background: none; border: none; border-radius: 5px;
    padding: 3px 8px; text-align: left; font-size: 12.5px;
  }
  .item:hover { background: var(--hover); }
  .item.current { font-weight: 600; }
  .remote { font-weight: 500; }
  .mark { width: 12px; flex: none; color: var(--accent); font-size: 11px; }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ab { font-size: 11px; color: var(--fg-2); font-family: var(--font-mono); }
  .mark.warn { color: var(--warn); }
  .item:disabled { opacity: 0.55; }
  .hidden-ref .name { opacity: 0.45; text-decoration: line-through; }
  .item.drop { box-shadow: inset 0 0 0 2px var(--accent); }
  .eye { font-size: 10px; color: var(--fg-2); opacity: 0; padding: 0 2px; }
  .item:hover .eye, .hidden-ref .eye { opacity: 1; }
  .gone { color: var(--warn); font-size: 11px; }
  .item.static { cursor: default; }
</style>

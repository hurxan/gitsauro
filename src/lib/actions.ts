// User-facing Git flows: confirmations, follow-up choices on known errors, then refresh.
import { api, toGitError } from "./api";
import { t } from "./i18n";
import { ask, progress } from "./ui.svelte";
import type { FlowKind, GitError, PullMode, Remote, ResetMode, Stash, Step, Worktree } from "./types";
import { open } from "@tauri-apps/plugin-dialog";
import { settings, applySettings } from "./settings.svelte";

export interface Ctx {
  refresh: () => Promise<void>;
  fail: (e: GitError) => void;
  remotes: () => Remote[];
}

export function createActions(ctx: Ctx) {
  /** Runs a call; returns the error instead of throwing. */
  async function tryCall(fn: () => Promise<unknown>): Promise<GitError | null> {
    try {
      await fn();
      return null;
    } catch (e) {
      return toGitError(e);
    }
  }

  /** Runs a call, reports any error, refreshes. Returns true on success. */
  async function run(fn: () => Promise<unknown>): Promise<boolean> {
    const err = await tryCall(fn);
    if (err) ctx.fail(err);
    await ctx.refresh();
    return !err;
  }

  async function net(op: string, fn: () => Promise<void>): Promise<GitError | null> {
    progress.op = op;
    progress.line = "";
    progress.percent = null;
    try {
      return await tryCall(fn);
    } finally {
      progress.op = null;
    }
  }

  /** Reports a network error (a user cancel is not an error) and refreshes. */
  async function finishNet(err: GitError | null) {
    if (err && err.kind !== "cancelled") ctx.fail(err);
    await ctx.refresh();
  }

  /** Splits "origin/feature/x" into its remote and branch using the configured remotes. */
  function splitRemote(full: string): [string, string] | null {
    const r = ctx
      .remotes()
      .filter((r) => full.startsWith(r.name + "/"))
      .sort((a, b) => b.name.length - a.name.length)[0];
    return r ? [r.name, full.slice(r.name.length + 1)] : null;
  }

  /** Remembers an identity as a profile (no duplicates). */
  function rememberProfile(name: string, email: string) {
    if (!settings.profiles.some((p) => p.name === name && p.email === email)) {
      settings.profiles = [...settings.profiles, { name, email }];
      applySettings();
    }
  }

  const a = {
    rememberProfile,
    lfsPull: async () => finishNet(await net("git lfs pull", api.lfsPull)),
    async lfsTrack() {
      const r = await ask({ title: t.lfsTrack, message: t.lfsTrackHint, input: { label: t.lfsPattern, value: "", placeholder: "*.psd" }, confirm: t.lfsTrackBtn });
      if (r) await run(() => api.lfsTrack(r.value));
    },
    /** Starts a git-flow branch, offering to set git-flow up first. */
    async flowStart(kind: FlowKind) {
      let flow = await api.gitflowConfig().catch(() => null);
      if (!flow) return;
      if (!flow.initialized) {
        if (!(await ask({ title: t.flowInitTitle, message: t.flowInitMessage(flow.main, flow.develop), confirm: t.flowInit }))) return;
        let err: GitError | null = null;
        flow = await api.gitflowInit().catch((e) => ((err = toGitError(e)), null));
        if (!flow) return err && ctx.fail(err);
      }
      const r = await ask({ title: t.flowStart[kind], input: { label: t.flowName(flow[kind]), value: "" }, confirm: t.create });
      if (r) await run(() => api.gitflowStart(kind, r.value.trim()));
    },
    async flowFinish(kind: FlowKind, name: string, flow: { main: string; develop: string }) {
      const into = kind === "feature" ? flow.develop : `${flow.main} + ${flow.develop}`;
      if (await ask({ title: t.flowFinish[kind], message: t.flowFinishMessage(name, into, kind !== "feature"), confirm: t.flowFinishBtn })) {
        await run(() => api.gitflowFinish(kind, name));
      }
    },
    /** Picks a saved identity (or a new one) for this repository's commits. */
    async chooseIdentity() {
      const cur = await api.identity().catch(() => null);
      const NEW = "\u0000new";
      const r = await ask({
        title: t.identityProfiles,
        message: cur?.name ? t.identityCurrent(cur.name, cur.email ?? "") : t.identityMessage,
        choices: [
          ...settings.profiles.map((p, i) => ({ value: String(i), label: p.name, hint: p.email })),
          { value: NEW, label: t.identityNew },
        ],
        confirm: t.identityApply,
      });
      if (!r) return;
      let p = settings.profiles[Number(r.choice)];
      if (r.choice === NEW || !p) {
        const n = await ask({
          title: t.identityNew,
          input: { label: t.identityName, value: "" },
          input2: { label: t.identityEmail, value: "", placeholder: "nome@esempio.it" },
          confirm: t.identityApply,
        });
        if (!n) return;
        p = { name: n.value.trim(), email: n.value2.trim() };
        rememberProfile(p.name, p.email);
      }
      await run(() => api.setIdentity(p.name, p.email, false));
    },

    fetch: async () => finishNet(await net("fetch", api.fetch)),
    fetchRemote: async (remote: string) => finishNet(await net("fetch", () => api.fetchRemote(remote))),
    pushBranch: async (branch: string) => finishNet(await net("push", () => api.pushBranch(branch, false))),
    updateBranch: async (branch: string) => finishNet(await net("fetch", () => api.updateBranch(branch))),

    async pull(mode: PullMode = "config") {
      let err = await net("pull", () => api.pull(mode));
      if (err?.kind === "divergent") {
        const r = await ask({
          title: t.divergentTitle,
          message: t.divergentMsg,
          choices: [
            { value: "rebase", label: t.pullRebase, hint: t.pullRebaseHint },
            { value: "merge", label: t.pullMerge, hint: t.pullMergeHint },
          ],
          confirm: t.pull,
        });
        if (!r) return ctx.refresh();
        err = await net("pull", () => api.pull(r.choice as PullMode));
      }
      await finishNet(err);
    },

    async push(force = false) {
      if (force && !(await ask({ title: t.forcePush, message: t.confirmForcePush, confirm: t.push, danger: true }))) return;
      const err = await net("push", () => api.push(force));
      if (err?.kind === "pushRejected") {
        const r = await ask({
          title: t.rejectedTitle,
          message: t.rejectedMsg,
          choices: [
            { value: "pull", label: t.pullFirst },
            { value: "force", label: t.forceWithLease, hint: t.forceWithLeaseHint },
          ],
          confirm: t.continue,
        });
        if (r?.choice === "pull") return a.pull();
        if (r?.choice === "force") return finishNet(await net("push", () => api.push(true)));
        return ctx.refresh();
      }
      await finishNet(err);
    },

    async newBranch(start: string | null) {
      const r = await ask({
        title: t.newBranch,
        input: { label: t.branchName, placeholder: "feature/nome" },
        check: { label: t.checkoutAfter, value: true },
        confirm: t.create,
      });
      if (r) await run(() => api.createBranch(r.value, start, r.checked));
    },

    checkout: (name: string) => run(() => api.checkoutBranch(name)),

    async checkoutRemote(full: string) {
      const parts = splitRemote(full);
      if (parts) await run(() => api.checkoutRemoteBranch(parts[0], parts[1]));
    },

    checkoutCommit: (hash: string) => run(() => api.checkoutCommit(hash)),

    async merge(rev: string, label: string, into: string) {
      const r = await ask({
        title: t.mergeTitle(label, into),
        choices: [
          { value: "auto", label: t.ffAuto, hint: t.ffAutoHint },
          { value: "noFf", label: t.noFf, hint: t.noFfHint },
          { value: "ffOnly", label: t.ffOnly, hint: t.ffOnlyHint },
        ],
        confirm: t.merge,
      });
      if (r) await run(() => api.merge(rev, r.choice as "auto" | "noFf" | "ffOnly"));
    },

    async renameBranch(name: string) {
      const r = await ask({ title: t.renameBranch, input: { label: t.branchName, value: name }, confirm: t.rename });
      if (r && r.value !== name) await run(() => api.renameBranch(name, r.value));
    },

    async deleteBranch(name: string) {
      if (!(await ask({ title: t.deleteBranch, message: t.confirmDeleteBranch(name), confirm: t.delete, danger: true }))) return;
      const err = await tryCall(() => api.deleteBranch(name, false));
      if (err?.kind === "notMerged") {
        if (await ask({ title: t.deleteBranch, message: t.confirmForceDelete(name), confirm: t.delete, danger: true })) {
          await run(() => api.deleteBranch(name, true));
        }
        return;
      }
      if (err) ctx.fail(err);
      await ctx.refresh();
    },

    async deleteRemoteBranch(full: string) {
      const parts = splitRemote(full);
      if (!parts) return;
      if (!(await ask({ title: t.deleteRemoteBranch, message: t.confirmDeleteRemote(full), confirm: t.delete, danger: true }))) return;
      await finishNet(await net("deleteRemote", () => api.deleteRemoteBranch(parts[0], parts[1])));
    },

    async addRemote() {
      const r = await ask({
        title: t.addRemote,
        input: { label: t.remoteName, value: ctx.remotes().length ? "" : "origin" },
        input2: { label: t.remoteUrl, placeholder: "git@server:gruppo/progetto.git" },
        confirm: t.add,
      });
      if (r) await run(() => api.addRemote(r.value, r.value2));
    },

    async renameRemote(name: string) {
      const r = await ask({ title: t.renameRemote, input: { label: t.remoteName, value: name }, confirm: t.rename });
      if (r && r.value !== name) await run(() => api.renameRemote(name, r.value));
    },

    async removeRemote(name: string) {
      if (await ask({ title: t.removeRemote, message: t.confirmRemoveRemote(name), confirm: t.remove, danger: true })) {
        await run(() => api.removeRemote(name));
      }
    },

    async control(action: "continue" | "skip" | "abort", label: string) {
      if (action === "abort" && !(await ask({ title: label, message: t.confirmAbort, confirm: t.abort, danger: true }))) return;
      await run(() => api.controlOperation(action));
    },

    copy: (text: string) => navigator.clipboard.writeText(text),

    async stash(paths: string[] = []) {
      const r = await ask({
        title: t.stashTitle,
        message: paths.length ? paths.join("\n") : undefined,
        input: { label: t.stashMessage },
        check: paths.length ? undefined : { label: t.stashUntracked, value: true },
        confirm: t.stash,
      });
      if (r) await run(() => api.stashPush(r.value, r.checked, paths));
    },

    stashApply: (s: Stash) => run(() => api.stashAct(s.index, s.hash, "apply")),
    stashPop: (s: Stash) => run(() => api.stashAct(s.index, s.hash, "pop")),
    async stashDrop(s: Stash) {
      if (await ask({ title: t.dropStash, message: t.confirmDropStash(s.message), confirm: t.delete, danger: true })) {
        await run(() => api.stashAct(s.index, s.hash, "drop"));
      }
    },

    async createTag(hash: string) {
      const r = await ask({
        title: t.createTag,
        input: { label: t.tagName, placeholder: "v1.0.0" },
        input2: { label: t.tagMessage, optional: true },
        confirm: t.create,
      });
      if (r) await run(() => api.createTag(r.value, hash, r.value2));
    },

    async deleteTag(name: string) {
      if (await ask({ title: t.deleteTag, message: t.confirmDeleteTag(name), confirm: t.delete, danger: true })) {
        await run(() => api.deleteTag(name));
      }
    },

    async pushTag(name: string | null) {
      const remote = await pickRemote();
      if (remote) await finishNet(await net("push", () => api.pushTag(remote, name)));
    },

    async deleteRemoteTag(name: string) {
      const remote = await pickRemote();
      if (!remote) return;
      if (await ask({ title: t.deleteRemoteTag, message: t.confirmDeleteRemoteTag(name, remote), confirm: t.delete, danger: true })) {
        await finishNet(await net("push", () => api.deleteRemoteTag(remote, name)));
      }
    },

    /** `hashes` newest first, as selected in the graph. */
    cherryPick: (hashes: string[]) => run(() => api.cherryPick([...hashes].reverse())),
    revert: (hashes: string[]) => run(() => api.revert(hashes)),

    async reset(hash: string, mode: ResetMode, branch: string) {
      if (mode === "hard" && !(await ask({ title: t.resetHard, message: t.confirmHardReset(branch, hash.slice(0, 7)), confirm: t.resetHard.replace("…", ""), danger: true }))) return;
      await run(() => api.reset(hash, mode));
    },

    rebaseOnto: (rev: string) => run(() => api.rebaseOnto(rev)),

    /** Loads the commits an interactive rebase onto `base` would rewrite; null on error. */
    async rebaseTodo(base: string) {
      try {
        return await api.rebaseTodo(base);
      } catch (e) {
        ctx.fail(toGitError(e));
        return null;
      }
    },

    rebaseInteractive: (base: string, steps: Step[]) => run(() => api.rebaseInteractive(base, steps)),

    updateSubmodules: async () => finishNet(await net("submodule update", api.updateSubmodules)),

    /** Creates a worktree in a folder next to the chosen parent; `locals` are existing branch names. */
    async addWorktree(locals: string[]) {
      const r = await ask({
        title: t.addWorktree.replace("…", ""),
        input: { label: t.worktreeBranch, placeholder: "feature/nome" },
        input2: { label: t.worktreeFolder, optional: true },
        confirm: t.continue,
      });
      if (!r) return;
      const parent = await open({ directory: true, title: t.chooseWorktreeParent });
      if (typeof parent !== "string") return;
      const sep = parent.includes("\\") ? "\\" : "/";
      const folder = (r.value2.trim() || r.value).replace(/[\\/]/g, "-");
      const path = parent.replace(/[\\/]$/, "") + sep + folder;
      const exists = locals.includes(r.value);
      await run(() => api.addWorktree(path, exists ? r.value : null, exists ? null : r.value));
    },

    async removeWorktree(w: Worktree) {
      const r = await ask({
        title: t.removeWorktree.replace("…", ""),
        message: t.confirmRemoveWorktree(w.path),
        check: { label: t.forceRemoveWorktree, value: false },
        confirm: t.removeWorktree.replace("…", ""),
        danger: true,
      });
      if (r) await run(() => api.removeWorktree(w.path, r.checked));
    },
  };

  /** The only remote, or the one the user picks. */
  async function pickRemote(): Promise<string | null> {
    const rs = ctx.remotes();
    if (rs.length === 0) {
      ctx.fail({ kind: "noRemote", message: "", stderr: "" });
      return null;
    }
    if (rs.length === 1) return rs[0].name;
    const r = await ask({ title: t.chooseRemote, choices: rs.map((x) => ({ value: x.name, label: x.name, hint: x.fetchUrl })), confirm: t.continue });
    return r?.choice ?? null;
  }
  return a;
}

export type Actions = ReturnType<typeof createActions>;

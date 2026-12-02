# GitSauro — project guide

Free, open-source desktop Git client (Windows, macOS, Linux), a lightweight GitKraken alternative.
No accounts, cloud, paid features or service integrations (GitHub/GitLab APIs, Jira…): only Git, done very well.
Priorities, in order: **correctness** (every operation behaves exactly like the terminal), **reliability**
(few mature dependencies), **security**, **lightness**, **polished UI**.

## Stack
- Backend: Rust 2021 (stable) + Tauri 2. Frontend: Svelte 5 (runes) + TypeScript + Vite, plain CSS with variables.
- Git engine: the system `git` binary (minimum 2.30, checked at startup with a clear error).
- Allowed crates: `tauri`, `tauri-plugin-dialog`, `serde`, `serde_json`, `thiserror`, `notify`, `tempfile` (tests);
  `anyhow` (binaries only), `tokio`, `tracing`, `which` if truly needed. Anything else: ask first, with a reason.
- Frontend dependencies: minimal, no UI library. The commit graph is drawn by hand on `<canvas>`.

## Layout
- `src-tauri/src/git/` — one module per area (status, diff, log, index, branch, remote, merge, rebase, stash, tag,
  blame, reflog, conflict, worktree, lfs, gitflow…). `runner.rs` is the **only** place that spawns processes.
- `src-tauri/src/commands/` — thin Tauri commands (glue only). `graph/` lane layout, `watcher/` file watching,
  `askpass.rs` credential prompts through the UI.
- `src/lib/api.ts` — the only `invoke()` caller, typed; `types.ts` mirrors the Rust structs; `i18n.ts` UI strings.
- `src/components/` — Graph, Diff, Staging, CommitPanel, MergeEditor, RebaseEditor, Sidebar, …

## Rules
- All Git logic lives in Rust; the frontend shows data and sends intents, never builds git commands.
- `runner.rs`: arguments as arrays (never a shell), `--` before paths, `LC_ALL=C`, `GIT_TERMINAL_PROMPT=0`,
  literal pathspecs, user config that alters output forced off; prefer `--porcelain=v2`, `-z`, NUL-separated
  `--format`. Timeouts, cancellation and `--progress` streaming for network operations.
- Auth is delegated to Git (ssh-agent, credential helpers, `GIT_ASKPASS` helper). Never store passwords or tokens.
- Errors: typed with `thiserror`, readable message (Italian and English) plus git's original stderr in "details".
- Destructive operations (reset --hard, force push, branch delete, stash drop, clean) always confirm;
  force push uses `--force-with-lease`.
- No git work on the main thread. Watcher: ~300 ms debounce, ignore changes GitSauro itself causes.
- Async replies must never land on another tab, file or selection; history page requests go through `serial()`.

## Security
- Minimal Tauri capabilities: no shell or generic fs access from the frontend, only registered commands.
- Strict CSP, no remote resources, no `eval`, no telemetry; the only network traffic is git's own.
- Validate every frontend input in Rust (paths inside the repo, ref names via `git check-ref-format`).
- Git output is untrusted: never render it as HTML.

## Performance targets
Cold start < 1 s · idle RAM < 150 MB · first graph screen of a 100k-commit repo < 1 s · installer < 15 MB · 60 fps scrolling.

## Quality
- Before changing a git module, write the integration test (`src-tauri/tests/`, temp repos via `tempfile`) that
  describes the behaviour; pure frontend helpers get `src/lib/*.test.ts`. Cover edge cases: spaces, unicode,
  newlines in names, binaries, CRLF, missing final newline, renames, hostile user config.
- When unsure how Git behaves, check it on a temporary repo instead of guessing.
- No `unwrap()`/`expect()` in production code unless a documented invariant.
- Known, deliberate limits are marked `shortcut: <limit>, <when to upgrade>`.
- After every change, all must pass:
  `cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
  and `npm run check && npm test && npm run build`. CI runs the same on Windows, macOS and Linux;
  watch for code that is only used under `#[cfg(unix)]`.
- UI testing in a browser against the real backend: `npm run dev` + `cd src-tauri && cargo run --example ui_bridge -- <repo> 1430`,
  then open `http://localhost:1420/tests/ui/index.html` (`window.__gz` fakes dialogs and can delay commands).
  Never test against the user's real repositories.

## Conventions
- Code, identifiers and comments in English; UI in Italian with English selectable (`it` and `en` in `i18n.ts`,
  same keys, no hard-coded UI text).
- Conventional Commits. Small functions, clear module responsibilities, document public functions.
- No new dependencies or features outside this guide without asking.
- Releases: bump the version in `package.json` and `src-tauri/tauri.conf.json`, push a `v*` tag; the Release
  workflow builds installers for every OS into a draft GitHub release.

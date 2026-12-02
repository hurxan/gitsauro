# GitSauro

A lightweight, free desktop Git client for Windows, macOS and Linux. No accounts, no cloud, no telemetry.
It drives the Git installed on your computer, so every operation behaves exactly like the terminal.

## Features

- **History**: all branches in a colored lane graph, smooth on 100,000+ commit repositories; search by message,
  author, hash, file or content; compare two commits or a commit with the working tree.
- **Changes**: stage, unstage and discard by file, hunk or single line; unified or side-by-side diffs (images too);
  commit, amend, GPG/SSH signing when configured in Git; edit text files in the app.
- **Branches and remotes**: create, rename, delete, checkout, merge (ff / no-ff), rebase; fetch, pull and push
  with progress and cancel.
- **Advanced**: interactive rebase with drag & drop, multiple cherry-pick and revert, stash (also partial), tags,
  reset, blame and file history, reflog, undo, submodules, worktrees, Git LFS, git-flow, identity profiles.
- **Conflicts**: three-way editor (base, ours, theirs) block by block, or your external merge tool.
- Tabs, light/dark theme, command palette (⌘/Ctrl+K), keyboard shortcuts, Italian and English UI.

## Install

Requires **Git 2.30+** (GitSauro tells you at startup if it's missing).
Download the package for your system from [Releases](https://github.com/hurxan/gitsauro/releases):
`.dmg` (macOS), `.msi`/`.exe` (Windows), `.AppImage`/`.deb`/`.rpm` (Linux).

> Packages are not signed. macOS: right-click the app → **Open** the first time.
> Windows SmartScreen: **More info** → **Run anyway**.

Authentication is handled by Git (ssh-agent, system credential helper); GitSauro never stores passwords or tokens.

## Shortcuts

⌘ on macOS, Ctrl on Windows and Linux.

| Keys | Action | Keys | Action |
|---|---|---|---|
| ⌘K | Command palette | ⌘B | New branch |
| ⌘O / ⌘T | Open repository (new tab) | ⌘Z | Undo last operation |
| ⌘W | Close tab | ⌘⇧F / ⌘⇧L / ⌘⇧P | Fetch / Pull / Push |
| ⌘1…9, Ctrl+Tab | Switch tab | ⌘+ / ⌘− | Zoom |
| ⌘R | Refresh | ⌘, | Settings |
| ⌘F | Search commits | ⌘Enter | Commit |
| ⌘0 | Local changes | Esc | Back to graph |

## Development

Requirements: Rust stable, Node.js 20+, Git 2.30+ and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```bash
npm install
npm run tauri dev      # run the app
npm run tauri build    # build installers
```

Checks (same as CI):

```bash
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
npm run check && npm test && npm run build
```

Project rules and architecture: [CLAUDE.md](CLAUDE.md). Commits follow [Conventional Commits](https://www.conventionalcommits.org/).

## License

[MIT](LICENSE)

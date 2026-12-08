# CodeDesk

A fast desktop terminal for AI coding agents (Claude Code, Codex, Antigravity CLI, Gemini CLI),
on your computer and on your servers. Terminal first, with a file panel, a file viewer and SSH.
Linux.

![CodeDesk: a terminal with tabs, the file panel, the viewer and an agent that needs you](assets/screenshots/main.png)

## Features

- **Tabs per folder.** Each tab is a real terminal in a project folder. Tabs, folders and
  layout come back after a restart.
- **See your agents at a glance.** Every tab shows if its agent is working, needs you or is
  done. A popup (and, if you like, a system notification and a sound) tells you when an agent in
  another tab needs you.
- **Usage.** How much of Claude's and Codex's 5-hour and weekly limits you have used.
- **File panel and viewer.** Browse the folder with git status, open files read-only with syntax
  colors, images included. File paths in the terminal output are clickable.
- **SSH.** Save hosts or import them from `~/.ssh/config`. With the small helper on the server,
  terminals keep running when you close the app or lose the connection, and come back when you
  reconnect.
- **Settings** in the app or as a plain `settings.json`. Fast: GPU drawing, big output stays
  smooth.

| Welcome | Settings |
| --- | --- |
| ![Welcome screen with recent folders](assets/screenshots/welcome.png) | ![Settings](assets/screenshots/settings.png) |

## Install

Download the newest version from the
[Releases page](https://github.com/reezanahamed/codedesk/releases/latest). It needs a 64-bit
(x86_64) Linux with glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36 or newer.

- **Ubuntu, Debian:** `sudo apt install ./CodeDesk_<version>_amd64.deb`
- **Fedora, openSUSE:** `sudo dnf install ./CodeDesk-<version>-1.x86_64.rpm`
- **Any Linux, no install (AppImage):** `chmod +x CodeDesk_<version>_amd64.AppImage`, then run it.
  On Ubuntu 22.04 and newer it needs FUSE 2: `sudo apt install libfuse2` (on 24.04:
  `libfuse2t64`).

CodeDesk updates itself: when a new version is ready it asks you to restart. A `.deb` or `.rpm`
install asks for your password to install the update.

The agents are not part of CodeDesk: install the ones you use (`claude`, `codex`, `agy`,
`gemini`) as their makers describe. Settings → Agents shows which ones CodeDesk found and can
install or update them for you.

## Use

1. **Open folder** (`Ctrl+Shift+O`) or **Connect to server** on the welcome screen.
2. Run an agent in the tab, for example `claude`. The tab's dot shows its state.
3. Open more tabs with `+` or `Ctrl+Shift+T`. Click the CodeDesk logo to go back to the welcome
   screen.
4. To see Claude's usage numbers, press **Connect** in the usage panel. CodeDesk then adds a
   small helper in front of your own Claude status line, which keeps working as before.

### Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl+Shift+T` | New tab in the same folder |
| `Ctrl+Shift+O` | New tab in another folder |
| `Ctrl+Shift+W` | Close tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Alt+1` … `Alt+9` | Go to tab 1 … 9 |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / paste |
| `Ctrl+Shift+F` | Find in the terminal |
| `Ctrl+Shift+B` | Show or hide the sidebar |
| `Ctrl+Shift+E` | Move between the sidebar and the terminal |
| `Ctrl+Shift+\` | Show or hide the viewer |
| `Ctrl+,` | Settings |
| `Ctrl+Shift+Q` | Quit |

### On servers

When you first connect to a server, CodeDesk asks to install its helper there
(`~/.aterm`, under 1 MB, no root needed). The helper keeps your terminals running on the server.
Without it everything else works, but a terminal ends when the connection does.

## Privacy

CodeDesk sends nothing about you or your work anywhere. It connects only to the servers you
choose and to GitHub, to check for a new version. Usage numbers come from files the agents
already write on your computer. SSH passwords and passphrases are saved only if you ask, and only
in your system keychain.

## Uninstall

1. **If you connected Claude usage:** first press **Disconnect** in CodeDesk (Settings → Agents,
   or in the usage panel). This puts your own Claude status line back. If you skip it, Claude
   keeps running the small helper script (`~/.local/share/codedesk/bin/codedesk-statusline`),
   which still works without the app; Disconnect in a later install removes it.
2. Remove the app:
   - `.deb`: `sudo apt remove code-desk`
   - `.rpm`: `sudo dnf remove code-desk`
   - AppImage: delete the file.
3. Optional, your settings and data (only if you don't want them back):
   `~/.config/dev.codedesk.desktop`, `~/.local/share/dev.codedesk.desktop`,
   `~/.local/share/codedesk`, and `~/.cache/dev.codedesk.desktop` if it exists. On servers you
   connected to: `~/.aterm`. Saved SSH passwords are in your system keychain.

## Build from source

Requirements: Rust (stable), Node 24+, pnpm, and the
[Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux):

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev \
  libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

```bash
pnpm install
pnpm tauri dev        # run the app
pnpm lint             # ESLint + Prettier + svelte-check + tsc
pnpm test             # frontend tests (Vitest)
pnpm e2e              # end-to-end tests in the real app
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

A copy built from source doesn't update itself.

Layout:

- `src/`: the window (Svelte 5, TypeScript). Only `src/lib/ipc/` talks to the Rust side.
- `src-tauri/`: the Tauri app (commands, state, logging).
- `crates/core-*`: the app's logic in plain Rust, tested without Tauri.
- `helper/`: `aterm-helper`, the small server program that keeps terminals running over SSH.
- `e2e/`: end-to-end tests.

## Contributing, security, license

- Bugs and ideas: [open an issue](https://github.com/reezanahamed/codedesk/issues). See
  [CONTRIBUTING.md](CONTRIBUTING.md).
- Security problems: please report them privately, see [SECURITY.md](SECURITY.md).
- [MIT License](LICENSE). Fonts: Inter and JetBrains Mono, under the SIL Open Font License
  (`src/assets/fonts/`).

# Changelog

All notable changes to this project. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
versions: [Semantic Versioning](https://semver.org/).

## 1.0.0 — 2026-12-08

The first public release, as **CodeDesk**.

### Added
- **Installers:** `.deb`, `.rpm` and AppImage for 64-bit Linux (glibc 2.35 or newer).
- **Updates:** CodeDesk checks for a new version, downloads it, and asks you to restart. Updates
  are signed. While agents run, it asks first, like closing does; your tabs come back after the
  restart. A `.deb` / `.rpm` install asks for your password to install the update.
- New app icon and logo; clicking the logo opens the welcome screen.
- The version is shown at the bottom of the Settings list.
- README with install, use, shortcuts, privacy and uninstall; contributing guide, security policy,
  code of conduct, issue forms. MIT License.

### Changed
- The app is now called **CodeDesk** (it was "aterminal"). Your settings, tabs, hosts and window
  size move over by themselves at the first start.
- The Claude status line helper moves to `~/.local/share/codedesk/bin/codedesk-statusline`; a
  connected Claude moves with it, your own status line command included.
- Terminals get `CODEDESK_SESSION_ID` (the old `ATERMINAL_SESSION_ID` still works).

## 0.9.0 — 2026-12-07

Hardening: faster, checked against speed budgets, reviewed for security, and tested end to end.
The last version before the release work (Phase 13).

### Added
- **Antigravity CLI** (`agy`), Google's successor of Gemini CLI, is a known agent: Install, Check for
  updates, continue the last conversation after a restart (`agy -c`).
- `Ctrl+Shift+E` moves the keyboard focus from the terminal to the sidebar and back.
- An error nothing else handled shows as "Something went wrong" instead of failing silently; a crash
  inside the app is written to the log file.

### Changed
- Faster: `cat` of a 100 MB file is about 35% faster; the start, the file panel, the viewer and the
  re-attach to a kept server terminal meet their speed budgets.
- **Open settings file** uses a text editor when the system's app for `.json` files is a browser.
- The text selection follows the accent color.

### Fixed
- Security review: control characters are removed from pasted text; git can't run a program from a
  repository's settings (`core.fsmonitor`); links in the terminal open only after a check; agent
  signals and titles have a size limit; the app's folders are private; hand-edited hosts are checked
  again; an SSH key file others can read is refused with the fix; Claude's settings are read again
  right before they are written.
- Dependencies: `serde_json` 1.0.157 (security advisories), `pin-project-lite` 0.2.19 (yanked).
- Many review fixes in every part: file panel through symlinks and renamed folders, SSH reconnects,
  the helper protocol, the PTY, the usage panel and the agents.

## 0.6.1 — 2026-12-06

Fixes from a code review of 0.6.0.

### Fixed
- A new terminal font size or font could apply only halfway (rows kept the wrong height).
- A setting just changed could jump back to its old value; after a broken settings file was deleted,
  no setting could be saved until a restart; if the file couldn't be written, a change was only half
  applied.
- **Remove helper** could report success while the helper kept running (home folder through a link),
  and froze the open server tabs when it failed.
- Server tabs were forgotten when their server couldn't be reached at the first start after a restart;
  they now come back at the next start. Their order and the active tab are kept while connecting.
- **Continue conversation** is hidden while a program runs in the tab, and an unused one stays for
  the next start.
- Settings → SSH no longer shows a helper version that may not be the one on the server.

## 0.6.0 — 2026-12-06

Settings, a safe close, and everything back after a restart. Feature-complete for v1.

### Added
- **Settings** (`Ctrl+,` or the gear): Terminal (font size, font, cursor, history, GPU drawing, paste
  warning), Shell (default shell, new tab in the same folder), Notifications (popup, system
  notification, sound), Agents (usage panel, Codex usage, Claude connect), SSH (helper: ask / always /
  never; servers with the helper and **Remove**), Look (accent color). Changes apply at once.
- The settings are a plain `settings.json` file (**Open settings file**); edits by hand apply live, a
  broken file falls back to the defaults with a warning and is kept as `settings.json.corrupt`.
- **Closing the app** while agents or other programs run on this computer asks first and lists them;
  server tabs kept by the helper are safe.
- **Tabs come back** after a restart: names, folders, order and the active tab. Server tabs connect
  again and show the terminal the helper kept, or a fresh shell in their folder.
- The window opens with its last size, position and maximized state.
- **Continue conversation**: a restored tab where claude, codex or gemini ran offers to continue the
  last conversation (`claude --continue`, `codex resume --last`, `gemini --resume latest`).

## 0.5.0 — 2026-12-06

Work on servers: terminals over SSH that keep running, and the server's files.

### Added
- Servers: save SSH hosts or import them from `~/.ssh/config`, log in with the SSH agent, a key file
  or a password, and open terminals on them.
- A new server's fingerprint is shown before connecting; a server whose key changed is blocked.
- When a connection drops, the app reconnects by itself (5 tries).
- With the small helper (asked once per server) terminals and agents on a server keep running when the
  connection drops or the app is closed. They continue after reconnecting, or are listed as "Still
  running". Closing a tab asks: keep it running or stop it. Without the helper a new shell starts.
- Server files: a server tab shows the server's files (path in green), with git marks and the
  read-only viewer ("On <server>"), updated about every 2 seconds. Big folders open quickly also on a
  slow line.
- **Open folder on <server>** (`Ctrl+Shift+O` on a server tab): type a path or pick a recent or
  listed folder; a new tab opens there. Recent server folders are on the welcome screen and in the
  `+` menu.
- Tab names show the server folder (`claude · prod:shop`); the status bar shows how fast the server
  answers.

### Fixed
- Terminal rows have the height of the design (22 px); they were about 29 px, so more lines fit now.

## 0.4.5 — 2026-12-02

More fixes for the file panel.

### Fixed
- File names sort as expected: `test.ts` comes before `test2.ts`, and `a-b` before `a1`.
- A folder that fails while it is being read (e.g. a network drive that drops) shows an error, not
  an empty or half-filled list.
- A file created just after you expand a folder no longer stays missing from the tree.
- When the system loses file events (a very large burst of changes), replaced folders keep updating
  afterwards.

## 0.4.4 — 2026-12-02

Fixes for the file panel and for freezes.

### Fixed
- Git marks keep updating after `git init` or `git clone .` in a folder that is already open.
- An expanded folder that is deleted and created again keeps updating.
- When the system's limit for watching files is reached, folders still open. A message says that
  they won't update by themselves.
- Slow disks and network drives no longer freeze the window while the app saves or checks folders.
  Recent folders that don't answer within 2 seconds are left out.
- One slow folder no longer blocks the files of the other tabs.
- If the app can't start, it shows why. Without a usable log folder it starts anyway.
- The numbers of a suspended codex no longer disappear when its terminal can't be checked once.

## 0.4.3 — 2026-12-02

Fixes for closing tabs.

### Fixed
- Closing a tab or quitting the app also ends a foreground program that ignores the polite request.
  Programs started with `nohup` or `setsid` keep running.
- Programs get time to save and print their last output when their tab closes, also while the
  window is behind with drawing.
- Ending a terminal no longer types Enter into a program that is still running.
- A tab with `exec sudo -i` closes instead of freezing.
- `echo prompt | claude` and `exec claude` are seen: the tab asks before it closes.
- A terminal that starts slowly no longer blocks the others (needed for SSH).

## 0.4.2 — 2026-12-02

Fixes for the usage numbers.

### Fixed
- codex started again right after quitting no longer shows the numbers of the one before.
- codex: when a new message can't be matched to one session, the old session's numbers no longer
  stay, unless that session fits too.
- Ctrl+Z and `fg`: the numbers of claude and codex come back.
- claude's context list works after node or bun was updated while claude runs.
- **Connect** works again after the app's data folder was deleted.
- **Disconnect** no longer shows an error when a busy claude writes a file at that moment.

## 0.4.1 — 2026-12-02

See which model runs, with which effort, and how full its context is.

### Added
- **Model · effort · context %** of the selected tab's claude or codex in the status bar. The
  colors change at 70% and 90%.
- **Details on click**: for claude the full context list, like `/context` (about 4 seconds, no
  tokens; MCP and some system tools count as Messages). For codex the totals.
- codex: model and context show a few seconds after your first message in the tab (and after
  `/new`). No setting is needed.

### Changed
- The **Connect Claude** window has a new text: the helper now also saves model, effort and
  context size. If you connected before, you are asked again before anything new is saved.

### Fixed
- The terminal was a few rows and columns too big and covered the top edge of the status bar.

## 0.4.0 — 2026-12-02

See how much of your Claude and Codex limits is used.

### Added
- **Usage panel** with real numbers: 5-hour and weekly limits of Claude Code and Codex, in %,
  with the reset time. Codex works by itself.
- **Connect Claude usage**: asks first, then adds a small helper to Claude Code's status line
  setting. Your own status line keeps working; **Disconnect** puts the setting back exactly.
  Only the usage numbers are saved. Pro, Max and Ultra plans (not with an API key).

### Changed
- Agents list: the **Update** button is now called **Check for updates**. It always shows for
  installed agents, because the app doesn't look up the latest version itself.

## 0.3.0 — 2026-12-02

Agent control: see what every agent is doing, and know when one needs you.

### Added
- **Agent states** on tab dots and in the status bar: working, needs you, done, error.
  Claude Code and Codex report them themselves (OSC 7501); for Gemini CLI, opencode,
  aider and older versions the app uses the window title, notifications, the bell and output.
- **Popup** when an agent in another tab needs you, with its question; a click goes to the
  tab. **System notification** when the window is in the background; a click opens the tab.
- **"Changed by claude · 1 min ago"** in the viewer.
- **Agents list** on the welcome screen: installed or not, version, Install / Update with the
  official command in a visible `install · <agent>` tab.
- **Back to your tabs** button on the welcome screen.
- **"gemini is not installed on this computer"** bar with Install, when the shell says
  "command not found" for claude, codex or gemini.

### Fixed
- Fast typing and automatic terminal replies can no longer arrive out of order.

## 0.2.0 — 2026-12-02

Files next to your terminal: a live file list and a read-only viewer.

### Added
- **Viewer** (read-only): syntax colors, line numbers, find (`Ctrl+F` inside the viewer),
  image preview, binary files with "Open with system app", and a question before showing
  files above 5 MB. Updates by itself when an agent changes the file and keeps the scroll
  position. Each folder remembers its open file.
- **Clickable file paths** in terminal output: `src/a.ts`, `src/a.ts:12:5`, compiler errors,
  grep, git diff, Python errors… open in the viewer at that line.
- **File panel** (style C): the selected tab's folder, folders first, natural order,
  fast for huge folders (only visible rows are drawn), live updates when files change,
  git marks `M` / `A` / `D` / `U`, `.gitignore`d entries dimmed, keyboard navigation and
  type-to-find, right-click menu (copy path, copy relative path, new tab here, reveal in
  file manager), Refresh and Collapse all. Each folder keeps its expanded folders and scroll.
- **Status bar**: current git branch.

## 0.1.0 — 2026-12-01

First usable version: a fast multi-tab terminal for Linux.

### Added
- **Terminal**: your login shell in a real terminal (xterm.js, WebGL with DOM fallback),
  256 colors / true color, emoji and CJK widths, clickable links, copy `Ctrl+Shift+C`,
  paste `Ctrl+Shift+V` (asks first for multi-line paste at a plain prompt), find `Ctrl+Shift+F`.
- **Tabs, each with its own folder**: label `<program> · <folder>` that follows the running
  program (`bash · shop` → `claude · shop`), rename by double-click, drag to reorder,
  close with button / middle-click / `Ctrl+Shift+W`, warning before closing a tab where a
  program still runs. Tabs keep running (and keep their scrollback) in the background.
- **New tabs**: `+` menu (new tab here, new tab in folder…, recent folders),
  `Ctrl+Shift+T` (same folder), `Ctrl+Shift+O` (folder picker). Switch with `Ctrl+Tab`,
  `Ctrl+Shift+Tab`, `Alt+1…9`.
- **Welcome screen**: Open folder, Just a terminal, recent folders. The next start reopens
  the last folder you worked in.
- **App shell**: custom title bar, resizable sidebar and viewer (sizes remembered),
  status bar. File list, viewer, usage and SSH show placeholders until their versions.

### Known limits
- File list (0.2.0), viewer (0.2.0), agent states (0.3.0), usage (0.4.0) and SSH (0.5.0)
  are not built yet.
- `cat` of a 100 MB file takes about 2.5× as long as GNOME Terminal (work planned for 0.9.0).

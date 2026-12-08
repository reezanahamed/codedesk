/**
 * App-wide limits and timings for the frontend. Rust has the same kind of list in
 * `core_common::limits`. Design values (colors, sizes) belong in theme/tokens.css.
 * Filled phase by phase.
 */

/** Text shown while a value is still loading. */
export const LOADING_PLACEHOLDER = '…'

// ---- Layout (ui-spec §3). Widths in px; the user can resize within limits. ----

/** Sidebar (files / SSH hosts + usage panel). */
export const SIDEBAR_WIDTH = { default: 270, min: 180, max: 480 } as const

/** Viewer panel. Its max is a share of the window width, not a fixed px value. */
export const VIEWER_WIDTH = { default: 400, min: 280, maxWindowRatio: 0.6 } as const

/** Arrow-key resize step for splitters, and the bigger step with Shift held. */
export const SPLITTER_KEY_STEP = 10
export const SPLITTER_KEY_STEP_LARGE = 50

/** Wait this long after the last layout change before saving it (drags fire often). */
export const LAYOUT_SAVE_DEBOUNCE_MS = 300
/** State key of the open tabs (they come back after a restart). */
export const OPEN_TABS_STATE_KEY = 'open-tabs'
/** Wait this long after a tab change before saving the tabs. */
export const TABS_SAVE_DEBOUNCE_MS = 300

/** Key of the layout entry in the Rust state store (`config_get` / `config_set`). */
export const LAYOUT_STATE_KEY = 'layout'

// ---- Usage panel (ui-spec §5.4) ----

/** At or above this percentage a usage bar turns warning color. */
export const USAGE_WARNING_PERCENT = 70
/** At or above this percentage a usage bar turns danger color. */
export const USAGE_DANGER_PERCENT = 90

/** Numbers older than this get their own "2 hours ago" and the note about this computer. */
export const USAGE_OLD_MS = 60 * 60_000

/** State key: the "Show your Claude usage limits?" question was already shown by itself. */
export const USAGE_ASKED_STATE_KEY = 'claude-usage-asked'

/** State key: users connected before v0.4.1 were asked about model, effort and context. */
export const SESSION_INFO_ASKED_STATE_KEY = 'claude-session-info-asked'

// ---- Popups ----

/** Info toasts close by themselves after this long. Errors stay until dismissed. */
export const INFO_TOAST_TIMEOUT_MS = 5000

// ---- Terminal (Phase 02) ----

/** After the font of Settings → Terminal → Font, in case it can't be loaded. */
export const TERMINAL_FONT_FALLBACK = 'ui-monospace, monospace'

/** Wait this long after the panel/window stops resizing before resizing the PTY. */
export const TERMINAL_RESIZE_DEBOUNCE_MS = 50

/**
 * Acknowledge drawn output to Rust in steps of this many bytes (flow control).
 * Mirrors `PTY_FLOW_ACK_STEP_BYTES` in core-common/src/limits.rs; must stay well
 * below the Rust high watermark (2 MB) or output could stall. Each ack is an IPC
 * round trip: fewer acks made `cat` 100 MB much faster (decision #239).
 */
export const TERMINAL_ACK_STEP_BYTES = 512 * 1024

/** Size used before the first fit (classic 80×24). */
export const TERMINAL_DEFAULT_SIZE = { cols: 80, rows: 24 } as const

/**
 * Longest text taken from a program's escape sequences (window title, agent
 * status, notifications). Longer ones are cut (titles) or ignored (signals): a
 * program could otherwise send megabytes per sequence to the app (12.18).
 */
export const TERMINAL_SIGNAL_MAX_CHARS = 4096

/** Pasted text with more lines than this is previewed this far in the paste warning. */
export const PASTE_PREVIEW_MAX_LINES = 8

// ---- Tabs (Phase 03) ----

/** Recent folders shown in the + menu, on the welcome screen and in screen 11. */
export const RECENT_FOLDERS_SHOWN = 5

/** Wait this long after switching tabs before saving the "last folder" (fast tab cycling). */
export const LAST_FOLDER_SAVE_DEBOUNCE_MS = 500

/** A tab must be dragged this far (px) before it starts to move (a click is not a drag). */
export const TAB_DRAG_THRESHOLD_PX = 5

/** `Alt+1` … `Alt+9` go to tabs 1–9 (ui-spec §6). */
export const TAB_SHORTCUT_COUNT = 9

/** Label word for a tab whose program isn't known yet. */
export const UNKNOWN_PROGRAM_LABEL = 'shell'

/** Label word for server tabs: which program runs there isn't known without the helper. */
export const SERVER_PROGRAM_LABEL = 'bash'

/** Encoding in the status bar (all text files are shown as UTF-8). */
export const ENCODING_LABEL = 'UTF-8'

// ---- SSH (Phase 08) ----

/** Port for new hosts; mirrors `DEFAULT_PORT` in core-ssh. */
export const SSH_DEFAULT_PORT = 22
/** Suggested key file for a new host (OpenSSH's default key type). */
export const SSH_DEFAULT_KEY_PATH = '~/.ssh/id_ed25519'
export const SSH_MAX_PORT = 65535

/** Longest wait for a connection's "connected" message after `ssh_connect` answered
 * (the two can arrive in any order, decision #115). */
export const SSH_CONNECTED_WAIT_MS = 2000

/** The status bar measures the time to the shown server this often (Phase 10). */
export const SSH_ROUND_TRIP_POLL_MS = 10_000

/** Redraw "Reconnecting in 3 s…" this often. */
export const RECONNECT_COUNTDOWN_TICK_MS = 250

/** A program on a server without output for this long is "quiet", not "working". */
export const SERVER_SESSION_QUIET_MS = 10_000

/** The hosts view asks this often what still runs on the servers. */
export const SERVER_SESSIONS_POLL_MS = 10_000

// ---- Lists & file panel (Phase 04) ----

/** Rows drawn above and below the visible part of a virtual list. */
export const VIRTUAL_LIST_OVERSCAN = 8

/** Rows a virtual list draws before it knows its own height. */
export const VIRTUAL_LIST_UNMEASURED_ROWS = 40

/** Type-to-find in a tree: keys typed within this time form one search word. */
export const TREE_TYPEAHEAD_RESET_MS = 700

/** After expanding/collapsing stops for this long, tell Rust which folders to watch. */
export const FILES_WATCH_DIRS_DEBOUNCE_MS = 200

// ---- Viewer (Phase 05) ----

/** Text files above this ask before opening; mirrors `VIEWER_MAX_FILE_BYTES` in Rust. */
export const VIEWER_MAX_FILE_BYTES = 5 * 1024 * 1024

/** Find in viewer stops counting (and marking) matches here. */
export const VIEWER_FIND_MAX_MATCHES = 5000

/** Terminal text searched for file paths around the hovered row (wrapped rows joined). */
export const FILE_LINK_MAX_LINE_CHARS = 4096

/** Paths checked per hovered line; mirrors `FS_FIND_FILES_MAX` in core-common/src/limits.rs. */
export const FILE_LINK_MAX_CANDIDATES = 64

/** After the start: load and warm up the viewer's code (CodeMirror), when nothing else runs. */
export const VIEWER_PRELOAD_DELAY_MS = 2000

// ---- Agents (Phase 06) ----

/** Signals per `agent_signals` call; mirrors `AGENT_SIGNALS_MAX` in core-common/src/limits.rs. */
export const AGENT_SIGNALS_MAX = 64

/** Collect signals this long before sending them (spinners change the title 10× a second). */
export const AGENT_SIGNALS_FLUSH_MS = 50

/** At most one system notification per tab in this time. */
export const AGENT_NOTIFY_INTERVAL_MS = 5000

/** "Changed by claude · 1 min ago" is redrawn this often. */
export const CLOCK_TICK_MS = 30_000

// ---- Remote files (Phase 10) ----

/** The server folder picker lists the typed folder after typing stops this long. */
export const SERVER_FOLDERS_LIST_DEBOUNCE_MS = 200

/** Id of the settings tab in the tab bar (terminal tabs have UUIDs, so no clash). */
export const SETTINGS_TAB_ID = 'settings'
/** Label of the settings tab (mockup screen 4). */
export const SETTINGS_TAB_LABEL = 'settings'

/** Choices of Settings → Terminal → History (lines kept per tab). */
export const SCROLLBACK_CHOICES = [1_000, 5_000, 10_000, 50_000, 100_000] as const

/**
 * The short sound with an agent notification (Settings → Notifications → Sound):
 * two soft tones made with Web Audio, so no sound file ships with the app.
 */
export const ALERT_SOUND = {
  /** Hz, played one after the other. */
  tones: [880, 1320],
  toneSeconds: 0.12,
  /** 0–1: quiet, it should not startle. */
  volume: 0.15,
  /** Each tone fades to this volume (an exponential fade can't reach 0). */
  fadeTo: 0.001,
} as const

/** Title of the popup for an error nothing else handled (12.20; the E2E tests look for it). */
export const UNEXPECTED_ERROR_TITLE = 'Something went wrong'

/** First update check after the start (13.8): not while the app is starting. */
export const UPDATE_FIRST_CHECK_DELAY_MS = 30_000
/** Then every 6 hours, for apps that stay open for days. */
export const UPDATE_CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000

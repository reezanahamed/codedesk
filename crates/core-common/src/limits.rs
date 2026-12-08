//! App-wide limits and timings (Rust side). The frontend has its own list in
//! `src/lib/constants.ts`.

use std::time::Duration;

/// Terminal output is sent to the UI at most this often (tech-spec §4): one frame
/// at 60 Hz. The first output after a quiet time goes at once (a typed key's echo).
/// Was 8 ms: during `cat` 100 MB the page then got twice as many messages to
/// write and draw (decision #239).
pub const PTY_OUTPUT_BATCH_INTERVAL: Duration = Duration::from_millis(16);

/// ...or as soon as this many bytes are waiting (tech-spec §4). Was 64 KB: with
/// 512 KB, the 16 ms interval and 512 KB acks, `cat` 100 MB took 11.6 s instead
/// of 17.7 s (decision #239). 1 MB was no faster. Parsing a full batch takes
/// ~50 ms on the user's laptop, well under the 500 ms "no freeze" limit.
pub const PTY_OUTPUT_BATCH_MAX_BYTES: usize = 512 * 1024;

/// Files bigger than this open in "large file" mode (tech-spec §5 core-fs).
pub const VIEWER_MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

/// Images up to this size are previewed (photos are often above 5 MB); bigger
/// ones only offer "Open with system app".
pub const VIEWER_MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// Most paths checked per `fs_find_files` call (one hovered terminal line).
pub const FS_FIND_FILES_MAX: usize = 64;

/// A NUL byte in this many first bytes marks a file as binary (tech-spec §5 core-fs).
pub const BINARY_SNIFF_BYTES: usize = 8 * 1024;

/// Output kept per session by `aterm-helper` for replay (tech-spec §6): 2 MB, plus what
/// can arrive before the program is paused, so a slow app never misses anything.
pub const HELPER_RING_BUFFER_BYTES: usize =
    PTY_FLOW_HIGH_WATERMARK_BYTES + 2 * PTY_READ_BUFFER_BYTES;

/// Largest message between the app and the helper, without its length.
pub const HELPER_FRAME_MAX_BYTES: usize = 1024 * 1024;

/// Most output bytes in one message; more input than this must be split, too.
pub const HELPER_CHUNK_BYTES: usize = 64 * 1024;

// Output and input must fit into a message with room to spare for the other fields.
const _: () = assert!(HELPER_CHUNK_BYTES * 2 <= HELPER_FRAME_MAX_BYTES);

/// Text a server may print (`.bashrc`) before the helper's first bytes.
pub const HELPER_NOISE_MAX_BYTES: usize = 64 * 1024;

/// Most sessions of one helper.
pub const HELPER_SESSIONS_MAX: usize = 100;

/// The helper's daemon ends after this long without sessions and without an app.
pub const HELPER_IDLE_EXIT: Duration = Duration::from_secs(5 * 60);

/// The end of a program is kept this long for an app that was away at that moment.
pub const HELPER_ENDED_KEEP: Duration = Duration::from_secs(60 * 60);

/// An app that is behind and draws nothing for this long counts as gone: the program
/// must not wait for a network that is dead (servers often notice only after minutes).
pub const HELPER_STALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Starting the helper's daemon is given up after this long...
pub const HELPER_START_TIMEOUT: Duration = Duration::from_secs(5);

/// ...it is started again after this long without an answer...
pub const HELPER_START_RETRY: Duration = Duration::from_millis(500);

/// ...and looked for this often.
pub const HELPER_START_POLL: Duration = Duration::from_millis(20);

/// How often the daemon looks whether it is still needed and can still be reached.
pub const HELPER_IDLE_CHECK: Duration = Duration::from_secs(1);

/// Wait after a failed try to accept an app, e.g. because of too many open files.
pub const HELPER_ACCEPT_RETRY: Duration = Duration::from_millis(400);

/// Most characters of the computer's name in the name of the socket. Socket paths may
/// have about 100 bytes.
pub const HELPER_HOST_MAX_CHARS: usize = 16;

/// An empty terminal starts at a new line if one begins this soon, not in the middle of
/// a line, a color or a character.
pub const HELPER_LINE_START_SEARCH_BYTES: usize = 8 * 1024;

/// Longest list of terminal modes looked at in one sequence; real ones are much shorter.
pub const HELPER_MODE_PARAMS_MAX_BYTES: usize = 64;

/// Most terminal modes remembered per session. Terminals know about 50.
pub const HELPER_MODES_MAX: usize = 64;

/// How long a terminal keeps the wrong size that makes programs draw everything again.
/// Programs that look too late see no change at all.
pub const HELPER_REDRAW_NUDGE: Duration = Duration::from_millis(100);

/// Copying the helper to a server is given up after this long (0.8 MB on a slow line).
pub const HELPER_UPLOAD_TIMEOUT: Duration = Duration::from_secs(180);

/// The helper on a server must say hello after this long. Longer than
/// [`HELPER_START_TIMEOUT`], so that its own error message arrives.
pub const HELPER_HELLO_TIMEOUT: Duration = Duration::from_secs(15);

/// A program that should end on a server: after this long without news its tab closes
/// anyway. Longer than [`PTY_KILL_GRACE`] on the server and the way back.
pub const HELPER_KILL_WAIT: Duration = Duration::from_millis(1500);

// On app quit, terminals get the chance to end properly.
const _: () = assert!(HELPER_KILL_WAIT.as_millis() < PTY_SHUTDOWN_TIMEOUT.as_millis());

/// A short command on a server must be done after this long...
pub const SSH_COMMAND_TIMEOUT: Duration = Duration::from_secs(20);

/// ...and may print this much.
pub const SSH_COMMAND_MAX_BYTES: usize = 256 * 1024;

/// One SFTP request for the file panel or viewer (list, stat, a part of a file)
/// gets no answer after this long: the connection is probably gone.
pub const SSH_SFTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Waiting times before each automatic reconnect; after the last one the app gives up
/// (5 tries, tech-spec §5 core-ssh).
pub const SSH_RECONNECT_DELAYS: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
];

/// A login that ended: how long to wait for the connection's last news, which says
/// whether the server hung up (a refusal) or the network broke (try again).
pub const SSH_LOGIN_END_WAIT: Duration = Duration::from_secs(2);

/// Starting a terminal on a connected server is given up after this long.
pub const SSH_TERMINAL_START_TIMEOUT: Duration = Duration::from_secs(15);

/// Output of one channel a server may send ahead of us. All terminals of a server
/// share one connection and russh stops reading it when one channel's buffer is full,
/// so both values are smaller than russh's (2 MB, 100): `Ctrl+C` must stay quick.
pub const SSH_WINDOW_BYTES: u32 = 1024 * 1024;

/// Packets (at most 32 KB each) kept per channel before that happens.
pub const SSH_CHANNEL_BUFFER_PACKETS: usize = 16;

/// On app quit, wait at most this long for saying goodbye to the servers.
pub const SSH_SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(500);

/// Opening the network connection to a server is given up after this long.
pub const SSH_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// The encrypted connection (without login) must be ready after this long.
pub const SSH_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);

/// A server with several addresses: try the next one after this long without an
/// answer (the value RFC 8305 recommends).
pub const SSH_NEXT_ADDRESS_DELAY: Duration = Duration::from_millis(250);

/// The server must answer a login step after this long. Long, because the answer can
/// wait for a person (a push message on the phone); OpenSSH servers give up after the
/// same time.
pub const SSH_LOGIN_STEP_TIMEOUT: Duration = Duration::from_secs(120);

/// Nothing heard from a server for this long: ask if it is still there...
pub const SSH_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(10);

/// ...and give up after this many questions without an answer.
pub const SSH_KEEPALIVE_MAX: usize = 3;

/// Folder listing requests on their way at once (OpenSSH answers 100 names each):
/// a 5k-file folder takes about 4 round trips instead of 50.
pub const SSH_SFTP_READDIR_IN_FLIGHT: usize = 16;

/// Longest wait for the answer when measuring the time to the server.
pub const SSH_ROUND_TRIP_TIMEOUT: Duration = Duration::from_secs(5);

/// Most keys of the SSH agent tried per login. Servers close the connection after
/// 6 failed tries (OpenSSH `MaxAuthTries`).
pub const SSH_AGENT_MAX_KEYS: usize = 5;

/// How often a wrong password or passphrase may be typed again.
pub const SSH_SECRET_TRIES: u32 = 3;

/// Most rounds of questions a server may ask during one login.
pub const SSH_QUESTION_ROUNDS_MAX: usize = 10;

/// Most saved SSH hosts.
pub const SSH_HOSTS_MAX: usize = 200;

/// Longest name, address or user of an SSH host.
pub const SSH_FIELD_MAX_CHARS: usize = 255;

/// Largest `~/.ssh/config` (or included file), `known_hosts` or key file read.
pub const SSH_FILE_MAX_BYTES: u64 = 4 * 1024 * 1024;

/// How deep `Include` in `~/.ssh/config` may go (same limit as OpenSSH).
pub const SSH_INCLUDE_MAX_DEPTH: usize = 16;

/// Number of daily log files kept in the app's log folder.
pub const LOG_FILES_KEPT: usize = 7;

/// Longest allowed key in the app state store (`core-config`).
pub const CONFIG_KEY_MAX_LEN: usize = 64;

/// Largest JSON value (serialized bytes) one state key may hold. State is small
/// (layout, tabs, recent folders); this stops a buggy caller from filling the disk.
pub const CONFIG_VALUE_MAX_BYTES: usize = 64 * 1024;

/// Unacknowledged terminal output (bytes sent to the UI but not yet drawn) above
/// which the PTY reader pauses. Keeps `cat huge-file` from flooding the webview, so
/// `Ctrl+C` still works right away (flow control, like VS Code's terminal).
pub const PTY_FLOW_HIGH_WATERMARK_BYTES: usize = 2 * 1024 * 1024;

/// The UI acknowledges drawn output in steps of about this many bytes (mirror:
/// `TERMINAL_ACK_STEP_BYTES` in `src/lib/constants.ts`). Must stay
/// well below [`PTY_FLOW_HIGH_WATERMARK_BYTES`] or reading could stall for good.
/// Was 128 KB: each ack is an IPC round trip, which is slow in WebKitGTK
/// (decision #239).
pub const PTY_FLOW_ACK_STEP_BYTES: usize = 512 * 1024;

// Checked at compile time: acks must come in small steps compared to the
// watermark, or the reader could wait forever for an ack that never comes.
const _: () = assert!(PTY_FLOW_ACK_STEP_BYTES * 4 <= PTY_FLOW_HIGH_WATERMARK_BYTES);

/// Read buffer for one PTY read call.
pub const PTY_READ_BUFFER_BYTES: usize = 64 * 1024;

/// After the shell exits, wait at most this long for its last output before
/// reporting the exit (a background job can keep the PTY open forever).
pub const PTY_EXIT_DRAIN_TIMEOUT: Duration = Duration::from_millis(200);

/// After a polite hang-up (SIGHUP), a program gets this long to quit before it is
/// killed for good (SIGKILL).
pub const PTY_KILL_GRACE: Duration = Duration::from_millis(500);

/// During that time: how often to look whether everything has ended.
pub const PTY_KILL_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// On app quit, wait at most this long for all terminal programs to end.
pub const PTY_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

/// Largest terminal size accepted from the UI (columns or rows).
pub const PTY_MAX_DIMENSION: u16 = 2000;

/// Value of `TERM` for every terminal session (tech-spec §5 core-pty).
pub const PTY_TERM: &str = "xterm-256color";

/// Environment variable with the terminal's [`crate::SessionId`], set in every
/// terminal. `core-usage/src/statusline.sh` reads it (same name there).
pub const SESSION_ID_ENV: &str = "CODEDESK_SESSION_ID";

/// Its name before the rename to CodeDesk (13.2, decision #251). Never set any
/// more, and removed from new terminals (an app started from an old terminal has
/// it); the status line helper still reads it as a fallback.
pub const OLD_SESSION_ID_ENV: &str = "ATERMINAL_SESSION_ID";

/// Value of `COLORTERM`: tells programs 24-bit color works (tech-spec §5 core-pty).
pub const PTY_COLORTERM: &str = "truecolor";

/// How often the foreground program of every terminal is checked (tab labels:
/// `bash` → `claude`). Short enough to feel instant, cheap enough to not matter.
pub const PTY_FOREGROUND_POLL_INTERVAL: Duration = Duration::from_millis(400);

/// Recent folders kept in the state file (newest first, no duplicates).
pub const RECENT_FOLDERS_MAX: usize = 10;

/// Recent server folders kept in the state file, all servers together.
pub const RECENT_SERVER_FOLDERS_MAX: usize = 20;

/// Saved folders that don't answer within this time (a dead network drive) count as
/// missing. Long enough for most sleeping disks.
pub const FOLDER_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// On app quit, wait at most this long for `state.json` to be saved.
pub const STATE_SAVE_TIMEOUT: Duration = Duration::from_secs(1);

/// File watcher: wait for this much quiet time before reporting changed folders,
/// so a burst (an agent writing 50 files, `git checkout`) becomes one refresh.
pub const FS_WATCH_DEBOUNCE: Duration = Duration::from_millis(100);

/// ...but report at least this often during a long burst, so the tree keeps
/// moving (acceptance: changes visible within 1 s).
pub const FS_WATCH_MAX_DELAY: Duration = Duration::from_millis(400);

/// A watched folder that is gone (or couldn't be watched) is tried again this often,
/// so a deleted and re-created open folder gets live updates again.
pub const FS_WATCH_RETRY_INTERVAL: Duration = Duration::from_secs(2);

/// Watch by polling (servers, decision #195): list the watched folders this often...
pub const FS_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// ...or this often once nothing changed for `FS_POLL_IDLE_AFTER`...
pub const FS_POLL_IDLE_INTERVAL: Duration = Duration::from_secs(5);

/// ...(the time without a change after which polling slows down)...
pub const FS_POLL_IDLE_AFTER: Duration = Duration::from_secs(60);

/// ...and wait at least this many times as long as the last round took, so a
/// slow line or many open folders never keep the connection busy.
pub const FS_POLL_BUSY_FACTOR: u32 = 4;

/// Folders listed at the same time in one polling round.
pub const FS_POLL_CONCURRENCY: usize = 8;

/// Most entries returned for one folder. Bigger folders are cut (and say so);
/// keeps one listing from flooding the UI. 10k entries must work (tech-spec §8).
pub const FS_LIST_MAX_ENTRIES: usize = 50_000;

/// A `git status` call that runs longer than this is stopped (huge repo,
/// network drive, a stuck lock). The tree then shows no marks.
pub const GIT_STATUS_TIMEOUT: Duration = Duration::from_secs(10);

/// After a failed check of which repo an open folder is in, the next file change
/// checks again, then at most this often.
pub const GIT_REPO_RETRY_INTERVAL: Duration = Duration::from_secs(30);

/// Most `git status` output read; beyond this the marks are cut (and say so).
pub const GIT_STATUS_MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

/// Most file marks sent to the UI for one folder.
pub const GIT_STATUS_MAX_MARKS: usize = 50_000;

/// An OSC 7501 report longer than this is ignored (the protocol's own limit).
pub const AGENT_REPORT_MAX_BYTES: usize = 4096;

/// Records kept per terminal (OSC 7501: at least 64, at most 256).
pub const AGENT_RECORDS_MAX: usize = 64;

/// Most characters of an agent's message shown in popups and notifications.
pub const AGENT_MESSAGE_MAX_CHARS: usize = 200;

/// Most signals accepted per `agent_signals` call (mirror:
/// `AGENT_SIGNALS_MAX` in `src/lib/constants.ts`).
pub const AGENT_SIGNALS_MAX: usize = 64;

/// An agent that reports nothing itself counts as done after this long without output.
pub const AGENT_QUIET: Duration = Duration::from_secs(3);

/// Output this soon after a key press is an echo, not work. A bell this soon is
/// about the key (e.g. nothing to delete), not a call for attention.
pub const AGENT_ECHO: Duration = Duration::from_millis(700);

/// How often quiet agents are looked for.
pub const AGENT_TICK_INTERVAL: Duration = Duration::from_millis(500);

/// "command not found" is looked for this long after Enter...
pub const NOT_FOUND_WINDOW: Duration = Duration::from_secs(3);

/// ...and only in this many bytes of output.
pub const NOT_FOUND_MAX_BYTES: usize = 8 * 1024;

/// A file counts as changed by an agent from this long before the agent was seen
/// working (detection can be late)...
pub const ATTRIBUTION_SLACK_BEFORE_MS: u64 = 1000;

/// ...until this long after (the report can come before the last write).
pub const ATTRIBUTION_SLACK_AFTER_MS: u64 = 2000;

/// Finished working times remembered for "changed by <agent>".
pub const ATTRIBUTION_MAX_PERIODS: usize = 500;

/// Looking for installed agents is given up after this long (a slow `.bashrc`).
pub const AGENT_CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// Most output read when looking for installed agents.
pub const AGENT_CHECK_MAX_BYTES: usize = 256 * 1024;

/// Most of a helper program's error output kept for its error line; the rest is
/// read and dropped.
pub const PROCESS_ERROR_KEEP_BYTES: u64 = 4 * 1024;

/// Most characters of a system notification's title or text.
pub const NOTIFICATION_MAX_CHARS: usize = 300;

/// How often the usage files of claude and codex are looked at. Looking costs one
/// `stat` per Codex session file; files are only read when something changed.
pub const USAGE_POLL_INTERVAL: Duration = Duration::from_secs(5);

/// The end of a Codex session file is read in steps: first this much...
pub const USAGE_CODEX_TAIL_BYTES: u64 = 64 * 1024;

/// ...then 8 times more each time, up to this much (one line can hold a whole tool output).
pub const USAGE_CODEX_TAIL_MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Most Codex session files read for one look.
pub const USAGE_CODEX_MAX_FILES: usize = 30;

/// A saved Claude limits file is smaller than this.
pub const USAGE_CLAUDE_MAX_BYTES: u64 = 16 * 1024;

/// Saved Claude limits older than this are deleted (the longest window is 7 days).
pub const USAGE_CLAUDE_KEEP: Duration = Duration::from_secs(8 * 24 * 60 * 60);

/// How often the app tries to remove the helper's data folder...
pub const USAGE_REMOVE_TRIES: u32 = 10;

/// ...and how long it waits in between.
pub const USAGE_REMOVE_WAIT: Duration = Duration::from_millis(50);

/// Connecting Claude starts again this often in all when its settings file
/// changes meanwhile (Claude or an editor saving it), then gives up (12.18).
pub const CLAUDE_SETTINGS_CONNECT_TRIES: u32 = 3;

/// Largest Claude settings file the app edits.
pub const CLAUDE_SETTINGS_MAX_BYTES: u64 = 4 * 1024 * 1024;

/// How often model, effort and context of the agents in the terminals are looked at.
pub const SESSION_INFO_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Most bytes read at once from a Codex session file (its end on the first look).
pub const SESSION_CODEX_READ_MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Most characters of a model or effort name.
pub const SESSION_NAME_MAX_CHARS: usize = 40;

/// The hidden `claude` that reads the context list is stopped after this long.
pub const CONTEXT_TIMEOUT: Duration = Duration::from_secs(20);

/// Most output read from the hidden `claude`.
pub const CONTEXT_MAX_BYTES: usize = 8 * 1024 * 1024;

/// Most rows of the context list; more means an unknown format.
pub const CONTEXT_MAX_ROWS: usize = 50;

/// A Codex turn and the report of it in the terminal belong together when the turn
/// started at most this long before the report (the report passes the UI first)...
pub const CODEX_TURN_BEFORE_MS: u64 = 1000;

/// ...or this long after it.
pub const CODEX_TURN_AFTER_MS: u64 = 300;

/// Wait this long after a turn started before looking for its session file.
pub const CODEX_TURN_WAIT_MS: u64 = 1500;

/// Stop looking for the session file of a turn after this long.
pub const CODEX_TURN_GIVE_UP_MS: u64 = 10_000;

/// How much of a Codex session file's end is searched for the start of a turn.
pub const CODEX_TURN_TAIL_BYTES: u64 = 4 * 1024 * 1024;

/// Longest first line of a Codex session file (it holds the instructions).
pub const CODEX_FIRST_LINE_MAX_BYTES: u64 = 1024 * 1024;

/// Listing the installed fonts (`fc-list`, Settings → Terminal → Font). Quick
/// normally; a cold font cache can take a few seconds.
pub const FONT_LIST_TIMEOUT: Duration = Duration::from_secs(10);
/// Output limit of `fc-list` (a few thousand font families at most).
pub const FONT_LIST_MAX_BYTES: usize = 1024 * 1024;

//! `aterm-helper`: runs on the server and keeps terminal sessions alive when the SSH
//! connection drops (tech-spec §6).
//!
//! The app starts `aterm-helper attach` through SSH. That connects to a daemon of the
//! same user (and starts it if needed), which owns the terminals. It listens only on a
//! Unix socket in the user's home folder, never on the network.

mod attach;
mod connection;
mod daemon;
mod error;
mod modes;
mod paths;
mod place;
mod ring;
mod session;
mod sessions;

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use core_common::limits::HELPER_IDLE_EXIT;

/// Argument: connect the app (standard input and output) with the daemon.
const ATTACH: &str = "attach";
/// Argument: be the daemon. Optional: seconds without work until it ends.
const DAEMON: &str = "daemon";
/// Argument: print the version.
const VERSION: &str = "--version";

/// Exit code for wrong arguments.
const USAGE: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        [ATTACH] => attach::run(),
        [DAEMON] => daemon::run(HELPER_IDLE_EXIT),
        [DAEMON, seconds] if seconds.parse::<u64>().is_ok() => {
            let seconds = seconds.parse().unwrap_or_default();
            daemon::run(Duration::from_secs(seconds))
        }
        [VERSION] => {
            let _ = writeln!(std::io::stdout(), "{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => {
            let usage = "aterm-helper keeps the terminals of CodeDesk running on this server.";
            let _ = writeln!(std::io::stderr(), "{usage}\nUsage: {ATTACH} | {VERSION}");
            return ExitCode::from(USAGE);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "aterm-helper: {error}");
            ExitCode::FAILURE
        }
    }
}

//! Runs a helper program (git, a shell) with a time limit and an output limit.

use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::limits::PROCESS_ERROR_KEEP_BYTES;

/// What a finished program returned.
#[derive(Debug)]
pub struct ProcessOutput {
    /// `true` when it exited with code 0 (or was ended because of the byte limit).
    pub success: bool,
    /// Standard output (cut at the byte limit).
    pub stdout: Vec<u8>,
    /// Standard output was longer than the limit.
    pub truncated: bool,
    /// First line of standard error (for logs / error messages).
    pub error_line: String,
}

/// Why [`run_limited`] has no output.
#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    /// It ran longer than the time limit and was stopped.
    #[error("the program took too long and was stopped")]
    Timeout,
    /// It couldn't start (e.g. not installed) or its output couldn't be read.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Runs `command` without input and collects its output.
///
/// # Errors
/// [`ProcessError::Timeout`] after `timeout`, [`ProcessError::Io`].
pub fn run_limited(
    command: &mut Command,
    timeout: Duration,
    max_bytes: usize,
) -> Result<ProcessOutput, ProcessError> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    // Both pipes are read at the same time: a program that fills one pipe while we
    // wait on the other would block until the timeout.
    let errors = thread::Builder::new()
        .name("process-stderr".into())
        .spawn(move || read_first_line(stderr))?;
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("process-output".into())
        .spawn(move || {
            let result = read_limited(stdout, max_bytes);
            let error = errors.join().unwrap_or_default();
            let _ = sender.send((result, error));
        })?;

    match receiver.recv_timeout(timeout) {
        Ok((result, error_line)) => {
            let (stdout, truncated) = result?;
            if truncated {
                // We stopped reading; it may be blocked writing. End it.
                let _ = child.kill();
            }
            let status = child.wait()?;
            Ok(ProcessOutput {
                success: status.success() || truncated,
                stdout,
                truncated,
                error_line,
            })
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(ProcessError::Timeout)
        }
    }
}

fn read_limited(
    stream: Option<impl Read>,
    max_bytes: usize,
) -> Result<(Vec<u8>, bool), std::io::Error> {
    let Some(stream) = stream else {
        return Ok((Vec::new(), false));
    };
    let mut buffer = Vec::new();
    let limit = u64::try_from(max_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    stream.take(limit).read_to_end(&mut buffer)?;
    let truncated = buffer.len() > max_bytes;
    buffer.truncate(max_bytes);
    Ok((buffer, truncated))
}

/// The first line; reads to the end, so the program never waits on a full pipe.
fn read_first_line(stream: Option<impl Read>) -> String {
    let mut start = Vec::new();
    if let Some(mut stream) = stream {
        let _ = stream
            .by_ref()
            .take(PROCESS_ERROR_KEEP_BYTES)
            .read_to_end(&mut start);
        let _ = io::copy(&mut stream, &mut io::sink());
    }
    let text = String::from_utf8_lossy(&start);
    text.lines().next().unwrap_or_default().trim().to_owned()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn collects_output_errors_and_status() {
        let limit = Duration::from_secs(5);
        let output = run_limited(&mut sh("echo hi; echo oops >&2; exit 3"), limit, 100).unwrap();
        assert_eq!(output.stdout, b"hi\n");
        assert_eq!(output.error_line, "oops");
        assert!(!output.success);
    }

    /// git with a Latin-1 file name; a program that floods its error output.
    #[test]
    fn the_error_line_survives_bad_bytes_and_floods() {
        let limit = Duration::from_secs(5);
        let script = r"printf 'fatal: caf\351 not found\n' >&2; exit 1";
        let output = run_limited(&mut sh(script), limit, 100).unwrap();
        assert_eq!(output.error_line, "fatal: caf\u{fffd} not found");
        let flood = "echo first >&2; head -c 1000000 /dev/zero >&2; echo out";
        let output = run_limited(&mut sh(flood), limit, 100).unwrap();
        assert_eq!(
            (output.error_line.as_str(), output.stdout.as_slice()),
            ("first", &b"out\n"[..])
        );
    }

    #[test]
    fn cuts_long_output_and_stops_slow_programs() {
        let output = run_limited(&mut sh("yes"), Duration::from_secs(5), 10).unwrap();
        assert!(output.truncated);
        assert_eq!(output.stdout.len(), 10);
        let slow = run_limited(&mut sh("sleep 5"), Duration::from_millis(50), 10);
        assert!(matches!(slow, Err(ProcessError::Timeout)));
    }
}

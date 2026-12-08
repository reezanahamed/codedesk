//! Short commands on a server, and what all channels share.

use std::time::Duration;

use core_common::limits::{SSH_COMMAND_MAX_BYTES, SSH_COMMAND_TIMEOUT};
use russh::client::Msg;
use russh::{Channel, ChannelMsg};
use tokio::time::timeout;

use crate::connection::Connection;
use crate::error::SshError;

/// The reason a failed command gives: its last line of error output that has text.
pub(crate) fn error_reason(stderr: &str) -> Option<&str> {
    stderr.lines().map(str::trim).rfind(|line| !line.is_empty())
}

/// What a command printed and how it ended.
#[derive(Debug, Default)]
pub(crate) struct Output {
    /// `None`: the server didn't say.
    pub(crate) status: Option<u32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Output {
    pub(crate) fn succeeded(&self) -> bool {
        self.status == Some(0)
    }
}

/// What a command printed, as bytes.
#[derive(Debug, Default)]
pub(crate) struct RawOutput {
    /// `None`: the server didn't say (or the output was cut).
    pub(crate) status: Option<u32>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    /// More than the limit came: the rest was not read.
    pub(crate) truncated: bool,
}

impl Connection {
    /// Runs a script with `sh`, whatever the user's login shell is.
    pub(crate) async fn run(&self, script: &str) -> Result<Output, SshError> {
        let raw = self
            .run_limited(script, SSH_COMMAND_TIMEOUT, SSH_COMMAND_MAX_BYTES)
            .await?;
        if raw.truncated {
            return Err(SshError::Protocol("the server says too much".into()));
        }
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Ok(Output {
            status: raw.status,
            stdout: text(&raw.stdout),
            stderr: text(&raw.stderr),
        })
    }

    /// Like [`Connection::run`], with its own time limit. Output above
    /// `max_bytes` is cut (`truncated`) and the command is left alone.
    pub(crate) async fn run_limited(
        &self,
        script: &str,
        limit: Duration,
        max_bytes: usize,
    ) -> Result<RawOutput, SshError> {
        let mut channel = self.open_channel().await?;
        let finished = timeout(limit, collect(&mut channel, script, max_bytes)).await;
        // Servers allow only a few open channels. Fails only if it is closed already.
        let _ = channel.close().await;
        finished.map_err(|_| SshError::Protocol("the server doesn't answer".into()))?
    }
}

/// The command line that runs a script with `sh`.
pub(crate) fn sh(script: &str) -> String {
    format!("exec sh -c {}", quote(script))
}

async fn collect(
    channel: &mut Channel<Msg>,
    script: &str,
    max_bytes: usize,
) -> Result<RawOutput, SshError> {
    channel.exec(true, sh(script)).await?;
    let mut output = RawOutput::default();
    let mut early_errors = Vec::new();
    accepted_apart(channel, &mut output.stdout, &mut early_errors, "a command").await?;
    output.stderr = early_errors;
    channel.eof().await?;
    loop {
        match channel.wait().await {
            Some(ChannelMsg::Data { data }) => output.stdout.extend_from_slice(&data),
            Some(ChannelMsg::ExtendedData { data, .. }) => output.stderr.extend_from_slice(&data),
            Some(ChannelMsg::ExitStatus { exit_status }) => output.status = Some(exit_status),
            Some(ChannelMsg::Close) => break,
            Some(_) => {}
            None => return Err(SshError::Protocol("the connection ended".into())),
        }
        if output.stdout.len() + output.stderr.len() > max_bytes {
            output.stdout.truncate(max_bytes);
            output.truncated = true;
            break;
        }
    }
    Ok(output)
}

/// Waits for the answer to a request. Output that comes before it goes to `early`.
pub(crate) async fn accepted(
    channel: &mut Channel<Msg>,
    early: &mut Vec<u8>,
    what: &str,
) -> Result<(), SshError> {
    let mut errors = Vec::new();
    accepted_apart(channel, early, &mut errors, what).await?;
    // A terminal shows both in one stream; `early` comes first, close enough.
    early.append(&mut errors);
    Ok(())
}

/// [`accepted`] that keeps the error output apart (review 12.11b #8).
async fn accepted_apart(
    channel: &mut Channel<Msg>,
    early: &mut Vec<u8>,
    errors: &mut Vec<u8>,
    what: &str,
) -> Result<(), SshError> {
    loop {
        match channel.wait().await {
            Some(ChannelMsg::Success) => return Ok(()),
            Some(ChannelMsg::Failure) => {
                return Err(SshError::Protocol(format!("the server refused {what}")));
            }
            Some(ChannelMsg::Data { data }) => early.extend_from_slice(&data),
            Some(ChannelMsg::ExtendedData { data, .. }) => errors.extend_from_slice(&data),
            Some(ChannelMsg::Close) | None => {
                return Err(SshError::Protocol(format!("the server closed {what}")));
            }
            Some(_) => {}
        }
    }
}

/// One word for sh, bash, zsh and fish. Backslashes stay outside the quotes: only fish
/// treats them specially inside.
pub(crate) fn quote(text: &str) -> String {
    let mut quoted = String::from("'");
    for c in text.chars() {
        match c {
            '\'' => quoted.push_str(r"'\''"),
            '\\' => quoted.push_str(r"'\\'"),
            c => quoted.push(c),
        }
    }
    quoted.push('\'');
    quoted
}

//! Opens SFTP channels: shared by the helper upload and [`crate::SftpFs`].

use std::time::Duration;

use russh::Channel;
use russh::client::Msg;
use russh_sftp::client::{Config, RawSftpSession, SftpSession};

use crate::connection::Connection;
use crate::error::SshError;
use crate::exec::accepted;

/// A new SFTP session on its own channel. `request_timeout`: how long one
/// request may wait for its answer.
pub(crate) async fn open_sftp(
    connection: &Connection,
    request_timeout: Duration,
) -> Result<SftpSession, SshError> {
    let channel = sftp_channel(connection).await?;
    let sftp = SftpSession::new_with_config(channel.into_stream(), config(request_timeout)).await;
    sftp.map_err(sftp_error)
}

/// A new SFTP session with only the basic requests, for asking many at once
/// (folder listings, [`crate::sftp_list`]).
pub(crate) async fn open_raw_sftp(
    connection: &Connection,
    request_timeout: Duration,
) -> Result<RawSftpSession, SshError> {
    let channel = sftp_channel(connection).await?;
    let sftp = RawSftpSession::new_with_config(channel.into_stream(), config(request_timeout));
    sftp.init().await.map_err(sftp_error)?;
    Ok(sftp)
}

async fn sftp_channel(connection: &Connection) -> Result<Channel<Msg>, SshError> {
    let mut channel = connection.open_channel().await?;
    channel.request_subsystem(true, "sftp").await?;
    // Nothing comes before we have said something.
    accepted(&mut channel, &mut Vec::new(), "SFTP").await?;
    Ok(channel)
}

fn config(request_timeout: Duration) -> Config {
    Config {
        request_timeout_secs: request_timeout.as_secs(),
        ..Config::default()
    }
}

fn sftp_error(error: russh_sftp::client::error::Error) -> SshError {
    SshError::Protocol(format!("SFTP: {error}"))
}

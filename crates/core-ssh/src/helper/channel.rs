//! The helper's channel as a blocking [`Read`], for `core-helper-proto`.

use std::io::{self, Read};

use core_common::limits::HELPER_NOISE_MAX_BYTES;
use russh::{ChannelMsg, ChannelReadHalf};
use tokio::runtime::Handle;

use crate::exec::error_reason;

pub(super) struct ChannelReader {
    channel: ChannelReadHalf,
    runtime: Handle,
    data: Vec<u8>,
    /// How much of `data` was read.
    used: usize,
    errors: Vec<u8>,
}

impl ChannelReader {
    /// `early`: what came before the channel was split.
    pub(super) fn new(channel: ChannelReadHalf, runtime: Handle, early: Vec<u8>) -> Self {
        Self {
            channel,
            runtime,
            data: early,
            used: 0,
            errors: Vec::new(),
        }
    }

    /// The last line of the error output.
    pub(super) fn last_error(&self) -> Option<String> {
        let text = String::from_utf8_lossy(&self.errors);
        let line = error_reason(&text)?;
        Some(line.chars().filter(|c| !c.is_control()).collect())
    }
}

impl Read for ChannelReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.used == self.data.len() {
            match self.runtime.block_on(self.channel.wait()) {
                Some(ChannelMsg::Data { data }) => {
                    self.data = data.to_vec();
                    self.used = 0;
                }
                Some(ChannelMsg::ExtendedData { data, .. }) => {
                    if self.errors.len() < HELPER_NOISE_MAX_BYTES {
                        self.errors.extend_from_slice(&data);
                    }
                }
                // Not `Eof`: the error output can still follow.
                Some(ChannelMsg::Close) | None => return Ok(0),
                Some(_) => {}
            }
        }
        let read = (&self.data[self.used..]).read(buffer)?;
        self.used += read;
        Ok(read)
    }
}

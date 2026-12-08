//! The `PtyBackend` abstraction: one interface for local terminals now and for
//! server terminals later (plain SSH in Phase 08, aterm-helper in Phase 09), so
//! the rest of the app never special-cases SSH (tech-spec §1).

use crate::error::PtyError;
use crate::foreground::ForegroundProcess;
use crate::types::{ExitInfo, PtySize, SpawnOptions};

/// Receives batched output bytes. Called from a background thread, in order.
pub type OutputSink = Box<dyn Fn(Vec<u8>) + Send + Sync>;

/// Called once when the session's program has ended and all its output was sent.
pub type ExitSink = Box<dyn FnOnce(ExitInfo) + Send>;

/// Where a session sends what happens to it.
pub struct SessionCallbacks {
    /// Batched output (see [`crate::OutputBatcher`]).
    pub on_output: OutputSink,
    /// The end of the session. Always called after the last `on_output`.
    pub on_exit: ExitSink,
}

/// Something that can start terminal sessions.
pub trait PtyBackend: Send + Sync {
    /// Start a program in a new terminal. Output and exit arrive through
    /// `callbacks` until the program ends.
    fn spawn(
        &self,
        options: SpawnOptions,
        callbacks: SessionCallbacks,
    ) -> Result<Box<dyn PtySession>, PtyError>;
}

/// One running terminal session. All methods take `&self` so the session
/// manager can call them without holding its lock.
pub trait PtySession: Send + Sync {
    /// Queue `data` as keyboard input. Never blocks the caller.
    fn write(&self, data: Vec<u8>) -> Result<(), PtyError>;

    /// Tell the program the terminal has a new size.
    fn resize(&self, size: PtySize) -> Result<(), PtyError>;

    /// The UI has drawn `bytes` of output (flow control, see [`crate::FlowControl`]).
    fn ack(&self, bytes: usize);

    /// End the program: hang up politely, force-kill after a grace period.
    fn kill(&self) -> Result<(), PtyError>;

    /// Stop showing the session but let its program run on, where that is possible
    /// (aterm-helper). Everywhere else this is [`PtySession::kill`].
    fn detach(&self) -> Result<(), PtyError> {
        self.kill()
    }

    /// The app quits. Like [`PtySession::detach`], but nothing that nobody misses stays
    /// behind (a shell without a program).
    fn quit(&self) -> Result<(), PtyError> {
        self.kill()
    }

    /// Process id of the program, if known (local sessions only).
    fn pid(&self) -> Option<u32>;

    /// The program in the terminal's foreground right now, if it can be found
    /// (local sessions on Linux; servers report it through the helper later).
    fn foreground(&self) -> Option<ForegroundProcess> {
        None
    }
}

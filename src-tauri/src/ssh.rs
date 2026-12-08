//! Connects `core-ssh` to the window: events, and questions with their answers.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_config::{HelperHost, HelperHosts};
use core_ssh::prompt::AnswerFuture;
use core_ssh::{
    Answer, ConnectionEvents, ConnectionInfo, ConnectionManager, Connector, HELPER_VERSION,
    HelperBinary, HelperPolicy, HelperState, Keychain, KnownHosts, Prompter, Question, SecretStore,
    SshHost,
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;

use crate::events::{
    SSH_QUESTION_CLOSED_EVENT, SSH_QUESTION_EVENT, SshQuestionPayload, emit_connection,
};
use crate::helper_binaries::HELPER_BINARIES;
use crate::state::{AppState, SshParts};

/// Where OpenSSH says its agent listens.
const AGENT_SOCKET_VAR: &str = "SSH_AUTH_SOCK";

/// The user's SSH folder and saved secrets.
#[derive(Clone)]
pub struct SshFiles {
    /// `~/.ssh`.
    pub dir: PathBuf,
    /// The system keychain.
    pub secrets: Arc<dyn SecretStore>,
}

impl std::fmt::Debug for SshFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshFiles")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

/// Everything SSH needs; nothing is connected yet.
pub fn start(app: &AppHandle) -> Result<SshParts, tauri::Error> {
    let home = app.path().home_dir()?;
    let files = SshFiles {
        dir: home.join(".ssh"),
        secrets: Arc::new(Keychain),
    };
    let connector = Connector::new(
        &home,
        KnownHosts::new(&files.dir),
        std::env::var_os(AGENT_SOCKET_VAR).map(PathBuf::from),
        Arc::clone(&files.secrets),
    );
    let prompts = Arc::new(Prompts::default());
    let events = Arc::new(WindowEvents {
        app: app.clone(),
        prompts: Arc::clone(&prompts),
    });
    Ok(SshParts {
        connections: ConnectionManager::new(connector, events),
        prompts,
        files,
    })
}

struct WindowEvents {
    app: AppHandle,
    prompts: Arc<Prompts>,
}

impl ConnectionEvents for WindowEvents {
    fn state(&self, info: ConnectionInfo) {
        if info.helper == HelperState::Active {
            remember_helper(&self.app, &info);
        }
        emit_connection(&self.app, &info);
    }

    fn prompter(&self, host: &SshHost) -> Arc<dyn Prompter> {
        Arc::new(WindowPrompter {
            app: self.app.clone(),
            prompts: Arc::clone(&self.prompts),
            host_name: host.name.clone(),
            address: format!("{}@{}", host.user, host.host),
        })
    }

    fn helper_policy(&self) -> HelperPolicy {
        let state = self.app.try_state::<AppState>();
        state.map_or_else(HelperPolicy::default, |state| {
            state.settings.settings().ssh.helper_policy
        })
    }

    fn helper_binaries(&self) -> &'static [HelperBinary] {
        HELPER_BINARIES
    }
}

/// Settings → SSH lists the servers with the helper. Only writes when the
/// list changes, so this stays quick on every connection state.
fn remember_helper(app: &AppHandle, info: &ConnectionInfo) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let host = HelperHost {
        host_id: info.host_id,
        name: info.name.clone(),
        version: HELPER_VERSION.to_owned(),
    };
    if let Err(error) = HelperHosts::new(&state.config).seen(host) {
        tracing::warn!(%error, "couldn't remember the server with the helper");
    }
}

/// Questions waiting for an answer.
#[derive(Debug, Default)]
pub struct Prompts {
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, oneshot::Sender<Answer>>>,
}

impl Prompts {
    fn add(&self) -> (u64, oneshot::Receiver<Answer>) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (send, receive) = oneshot::channel();
        self.lock().insert(id, send);
        (id, receive)
    }

    /// Gives the user's answer. An old question is ignored.
    pub fn answer(&self, id: u64, answer: Answer) {
        if let Some(waiting) = self.lock().remove(&id) {
            // The connecting may have just been cancelled.
            let _ = waiting.send(answer);
        }
    }

    /// `true` if it was still waiting.
    fn remove(&self, id: u64) -> bool {
        self.lock().remove(&id).is_some()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u64, oneshot::Sender<Answer>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct WindowPrompter {
    app: AppHandle,
    prompts: Arc<Prompts>,
    host_name: String,
    address: String,
}

impl Prompter for WindowPrompter {
    fn ask(&self, question: Question) -> AnswerFuture<'_> {
        Box::pin(async move {
            let (question_id, answer) = self.prompts.add();
            // Dropped without an answer when connecting is cancelled.
            let _shown = Shown {
                prompter: self,
                question_id,
            };
            let payload = SshQuestionPayload {
                question_id,
                host_name: self.host_name.clone(),
                address: self.address.clone(),
                question,
            };
            if let Err(error) = self.app.emit(SSH_QUESTION_EVENT, payload) {
                tracing::warn!(%error, "couldn't ask the user");
                return Answer::No;
            }
            answer.await.unwrap_or(Answer::No)
        })
    }
}

/// Takes the question off the screen if nobody answered it.
struct Shown<'a> {
    prompter: &'a WindowPrompter,
    question_id: u64,
}

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        let prompter = self.prompter;
        if prompter.prompts.remove(self.question_id)
            && let Err(error) = prompter
                .app
                .emit(SSH_QUESTION_CLOSED_EVENT, self.question_id)
        {
            tracing::debug!(%error, "couldn't close a question");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_reach_only_their_question() {
        let prompts = Prompts::default();
        let (first, mut first_answer) = prompts.add();
        let (second, mut second_answer) = prompts.add();
        prompts.answer(second, Answer::Yes);
        prompts.answer(second, Answer::No);
        assert_eq!(second_answer.try_recv(), Ok(Answer::Yes));
        assert!(first_answer.try_recv().is_err());
        assert!(prompts.remove(first));
        assert!(!prompts.remove(first));
    }
}

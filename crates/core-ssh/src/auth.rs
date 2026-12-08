//! Logging in: SSH agent, key file, password and the server's own questions.
//!
//! Every request to the server has a time limit ([`answer`]): keepalives only
//! start after the login. Questions to the user have none.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use core_common::limits::{SSH_AGENT_MAX_KEYS, SSH_QUESTION_ROUNDS_MAX, SSH_SECRET_TRIES};
use core_common::text::clean_line;
use russh::client::{Handle, KeyboardInteractiveAuthResponse};
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::AgentClient;
use russh::keys::{
    Error as KeyError, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey, decode_secret_key,
    load_public_key,
};
use russh::{AgentAuthError, MethodKind, MethodSet, client::AuthResult};
use tokio::time::timeout;

use crate::config::{expand_home, read_text};
use crate::connection::ClientHandler;
use crate::error::SshError;
use crate::hosts::{AuthMethod, SshHost};
use crate::prompt::{Answer, Prompter, Question, Secret};
use crate::secrets::{SecretKey, SecretStore};

/// Methods a server lists, as OpenSSH writes them: `publickey,password`.
fn method_names(methods: &MethodSet) -> String {
    let names: Vec<&str> = methods.iter().map(Into::into).collect();
    names.join(",")
}

fn failed(methods: &MethodSet) -> SshError {
    SshError::LoginFailed {
        methods: method_names(methods),
    }
}

/// How far a step of the login got.
enum Step {
    Done,
    /// Refused. With `partial` the step was right, but the server wants one more.
    Refused {
        methods: MethodSet,
        partial: bool,
    },
}

impl Step {
    fn new(result: AuthResult) -> Result<Self, SshError> {
        match result {
            AuthResult::Success => Ok(Self::Done),
            AuthResult::Failure {
                remaining_methods,
                partial_success,
            } => Self::refused(remaining_methods, partial_success),
        }
    }

    /// An empty list is russh's way to say that the connection has ended.
    fn refused(methods: MethodSet, partial: bool) -> Result<Self, SshError> {
        if methods.is_empty() {
            return Err(SshError::LoginEnded);
        }
        Ok(Self::Refused { methods, partial })
    }
}

/// The session is gone, or something else.
fn login_error(error: russh::Error) -> SshError {
    match error {
        russh::Error::SendError | russh::Error::RecvError => SshError::LoginEnded,
        error => error.into(),
    }
}

/// One login on an open connection.
pub(crate) struct Login<'a> {
    pub handle: &'a mut Handle<ClientHandler>,
    pub host: &'a SshHost,
    pub home: &'a Path,
    pub agent_socket: Option<&'a Path>,
    pub secrets: &'a Arc<dyn SecretStore>,
    pub prompter: &'a dyn Prompter,
    pub step_timeout: Duration,
}

/// Waits for the server's answer, but not for ever.
async fn answer<T>(
    limit: Duration,
    request: impl Future<Output = Result<T, russh::Error>>,
) -> Result<T, SshError> {
    match timeout(limit, request).await {
        Ok(result) => result.map_err(login_error),
        Err(_) => Err(no_answer()),
    }
}

fn no_answer() -> SshError {
    SshError::Unreachable("The server stopped answering during the login.".into())
}

impl Login<'_> {
    /// Log in the way the host says.
    pub async fn run(mut self) -> Result<(), SshError> {
        // Also tells which methods the server offers.
        let none = self.handle.authenticate_none(&self.host.user);
        let none = answer(self.step_timeout, none).await?;
        let Step::Refused { methods, .. } = Step::new(none)? else {
            return Ok(());
        };
        let step = match self.host.auth.clone() {
            AuthMethod::Password => return self.password(methods).await,
            AuthMethod::Agent | AuthMethod::Key { .. }
                if !methods.contains(&MethodKind::PublicKey) =>
            {
                return Err(failed(&methods));
            }
            AuthMethod::Agent => self
                .agent(None)
                .await?
                .ok_or_else(|| SshError::Agent("The SSH agent didn't sign the login.".into()))?,
            AuthMethod::Key { path } => self.key_file(&path).await?,
        };
        match step {
            Step::Done => Ok(()),
            // The key was right; the server also wants a password or a code.
            Step::Refused {
                methods,
                partial: true,
            } => self.password(methods).await,
            Step::Refused { methods, .. } => Err(failed(&methods)),
        }
    }

    /// Try the agent's keys; only the key `wanted` if given. `None` if the agent signed
    /// nothing, so the server hasn't judged any key.
    async fn agent(&mut self, wanted: Option<&PublicKey>) -> Result<Option<Step>, SshError> {
        let no_agent = || SshError::Agent("No SSH agent is running.".into());
        let socket = self.agent_socket.ok_or_else(no_agent)?;
        let mut agent = AgentClient::connect_uds(socket)
            .await
            .map_err(|_| no_agent())?;
        let keys: Vec<PublicKey> = agent
            .request_identities()
            .await
            .map_err(|error| SshError::Agent(format!("SSH agent: {error}")))?
            .into_iter()
            .filter_map(|identity| match identity {
                AgentIdentity::PublicKey { key, .. } => Some(key),
                AgentIdentity::Certificate { .. } => None,
            })
            .filter(|key| wanted.is_none_or(|wanted| wanted.key_data() == key.key_data()))
            .take(SSH_AGENT_MAX_KEYS)
            .collect();
        if keys.is_empty() {
            return Err(SshError::Agent("The SSH agent has no keys.".into()));
        }
        let mut last = None;
        for key in keys {
            let hash = self.rsa_hash(key.algorithm().is_rsa()).await?;
            let user = self.host.user.clone();
            let request = self
                .handle
                .authenticate_publickey_with(user, key, hash, &mut agent);
            match timeout(self.step_timeout, request).await {
                Err(_) => return Err(no_answer()),
                Ok(Err(AgentAuthError::Send(_))) => return Err(SshError::LoginEnded),
                // E.g. the user said no to the agent's own question: try the next key.
                Ok(Err(error)) => {
                    tracing::debug!(%error, "the SSH agent didn't sign");
                    continue;
                }
                Ok(Ok(result)) => last = Some(Step::new(result)?),
            }
            if matches!(last, Some(Step::Done | Step::Refused { partial: true, .. })) {
                break;
            }
        }
        Ok(last)
    }

    /// The key file; through the agent if that has the key (no passphrase needed then).
    async fn key_file(&mut self, shown: &str) -> Result<Step, SshError> {
        let path = expand_home(shown, self.home);
        let mut public = path.clone().into_os_string();
        public.push(".pub");
        if self.agent_socket.is_some()
            && let Ok(public) = load_public_key(PathBuf::from(public))
        {
            match self.agent(Some(&public)).await {
                // Also when refused: the file holds the same key.
                Ok(Some(step)) => return Ok(step),
                Ok(None) | Err(SshError::Agent(_)) => {}
                Err(error) => return Err(error),
            }
        }
        let key = self.load_key(shown, &path).await?;
        let hash = self.rsa_hash(key.algorithm().is_rsa()).await?;
        let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
        let request = self.handle.authenticate_publickey(&self.host.user, key);
        Step::new(answer(self.step_timeout, request).await?)
    }

    /// Never SHA-1 (as OpenSSH since 8.8).
    async fn rsa_hash(&self, is_rsa: bool) -> Result<Option<HashAlg>, SshError> {
        if !is_rsa {
            return Ok(None);
        }
        let best = self.handle.best_supported_rsa_hash().await?.flatten();
        Ok(best.or(Some(HashAlg::Sha512)))
    }

    async fn load_key(&self, shown: &str, path: &Path) -> Result<PrivateKey, SshError> {
        check_key_is_private(path)?;
        let text = Secret::new(read_text(path)?);
        match protection(text.expose()) {
            Protection::Unsupported => {
                return Err(SshError::file(path, convert_hint("a key format", path)));
            }
            Protection::Passphrase => {}
            Protection::Unknown => match decode(&text, None).await {
                Ok(key) => return Ok(key),
                Err(KeyError::KeyIsEncrypted) => {}
                Err(error) => return Err(SshError::file(path, error)),
            },
        }
        let saved = SecretKey::Passphrase(path.display().to_string());
        if let Some(passphrase) = self.saved(&saved).await {
            match decode(&text, Some(passphrase)).await {
                Ok(key) => return Ok(key),
                Err(_) => self.forget(&saved).await,
            }
        }
        for attempt in 0..SSH_SECRET_TRIES {
            let question = Question::Passphrase {
                path: shown.to_owned(),
                again: attempt > 0,
            };
            let (passphrase, remember) = self.ask_secret(question).await?;
            if let Ok(key) = decode(&text, Some(passphrase.clone())).await {
                if remember {
                    self.remember(saved, passphrase).await;
                }
                return Ok(key);
            }
        }
        Err(SshError::file(
            path,
            convert_hint("wrong passphrase, or a key format", path),
        ))
    }

    /// Password, or the server's questions if it wants those instead.
    async fn password(&mut self, mut methods: MethodSet) -> Result<(), SshError> {
        let saved_as = SecretKey::password(self.host);
        let mut saved = self.saved(&saved_as).await;
        let mut password_done = false;
        let mut asked = 0;
        while asked < SSH_SECRET_TRIES {
            let mut attempt = PasswordTry {
                saved: saved.take(),
                typed: None,
                again: asked > 0,
                saved_sent: false,
                other_answered: false,
                password_done,
            };
            let step = if methods.contains(&MethodKind::Password) {
                let password = self.next_password(&mut attempt).await?;
                let request = self
                    .handle
                    .authenticate_password(&self.host.user, password.expose());
                Step::new(answer(self.step_timeout, request).await?)?
            } else if methods.contains(&MethodKind::KeyboardInteractive) {
                self.questions(&mut attempt).await?
            } else {
                return Err(failed(&methods));
            };
            let right = matches!(step, Step::Done | Step::Refused { partial: true, .. });
            let password_sent = attempt.saved_sent || attempt.typed.is_some();
            if right && let Some((secret, true)) = attempt.typed {
                self.remember(saved_as.clone(), secret).await;
            }
            let Step::Refused {
                methods: next,
                partial,
            } = step
            else {
                return Ok(());
            };
            if partial {
                password_done |= password_sent;
                if method_names(&next) == method_names(&methods) {
                    // Never ask for ever.
                    asked += 1;
                }
            } else if attempt.saved_sent && !attempt.other_answered {
                self.forget(&saved_as).await;
            } else {
                asked += 1;
            }
            // Not used in this try.
            saved = attempt.saved;
            methods = next;
        }
        Err(failed(&methods))
    }

    async fn next_password(&self, attempt: &mut PasswordTry) -> Result<Secret, SshError> {
        if let Some(saved) = attempt.saved.take() {
            attempt.saved_sent = true;
            return Ok(saved);
        }
        let question = Question::Password {
            again: attempt.again,
        };
        let (secret, remember) = self.ask_secret(question).await?;
        attempt.typed = Some((secret.clone(), remember && !attempt.password_done));
        Ok(secret)
    }

    /// `keyboard-interactive`. One of the questions can be the password.
    async fn questions(&mut self, attempt: &mut PasswordTry) -> Result<Step, SshError> {
        let user = self.host.user.clone();
        let start = self
            .handle
            .authenticate_keyboard_interactive_start(user, None);
        let mut response = answer(self.step_timeout, start).await?;
        let mut password_asked = attempt.password_done;
        for _ in 0..SSH_QUESTION_ROUNDS_MAX {
            let prompts = match response {
                KeyboardInteractiveAuthResponse::Success => return Ok(Step::Done),
                KeyboardInteractiveAuthResponse::Failure {
                    remaining_methods,
                    partial_success,
                } => {
                    return Step::refused(remaining_methods, partial_success);
                }
                KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => prompts,
            };
            let mut answers = Vec::with_capacity(prompts.len());
            for prompt in &prompts {
                let is_password = !password_asked
                    && prompts.len() == 1
                    && !prompt.echo
                    && asks_for_password(&prompt.prompt);
                let typed = if is_password {
                    password_asked = true;
                    self.next_password(attempt).await?
                } else {
                    attempt.other_answered = true;
                    let question = Question::Server {
                        text: clean_line(&prompt.prompt).unwrap_or_default(),
                        echo: prompt.echo,
                    };
                    self.ask_secret(question).await?.0
                };
                answers.push(typed.expose().to_owned());
            }
            let reply = self
                .handle
                .authenticate_keyboard_interactive_respond(answers);
            response = answer(self.step_timeout, reply).await?;
        }
        Err(SshError::Protocol(
            "The server asks too many questions.".into(),
        ))
    }

    async fn ask_secret(&self, question: Question) -> Result<(Secret, bool), SshError> {
        match self.prompter.ask(question).await {
            Answer::Secret { secret, remember } => Ok((secret, remember)),
            Answer::Yes | Answer::No => Err(SshError::Cancelled),
        }
    }

    async fn saved(&self, key: &SecretKey) -> Option<Secret> {
        let key = key.clone();
        self.keychain(move |secrets| secrets.get(&key)).await?
    }

    async fn remember(&self, key: SecretKey, secret: Secret) {
        self.keychain(move |secrets| secrets.set(&key, &secret))
            .await;
    }

    async fn forget(&self, key: &SecretKey) {
        let key = key.clone();
        self.keychain(move |secrets| secrets.remove(&key)).await;
    }

    /// The keychain can block (it may ask the user to unlock it).
    async fn keychain<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn SecretStore) -> T + Send + 'static,
    ) -> Option<T> {
        let secrets = Arc::clone(self.secrets);
        tokio::task::spawn_blocking(move || work(secrets.as_ref()))
            .await
            .ok()
    }
}

/// What the text of a key file says about its protection.
#[derive(Debug, PartialEq, Eq)]
enum Protection {
    /// Needs a passphrase, but russh only finds out with one.
    Passphrase,
    /// Encrypted in a way russh 0.65 can't read, even with the right passphrase.
    Unsupported,
    /// russh can tell.
    Unknown,
}

fn protection(text: &str) -> Protection {
    if text.contains("BEGIN ENCRYPTED PRIVATE KEY") {
        Protection::Passphrase
    } else if text.contains("Proc-Type: 4,ENCRYPTED")
        && !(text.contains("BEGIN RSA PRIVATE KEY") && text.contains("DEK-Info: AES-128-CBC"))
    {
        Protection::Unsupported
    } else {
        Protection::Unknown
    }
}

/// Permission bits for the group and others: a private key must have none.
#[cfg(unix)]
const KEY_FILE_OTHERS_BITS: u32 = 0o077;

/// Like OpenSSH: a private key other users can read is not used, and the error
/// says how to fix it (12.18).
fn check_key_is_private(path: &Path) -> Result<(), SshError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)
            .map_err(|error| SshError::file(path, error))?
            .permissions()
            .mode();
        if mode & KEY_FILE_OTHERS_BITS != 0 {
            return Err(SshError::file(path, private_key_hint(path)));
        }
    }
    Ok(())
}

/// Why a readable key is refused, and the command that fixes it.
fn private_key_hint(path: &Path) -> String {
    format!(
        "other users can open this key file, so it is not used (like OpenSSH). This command \
         makes it private: chmod 600 '{}'",
        path.display()
    )
}

fn convert_hint(problem: &str, path: &Path) -> String {
    format!(
        "{problem} the app can't read. This command changes the file to the current format: \
         ssh-keygen -p -f '{}'",
        path.display()
    )
}

/// Does a hidden question ask for the account's password? Strict, because "One-time
/// password" and the like must never get the saved one or be saved as it.
fn asks_for_password(prompt: &str) -> bool {
    let prompt = prompt.trim().trim_end_matches(':').trim().to_lowercase();
    prompt == "password" || prompt.ends_with("'s password") || prompt.starts_with("password for ")
}

/// The password of one try.
struct PasswordTry {
    saved: Option<Secret>,
    /// Typed by the user, and whether to remember it.
    typed: Option<(Secret, bool)>,
    again: bool,
    /// The saved password was sent.
    saved_sent: bool,
    /// Another question was answered: a refusal may be about that answer.
    other_answered: bool,
    /// A password was already right: the next question is about something else.
    password_done: bool,
}

/// Decrypting is slow on purpose, so not on an async thread.
async fn decode(text: &Secret, passphrase: Option<Secret>) -> Result<PrivateKey, KeyError> {
    let text = text.clone();
    tokio::task::spawn_blocking(move || {
        decode_secret_key(text.expose(), passphrase.as_ref().map(Secret::expose))
    })
    .await
    .unwrap_or(Err(KeyError::CouldNotReadKey))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_key_others_can_read_is_refused_with_the_fix() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("id_ed25519");
        std::fs::write(&key, "key").unwrap();
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(check_key_is_private(&key).is_ok());
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
        let error = check_key_is_private(&key).unwrap_err().to_string();
        assert!(error.contains("chmod 600"), "{error}");
    }

    #[test]
    fn only_the_account_password_counts_as_password() {
        for prompt in [
            "Password: ",
            "password:",
            "dev@web's password:",
            "Password for dev@web:",
        ] {
            assert!(asks_for_password(prompt), "{prompt}");
        }
        for prompt in [
            "One-time password (OATH) for `dev': ",
            "One-time password: ",
            "Verification code: ",
            "New password: ",
            "Password + code: ",
            "",
        ] {
            assert!(!asks_for_password(prompt), "{prompt}");
        }
    }

    #[test]
    fn key_protection() {
        let pem = |kind: &str, cipher: &str| {
            protection(&format!(
                "-----BEGIN {kind} PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: {cipher},00\n"
            ))
        };
        assert_eq!(pem("RSA", "AES-128-CBC"), Protection::Unknown);
        assert_eq!(pem("RSA", "AES-256-CBC"), Protection::Unsupported);
        assert_eq!(pem("EC", "AES-128-CBC"), Protection::Unsupported);
        assert_eq!(
            protection("-----BEGIN ENCRYPTED PRIVATE KEY-----\n"),
            Protection::Passphrase
        );
        assert_eq!(
            protection("-----BEGIN OPENSSH PRIVATE KEY-----\n"),
            Protection::Unknown
        );
    }
}

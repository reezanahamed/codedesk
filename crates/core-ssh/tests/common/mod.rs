//! A small SSH server inside the test (russh can also be a server), so no Docker
//! and no `sshd` are needed.
// Not every test file uses everything.
#![allow(dead_code, missing_docs, clippy::unwrap_used, clippy::expect_used)]

pub mod sshd;

use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use core_common::HostId;
use core_ssh::prompt::AnswerFuture;
use core_ssh::{
    Answer, AuthMethod, Connector, KnownHosts, Prompter, Question, Secret, SecretKey, SecretStore,
    SshHost,
};
use russh::keys::{Algorithm, PrivateKey, PublicKey};
use russh::server::{Auth, Msg, Response, Server as _, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, MethodKind, MethodSet, server};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

pub const USER: &str = "dev";
pub const PASSWORD: &str = "correct horse";
pub const CODE: &str = "123456";
pub const FLOOD_BYTES: usize = 8 * 1024 * 1024;

pub fn new_key() -> PrivateKey {
    PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).unwrap()
}

/// What the server accepts.
#[derive(Clone, Default)]
pub struct Rules {
    pub methods: Vec<MethodKind>,
    pub key: Option<PublicKey>,
    /// After the right key also ask for a code.
    pub key_then_code: bool,
    /// Questions one after the other, with the right answers. Empty = `Password: `.
    pub questions: Vec<(&'static str, &'static str)>,
    /// Drop the connection at the first wrong password, without a goodbye (like a
    /// network that breaks).
    pub hang_up: bool,
    /// Refused logins before the server says goodbye (like `MaxAuthTries`); 0 = russh's.
    pub max_tries: usize,
    /// Never answer the first login request.
    pub silent: bool,
    /// Refuse every terminal.
    pub refuse_terminal: bool,
    /// Channels the client has closed (shared by all connections).
    pub closed_channels: Arc<AtomicUsize>,
}

#[derive(Clone)]
struct Handler {
    rules: Rules,
    /// Questions answered in this login.
    answered: usize,
    /// `TERM` and size of the last terminal.
    terminal: String,
}

impl Handler {
    fn refuse(methods: &[MethodKind], partial_success: bool) -> Auth {
        let mut set = MethodSet::empty();
        methods.iter().for_each(|method| set.push(*method));
        Auth::Reject {
            proceed_with_methods: Some(set),
            partial_success,
        }
    }
}

impl server::Server for Handler {
    type Handler = Self;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        self.clone()
    }
}

impl server::Handler for Handler {
    type Error = russh::Error;

    async fn auth_none(&mut self, _: &str) -> Result<Auth, Self::Error> {
        if self.rules.silent {
            std::future::pending::<()>().await;
        }
        Ok(Self::refuse(&self.rules.methods, false))
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if user == USER && password == PASSWORD {
            Auth::Accept
        } else if self.rules.hang_up {
            return Err(russh::Error::Disconnect);
        } else {
            Self::refuse(&self.rules.methods, false)
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        let right = user == USER
            && self
                .rules
                .key
                .as_ref()
                .is_some_and(|known| known.key_data() == key.public_key.key_data());
        Ok(match (right, self.rules.key_then_code) {
            (true, true) => Self::refuse(&[MethodKind::KeyboardInteractive], true),
            (true, false) => Auth::Accept,
            (false, _) => Self::refuse(&self.rules.methods, false),
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _: &str,
        _: &str,
        response: Option<Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let questions = if self.rules.key_then_code {
            vec![("Code:\u{1b}[31m ", CODE)]
        } else if self.rules.questions.is_empty() {
            vec![("Password: ", PASSWORD)]
        } else {
            self.rules.questions.clone()
        };
        match response {
            None => self.answered = 0,
            Some(mut answers) => {
                let wanted = questions[self.answered].1.as_bytes();
                if answers.next().is_none_or(|answer| &answer[..] != wanted) {
                    return Ok(Self::refuse(&self.rules.methods, false));
                }
                self.answered += 1;
            }
        }
        Ok(match questions.get(self.answered) {
            None => Auth::Accept,
            Some((prompt, _)) => Auth::Partial {
                name: "".into(),
                instructions: "".into(),
                prompts: Cow::Owned(vec![((*prompt).into(), false)]),
            },
        })
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        term: &str,
        cols: u32,
        rows: u32,
        _: u32,
        _: u32,
        _: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.rules.refuse_terminal {
            session.channel_failure(channel)?;
            return Ok(());
        }
        session.channel_success(channel)?;
        self.terminal = format!("{term} {cols}x{rows}");
        Ok(())
    }

    async fn channel_close(&mut self, _: ChannelId, _: &mut Session) -> Result<(), Self::Error> {
        self.rules.closed_channels.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        session.data(channel, format!("[{}]", self.terminal).into_bytes())?;
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        cols: u32,
        rows: u32,
        _: u32,
        _: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.data(channel, format!("[{cols}x{rows}]").into_bytes())?;
        Ok(())
    }

    /// Like `cat`; `exit` ends with code 3, `flood` prints [`FLOOD_BYTES`].
    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        match data {
            b"exit" => {
                session.exit_status_request(channel, 3)?;
                session.close(channel)?;
            }
            b"flood" => session.data(channel, vec![b'x'; FLOOD_BYTES])?,
            _ => session.data(channel, data.to_vec())?,
        }
        Ok(())
    }

    /// Answers with the command itself.
    async fn exec_request(
        &mut self,
        channel: ChannelId,
        command: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        session.data(channel, command.to_vec())?;
        session.exit_status_request(channel, 0)?;
        session.close(channel)?;
        Ok(())
    }
}

/// A running server; stops when dropped.
pub struct TestServer {
    pub port: u16,
    task: JoinHandle<()>,
    stop: russh::server::RunningServerHandle,
}

impl TestServer {
    pub async fn start(host_key: PrivateKey, rules: Rules) -> Self {
        Self::start_on(0, host_key, rules).await
    }

    pub async fn start_on(port: u16, host_key: PrivateKey, rules: Rules) -> Self {
        let socket = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let config = Arc::new(server::Config {
            auth_rejection_time: Duration::from_millis(10),
            auth_rejection_time_initial: Some(Duration::ZERO),
            keys: vec![host_key],
            max_auth_attempts: match rules.max_tries {
                0 => server::Config::default().max_auth_attempts,
                tries => tries,
            },
            ..Default::default()
        });
        let (send, receive) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let mut handler = Handler {
                rules,
                answered: 0,
                terminal: String::new(),
            };
            let running = handler.run_on_socket(config, &socket);
            let _ = send.send(running.handle());
            let _ = running.await;
        });
        Self {
            port,
            task,
            stop: receive.await.unwrap(),
        }
    }

    /// Ends all connections and frees the port.
    pub async fn stop(self) {
        self.stop.shutdown("bye".into());
        let _ = self.task.await;
    }
}

/// Gives prepared answers and remembers the questions.
#[derive(Default)]
pub struct Script {
    answers: Mutex<VecDeque<Answer>>,
    pub asked: Mutex<Vec<Question>>,
}

impl Script {
    pub fn new(answers: impl IntoIterator<Item = Answer>) -> Self {
        Self {
            answers: Mutex::new(answers.into_iter().collect()),
            asked: Mutex::default(),
        }
    }

    pub fn push(&self, answer: Answer) {
        self.answers.lock().unwrap().push_back(answer);
    }

    pub fn asked(&self) -> Vec<Question> {
        self.asked.lock().unwrap().clone()
    }
}

impl Prompter for Script {
    fn ask(&self, question: Question) -> AnswerFuture<'_> {
        self.asked.lock().unwrap().push(question);
        let answer = self.answers.lock().unwrap().pop_front();
        Box::pin(async move { answer.expect("a question without a prepared answer") })
    }
}

impl Client {
    /// Everything in the keychain.
    pub fn saved(&self) -> Vec<String> {
        let secrets = self.secrets.0.lock().unwrap();
        secrets.values().map(|s| s.expose().to_owned()).collect()
    }
}

pub fn typed(text: &str, remember: bool) -> Answer {
    Answer::Secret {
        secret: Secret::new(text.into()),
        remember,
    }
}

#[derive(Default)]
pub struct MemorySecrets(pub Mutex<HashMap<SecretKey, Secret>>);

impl SecretStore for MemorySecrets {
    fn get(&self, key: &SecretKey) -> Option<Secret> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &SecretKey, secret: &Secret) -> bool {
        self.0.lock().unwrap().insert(key.clone(), secret.clone());
        true
    }
    fn remove(&self, key: &SecretKey) {
        self.0.lock().unwrap().remove(key);
    }
}

/// A home folder of its own: nothing of the real user is used.
pub struct Client {
    pub home: tempfile::TempDir,
    pub secrets: Arc<MemorySecrets>,
    pub agent: Option<PathBuf>,
}

impl Client {
    pub fn new() -> Self {
        Self {
            home: tempfile::tempdir().unwrap(),
            secrets: Arc::default(),
            agent: None,
        }
    }

    pub fn known_hosts(&self) -> KnownHosts {
        KnownHosts::only(self.home.path().join(".ssh/known_hosts"))
    }

    pub fn trust(&self, server: &TestServer, key: &PrivateKey) {
        self.known_hosts()
            .add("127.0.0.1", server.port, key.public_key())
            .unwrap();
    }

    pub fn connector(&self) -> Connector {
        Connector::new(
            self.home.path(),
            self.known_hosts(),
            self.agent.clone(),
            Arc::clone(&self.secrets) as Arc<dyn SecretStore>,
        )
    }

    /// Writes the private key to `~/key`, readable by the user only (as the app
    /// requires, like OpenSSH).
    pub fn write_key(&self, key: &PrivateKey) -> AuthMethod {
        use std::os::unix::fs::PermissionsExt;
        let text = key.to_openssh(Default::default()).unwrap();
        let path = self.home.path().join("key");
        std::fs::write(&path, text.as_bytes()).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        AuthMethod::Key {
            path: "~/key".into(),
        }
    }
}

pub fn host(server: &TestServer, auth: AuthMethod) -> SshHost {
    SshHost {
        id: HostId::new(),
        name: "test".into(),
        host: "127.0.0.1".into(),
        port: server.port,
        user: USER.into(),
        auth,
    }
}

//! Connecting to a real SSH server (inside the test).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use common::{CODE, Client, PASSWORD, Rules, Script, TestServer, host, new_key, typed};
use core_ssh::{Answer, AuthMethod, Connection, Question, SavedKey, SecretKey, SshError};
use russh::keys::PrivateKey;
use russh::{ChannelMsg, MethodKind};

fn key_rules(key: &PrivateKey) -> Rules {
    Rules {
        methods: vec![MethodKind::PublicKey],
        key: Some(key.public_key().clone()),
        ..Rules::default()
    }
}

fn password_rules(method: MethodKind) -> Rules {
    Rules {
        methods: vec![method],
        ..Rules::default()
    }
}

async fn echo(connection: &Connection, text: &str) -> String {
    let mut channel = connection.open_channel().await.unwrap();
    channel.exec(true, text).await.unwrap();
    let mut output = Vec::new();
    while let Some(message) = channel.wait().await {
        if let ChannelMsg::Data { data } = message {
            output.extend_from_slice(&data);
        }
    }
    String::from_utf8(output).unwrap()
}

#[tokio::test]
async fn first_connection_asks_once_and_saves_the_key() {
    let (host_key, key, client) = (new_key(), new_key(), Client::new());
    let server = TestServer::start(host_key.clone(), key_rules(&key)).await;
    let host = host(&server, client.write_key(&key));
    let script = Script::new([Answer::Yes]);
    let connection = client.connector().connect(&host, &script).await.unwrap();
    assert_eq!(echo(&connection, "hello").await, "hello");
    assert_eq!(
        script.asked(),
        [Question::TrustHost {
            key: SavedKey::from(host_key.public_key())
        }]
    );
    let again = Script::default();
    client.connector().connect(&host, &again).await.unwrap();
    assert!(again.asked().is_empty());
}

#[tokio::test]
async fn untrusted_server_saves_nothing() {
    let (key, client) = (new_key(), Client::new());
    let server = TestServer::start(new_key(), key_rules(&key)).await;
    let host = host(&server, client.write_key(&key));
    let script = Script::new([Answer::No]);
    let result = client.connector().connect(&host, &script).await;
    assert!(matches!(result, Err(SshError::Cancelled)));
    assert!(!client.home.path().join(".ssh/known_hosts").exists());
}

#[tokio::test]
async fn changed_identity_blocks_until_replaced() {
    let (old, new, key, client) = (new_key(), new_key(), new_key(), Client::new());
    let server = TestServer::start(new.clone(), key_rules(&key)).await;
    client.trust(&server, &old);
    let host = host(&server, client.write_key(&key));

    let script = Script::new([Answer::No]);
    let result = client.connector().connect(&host, &script).await;
    assert!(matches!(result, Err(SshError::IdentityChanged)));
    assert_eq!(
        script.asked(),
        [Question::IdentityChanged {
            saved: vec![SavedKey::from(old.public_key())],
            now: SavedKey::from(new.public_key()),
        }]
    );

    let script = Script::new([Answer::Yes]);
    client.connector().connect(&host, &script).await.unwrap();
    client
        .connector()
        .connect(&host, &Script::default())
        .await
        .unwrap();
}

#[tokio::test]
async fn wrong_key_says_what_the_server_wants() {
    let client = Client::new();
    let host_key = new_key();
    let server = TestServer::start(host_key.clone(), key_rules(&new_key())).await;
    client.trust(&server, &host_key);
    let host = host(&server, client.write_key(&new_key()));
    let error = client
        .connector()
        .connect(&host, &Script::default())
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Permission denied (publickey)");
}

#[tokio::test]
async fn password_is_asked_again_and_remembered_only_when_right() {
    for method in [MethodKind::Password, MethodKind::KeyboardInteractive] {
        let (host_key, client) = (new_key(), Client::new());
        let server = TestServer::start(host_key.clone(), password_rules(method)).await;
        client.trust(&server, &host_key);
        let host = host(&server, AuthMethod::Password);
        let script = Script::new([typed("wrong", true), typed(PASSWORD, true)]);
        client.connector().connect(&host, &script).await.unwrap();
        assert_eq!(
            script.asked(),
            [
                Question::Password { again: false },
                Question::Password { again: true }
            ]
        );
        assert_eq!(client.saved(), [PASSWORD]);
        // Now without a question.
        client
            .connector()
            .connect(&host, &Script::default())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn old_saved_password_is_forgotten() {
    let (host_key, client) = (new_key(), Client::new());
    let server = TestServer::start(host_key.clone(), password_rules(MethodKind::Password)).await;
    client.trust(&server, &host_key);
    let host = host(&server, AuthMethod::Password);
    let saved_as = SecretKey::password(&host);
    client
        .secrets
        .0
        .lock()
        .unwrap()
        .insert(saved_as.clone(), core_ssh::Secret::new("old".into()));
    let script = Script::new([typed(PASSWORD, false)]);
    client.connector().connect(&host, &script).await.unwrap();
    assert!(!client.secrets.0.lock().unwrap().contains_key(&saved_as));
}

#[tokio::test]
async fn three_wrong_passwords_are_enough() {
    let (host_key, client) = (new_key(), Client::new());
    let server = TestServer::start(host_key.clone(), password_rules(MethodKind::Password)).await;
    client.trust(&server, &host_key);
    let host = host(&server, AuthMethod::Password);
    let script = Script::new([typed("a", true), typed("b", true), typed("c", true)]);
    let error = client
        .connector()
        .connect(&host, &script)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Permission denied (password)");
    assert!(client.secrets.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn key_and_then_a_code() {
    let (host_key, key, client) = (new_key(), new_key(), Client::new());
    let rules = Rules {
        key_then_code: true,
        ..key_rules(&key)
    };
    let server = TestServer::start(host_key.clone(), rules).await;
    client.trust(&server, &host_key);
    let host = host(&server, client.write_key(&key));
    let script = Script::new([typed(CODE, true)]);
    client.connector().connect(&host, &script).await.unwrap();
    assert_eq!(
        script.asked(),
        [Question::Server {
            text: "Code: [31m".into(),
            echo: false
        }]
    );
    // A one-time code is never saved.
    assert!(client.secrets.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_silent_server_does_not_block_for_ever() {
    let (host_key, client) = (new_key(), Client::new());
    let rules = Rules {
        silent: true,
        ..password_rules(MethodKind::Password)
    };
    let server = TestServer::start(host_key.clone(), rules).await;
    client.trust(&server, &host_key);
    let host = host(&server, AuthMethod::Password);
    let connector = client
        .connector()
        .with_login_step_timeout(Duration::from_millis(200));
    let script = Script::default();
    let result = tokio::time::timeout(Duration::from_secs(5), connector.connect(&host, &script));
    let error = result.await.unwrap().unwrap_err();
    assert!(matches!(error, SshError::Unreachable(_)), "{error}");
}

/// Key made by the real `ssh-keygen`.
fn keygen(client: &Client, passphrase: &str, kind: &[&str]) -> Option<AuthMethod> {
    let made = Command::new("ssh-keygen")
        .args(kind)
        .args(["-q", "-N", passphrase, "-f"])
        .arg(client.home.path().join("key"))
        .status();
    if made.is_err() {
        eprintln!("skipped: ssh-keygen is not installed");
        return None;
    }
    assert!(made.unwrap().success());
    Some(AuthMethod::Key {
        path: "~/key".into(),
    })
}

fn public_key_rules(client: &Client) -> Rules {
    let public = russh::keys::load_public_key(client.home.path().join("key.pub")).unwrap();
    Rules {
        methods: vec![MethodKind::PublicKey],
        key: Some(public),
        ..Rules::default()
    }
}

#[tokio::test]
async fn passphrase_is_asked_again_and_remembered() {
    for kind in [
        &["-t", "ed25519"][..],
        &["-t", "rsa", "-b", "2048"],
        &["-t", "rsa", "-b", "2048", "-m", "PEM"],
        &["-t", "rsa", "-b", "2048", "-m", "PKCS8"],
        &["-t", "ecdsa", "-m", "PKCS8"],
    ] {
        let (host_key, client) = (new_key(), Client::new());
        let Some(auth) = keygen(&client, "open sesame", kind) else {
            return;
        };
        let server = TestServer::start(host_key.clone(), public_key_rules(&client)).await;
        client.trust(&server, &host_key);
        let host = host(&server, auth);
        let script = Script::new([typed("wrong", true), typed("open sesame", true)]);
        client
            .connector()
            .connect(&host, &script)
            .await
            .unwrap_or_else(|error| panic!("{kind:?}: {error}"));
        assert_eq!(script.asked().len(), 2, "{kind:?}");
        client
            .connector()
            .connect(&host, &Script::default())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn unreadable_key_format_is_said_without_asking() {
    let (host_key, client) = (new_key(), Client::new());
    let Some(auth) = keygen(&client, "open sesame", &["-t", "ecdsa", "-m", "PEM"]) else {
        return;
    };
    let server = TestServer::start(host_key.clone(), public_key_rules(&client)).await;
    client.trust(&server, &host_key);
    let host = host(&server, auth);
    let result = client.connector().connect(&host, &Script::default()).await;
    let error = result.unwrap_err().to_string();
    assert!(error.contains("ssh-keygen -p -f"), "{error}");
    // What the message says to do works.
    let converted = Command::new("ssh-keygen")
        .args(["-q", "-p", "-P", "open sesame", "-N", "open sesame", "-f"])
        .arg(client.home.path().join("key"))
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(converted.success());
    let script = Script::new([typed("open sesame", false)]);
    client.connector().connect(&host, &script).await.unwrap();
}

#[tokio::test]
async fn saved_password_never_goes_to_another_server() {
    let (host_key, client) = (new_key(), Client::new());
    let server = TestServer::start(host_key.clone(), password_rules(MethodKind::Password)).await;
    client.trust(&server, &host_key);
    let mut host = host(&server, AuthMethod::Password);
    let script = Script::new([typed(PASSWORD, true)]);
    client.connector().connect(&host, &script).await.unwrap();

    // The same saved host, edited.
    host.host = "localhost".into();
    let known = client.known_hosts();
    known
        .add("localhost", server.port, host_key.public_key())
        .unwrap();
    let script = Script::new([Answer::No]);
    let result = client.connector().connect(&host, &script).await;
    assert!(matches!(result, Err(SshError::Cancelled)), "{result:?}");
    assert_eq!(script.asked(), [Question::Password { again: false }]);
}

fn question_rules(questions: &[(&'static str, &'static str)]) -> Rules {
    Rules {
        questions: questions.to_vec(),
        ..password_rules(MethodKind::KeyboardInteractive)
    }
}

#[tokio::test]
async fn one_time_password_is_not_the_password() {
    let (host_key, client) = (new_key(), Client::new());
    let prompt = "One-time password (OATH) for `dev': ";
    let server = TestServer::start(host_key.clone(), question_rules(&[(prompt, CODE)])).await;
    client.trust(&server, &host_key);
    let host = host(&server, AuthMethod::Password);
    let script = Script::new([typed(CODE, true)]);
    client.connector().connect(&host, &script).await.unwrap();
    assert!(matches!(script.asked()[..], [Question::Server { .. }]));
    assert!(client.saved().is_empty());
}

#[tokio::test]
async fn wrong_code_keeps_the_saved_password() {
    let (host_key, client) = (new_key(), Client::new());
    let rules = question_rules(&[("Password: ", PASSWORD), ("Verification code: ", CODE)]);
    let server = TestServer::start(host_key.clone(), rules).await;
    client.trust(&server, &host_key);
    let host = host(&server, AuthMethod::Password);
    let script = Script::new([typed(PASSWORD, true), typed(CODE, true)]);
    client.connector().connect(&host, &script).await.unwrap();

    let script = Script::new([typed("wrong", false), Answer::No]);
    let result = client.connector().connect(&host, &script).await;
    assert!(matches!(result, Err(SshError::Cancelled)));
    assert_eq!(client.saved(), [PASSWORD]);
    // The second try asks for the password: the saved one could be the wrong one.
    assert_eq!(script.asked()[1], Question::Password { again: true });
}

/// Too many wrong tries: the server says goodbye. Not "permission denied", and not
/// the network either (auto-reconnect must stop).
#[tokio::test]
async fn a_server_that_hangs_up_is_not_permission_denied() {
    let (host_key, client) = (new_key(), Client::new());
    let rules = Rules {
        max_tries: 2,
        ..password_rules(MethodKind::Password)
    };
    let server = TestServer::start(host_key.clone(), rules).await;
    client.trust(&server, &host_key);
    let host = host(&server, AuthMethod::Password);
    let script = Script::new((0..5).map(|_| typed("wrong", false)));
    let error = client
        .connector()
        .connect(&host, &script)
        .await
        .unwrap_err();
    assert!(matches!(error, SshError::LoginEnded), "{error}");
}

/// The connection breaks during the login: the network, so auto-reconnect goes on.
#[tokio::test]
async fn a_connection_that_breaks_during_the_login_is_the_network() {
    let (host_key, client) = (new_key(), Client::new());
    let rules = Rules {
        hang_up: true,
        ..password_rules(MethodKind::Password)
    };
    let server = TestServer::start(host_key.clone(), rules).await;
    client.trust(&server, &host_key);
    let host = host(&server, AuthMethod::Password);
    let script = Script::new([typed("wrong", false)]);
    let error = client
        .connector()
        .connect(&host, &script)
        .await
        .unwrap_err();
    assert!(matches!(error, SshError::Unreachable(_)), "{error}");
}

struct Agent(Child);

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// An agent of its own; the real one is never touched.
async fn start_agent(client: &Client) -> Option<(Agent, PathBuf)> {
    let socket = client.home.path().join("agent");
    let started = Command::new("ssh-agent")
        .args(["-D", "-a"])
        .arg(&socket)
        .stdout(Stdio::null())
        .spawn();
    let Ok(child) = started else {
        eprintln!("skipped: ssh-agent is not installed");
        return None;
    };
    let agent = Agent(child);
    for _ in 0..200 {
        if socket.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Some((agent, socket))
}

fn add_to_agent(client: &Client, socket: &Path) {
    let added = Command::new("ssh-add")
        .arg("-q")
        .arg(client.home.path().join("key"))
        .env("SSH_AUTH_SOCK", socket)
        .status()
        .unwrap();
    assert!(added.success());
}

#[tokio::test]
async fn refused_agent_key_is_not_tried_again_from_the_file() {
    let (host_key, mut client) = (new_key(), Client::new());
    let Some(auth) = keygen(&client, "", &["-t", "ed25519"]) else {
        return;
    };
    let Some((_agent, socket)) = start_agent(&client).await else {
        return;
    };
    add_to_agent(&client, &socket);
    client.agent = Some(socket);
    // From now on the file needs a passphrase.
    let changed = Command::new("ssh-keygen")
        .args(["-q", "-p", "-P", "", "-N", "open sesame", "-f"])
        .arg(client.home.path().join("key"))
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(changed.success());
    let server = TestServer::start(host_key.clone(), key_rules(&new_key())).await;
    client.trust(&server, &host_key);
    let error = client
        .connector()
        .connect(&host(&server, auth), &Script::default())
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Permission denied (publickey)");
}

#[tokio::test]
async fn agent_logs_in_without_a_passphrase() {
    let (host_key, mut client) = (new_key(), Client::new());
    let Some(key_auth) = keygen(&client, "", &["-t", "ed25519"]) else {
        return;
    };
    let Some((_agent, socket)) = start_agent(&client).await else {
        return;
    };
    client.agent = Some(socket.clone());
    let server = TestServer::start(host_key.clone(), public_key_rules(&client)).await;
    client.trust(&server, &host_key);

    let by_agent = host(&server, AuthMethod::Agent);
    let error = client
        .connector()
        .connect(&by_agent, &Script::default())
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "The SSH agent has no keys.");

    add_to_agent(&client, &socket);
    let connector = client.connector();
    connector
        .connect(&by_agent, &Script::default())
        .await
        .unwrap();
    // The host says "key file", but the agent has that key: the file isn't needed.
    std::fs::remove_file(client.home.path().join("key")).unwrap();
    connector
        .connect(&host(&server, key_auth), &Script::default())
        .await
        .unwrap();
}

#[tokio::test]
async fn no_agent_and_no_server_are_clear_errors() {
    let (host_key, client) = (new_key(), Client::new());
    let server = TestServer::start(host_key.clone(), key_rules(&new_key())).await;
    client.trust(&server, &host_key);
    let host = host(&server, AuthMethod::Agent);
    let connector = client.connector();
    let error = connector.connect(&host, &Script::default()).await;
    assert_eq!(error.unwrap_err().to_string(), "No SSH agent is running.");
    server.stop().await;
    let error = connector.connect(&host, &Script::default()).await;
    assert!(matches!(error, Err(SshError::Unreachable(_))));
}

#[tokio::test]
async fn the_end_of_the_connection_is_noticed() {
    let (host_key, key, client) = (new_key(), new_key(), Client::new());
    let server = TestServer::start(host_key.clone(), key_rules(&key)).await;
    client.trust(&server, &host_key);
    let host = host(&server, client.write_key(&key));
    let connector = client.connector();
    let connection = connector.connect(&host, &Script::default()).await.unwrap();
    let port = server.port;
    let wait = Duration::from_secs(5);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), connection.closed())
            .await
            .is_err()
    );
    server.stop().await;
    tokio::time::timeout(wait, connection.closed())
        .await
        .unwrap();

    // The same server again: connect once more, then close it ourselves.
    let _server = TestServer::start_on(port, host_key, key_rules(&key)).await;
    let connection = connector.connect(&host, &Script::default()).await.unwrap();
    assert_eq!(echo(&connection, "back").await, "back");
    connection.disconnect().await;
    tokio::time::timeout(wait, connection.closed())
        .await
        .unwrap();
}

/// An ended connection is "not connected", not a protocol error (review 12.11b #5).
#[tokio::test]
async fn round_trip_of_an_ended_connection_is_not_connected() {
    let (host_key, key, client) = (new_key(), new_key(), Client::new());
    let server = TestServer::start(host_key.clone(), key_rules(&key)).await;
    let host = host(&server, client.write_key(&key));
    let connection = client
        .connector()
        .connect(&host, &Script::new([Answer::Yes]))
        .await
        .unwrap();
    assert!(connection.round_trip(Duration::from_secs(5)).await.is_ok());
    server.stop().await;
    connection.closed().await;
    let ended = connection.round_trip(Duration::from_secs(5)).await;
    assert!(matches!(ended, Err(SshError::NotConnected)), "{ended:?}");
}

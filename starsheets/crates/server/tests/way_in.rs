//! Card 695: the real program's commands. `way-in` makes a code beside a running server without
//! touching its accounts, and a word that is no command starts nothing.
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn program(root: &Path, port: u16) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_starsheets-server"));
    c.env("STORE", root.join("data"))
        .env("STARBASE_PHOTOS_CACHE", root.join("cache"))
        .env("STARBASE_PASSWORD", "s695-setup-code")
        .env("PORT", port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

/// Runs a command to its end; one that goes on (a server) is stopped, and fails the test.
fn run(root: &Path, port: u16, words: &[&str]) -> Output {
    let mut child = program(root, port).args(words).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{words:?} is still running");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn post(port: u16, path: &str, body: &str) -> String {
    let mut sock = TcpStream::connect(("127.0.0.1", port)).unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    write!(
        sock,
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut got = String::new();
    sock.read_to_string(&mut got).unwrap();
    got
}

#[test]
fn a_word_that_is_no_command_starts_nothing() {
    let root = tempfile::tempdir().unwrap();
    for words in [&["wayin"][..], &["Way-in"], &[""], &["way-in", "a", "b"], &["way-in", "--help"]] {
        let out = run(root.path(), free_port(), words);
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert_eq!(out.status.code(), Some(2), "{words:?}: {said}");
        assert!(said.contains("way-in [username]"), "{words:?} shows the help: {said}");
    }
    for word in ["help", "--help", "-h"] {
        let out = run(root.path(), free_port(), &[word]);
        assert_eq!(out.status.code(), Some(0), "{word}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("way-in [username]"), "{word}");
    }
    assert!(!root.path().join("data").exists(), "no files were made");
}

#[test]
fn a_code_made_beside_the_running_server_lets_the_owner_in() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    // The folder inside STORE that somebody chose for the files, as Settings leaves it: without
    // `.starsheets` an empty one is taken for a disk that isn't connected (start_check.rs).
    std::fs::create_dir_all(data.join("Team/.starsheets")).unwrap();
    std::fs::write(data.join(".starsheets-root"), "Team").unwrap();
    let port = free_port();
    let early = run(root.path(), port, &["way-in"]);
    assert_eq!(early.status.code(), Some(1), "no accounts yet");
    assert!(String::from_utf8_lossy(&early.stderr).contains("no accounts"));

    let _server = Server(program(root.path(), port).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    let end = Instant::now() + Duration::from_secs(60);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < end, "the server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let made = post(port, "/api/setup", r#"{"code":"s695-setup-code","username":"boss","name":"Boss","password":"bosspassword"}"#);
    assert!(made.starts_with("HTTP/1.1 200"), "{made}");
    let users = data.join("Team/.starsheets/users.json");
    let accounts = std::fs::read(&users).unwrap();

    let out = run(root.path(), port, &["way-in"]);
    let said = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{said}{}", String::from_utf8_lossy(&out.stderr));
    assert!(said.starts_with("Code for boss: "), "{said}");
    assert_eq!(std::fs::read(&users).unwrap(), accounts, "the accounts are the server's to write");
    let code = said.lines().next().unwrap().rsplit(' ').next().unwrap();

    let body = format!(r#"{{"code":"{code}","password":"a brand new one"}}"#);
    let got = post(port, "/api/way-in", &body);
    assert!(got.starts_with("HTTP/1.1 200"), "{got}");
    assert!(post(port, "/api/way-in", &body).starts_with("HTTP/1.1 401"), "once");
    assert!(post(port, "/api/login", r#"{"username":"boss","password":"a brand new one"}"#).starts_with("HTTP/1.1 200"));
}

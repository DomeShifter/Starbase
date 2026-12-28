//! Card 379 B3: the real server program's start-up (start.rs): what `healthcheck` answers to
//! Docker, and that the Bin clean-up's clock is started. (The stop is in stop_saves.rs.)
#![cfg(unix)]

use std::path::Path;
use std::process::{Child, Command, Stdio};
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
        .env("STARBASE_AUTH", "off")
        .env("PORT", port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c
}

/// Tries until `ok` or a minute has passed.
fn within_a_minute(mut ok: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        if ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn healthcheck_and_the_bin_clean_up_start_with_the_server() {
    let root = tempfile::tempdir().unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    // A `healthcheck` that never ends fails the test (and is stopped) instead of hanging it.
    let healthcheck = || {
        let mut asked = Server(program(root.path(), port).arg("healthcheck").spawn().unwrap());
        let mut ended = None;
        assert!(
            within_a_minute(|| {
                ended = asked.0.try_wait().unwrap();
                ended.is_some()
            }),
            "healthcheck gave no answer in a minute"
        );
        ended.unwrap().code()
    };
    assert_eq!(healthcheck(), Some(1), "no server is running");

    let _server = Server(program(root.path(), port).spawn().unwrap());
    assert!(within_a_minute(|| healthcheck() == Some(0)), "the running server is healthy");

    let log = root.path().join("data/.starsheets/log.txt");
    let ran = || std::fs::read_to_string(&log).is_ok_and(|t| t.contains("bin clean-up: first run"));
    assert!(within_a_minute(ran), "the first Bin clean-up runs at start-up");
}

/// Card 702: a server that an earlier version left half way through making the first account: its
/// files are hidden in `.moving-…`. They come back at the next start, nothing is replaced, and what
/// only looks like such a folder is left alone.
#[test]
fn files_hidden_by_an_earlier_version_come_back() {
    for done in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let write = |rel: &str, text: &str| {
            let full = data.join(rel);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        };
        let user = r#"{"users":[{"username":"boss","name":"Boss","colour":"","owner":true,"hash":"x","created":1,"id":"0011223344556677"}]}"#;
        write(".starsheets/users.json", user);
        write(".moving-0a1b2c3d/Work/Plan.txt", "plan");
        write(".moving-0a1b2c3d/Note.txt", "old");
        write(".moving-ffffffff/Note.txt", "older");
        write(".moving-house/List.txt", "mine");
        if done {
            write(".starsheets/layout.json", r#"{"layout":"spaces"}"#);
            write("boss/Note.txt", "new");
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let _server = Server(program(root.path(), port).env("STARBASE_AUTH", "on").spawn().unwrap());
        let read = |rel: &str| std::fs::read_to_string(data.join(rel)).unwrap_or_default();
        assert!(within_a_minute(|| std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()), "it starts");
        assert_eq!(read("boss/Work/Plan.txt"), "plan");
        let notes = [read("boss/Note.txt"), read("boss/Note (2).txt"), read("boss/Note (3).txt")];
        assert_eq!(notes, if done { ["new", "old", "older"] } else { ["old", "older", ""] });
        assert_eq!(read(".moving-house/List.txt"), "mine");
        assert!(!data.join(".moving-0a1b2c3d").exists() && !data.join(".moving-ffffffff").exists());
    }
}

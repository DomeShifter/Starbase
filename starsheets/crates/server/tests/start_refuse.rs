//! Card 702: the real server program with a data folder that something is wrong with. Where it
//! would look new, or can't read what everybody needs, it stops, says which folder and what to do,
//! and changes nothing. Where people can still look at their files it starts and says what is wrong.
#![cfg(unix)]

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const USER: &str = r#"{"users":[{"username":"boss","name":"Boss","colour":"","owner":true,"hash":"x","created":1,"id":"0011223344556677"}]}"#;

const CODE: &str = "made-up-setup-code";

/// The server doesn't run as root here: root may read and write everything, whatever the rights say.
const SOMEBODY: u32 = 1000;

fn root() -> bool {
    // SAFETY: only reads this process's own number.
    unsafe { libc::geteuid() == 0 }
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Place {
    dir: tempfile::TempDir,
}

impl Place {
    fn new() -> Place {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("data")).unwrap();
        Place { dir }
    }

    /// A server with an account, as a stop leaves it.
    fn used() -> Place {
        let p = Place::new();
        p.used_in("");
        p
    }

    fn used_in(&self, sub: &str) {
        let sub = if sub.is_empty() { String::new() } else { format!("{sub}/") };
        for (name, text) in
            [("users.json", USER), ("layout.json", r#"{"layout":"spaces"}"#), ("sessions.json", "{}"), ("index.json", "{}"), ("folders.json", "{}")]
        {
            self.write(&format!("{sub}.starsheets/{name}"), text);
        }
        self.write(&format!("{sub}boss/Note.txt"), "note");
    }

    fn at(&self, rel: &str) -> PathBuf {
        self.dir.path().join("data").join(rel)
    }

    fn write(&self, rel: &str, text: &str) {
        fs::create_dir_all(self.at(rel).parent().unwrap()).unwrap();
        fs::write(self.at(rel), text).unwrap();
    }

    fn rights(&self, rel: &str, mode: u32) {
        fs::set_permissions(self.at(rel), Permissions::from_mode(mode)).unwrap();
    }

    /// Starts the program: how it ended (None: it runs and answers) and what it said.
    fn start(&self, auth: &str) -> (Option<i32>, String) {
        let (ended, said, _) = self.run(auth);
        (ended, said)
    }

    /// The same, with the server still running and its port.
    fn run(&self, auth: &str) -> (Option<i32>, String, Option<(Server, u16)>) {
        let top = self.dir.path();
        let program = top.join("server");
        if !program.exists() {
            fs::copy(env!("CARGO_BIN_EXE_starsheets-server"), &program).unwrap();
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let log = fs::File::create(top.join("log")).unwrap();
        let mut c = Command::new(&program);
        c.env("STORE", top.join("data"))
            .env("STARBASE_PHOTOS_CACHE", top.join("cache"))
            .env("STARBASE_AUTH", auth)
            .env("STARBASE_PASSWORD", CODE)
            .env("PORT", port.to_string())
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log));
        if root() {
            fs::set_permissions(top, Permissions::from_mode(0o755)).unwrap();
            give(top);
            if top.join("others").exists() {
                std::os::unix::fs::chown(top.join("data"), Some(99), Some(99)).unwrap();
            }
            c.uid(SOMEBODY).gid(SOMEBODY);
        }
        let end = Instant::now() + Duration::from_secs(60);
        let mut server = loop {
            match c.spawn() {
                Ok(s) => break Server(s),
                // Another test's child still holds the copy open for a moment.
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => panic!("{e}"),
            }
        };
        let said = || fs::read_to_string(top.join("log")).unwrap();
        while Instant::now() < end {
            if let Some(ended) = server.0.try_wait().unwrap() {
                return (Some(ended.code().unwrap_or(-1)), said(), None);
            }
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                // What is looked at beside the start is in the log soon after.
                std::thread::sleep(Duration::from_millis(700));
                return (None, said(), Some((server, port)));
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        panic!("neither ended nor answered in a minute: {}", said());
    }

    fn stops(&self, auth: &str, words: &[&str]) -> String {
        let (ended, said) = self.start(auth);
        assert_eq!(ended, Some(1), "it must stop: {said}");
        assert!(said.contains("Starbase can't start: "), "{said}");
        for w in words {
            assert!(said.contains(w), "{w:?} is missing: {said}");
        }
        said
    }

    fn starts(&self, auth: &str, words: &[&str]) -> String {
        let (ended, said) = self.start(auth);
        assert_eq!(ended, None, "it must start: {said}");
        for w in words {
            assert!(said.contains(w), "{w:?} is missing: {said}");
        }
        said
    }
}

const LOGIN: &str = r#"{"username":"boss","password":"bosspassword"}"#;

/// One request and its whole answer.
fn ask(port: u16, method: &str, path: &str, cookie: &str, body: &str) -> String {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let cookie = if cookie.is_empty() { String::new() } else { format!("Cookie: {cookie}\r\n") };
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{cookie}Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = Vec::new();
    s.read_to_end(&mut answer).unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

fn cookie_of(answer: &str) -> String {
    let line = answer.lines().find(|l| l.to_lowercase().starts_with("set-cookie:")).unwrap_or_else(|| panic!("no cookie: {answer}"));
    line.split_once(':').unwrap().1.split(';').next().unwrap().trim().to_string()
}

/// The text `key` has in an answer.
fn text_of(answer: &str, key: &str) -> String {
    let (_, rest) = answer.split_once(&format!("\"{key}\":\"")).unwrap_or_else(|| panic!("no {key}: {answer}"));
    rest.split('"').next().unwrap().to_string()
}

/// Everything below `dir` belongs to [`SOMEBODY`].
fn give(dir: &Path) {
    std::os::unix::fs::lchown(dir, Some(SOMEBODY), Some(SOMEBODY)).unwrap();
    if fs::symlink_metadata(dir).unwrap().is_dir() {
        for e in fs::read_dir(dir).unwrap() {
            give(&e.unwrap().path());
        }
    }
}

#[test]
fn records_that_cant_be_written_still_show_the_files() {
    let p = Place::new();
    let (link, cookie, id) = {
        let (_, said, server) = p.run("on");
        let (_server, port) = server.expect(&said);
        let made = ask(port, "POST", "/api/setup", "", &format!(r#"{{"code":"{CODE}","username":"boss","name":"Boss","password":"bosspassword"}}"#));
        assert!(made.starts_with("HTTP/1.1 2"), "{made}");
        let cookie = cookie_of(&ask(port, "POST", "/api/login", "", LOGIN));
        let made = ask(port, "POST", "/api/files?name=Note.csv&as_is=1&folder=boss", &cookie, "a,words of mine\n");
        assert!(made.starts_with("HTTP/1.1 2"), "{made}");
        let id = text_of(&made, "id");
        for _ in 0..2 {
            assert!(ask(port, "GET", "/api/files", &cookie, "").contains("Note.csv"));
        }
        let shared = ask(port, "POST", &format!("/api/files/{id}/sharing"), &cookie, r#"{"people":{},"public":{"on":true}}"#);
        (text_of(&shared, "token"), cookie, id)
    };
    let at = p.at(".starsheets");
    p.rights(".starsheets", 0o555);
    let (ended, said, server) = p.run("on");
    assert_eq!(ended, None, "it must start: {said}");
    for w in ["can't write in", at.to_str().unwrap(), "chmod -R u+rwX", "nobody new can sign in", "saving can fail", "often still"] {
        assert!(said.contains(w), "{w:?} is missing: {said}");
    }
    {
        let (_server, port) = server.unwrap();
        let list = ask(port, "GET", "/api/files", &cookie, "");
        assert!(list.starts_with("HTTP/1.1 200") && list.contains("Note.csv"), "{list}");
        for path in [format!("/api/files/{id}"), format!("/api/public/{link}/download")] {
            let got = ask(port, "GET", &path, if path.contains("public") { "" } else { &cookie }, "");
            assert!(got.starts_with("HTTP/1.1 200") && got.contains("words of mine"), "{path}: {got}");
        }
        // What the log says doesn't work.
        let got = ask(port, "POST", "/api/login", "", LOGIN);
        assert!(!got.starts_with("HTTP/1.1 2"), "{got}");
    }
    p.rights(".starsheets", 0o755);
    p.starts("on", &["Sign-in is on (1 accounts)."]);
    let left: Vec<_> = fs::read_dir(&at).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.contains("try")).collect();
    assert!(left.is_empty(), "the test file is gone again: {left:?}");
}

#[test]
fn a_folder_nothing_can_be_made_in_stops_it() {
    for auth in ["on", "off"] {
        let p = Place::new();
        p.rights("", 0o555);
        let at = p.at("");
        p.stops(
            auth,
            &["can't write in", at.to_str().unwrap().trim_end_matches('/'), "Did this server have accounts before?", "Starbase doesn't start"],
        );
    }
}

/// The data folder is somebody else's: the accounts are there, and nothing is said of a missing disk.
#[test]
fn a_data_folder_that_cant_be_looked_into_stops_it() {
    let p = Place::used();
    fs::write(p.dir.path().join("others"), "").unwrap();
    // Without root nothing can be given away: closed to its owner is refused in the same way.
    p.rights("", if root() { 0o700 } else { 0o600 });
    let said = p.stops("on", &["can't look into", if root() { "chown -R" } else { "chmod -R" }]);
    p.rights("", 0o755);
    assert!(!said.contains("accounts before") && !said.contains("isn't connected") && !said.contains("-root"), "{said}");
}

#[test]
fn a_file_nobody_can_do_without_stops_it() {
    for name in ["users.json", "sessions.json", "layout.json", "index.json", "folders.json"] {
        let p = Place::used();
        let rel = format!(".starsheets/{name}");
        let before = fs::read(p.at(&rel)).unwrap();
        p.rights(&rel, 0);
        p.stops("on", &["can't read", p.at(&rel).to_str().unwrap(), "chmod -R u+rwX"]);
        p.rights(&rel, 0o600);
        assert_eq!(fs::read(p.at(&rel)).unwrap(), before, "{name} is as it was");
        p.starts("on", &["Sign-in is on (1 accounts)."]);
    }
}

/// A damaged list of accounts is said, waited for and left as it is.
#[test]
fn a_damaged_list_of_accounts_is_waited_for() {
    for bad in ["", &USER[..USER.len() / 2]] {
        let p = Place::used();
        let users = p.at(".starsheets/users.json");
        fs::write(&users, bad).unwrap();
        let (ended, said, server) = p.run("on");
        assert_eq!(ended, None, "it must start: {said}");
        for w in ["The accounts can't be read right now", users.to_str().unwrap(), "good copy"] {
            assert!(said.contains(w), "{w:?} is missing: {said}");
        }
        assert!(!said.contains("No accounts yet") && !said.contains("setup code"), "{said}");
        let (_server, port) = server.unwrap();
        let setup = format!(r#"{{"code":"{CODE}","username":"ann","name":"Ann","password":"annpassword"}}"#);
        for (method, path, body) in [("GET", "/api/info", ""), ("POST", "/api/setup", &*setup), ("POST", "/api/login", LOGIN)] {
            let got = ask(port, method, path, "", body);
            assert!(got.starts_with("HTTP/1.1 503") && got.contains("\"unread\":true"), "{path}: {got}");
        }
        assert_eq!(fs::read_to_string(&users).unwrap(), bad, "it is as it was");
        fs::write(&users, USER).unwrap();
        let info = ask(port, "GET", "/api/info", "", "");
        assert!(info.starts_with("HTTP/1.1 200") && info.contains("\"setup\":false"), "without another start: {info}");
    }
}

/// The same without layout.json: whether the folders are people's own can't be told, so it stops and names both.
#[test]
fn a_damaged_list_of_accounts_without_a_layout_stops_it() {
    let p = Place::used();
    let (users, layout) = (p.at(".starsheets/users.json"), p.at(".starsheets/layout.json"));
    let good = fs::read(&layout).unwrap();
    fs::write(&users, &USER[..USER.len() / 2]).unwrap();
    fs::remove_file(&layout).unwrap();
    let both = [users.to_str().unwrap(), layout.to_str().unwrap()];
    let said = p.stops("on", &["Nothing was moved", r#"{"layout": "spaces"}"#]);
    let last = said.lines().find(|l| l.contains("Starbase can't start: ")).unwrap();
    assert!(both.iter().all(|f| last.contains(f)) && !last.contains("in a moment"), "{last}");
    assert!(p.at("boss/Note.txt").exists() && !layout.exists());
    assert_eq!(fs::read_to_string(&users).unwrap(), USER[..USER.len() / 2], "it is as it was");
    fs::write(&layout, good).unwrap();
    fs::write(&users, USER).unwrap();
    p.starts("on", &["Sign-in is on (1 accounts)."]);
    assert!(p.at("boss/Note.txt").exists());
}

/// The accounts are good and layout.json is not: the log says which file to put back, and with a
/// good copy it starts.
#[test]
fn a_missing_layout_stops_it() {
    let p = Place::used();
    let layout = p.at(".starsheets/layout.json");
    let good = fs::read(&layout).unwrap();
    for text in [None, Some(""), Some("{}")] {
        fs::remove_file(&layout).unwrap();
        if let Some(text) = text {
            fs::write(&layout, text).unwrap();
        }
        let begins = "Starbase can't start: It looks as if everyone has a folder of their own already, and ";
        p.stops("on", &[begins, layout.to_str().unwrap(), "good copy", r#"{"layout": "spaces"}"#]);
        assert!(p.at("boss/Note.txt").exists() && !p.at("boss/boss").exists(), "{text:?}");
        fs::write(&layout, &good).unwrap();
        p.starts("on", &["Sign-in is on (1 accounts)."]);
        assert!(p.at("boss/Note.txt").exists(), "{text:?}");
    }
}

#[test]
fn a_chosen_folder_that_isnt_there_stops_it() {
    for auth in ["on", "off"] {
        let p = Place::new();
        p.write(".starsheets-root", "big\n");
        let at = p.at("big");
        let words = ["your files are kept in", at.to_str().unwrap(), "missing or empty", "-v or volumes"];
        p.stops(auth, &words);
        assert!(!at.exists(), "it is never made");
        // What Docker leaves of a disk that isn't connected.
        fs::create_dir_all(at.join("lost+found")).unwrap();
        p.stops(auth, &words);
        assert!(!at.join(".starsheets").exists());
        // As the message says for a folder that is meant to be empty.
        fs::create_dir(at.join(".starsheets")).unwrap();
        p.starts(auth, &[]);
    }
    // Files without Starbase's own records: with accounts, nobody could sign in to see them.
    let p = Place::new();
    p.write(".starsheets-root", "big");
    p.write("big/boss/Note.txt", "note");
    p.stops("on", &["your files are kept in", ".starsheets"]);
    p.starts("off", &["has no .starsheets"]);
}

#[test]
fn a_note_that_cant_be_understood_stops_it() {
    for (text, mode) in [("big", 0), ("../up", 0o644)] {
        let p = Place::new();
        p.used_in("big");
        p.write(".starsheets-root", text);
        p.rights(".starsheets-root", mode);
        p.stops("on", &[p.at(".starsheets-root").to_str().unwrap(), "which folder"]);
        assert!(!p.at(".starsheets").exists(), "no new server beside the old one");
        // A server that went on at the top all the same goes on.
        p.used_in("");
        p.starts("on", &["Sign-in is on (1 accounts).", "which folder"]);
    }
}

#[test]
fn what_is_only_unusual_still_starts() {
    let quiet = |said: &str| assert!(!said.contains("can't"), "{said}");
    quiet(&Place::new().starts("on", &["No accounts yet.", "Did this server have accounts before?", "make no account"]));
    quiet(&Place::new().starts("off", &[]));
    quiet(&Place::used().starts("on", &["Sign-in is on (1 accounts)."]));
    // The top folder chosen again (an empty line).
    let p = Place::used();
    p.write(".starsheets-root", "\n");
    quiet(&p.starts("on", &["Sign-in is on (1 accounts)."]));
    let p = Place::new();
    p.used_in("a/big");
    p.write(".starsheets-root", "a/big");
    quiet(&p.starts("on", &["Sign-in is on (1 accounts)."]));
    // Signed-out servers show what is there, also when nothing can be saved.
    let p = Place::used();
    p.rights(".starsheets", 0o555);
    p.starts("off", &["can't write in", p.at(".starsheets").to_str().unwrap()]);
}

#[test]
fn what_most_people_can_do_without_is_only_named() {
    for name in [
        ".starsheets/mounts.json",
        ".starsheets/sharing.json",
        ".starsheets/mounts.json.bak",
        ".starsheets/people/boss.json",
        ".starsheets-backup.json",
    ] {
        let p = Place::used();
        p.write(name, "{}");
        p.rights(name, 0);
        p.starts("on", &["Sign-in is on (1 accounts).", "can't read", name.rsplit('/').next().unwrap()]);
    }
    for dir in ["", "boss", ".starsheets/people"] {
        let p = Place::used();
        fs::create_dir_all(p.at(dir)).unwrap();
        p.rights(dir, 0o555);
        p.starts("on", &["Sign-in is on (1 accounts).", "can't write in", p.at(dir).to_str().unwrap().trim_end_matches('/')]);
        p.rights(dir, 0o755);
    }
}

/// An empty folder chosen on the setup page: the server ends to start again, and does.
#[test]
fn an_empty_folder_chosen_at_setup_starts() {
    use std::io::{Read, Write};
    let p = Place::new();
    let top = p.dir.path();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_starsheets-server"))
            .env("STORE", top.join("data"))
            .env("STARBASE_PHOTOS_CACHE", top.join("cache"))
            .env("STARBASE_AUTH", "on")
            .env("STARBASE_PASSWORD", CODE)
            .env("PORT", port.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + Duration::from_secs(60);
    let mut s = loop {
        match std::net::TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => break s,
            Err(e) => assert!(Instant::now() < end, "no answer in a minute: {e}"),
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let body = r#"{"folder":"big","mode":"use","code":"made-up-setup-code"}"#;
    write!(
        s,
        "POST /api/storage HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).unwrap();
    assert!(answer.contains("\"restarting\":true"), "{answer}");
    while server.0.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "it doesn't end");
        std::thread::sleep(Duration::from_millis(30));
    }
    let (ended, said) = p.start("on");
    assert!(ended.is_none() && said.contains("No accounts yet.") && said.contains(p.at("big").to_str().unwrap()), "{said}");
}

//! Card 518: a read of a records file that fails for a moment (the storage away) is never "no
//! access" for somebody with a spreadsheet open or opening it. The tab throws away what it has not
//! sent when it hears that, so the server only says it when it could read everything. The n-th
//! read of each file fails, for EVERY n a look has.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gridcraft_engine::Session;
use serde_json::{Value, json};
use starsheets_sync::{self as sync, ToClient, ToServer, queue::Queue};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::*;
use crate::live::tests::{Tab, edit, join_as, leave};
use crate::sharing::{Item, Role, Share};
use crate::store::{UNKEPT, end_fail_anywhere, fail_read_anywhere};
use crate::tests::{cookie_of, owned, post, read_frame, send};

/// The server's owner, a shared drive's member, a person with a share, one with only the link.
const PEOPLE: [&str; 4] = ["boss", "bob", "cy", "dan"];

struct World {
    app: Shared,
    cookies: Vec<String>,
    /// The owner's file, shared with cy by name and with dan by link.
    mine: String,
    /// A file in the drive bob is an Editor of.
    team: String,
    /// The records files a look reads.
    records: Vec<PathBuf>,
}

impl Drop for World {
    fn drop(&mut self) {
        let mut unkept = UNKEPT.lock().unwrap_or_else(|e| e.into_inner());
        for r in &self.records {
            unkept.remove(r);
        }
    }
}

impl World {
    async fn new() -> World {
        let (app, ip, boss) = owned().await;
        let mut cookies = vec![boss.clone()];
        for name in &PEOPLE[1..] {
            let body = json!({"username": name, "name": name, "password": format!("{name}password1")});
            assert_eq!(post(&app, &ip, "/api/users", &boss, body).await.status, 200);
            cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await));
        }
        let drive = post(&app, &ip, "/api/drives", &boss, json!({"name": "Team"})).await.json["id"].as_str().unwrap().to_string();
        let version = send(&app, &ip, "GET", &format!("/api/drives/{drive}"), &boss, &[], vec![]).await.json["version"].clone();
        let members = json!({"members": [["boss", "manager"], ["bob", "editor"]], "version": version});
        let r = send(&app, &ip, "PUT", &format!("/api/drives/{drive}/members"), &boss, &[], serde_json::to_vec(&members).unwrap()).await;
        assert_eq!(r.status, 200, "members: {}", r.json);
        let mut ids = Vec::new();
        for folder in ["boss".to_string(), format!("%2B{drive}")] {
            let r = send(&app, &ip, "POST", &format!("/api/files?name=Plan.csv&as_is=1&folder={folder}"), &boss, &[], b"a,1\n".to_vec()).await;
            ids.push(r.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", r.json)).to_string());
        }
        let meta = app.store.meta();
        let mut records: Vec<PathBuf> =
            ["users.json", "index.json", "sharing.json", "folders.json", "missing.json", "locked.json", "retired.json"].map(|f| meta.join(f)).into();
        records.push(app.store.full(&format!("+{drive}")).join(crate::drives::RECORD));
        let w = World { mine: ids.remove(0), team: ids.remove(0), app, cookies, records };
        w.share(true);
        // There to be read: Starbase makes these only when they are needed.
        for r in &w.records {
            if !r.exists() {
                std::fs::write(r, "{}").unwrap();
            }
        }
        UNKEPT.lock().unwrap_or_else(|e| e.into_inner()).extend(w.records.clone());
        w
    }

    fn share(&self, on: bool) {
        let share = if on { Share { people: vec![("cy".into(), Role::Edit)], link: Role::Edit, ..Default::default() } } else { Share::default() };
        crate::sharing::set(&self.app.store, Item::File(&self.mine), &share).unwrap();
    }

    fn file(&self, who: usize) -> &str {
        if PEOPLE[who] == "bob" { &self.team } else { &self.mine }
    }

    fn record(&self, name: &str) -> &Path {
        self.records.iter().find(|r| r.ends_with(name)).unwrap()
    }

    fn user(&self, who: usize) -> auth::User {
        auth::users(&self.app.store).into_iter().find(|u| u.username == PEOPLE[who]).unwrap()
    }
}

/// The file has another time, as after a change by hand: views of who may see what are made again.
fn touch(record: &Path) {
    let was = std::fs::metadata(record).unwrap().modified().unwrap();
    std::fs::File::options().append(true).open(record).unwrap().set_modified(was + Duration::from_secs(1)).unwrap();
}

/// The next message about access or the tab's change; None: the connection is over.
fn heard(t: &mut Tab) -> Option<ToClient> {
    let end = std::time::Instant::now() + Duration::from_secs(60);
    while std::time::Instant::now() < end {
        match t.rx.try_recv() {
            Ok(m) => {
                let m: ToClient = serde_json::from_str(&m).unwrap();
                if matches!(m, ToClient::Applied { .. } | ToClient::Rejected { .. } | ToClient::NoAccess { .. } | ToClient::Welcome { .. }) {
                    return Some(m);
                }
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => return None,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    panic!("nothing from the server");
}

/// What becomes of a change the tab sends now. The room answers in order: after a recheck asked
/// for before it.
fn typed(w: &World, who: usize, t: &mut Tab, text: &str) -> Result<(), String> {
    edit(&w.app, w.file(who), t, "cell.set", json!({"cell": format!("C{}", who + 1), "input": text}));
    let me = PEOPLE[who];
    loop {
        match heard(t) {
            Some(ToClient::Applied { client, seq, change, .. }) => {
                t.seq = seq;
                if client == me {
                    return Ok(());
                }
                sync::apply(&mut t.session, &change).unwrap();
            }
            Some(ToClient::Welcome { can_edit, .. }) => return Err(format!("{me}: a new role, may edit: {can_edit}")),
            m => return Err(format!("{me}: {m:?}")),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_read_while_rights_are_checked_again_takes_nobodys_access() {
    let w = World::new().await;
    let mut tabs: Vec<Tab> = (0..PEOPLE.len()).map(|who| join_as(&w.app, w.file(who), PEOPLE[who], PEOPLE[who], Some(w.user(who)), true)).collect();
    let mut wrong = Vec::new();
    for record in &w.records {
        let name = record.file_name().unwrap().to_string_lossy();
        let mut failed = 0;
        for n in 0..200 {
            touch(record);
            fail_read_anywhere(record, n);
            w.app.rooms.recheck_access();
            for (who, t) in tabs.iter_mut().enumerate() {
                if let Err(got) = typed(&w, who, t, &format!("{name} {n}")) {
                    wrong.push(format!("read {n} of {name} failed: {got}"));
                    leave(&w.app, w.file(who), PEOPLE[who]);
                    *t = join_as(&w.app, w.file(who), PEOPLE[who], PEOPLE[who], Some(w.user(who)), true);
                }
            }
            if !end_fail_anywhere(record) {
                break;
            }
            failed += 1;
        }
        assert!((1..200).contains(&failed), "{name}: {failed} reads failed");
    }
    assert!(wrong.is_empty(), "{} times: {:?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn access_taken_away_during_a_failed_read_ends_at_the_next_look() {
    for record in ["users.json", "index.json", "sharing.json"] {
        let w = World::new().await;
        let mut tabs: Vec<(usize, Tab)> =
            (0..PEOPLE.len()).map(|who| (who, join_as(&w.app, w.file(who), PEOPLE[who], PEOPLE[who], Some(w.user(who)), true))).collect();
        // By hand in the drive's record: no route looks at the open files again at once.
        let drive = w.record(crate::drives::RECORD);
        let mut rec: Value = serde_json::from_slice(&std::fs::read(drive).unwrap()).unwrap();
        rec["members"].as_array_mut().unwrap().retain(|m| m["u"] != "bob");
        std::fs::write(drive, serde_json::to_vec(&rec).unwrap()).unwrap();
        // This one reads the shares itself, so the failure comes right after it.
        w.share(false);
        fail_read_anywhere(w.record(record), 0);
        touch(w.record("sharing.json"));
        w.app.rooms.recheck_access();
        for (who, t) in &mut tabs {
            if PEOPLE[*who] == "boss" {
                continue;
            }
            let got = heard(t);
            assert!(matches!(got, Some(ToClient::NoAccess { .. })), "{record}: {} is told: {got:?}", PEOPLE[*who]);
            assert!(heard(t).is_none(), "{record}: {}'s connection is ended", PEOPLE[*who]);
        }
        typed(&w, 0, &mut tabs[0].1, "still here").unwrap();
        assert!(end_fail_anywhere(w.record(record)), "{record}: a read failed");
    }
}

/// One failed look at the drive, and its record as it is now says "not in it": that is no guess.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_taken_out_is_told_although_a_look_at_the_drive_failed() {
    let w = World::new().await;
    let mut bob = join_as(&w.app, &w.team, "bob", "bob", Some(w.user(1)), true);
    let drive = w.record(crate::drives::RECORD);
    let mut rec: Value = serde_json::from_slice(&std::fs::read(drive).unwrap()).unwrap();
    rec["members"].as_array_mut().unwrap().retain(|m| m["u"] != "bob");
    fail_read_anywhere(drive, 0);
    std::fs::write(drive, serde_json::to_vec(&rec).unwrap()).unwrap();
    w.app.rooms.recheck_access();
    let got = heard(&mut bob);
    assert!(matches!(got, Some(ToClient::NoAccess { .. })), "{got:?}");
    assert!(end_fail_anywhere(drive), "a look at the drive failed first");
}

/// Card 518 review: a drive whose record stays unreadable concerns only the files in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_drive_that_stays_unreadable_holds_nobody_up() {
    let w = World::new().await;
    // A link to itself: every look in it is an error, never "not there".
    let other = w.app.store.full("+0123456789abcdef");
    std::os::unix::fs::symlink(&other, &other).unwrap();
    let e = std::fs::symlink_metadata(other.join(crate::drives::RECORD)).unwrap_err();
    assert_ne!(e.kind(), std::io::ErrorKind::NotFound, "set-up");
    let mut tabs: Vec<Tab> = (0..PEOPLE.len()).map(|who| join_as(&w.app, w.file(who), PEOPLE[who], PEOPLE[who], Some(w.user(who)), true)).collect();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let served = router(w.app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    for (who, cookie) in w.cookies.iter().enumerate() {
        assert_eq!(Page::new().join(at, cookie, w.file(who)).await, Tried::Joined, "{} joins", PEOPLE[who]);
    }
    let drive = w.record(crate::drives::RECORD);
    let mut rec: Value = serde_json::from_slice(&std::fs::read(drive).unwrap()).unwrap();
    rec["members"].as_array_mut().unwrap().retain(|m| m["u"] != "bob");
    std::fs::write(drive, serde_json::to_vec(&rec).unwrap()).unwrap();
    w.share(false);
    w.app.rooms.recheck_access();
    for (who, t) in tabs.iter_mut().enumerate().skip(1) {
        let got = typed(&w, who, t, "too late").unwrap_err();
        assert!(got.contains("NoAccess"), "cut off at once: {got}");
    }
    typed(&w, 0, &mut tabs[0], "still here").unwrap();
}

/// Every read of one record fails for a while, not only one: the file's own drive, the removed
/// accounts, the ids without a file (just after a start: no good record of those in memory).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_record_that_stays_unreadable_for_a_while_takes_nobodys_access() {
    let w = World::new().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let served = router(w.app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    for (name, who) in [(crate::drives::RECORD, 1), ("retired.json", 1), ("missing.json", 2)] {
        let (record, file) = (w.record(name), w.file(who));
        let mut tab = join_as(&w.app, file, PEOPLE[who], PEOPLE[who], Some(w.user(who)), true);
        crate::store::forget_missing(record);
        touch(record);
        fail_read_anywhere(record, usize::MAX);
        for n in 0..2 {
            w.app.rooms.recheck_access();
            typed(&w, who, &mut tab, &format!("{name} {n}")).unwrap();
            assert_eq!(Page::new().join(at, &w.cookies[who], file).await, Tried::Shut, "{name}: tries again");
        }
        assert!(!end_fail_anywhere(record), "{name}: still unreadable until here");
        assert_eq!(Page::new().join(at, &w.cookies[who], file).await, Tried::Joined, "{name}: at once when it can be read");
        w.app.rooms.recheck_access();
        typed(&w, who, &mut tab, "after").unwrap();
        leave(&w.app, file, PEOPLE[who]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_to_view_only_during_a_failed_read_comes_at_the_next_look() {
    let w = World::new().await;
    let mut cy = join_as(&w.app, &w.mine, "cy", "cy", Some(w.user(2)), true);
    let share = Share { people: vec![("cy".into(), Role::View)], ..Default::default() };
    crate::sharing::set(&w.app.store, Item::File(&w.mine), &share).unwrap();
    fail_read_anywhere(w.record("sharing.json"), 0);
    touch(w.record("sharing.json"));
    w.app.rooms.recheck_access();
    let got = heard(&mut cy);
    assert!(matches!(got, Some(ToClient::Welcome { can_edit: false, .. })), "view-only, not thrown out: {got:?}");
    let got = typed(&w, 2, &mut cy, "x").unwrap_err();
    assert!(got.contains("Rejected"), "{got}");
}

/// A tab as the web app is one: its changes wait in the app's own queue until the server has them.
struct Page {
    s: Session,
    q: Queue,
    sock: Option<TcpStream>,
    you: String,
}

/// How a try to join ended.
#[derive(Debug, PartialEq)]
enum Tried {
    Joined,
    /// The connection ended without a word about access: the app tries again.
    Shut,
    /// "No access": the app throws away what waits and never tries again.
    NoAccess,
    /// It may only look now.
    ViewOnly,
}

impl Page {
    fn new() -> Page {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.sync_log = Some(Vec::new());
        Page { s, q: Queue::default(), sock: None, you: String::new() }
    }

    async fn say(&mut self, m: &ToServer) {
        let body = serde_json::to_vec(m).unwrap();
        // A mask of zeros leaves the bytes as they are.
        let mut frame = vec![0x81, 0x80 | 126];
        frame.extend(u16::try_from(body.len()).unwrap().to_be_bytes());
        frame.extend([0; 4]);
        frame.extend(body);
        self.sock.as_mut().unwrap().write_all(&frame).await.unwrap();
    }

    async fn hear(&mut self) -> Option<ToClient> {
        loop {
            let read = read_frame(self.sock.as_mut().unwrap());
            match tokio::time::timeout(Duration::from_secs(60), read).await.expect("an answer")? {
                (1, b) => return Some(serde_json::from_slice(&b).unwrap()),
                (2, b) => return Some(serde_json::from_str(&sync::unpack(&b).unwrap()).unwrap()),
                (8, _) => return None,
                _ => {}
            }
        }
    }

    async fn join(&mut self, at: SocketAddr, cookie: &str, file: &str) -> Tried {
        let mut sock = TcpStream::connect(at).await.unwrap();
        let ask = format!(
            "GET /api/live HTTP/1.1\r\nHost: {at}\r\nOrigin: http://{at}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nCookie: {cookie}\r\n\r\n"
        );
        sock.write_all(ask.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(sock.read_u8().await.unwrap());
        }
        if !head.starts_with(b"HTTP/1.1 101") {
            return Tried::Shut;
        }
        self.sock = Some(sock);
        let hello =
            ToServer::Hello { file: file.into(), build: String::new(), client: "tab".into(), protocol: sync::PROTOCOL, have: None, page: None };
        self.say(&hello).await;
        loop {
            match self.hear().await {
                None => return Tried::Shut,
                Some(ToClient::NoAccess { .. }) => return Tried::NoAccess,
                Some(ToClient::Welcome { can_edit: false, .. }) => return Tried::ViewOnly,
                Some(ToClient::Welcome { seq, workbook, spills, you, done, .. }) => {
                    self.you = you;
                    let wb = sync::workbook_from_parts(&workbook.unwrap(), &spills, None).unwrap();
                    for m in self.q.welcome(&mut self.s, seq, Arc::new(wb), &done).send {
                        self.say(&m).await;
                    }
                    return Tried::Joined;
                }
                Some(_) => {}
            }
        }
    }

    /// Types while there is no connection.
    fn type_offline(&mut self, cell: &str, text: &str) {
        self.sock = None;
        self.q.closed(0);
        self.s.execute("cell.set", json!({"cell": cell, "input": text})).unwrap();
        let steps = self.s.sync_log.replace(Vec::new()).unwrap();
        let doc = self.s.active().unwrap().uid;
        for step in self.q.merge_resizes(steps, doc, false) {
            assert!(self.q.step(&mut self.s, step, false).send.is_empty(), "nothing goes out");
        }
        assert!(!self.q.is_empty(), "it waits");
    }

    /// Until the server has taken everything that waits.
    async fn all_taken(&mut self) {
        while !self.q.is_empty() {
            match self.hear().await.expect("still joined") {
                ToClient::Applied { seq, client, cseq, change } => {
                    let mine = client == self.you;
                    self.q.applied(&mut self.s, seq, mine, cseq, &change);
                }
                m @ (ToClient::Rejected { .. } | ToClient::NoAccess { .. }) => panic!("{m:?}"),
                _ => {}
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn joining_during_a_failed_read_tries_again_and_brings_everything() {
    let w = World::new().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let served = router(w.app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    let mut wrong = Vec::new();
    for (who, cookie) in w.cookies.iter().enumerate() {
        let mut p = Page::new();
        assert_eq!(p.join(at, cookie, w.file(who)).await, Tried::Joined, "set-up: {}", PEOPLE[who]);
        for record in &w.records {
            let name = record.file_name().unwrap().to_string_lossy();
            let mut failed = 0;
            for n in 0..200 {
                let text = format!("{name} {n}");
                p.type_offline("C1", &text);
                touch(record);
                fail_read_anywhere(record, n);
                let mut tried = Vec::new();
                while tried.last() != Some(&Tried::Joined) && tried.len() < 6 {
                    tried.push(p.join(at, cookie, w.file(who)).await);
                }
                let fired = end_fail_anywhere(record);
                assert_eq!(tried.last(), Some(&Tried::Joined), "{}: read {n} of {name} failed: {tried:?}", PEOPLE[who]);
                if tried.contains(&Tried::NoAccess) || tried.contains(&Tried::ViewOnly) {
                    wrong.push(format!("{}: read {n} of {name} failed: {tried:?}", PEOPLE[who]));
                }
                p.all_taken().await;
                let now = w.app.rooms.live_workbook(w.file(who)).unwrap();
                let cell = now.sheets[0].value(gridcraft_engine::core::CellRef::parse("C1").unwrap()).to_text().unwrap();
                assert_eq!(cell, text, "what waited is in the file");
                if !fired {
                    break;
                }
                failed += 1;
            }
            assert!(failed < 200, "{name}: too many reads");
            assert!(failed > 0 || !["users.json", "index.json", "sharing.json"].contains(&&*name), "{name}: read when joining");
        }
    }
    assert!(wrong.is_empty(), "{} times: {:?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

/// The other side: who has no access is told so, at once, when everything can be read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn joining_without_access_is_still_refused() {
    let w = World::new().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let served = router(w.app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    let cy = &w.cookies[2];
    assert_eq!(Page::new().join(at, cy, &w.mine).await, Tried::Joined, "with the share");
    assert_eq!(Page::new().join(at, cy, &w.team).await, Tried::NoAccess, "not in the drive");
    w.share(false);
    assert_eq!(Page::new().join(at, cy, &w.mine).await, Tried::NoAccess, "the share ended");
    // Card 303: to the server's owner, a file in a drive he is not in is an id that names nothing.
    let drive = w.record(crate::drives::RECORD);
    let mut rec: Value = serde_json::from_slice(&std::fs::read(drive).unwrap()).unwrap();
    rec["members"].as_array_mut().unwrap().retain(|m| m["u"] != "boss");
    std::fs::write(drive, serde_json::to_vec(&rec).unwrap()).unwrap();
    let made_up = Page::new().join(at, &w.cookies[0], "0123456789abcdef").await;
    assert_ne!(made_up, Tried::NoAccess, "set-up");
    assert_eq!(Page::new().join(at, &w.cookies[0], &w.team).await, made_up, "the owner, not in the drive");
}

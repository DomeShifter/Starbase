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
use crate::store::{UNKEPT, end_fail_anywhere, fail_read_anywhere, put_back_during_read, was_put_back};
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

    /// What the open file has in this person's own cell.
    fn cell(&self, who: usize) -> String {
        self.at(self.file(who), &format!("C{}", who + 1))
    }

    fn at(&self, file: &str, cell: &str) -> String {
        let wb = self.app.rooms.live_workbook(file).unwrap();
        wb.sheets[0].value(gridcraft_engine::core::CellRef::parse(cell).unwrap()).to_text().unwrap_or_default()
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

/// Types into the tab's own cell and sends it.
fn types(w: &World, who: usize, t: &mut Tab, text: &str) {
    edit(&w.app, w.file(who), t, "cell.set", json!({"cell": format!("C{}", who + 1), "input": text}));
}

/// What becomes of a change the tab sends now. The room answers in order: after a recheck asked
/// for before it.
fn typed(w: &World, who: usize, t: &mut Tab, text: &str) -> Result<(), String> {
    types(w, who, t, text);
    answered(who, t)
}

/// The answer to the tab's next change.
fn answered(who: usize, t: &mut Tab) -> Result<(), String> {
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
            types(&w, who, &mut tab, &format!("{name} {n}"));
            assert_eq!(Page::new().join(at, &w.cookies[who], file).await, Tried::Shut, "{name}: tries again");
        }
        assert_ne!(w.cell(who), format!("{name} 1"), "{name}: not taken while nobody can tell");
        assert!(!end_fail_anywhere(record), "{name}: still unreadable until here");
        assert_eq!(Page::new().join(at, &w.cookies[who], file).await, Tried::Joined, "{name}: at once when it can be read");
        for n in 0..2 {
            assert_eq!(answered(who, &mut tab), Ok(()), "{name} {n}: taken now");
        }
        assert_eq!(w.cell(who), format!("{name} 1"));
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
pub(crate) struct Page {
    pub(crate) s: Session,
    pub(crate) q: Queue,
    pub(crate) sock: Option<TcpStream>,
    pub(crate) you: String,
    /// Its own id, and whose page it says it is.
    pub(crate) tab: String,
    pub(crate) page: Option<String>,
}

/// How a try to join ended.
#[derive(Debug, PartialEq)]
pub(crate) enum Tried {
    Joined,
    /// The connection ended without a word about access: the app tries again.
    Shut,
    /// "No access": the app throws away what waits and never tries again.
    NoAccess,
    /// It may only look now.
    ViewOnly,
}

impl Page {
    pub(crate) fn new() -> Page {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.sync_log = Some(Vec::new());
        Page { s, q: Queue::default(), sock: None, you: String::new(), tab: "tab".into(), page: None }
    }

    pub(crate) async fn say(&mut self, m: &ToServer) {
        let body = serde_json::to_vec(m).unwrap();
        // A mask of zeros leaves the bytes as they are.
        let mut frame = vec![0x81, 0x80 | 126];
        frame.extend(u16::try_from(body.len()).unwrap().to_be_bytes());
        frame.extend([0; 4]);
        frame.extend(body);
        self.sock.as_mut().unwrap().write_all(&frame).await.unwrap();
    }

    pub(crate) async fn hear(&mut self) -> Option<ToClient> {
        // For all of them together: signs of life alone are no answer.
        let end = tokio::time::Instant::now() + Duration::from_secs(60);
        loop {
            let read = read_frame(self.sock.as_mut().unwrap());
            match tokio::time::timeout_at(end, read).await.expect("an answer")? {
                (1, b) => return Some(serde_json::from_slice(&b).unwrap()),
                (2, b) => return Some(serde_json::from_str(&sync::unpack(&b).unwrap()).unwrap()),
                (8, _) => return None,
                _ => {}
            }
        }
    }

    pub(crate) async fn join(&mut self, at: SocketAddr, cookie: &str, file: &str) -> Tried {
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
        let hello = ToServer::Hello {
            file: file.into(),
            build: String::new(),
            client: self.tab.clone(),
            protocol: sync::PROTOCOL,
            have: None,
            page: self.page.clone(),
            last: None,
        };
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

    /// Does something while connected.
    async fn does(&mut self, id: &str, p: Value) {
        self.s.execute(id, p).unwrap();
        let steps = self.s.sync_log.replace(Vec::new()).unwrap();
        let doc = self.s.active().unwrap().uid;
        for step in self.q.merge_resizes(steps, doc, false) {
            for m in self.q.step(&mut self.s, step, true).send {
                self.say(&m).await;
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
    pub(crate) async fn all_taken(&mut self) {
        while !self.q.is_empty() {
            match self.hear().await.expect("still joined") {
                ToClient::Applied { seq, client, cseq, change, .. } => {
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

/// A record that is away for a moment, as when the storage is, or read as nothing at all.
struct Away {
    record: PathBuf,
    was: Vec<u8>,
}

impl Away {
    fn new(record: &Path, how: &str) -> Away {
        let was = std::fs::read(record).unwrap();
        if how == "gone" {
            std::fs::remove_file(record).unwrap()
        } else {
            std::fs::write(record, "").unwrap()
        }
        Away { record: record.into(), was }
    }

    fn back(self) {
        std::fs::write(&self.record, &self.was).unwrap();
        touch(&self.record);
    }
}

/// Everything that has come to the tab; it takes in what others changed.
fn all_heard(who: usize, t: &mut Tab) -> Vec<String> {
    let me = PEOPLE[who];
    let all: Vec<String> = std::iter::from_fn(|| t.rx.try_recv().ok()).collect();
    for m in &all {
        if let ToClient::Applied { client, seq, change, .. } = serde_json::from_str(m).unwrap() {
            t.seq = seq;
            if client != me {
                sync::apply(&mut t.session, &change).unwrap();
            }
        }
    }
    all
}

const HOW: [(&str, &str); 4] = [("users.json", "gone"), ("sharing.json", "gone"), ("users.json", "empty"), ("sharing.json", "empty")];

/// Long enough for a few looks at who may still have the file open.
const A_FEW_LOOKS: Duration = Duration::from_millis(1500);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn while_nobody_can_tell_nothing_is_taken_or_sent_and_then_everything_goes_on() {
    for (name, how) in HOW {
        let w = World::new().await;
        let mut tabs: Vec<Tab> =
            (0..PEOPLE.len()).map(|who| join_as(&w.app, w.file(who), PEOPLE[who], PEOPLE[who], Some(w.user(who)), true)).collect();
        for (who, t) in tabs.iter_mut().enumerate() {
            typed(&w, who, t, "before").unwrap();
        }
        let away = Away::new(w.record(name), how);
        w.app.rooms.recheck_access();
        for file in [&w.mine, &w.team] {
            // The room answers this after the look.
            w.app.rooms.live_workbook(file).unwrap();
        }
        // On its way before the look.
        for (who, t) in tabs.iter_mut().enumerate() {
            let early = all_heard(who, t);
            assert!(!early.iter().any(|m| m.contains("no_access")), "{name} {how}: {}: {early:?}", PEOPLE[who]);
        }
        for (who, t) in tabs.iter_mut().enumerate() {
            types(&w, who, t, "meanwhile");
        }
        tokio::time::sleep(A_FEW_LOOKS).await;
        for (who, t) in tabs.iter_mut().enumerate() {
            assert_eq!(all_heard(who, t), Vec::<String>::new(), "{name} {how}: {} hears nothing", PEOPLE[who]);
            assert_eq!(w.cell(who), "before", "{name} {how}: {}: nothing is taken", PEOPLE[who]);
        }
        let sheet = w.app.rooms.add_sheets(&w.app, &w.mine, "more.csv".into(), b"x\n".to_vec(), "boss".into());
        assert!(sheet.unwrap_err().contains("Try again"), "{name} {how}: whoever asks for more is told");
        away.back();
        for (who, t) in tabs.iter_mut().enumerate() {
            assert_eq!(answered(who, t), Ok(()), "{name} {how}");
            assert_eq!(w.cell(who), "meanwhile", "{name} {how}: {}", PEOPLE[who]);
            typed(&w, who, t, "after").unwrap();
        }
    }
}

/// The look that finds the file just being put back, still empty, tells nobody they have no access.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_is_being_put_back_ends_nobodys_access() {
    for name in ["users.json", "sharing.json"] {
        let w = World::new().await;
        let mut tabs: Vec<Tab> =
            (0..PEOPLE.len()).map(|who| join_as(&w.app, w.file(who), PEOPLE[who], PEOPLE[who], Some(w.user(who)), true)).collect();
        for (who, t) in tabs.iter_mut().enumerate() {
            typed(&w, who, t, "before").unwrap();
        }
        let away = Away::new(w.record(name), "gone");
        put_back_during_read(&away.record, away.was.clone());
        w.app.rooms.recheck_access();
        let end = std::time::Instant::now() + Duration::from_secs(60);
        while !was_put_back(&away.record) {
            assert!(std::time::Instant::now() < end, "{name}: a look comes");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(A_FEW_LOOKS).await;
        for (who, t) in tabs.iter_mut().enumerate() {
            let got = all_heard(who, t);
            assert!(!got.iter().any(|m| m.contains("no_access")), "{name}: {}: {got:?}", PEOPLE[who]);
            typed(&w, who, t, "after").unwrap();
            assert_eq!(w.cell(who), "after", "{name}: {}", PEOPLE[who]);
        }
    }
}

/// Who lost access while nobody could tell is told as soon as somebody can, and what he typed since
/// is not taken; the others go on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn access_that_ended_meanwhile_ends_as_soon_as_the_list_can_be_read() {
    for (name, how) in HOW {
        let w = World::new().await;
        let mut boss = join_as(&w.app, &w.mine, "boss", "boss", Some(w.user(0)), true);
        let mut cy = join_as(&w.app, &w.mine, "cy", "cy", Some(w.user(2)), true);
        typed(&w, 2, &mut cy, "before").unwrap();
        let mut away = Away::new(w.record(name), how);
        w.app.rooms.recheck_access();
        w.app.rooms.live_workbook(&w.mine).unwrap();
        all_heard(2, &mut cy);
        types(&w, 2, &mut cy, "too late");
        types(&w, 0, &mut boss, "not for cy");
        let mut all: Value = serde_json::from_slice(&away.was).unwrap();
        if name == "users.json" {
            all["users"].as_array_mut().unwrap().retain(|u| u["username"] != "cy");
        } else {
            all["files"].as_object_mut().unwrap().remove(&w.mine);
        }
        away.was = serde_json::to_vec(&all).unwrap();
        away.back();
        let got = heard(&mut cy);
        assert!(matches!(got, Some(ToClient::NoAccess { .. })), "{name} {how}: cy is told, and nothing else first: {got:?}");
        assert!(heard(&mut cy).is_none(), "{name} {how}: cy's connection is ended");
        while w.cell(0) != "not for cy" {
            assert_eq!(answered(0, &mut boss), Ok(()), "{name} {how}");
        }
        assert_eq!(w.cell(2), "before", "{name} {how}: not taken");
    }
}

/// The file is changed outside Starbase while nobody can tell: who still has access gets it once
/// that is known, and who has none never does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_waits_for_somebody_whose_access_ended_never_reaches_him() {
    let w = World::new().await;
    let mut boss = join_as(&w.app, &w.mine, "boss", "boss", Some(w.user(0)), true);
    let mut cy = join_as(&w.app, &w.mine, "cy", "cy", Some(w.user(2)), true);
    let mut away = Away::new(w.record("sharing.json"), "gone");
    w.app.rooms.recheck_access();
    w.app.rooms.live_workbook(&w.mine).unwrap();
    let path = w.app.store.path_of(&w.mine).unwrap().unwrap();
    std::fs::write(w.app.store.full(&path), "a,from outside\n").unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(60);
    while w.at(&w.mine, "B1") != "from outside" {
        assert!(std::time::Instant::now() < end, "the room reads it");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut to_cy = all_heard(2, &mut cy);
    let mut all: Value = serde_json::from_slice(&away.was).unwrap();
    all["files"].as_object_mut().unwrap().remove(&w.mine);
    away.was = serde_json::to_vec(&all).unwrap();
    away.back();
    while !cy.rx.is_closed() || !cy.rx.is_empty() {
        assert!(std::time::Instant::now() < end, "cy's connection is ended");
        to_cy.extend(all_heard(2, &mut cy));
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(to_cy.last().is_some_and(|m| m.contains("no_access")), "{to_cy:?}");
    assert!(!to_cy.iter().any(|m| m.contains("from outside")), "{to_cy:?}");
    while !all_heard(0, &mut boss).iter().any(|m| m.contains("from outside")) {
        assert!(std::time::Instant::now() < end, "the owner gets it");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// As the web app does it, with what it has not sent and a connection that breaks meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_waits_in_the_page_arrives_once_when_the_list_is_back() {
    for cut in [false, true] {
        let w = World::new().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let served = router(w.app.clone()).into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(listener, served).await });
        let mut cy = Page::new();
        assert_eq!(cy.join(at, &w.cookies[2], &w.mine).await, Tried::Joined);
        cy.does("cell.set", json!({"cell": "A3", "input": "mark"})).await;
        cy.all_taken().await;
        let away = Away::new(w.record("sharing.json"), "gone");
        w.app.rooms.recheck_access();
        w.app.rooms.live_workbook(&w.mine).unwrap();
        // A second time it would move the mark once more.
        cy.does("home.insertRows", json!({"rows": "2:2"})).await;
        tokio::time::sleep(A_FEW_LOOKS).await;
        assert_eq!(w.at(&w.mine, "A3"), "mark", "not taken");
        if cut {
            cy.sock = None;
            cy.q.closed(0);
            assert_eq!(cy.join(at, &w.cookies[2], &w.mine).await, Tried::Shut, "never told that it has no access");
            cy.sock = None;
            cy.q.closed(0);
        }
        away.back();
        if cut {
            assert_eq!(cy.join(at, &w.cookies[2], &w.mine).await, Tried::Joined);
        }
        cy.all_taken().await;
        assert_eq!((w.at(&w.mine, "A3"), w.at(&w.mine, "A4")), (String::new(), "mark".into()), "once (cut: {cut})");
    }
}

/// A server where nobody has shared anything yet has no list of shares, and that is no failed read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_that_never_was_holds_nobody_up() {
    let (app, ip, boss) = owned().await;
    let r = send(&app, &ip, "POST", "/api/files?name=Plan.csv&as_is=1&folder=boss", &boss, &[], b"a,1\n".to_vec()).await;
    let file = r.json["id"].as_str().unwrap().to_string();
    assert!(!app.store.meta().join("sharing.json").exists(), "set-up");
    let me = auth::users(&app.store).into_iter().next();
    let mut t = join_as(&app, &file, "boss", "boss", me, true);
    app.rooms.recheck_access();
    edit(&app, &file, &mut t, "cell.set", json!({"cell": "C1", "input": "first"}));
    assert_eq!(answered(0, &mut t), Ok(()));
}

/// The file goes to the Bin while the list of locked pictures is damaged: its owner, who would keep
/// it open otherwise, is not told that it isn't theirs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_damaged_list_of_locked_pictures_puts_nobody_out_of_a_binned_file() {
    let w = World::new().await;
    let mut boss = join_as(&w.app, &w.mine, "boss", "boss", Some(w.user(0)), true);
    typed(&w, 0, &mut boss, "before").unwrap();
    let away = Away::new(w.record("locked.json"), "empty");
    let uri = format!("/api/files/{}", w.mine);
    let r = send(&w.app, "127.0.0.1", "DELETE", &uri, &w.cookies[0], &[], vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    tokio::time::sleep(A_FEW_LOOKS).await;
    let got = all_heard(0, &mut boss);
    assert!(!got.iter().any(|m| m.contains("no_access")), "{got:?}");
    away.back();
    typed(&w, 0, &mut boss, "after").unwrap();
}

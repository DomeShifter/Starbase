//! Live lines follow the sign-in they were opened with (lines.rs), over real sockets.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::time::Duration;

use serde_json::{Value, json};
use starsheets_sync::{ToClient, ToServer};
use tokio::io::AsyncWriteExt as _;
use tokio::net::TcpStream;

use crate::live_failed_read_tests::{Page, Tried};
use crate::sharing::{Item, Role, Share};
use crate::store::{end_fail_anywhere, fail_read_anywhere, parses_of};
use crate::tests::{cookie_of, owned, post, read_frame, send};
use crate::{Shared, auth, folderlive, router};

/// As lines.rs has it in tests.
const RECHECK: Duration = Duration::from_millis(300);

struct World {
    app: Shared,
    ip: String,
    at: SocketAddr,
    boss: String,
    /// The owner's spreadsheet, which ann and bob may edit.
    file: String,
}

async fn world() -> World {
    let (app, ip, boss) = owned().await;
    for name in ["ann", "bob"] {
        let body = json!({"username": name, "name": name, "password": format!("{name}password1")});
        assert_eq!(post(&app, &ip, "/api/users", &boss, body).await.status, 200);
    }
    let r = send(&app, &ip, "POST", "/api/files?name=Plan.csv&as_is=1&folder=boss", &boss, &[], b"a,1\n".to_vec()).await;
    let file = r.json["id"].as_str().unwrap().to_string();
    let share = Share { people: vec![("ann".into(), Role::Edit), ("bob".into(), Role::Edit)], ..Default::default() };
    crate::sharing::set(&app.store, Item::File(&file), &share).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let served = router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    World { app, ip, at, boss, file }
}

impl World {
    fn sign_in(&self, who: &str) -> String {
        format!("starsheets_session={}", auth::new_session(&self.app.store, who).unwrap())
    }

    fn sign_in_sso(&self, who: &str) -> String {
        let sso = auth::SsoSession { id_token: "", secs: 3600, fresh: false };
        format!("starsheets_session={}", auth::new_session_with(&self.app.store, who, Some(sso)).unwrap())
    }

    fn sessions(&self) -> std::path::PathBuf {
        self.app.store.meta().join("sessions.json")
    }

    /// The time of every sign-in of `who` made up to now is over.
    fn run_out(&self, who: &str) {
        let mut all = self.app.store.load_json(&self.sessions());
        all.values_mut().filter(|s| s["user"] == who).for_each(|s| s["expires"] = json!(1.0));
        self.app.store.save_json_unrelated(&self.sessions(), &Value::Object(all)).unwrap();
    }

    async fn line(&self, tab: &str, who: &str, cookie: &str) -> Page {
        let mut p = Page::new();
        (p.tab, p.page) = (tab.into(), Some(who.into()));
        assert_eq!(p.join(self.at, cookie, &self.file).await, Tried::Joined, "set-up: {tab}");
        p
    }

    /// A folder line that watches `folder`.
    async fn folder_line(&self, cookie: &str, folder: &str) -> TcpStream {
        let mut s = TcpStream::connect(self.at).await.unwrap();
        let at = self.at;
        let ask = format!(
            "GET /api/folders/live HTTP/1.1\r\nHost: {at}\r\nOrigin: http://{at}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nCookie: {cookie}\r\n\r\n"
        );
        s.write_all(ask.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(tokio::io::AsyncReadExt::read_u8(&mut s).await.unwrap());
        }
        assert!(head.starts_with(b"HTTP/1.1 101"));
        let body = serde_json::to_vec(&json!({"watch": [[1, folder]]})).unwrap();
        let mut frame = vec![0x81, 0x80 | u8::try_from(body.len()).unwrap(), 0, 0, 0, 0];
        frame.extend(body);
        s.write_all(&frame).await.unwrap();
        let (_, b) = read_frame(&mut s).await.unwrap();
        assert!(serde_json::from_slice::<Value>(&b).unwrap().get("live").is_some());
        s
    }

    fn cell(&self, cell: &str) -> String {
        let wb = self.app.rooms.live_workbook(&self.file).unwrap();
        wb.sheets[0].value(gridcraft_engine::core::CellRef::parse(cell).unwrap()).to_text().unwrap_or_default()
    }
}

/// Types; what the queue wants sent goes out when the page thinks it is connected.
async fn types(p: &mut Page, cell: &str, text: &str) {
    p.s.execute("cell.set", json!({"cell": cell, "input": text})).unwrap();
    let steps = p.s.sync_log.replace(Vec::new()).unwrap();
    let doc = p.s.active().unwrap().uid;
    for step in p.q.merge_resizes(steps, doc, false) {
        let online = p.sock.is_some();
        for m in p.q.step(&mut p.s, step, online).send {
            tells(p, &m).await;
        }
    }
}

/// `Page::say`, also on a connection the server has closed meanwhile.
async fn tells(p: &mut Page, m: &ToServer) {
    let body = serde_json::to_vec(m).unwrap();
    let mut frame = vec![0x81, 0x80 | 126];
    frame.extend(u16::try_from(body.len()).unwrap().to_be_bytes());
    frame.extend([0; 4]);
    frame.extend(body);
    if let Some(sock) = p.sock.as_mut() {
        let _ = sock.write_all(&frame).await;
    }
}

/// What the page still hears until its line is closed, and the code it is closed with.
async fn closes(sock: &mut TcpStream, what: &str) -> (Vec<Value>, u16) {
    let mut heard = Vec::new();
    let all = async {
        loop {
            match read_frame(sock).await {
                Some((1, b)) => heard.push(serde_json::from_slice(&b).unwrap()),
                Some((8, b)) => return b.first_chunk().map_or(0, |c| u16::from_be_bytes(*c)),
                Some(_) => {}
                None => return 0,
            }
        }
    };
    let code = tokio::time::timeout(Duration::from_secs(20), all).await;
    (heard, code.unwrap_or_else(|_| panic!("{what}: the line still stands")))
}

/// Takes in what has come; false: the line is closed.
async fn takes_in(p: &mut Page, wait: Duration) -> bool {
    loop {
        let Some(sock) = p.sock.as_mut() else { return false };
        match tokio::time::timeout(wait, sock.peek(&mut [0])).await {
            Err(_) => return true,
            Ok(Ok(1..)) => {}
            Ok(_) => return hang_up(p),
        }
        match p.hear().await {
            None => return hang_up(p),
            Some(ToClient::Applied { seq, client, cseq, change, .. }) => {
                let mine = client == p.you;
                p.q.applied(&mut p.s, seq, mine, cseq, &change);
            }
            Some(ToClient::NeedState { cseq }) => {
                for m in p.q.need_state(cseq).send {
                    tells(p, &m).await;
                }
            }
            Some(m @ (ToClient::Rejected { .. } | ToClient::NoAccess { .. })) => panic!("{}: {m:?}", p.tab),
            Some(_) => {}
        }
    }
}

fn hang_up(p: &mut Page) -> bool {
    p.sock = None;
    p.q.closed(crate::lines::SIGN_IN_OVER);
    false
}

const WAYS: [&str; 6] =
    ["signed out", "own new password elsewhere", "new password from the owner", "account removed", "single sign-on ended", "ran out"];

async fn ends(w: &World, way: &str, cookie: &str, other: &str) {
    let status = match way {
        "signed out" => post(&w.app, &w.ip, "/api/logout", cookie, json!({})).await.status,
        "own new password elsewhere" => {
            post(&w.app, &w.ip, "/api/me", other, json!({"password": "annpassword2", "current_password": "annpassword1"})).await.status
        }
        "new password from the owner" => {
            post(&w.app, &w.ip, "/api/users/password", &w.boss, json!({"username": "ann", "password": "annpassword3"})).await.status
        }
        "account removed" => send(&w.app, &w.ip, "DELETE", "/api/users?username=ann", &w.boss, &[], vec![]).await.status,
        "single sign-on ended" => auth::end_sso_sessions(&w.app.store, "ann").map_or(500, |()| 200),
        _ => {
            w.run_out("ann");
            200
        }
    };
    assert_eq!(status, 200, "{way}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_line_ends_with_its_sign_in() {
    for way in WAYS {
        let w = world().await;
        let cookie = if way == "single sign-on ended" { w.sign_in_sso("ann") } else { w.sign_in("ann") };
        let other = w.sign_in("ann");
        let mut ann = w.line("one", "ann", &cookie).await;
        let mut second = w.line("two", "ann", &other).await;
        let mut boss = w.line("boss", "boss", &w.boss).await;
        let mut folder = w.folder_line(&cookie, "ann").await;
        folderlive::folder_changed(&w.app.store.root, "ann");
        assert_eq!(read_frame(&mut folder).await.unwrap().1, br#"{"changed":[1]}"#, "{way}: set-up");
        types(&mut ann, "A5", "before").await;
        ann.all_taken().await;

        ends(&w, way, &cookie, &other).await;
        if way == "ran out" {
            // Found by a look at the list; until then it stands.
            let (_, code) = closes(ann.sock.as_mut().unwrap(), way).await;
            assert_eq!(code, crate::lines::SIGN_IN_OVER);
            // The look tells one line after the other: the folder line may be a moment later than ann's.
            let end = std::time::Instant::now() + Duration::from_secs(20);
            while !crate::lines::all_over(&w.app.store, cookie.split_once('=').unwrap().1) {
                assert!(std::time::Instant::now() < end, "{way}: a line was not told");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
        types(&mut ann, "B5", "after").await;
        types(&mut boss, "C5", "of others").await;
        boss.all_taken().await;
        folderlive::folder_changed(&w.app.store.root, "ann");
        if way != "ran out" {
            let (heard, code) = closes(ann.sock.as_mut().unwrap(), way).await;
            let heard: Vec<String> = heard.iter().map(Value::to_string).collect();
            assert!(!heard.iter().any(|m| m.contains("of others")), "{way}: heard after it ended: {heard:?}");
            // The account is gone: the room may be the first to say so.
            if way != "account removed" {
                assert_eq!(code, crate::lines::SIGN_IN_OVER, "{way}");
                assert!(!heard.iter().any(|m| m.contains("no_access")), "{way}: the page would drop what waits: {heard:?}");
            }
        }
        let (heard, _) = closes(&mut folder, way).await;
        assert!(heard.is_empty(), "{way}: folder line: {heard:?}");
        types(&mut boss, "D5", "and on").await;
        boss.all_taken().await;
        assert_eq!((w.cell("A5"), w.cell("B5"), w.cell("D5")), ("before".into(), String::new(), "and on".into()), "{way}");

        // The other sign-in of the same person has its own life.
        if matches!(way, "signed out" | "single sign-on ended") {
            tokio::time::sleep(RECHECK * 3).await;
            types(&mut second, "E5", "still in").await;
            second.all_taken().await;
            assert_eq!(w.cell("E5"), "still in", "{way}");
        } else {
            closes(second.sock.as_mut().unwrap(), way).await;
        }
        assert_eq!(Page::new().join(w.at, &cookie, &w.file).await, Tried::Shut, "{way}: no new line either");
    }
}

/// The room is busy while the change waits for its turn; the sign-in ends meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_that_waits_its_turn_is_not_taken_after_the_sign_in_ended() {
    let w = world().await;
    let cookie = w.sign_in("ann");
    let mut ann = w.line("one", "ann", &cookie).await;
    // The room looks who may see the file, which waits for this lock.
    let app = w.app.clone();
    let (held, is_held) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        held.send(()).unwrap();
        let _ = wait.recv();
    });
    is_held.recv().unwrap();
    w.app.rooms.recheck_access();
    tokio::time::sleep(Duration::from_millis(100)).await;
    types(&mut ann, "B5", "too late").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    auth::end_session(&w.app.store, cookie.split_once('=').unwrap().1).unwrap();
    go.send(()).unwrap();
    holder.join().unwrap();
    closes(ann.sock.as_mut().unwrap(), "signed out").await;
    assert_eq!(w.cell("B5"), "");
    // Signed in again: it was not lost.
    hang_up(&mut ann);
    assert_eq!(ann.join(w.at, &w.sign_in("ann"), &w.file).await, Tried::Joined);
    ann.all_taken().await;
    assert_eq!(w.cell("B5"), "too late");
}

/// The room itself hands nothing more over, whatever its connection is doing at that moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_room_hands_nothing_to_a_line_whose_sign_in_ended() {
    let w = world().await;
    let mut boss = w.line("boss", "boss", &w.boss).await;
    let token = auth::new_session(&w.app.store, "ann").unwrap();
    let line = Some(crate::lines::Line::open(&w.app.store, &token));
    let user = auth::users(&w.app.store).into_iter().find(|u| u.username == "ann");
    let out = w.app.rooms.join_for_tests(&w.app, &w.file, "ann-1", user, line);
    types(&mut boss, "B5", "first word").await;
    boss.all_taken().await;
    auth::end_session(&w.app.store, &token).unwrap();
    types(&mut boss, "B6", "second word").await;
    boss.all_taken().await;
    let heard: Vec<String> = std::iter::from_fn({
        let mut out = out;
        move || out.try_recv().ok()
    })
    .collect();
    assert!(heard.iter().any(|m| m.contains("first word")) && !heard.iter().any(|m| m.contains("second word")), "{heard:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_page_that_changes_the_password_goes_on_with_its_new_cookie() {
    let w = world().await;
    let old = w.sign_in("ann");
    let mut ann = w.line("one", "ann", &old).await;
    let r = post(&w.app, &w.ip, "/api/me", &old, json!({"password": "annpassword2", "current_password": "annpassword1"})).await;
    assert_eq!(r.status, 200);
    let new = cookie_of(&r);
    types(&mut ann, "B5", "typed meanwhile").await;
    closes(ann.sock.as_mut().unwrap(), "new password").await;
    hang_up(&mut ann);
    types(&mut ann, "B6", "and offline").await;
    assert_eq!(ann.join(w.at, &old, &w.file).await, Tried::Shut);
    assert_eq!(ann.join(w.at, &new, &w.file).await, Tried::Joined);
    ann.all_taken().await;
    assert_eq!((w.cell("B5"), w.cell("B6")), ("typed meanwhile".into(), "and offline".into()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_of_sign_ins_that_cannot_be_read_ends_nobodys_line() {
    let w = world().await;
    let mut ann = w.line("one", "ann", &w.sign_in("ann")).await;
    let mut folder = w.folder_line(&w.sign_in("ann"), "ann").await;
    let before = parses_of(&w.sessions());
    fail_read_anywhere(&w.sessions(), usize::MAX);
    tokio::time::sleep(RECHECK * 6).await;
    assert!(parses_of(&w.sessions()) >= before + 2, "it was looked at, and again");
    types(&mut ann, "B5", "still in").await;
    ann.all_taken().await;
    folderlive::folder_changed(&w.app.store.root, "ann");
    assert_eq!(read_frame(&mut folder).await.unwrap().1, br#"{"changed":[1]}"#);
    end_fail_anywhere(&w.sessions());
    // It can be read again: now it counts.
    w.run_out("ann");
    closes(ann.sock.as_mut().unwrap(), "ran out").await;
    closes(&mut folder, "ran out").await;
}

/// The list is there, then gone or read as nothing for a moment: that says nothing about anybody.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_of_sign_ins_that_is_away_ends_nobodys_line_and_is_not_begun_again() {
    for how in ["gone", "empty"] {
        let w = world().await;
        let cookie = w.sign_in("ann");
        let mut ann = w.line("one", "ann", &cookie).await;
        let mut folder = w.folder_line(&w.sign_in("ann"), "ann").await;
        let was = std::fs::read(w.sessions()).unwrap();
        let before = parses_of(&w.sessions());
        if how == "gone" {
            std::fs::remove_file(w.sessions()).unwrap()
        } else {
            std::fs::write(w.sessions(), "").unwrap()
        }
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while parses_of(&w.sessions()) < before + 3 {
            assert!(std::time::Instant::now() < end, "{how}: looked at, and again");
            assert!(takes_in(&mut ann, Duration::from_millis(50)).await, "{how}: the line stands");
        }
        types(&mut ann, "B5", "still in").await;
        while w.cell("B5").is_empty() {
            assert!(takes_in(&mut ann, Duration::from_millis(50)).await, "{how}: the line stands");
        }
        folderlive::folder_changed(&w.app.store.root, "ann");
        assert_eq!(read_frame(&mut folder).await.unwrap().1, br#"{"changed":[1]}"#, "{how}");
        if how == "gone" {
            let r = post(&w.app, &w.ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword1"})).await;
            assert_eq!(r.status, 503, "nobody can be signed in now: {}", r.json);
            assert!(auth::end_all_sessions(&w.app.store, "bob").is_err(), "nor be said to be signed out");
            assert!(!w.sessions().exists(), "no new list in its place");
        }
        std::fs::write(w.sessions(), &was).unwrap();
        // It can be read again: signing in works, and an end counts.
        w.sign_in("bob");
        assert_eq!(w.line("two", "ann", &cookie).await.tab, "two", "{how}: the sign-ins from before are still there");
        w.run_out("ann");
        closes(ann.sock.as_mut().unwrap(), "ran out").await;
        closes(&mut folder, "ran out").await;
    }
}

#[test]
fn a_server_without_a_list_of_sign_ins_yet_begins_one() {
    let store = crate::store::Store { root: crate::testapp::temp_folder("starsheets-first"), keep: 3, spaces: false };
    assert!(auth::sessions_now(&store).unwrap().is_empty());
    let token = auth::new_session(&store, "ann").unwrap();
    assert!(auth::sessions_now(&store).unwrap().contains(&auth::token_hash(&token)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fifty_lines_are_looked_at_together() {
    let w = world().await;
    let cookies: Vec<String> = (0..5).map(|_| w.sign_in("ann")).collect();
    let mut lines = Vec::new();
    for n in 0..50 {
        lines.push(w.folder_line(&cookies[n % 5], "ann").await);
    }
    let (before, start) = (parses_of(&w.sessions()), std::time::Instant::now());
    tokio::time::sleep(RECHECK * 5).await;
    let (looks, most) = (parses_of(&w.sessions()) - before, start.elapsed().as_millis() / RECHECK.as_millis() + 1);
    assert!(looks >= 1 && u128::from(looks) <= most, "{looks} looks, at most {most}");
    w.run_out("ann");
    for l in &mut lines {
        closes(l, "ran out").await;
    }
}

/// No session, nothing to follow: sign-in switched off, and a desktop app's own token.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lines_without_a_session_stand() {
    let w = world().await;
    let token = crate::devices::new_token(&w.app.store, "ann", "Laptop", false).unwrap();
    let mut headers = axum::http::HeaderMap::new();
    let cookie = w.sign_in("ann");
    headers.insert("cookie", cookie.parse().unwrap());
    assert!(crate::session_line(&w.app, &headers).is_some());
    headers.insert("authorization", format!("Bearer {token}").parse().unwrap());
    assert!(crate::session_line(&w.app, &headers).is_none(), "a desktop app, whatever cookie comes with it");
    let off = crate::tests::app(false);
    headers.remove("authorization");
    assert!(crate::session_line(&off, &headers).is_none(), "sign-in is off");
    let never = tokio::time::timeout(RECHECK * 3, crate::lines::over(&off, None)).await;
    assert!(never.is_err());
}

/// One browser with two tabs of ann's page, somebody else's changes meanwhile, and sign-ins that end,
/// change and come back in any order. At every moment only words of a line that was signed in are in
/// the file; at the end every word is, once ann is back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whatever_order_it_happens_in_nothing_is_lost_and_nothing_slips_in() {
    let seeds = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(12u64);
    let mut trail = Vec::new();
    for seed in 1..=seeds {
        trail.extend(one_afternoon(seed).await);
    }
    let times = |what| trail.iter().filter(|t| **t == what).count();
    assert!(times("in again") > 5 && times("refused") > 5, "tried too little: {trail:?}");
}

async fn one_afternoon(seed: u64) -> Vec<&'static str> {
    let w = world().await;
    let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut roll = move |n: u64| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice >> 11) % n
    };
    let mut trail = Vec::new();
    // Whose cookie the browser has, and whether that sign-in stands.
    let (mut jar, mut who) = (w.sign_in("ann"), "ann");
    let mut password = "annpassword1".to_string();
    let mut boss = w.line("boss", "boss", &w.boss).await;
    let mut tabs = [w.line("one", "ann", &jar).await, w.line("two", "ann", &jar).await];
    // Per tab: its line is a signed-in one, and the cookie it was opened with.
    let mut good = [true, true];
    let mut with = [jar.clone(), jar.clone()];
    // Every word typed (its cell), and those that may be in the file.
    let mut words: BTreeMap<String, String> = BTreeMap::new();
    let (mut typed_by, mut may): ([Vec<String>; 2], BTreeSet<String>) = Default::default();
    let mut steps = Vec::new();
    for n in 0..40 {
        let step = match roll(14) {
            0..=4 => {
                let t = usize::from(roll(2) == 1);
                let cell = format!("{}{}", ["B", "C"][t], n + 2);
                types(&mut tabs[t], &cell, &format!("w{n}")).await;
                words.insert(cell.clone(), format!("w{n}"));
                typed_by[t].push(cell.clone());
                if good[t] {
                    may.insert(cell);
                }
                "typed"
            }
            5 => {
                types(&mut boss, &format!("D{}", n + 2), "b").await;
                takes_in(&mut boss, Duration::from_millis(10)).await;
                "others typed"
            }
            6 if who == "ann" => {
                assert_eq!(post(&w.app, &w.ip, "/api/logout", &jar, json!({})).await.status, 200);
                who = "";
                (0..2).filter(|t| with[*t] == jar).for_each(|t| good[t] = false);
                "signed out"
            }
            7 => {
                // On another device, or in this browser (which then has a new cookie).
                let here = who == "ann" && roll(2) == 0;
                let from = if here { jar.clone() } else { w.sign_in("ann") };
                let next = format!("annpassword{}", n + 10);
                let r = post(&w.app, &w.ip, "/api/me", &from, json!({"password": next, "current_password": password})).await;
                assert_eq!(r.status, 200, "{}", r.json);
                (password, good) = (next, [false; 2]);
                if here {
                    jar = cookie_of(&r);
                } else if who == "ann" {
                    who = "";
                }
                "new password"
            }
            8 if who == "ann" => {
                w.run_out("ann");
                who = "";
                for t in tabs.iter_mut().filter(|t| t.sock.is_some()) {
                    let end = std::time::Instant::now() + Duration::from_secs(20);
                    while takes_in(t, Duration::from_millis(20)).await {
                        assert!(std::time::Instant::now() < end, "seed {seed}: the line still stands");
                    }
                }
                good = [false; 2];
                "ran out"
            }
            9 if roll(2) == 0 => {
                let list = w.app.store.meta().join(["sessions.json", "sharing.json", "users.json"][roll(3) as usize]);
                let aside = list.with_extension("aside");
                std::fs::rename(&list, &aside).unwrap();
                let t = usize::from(roll(2) == 1);
                let cell = format!("{}{}", ["B", "C"][t], n + 2);
                types(&mut tabs[t], &cell, &format!("w{n}")).await;
                words.insert(cell.clone(), format!("w{n}"));
                typed_by[t].push(cell.clone());
                if good[t] {
                    may.insert(cell);
                }
                tokio::time::sleep(RECHECK * 2).await;
                std::fs::rename(&aside, &list).unwrap();
                // The one write that is refused after a failed read, as below.
                w.app.store.save_json_unrelated(&list, &Value::Object(w.app.store.load_json(&list))).unwrap();
                "a list away"
            }
            9 => {
                fail_read_anywhere(&w.sessions(), 0);
                tokio::time::sleep(RECHECK * 2).await;
                end_fail_anywhere(&w.sessions());
                // After a failed read the store refuses one write that makes the list much shorter
                // (here: the sign-ins that ran out). This write is that one, and changes nothing.
                w.app.store.save_json_unrelated(&w.sessions(), &Value::Object(w.app.store.load_json(&w.sessions()))).unwrap();
                "a failed look"
            }
            10..=12 => {
                who = if roll(3) == 0 { "bob" } else { "ann" };
                jar = w.sign_in(who);
                "signed in"
            }
            _ => {
                let t = usize::from(roll(2) == 1);
                hang_up(&mut tabs[t]);
                good[t] = false;
                "network gone"
            }
        };
        steps.push(step);
        // Each tab notices what happened, and tries again as the page does.
        for t in 0..2 {
            if takes_in(&mut tabs[t], Duration::from_millis(10)).await || roll(3) == 0 {
                continue;
            }
            assert!(!good[t], "seed {seed}: tab {t} lost a good line: {steps:?}");
            // Before the try: what waits goes out with the Welcome.
            if who == "ann" {
                may.extend(typed_by[t].iter().cloned());
            }
            match tabs[t].join(w.at, &jar, &w.file).await {
                Tried::Joined => {
                    assert_eq!(who, "ann", "seed {seed}: {steps:?}");
                    (good[t], with[t]) = (true, jar.clone());
                    trail.push("in again");
                }
                Tried::Shut => {
                    assert_ne!(who, "ann", "seed {seed}: {steps:?}");
                    tabs[t].sock = None;
                    trail.push("refused");
                }
                other => panic!("seed {seed}: {other:?}: {steps:?}"),
            }
        }
        for (cell, word) in &words {
            let now = w.cell(cell);
            assert!(now.is_empty() || (now == *word && may.contains(cell)), "seed {seed}: {cell} is {now:?} ({word}): {steps:?}");
        }
    }
    jar = w.sign_in("ann");
    for (t, tab) in tabs.iter_mut().enumerate() {
        hang_up(tab);
        assert_eq!(tab.join(w.at, &jar, &w.file).await, Tried::Joined, "seed {seed}: {steps:?}");
        let end = std::time::Instant::now() + Duration::from_secs(30);
        while !tab.q.is_empty() {
            assert!(takes_in(tab, Duration::from_millis(20)).await, "seed {seed}: tab {t}: {steps:?}");
            assert!(std::time::Instant::now() < end, "seed {seed}: tab {t} still waits: {steps:?}");
        }
    }
    for (cell, word) in &words {
        assert_eq!(&w.cell(cell), word, "seed {seed}: {cell}: {steps:?}");
    }
    trail
}

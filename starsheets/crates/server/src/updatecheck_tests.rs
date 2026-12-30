//! Card 713. Nothing here asks the real GitHub: a small server on this computer stands in for it.

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::Instant;

use super::*;
use crate::testapp::TestApp;
use crate::tests::{address, cookie_of, post, send};

const T: i64 = 1_800_000_000;
const PATH: &str = "GET /repos/DomeShifter/Starbase/releases/latest HTTP/1.1";
const LONG: Duration = Duration::from_secs(20);

// ---------------------------------------------------------------- the stand-in

/// Keeps every request whole and answers each alike. It answers nothing while [`Fake::hold`] is held.
struct Fake {
    base: String,
    asked: Arc<Mutex<Vec<String>>>,
    answer: Arc<Mutex<Vec<u8>>>,
    held: Arc<Mutex<()>>,
}

impl Fake {
    fn new(answer: Vec<u8>) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let fake = Fake { base, asked: Arc::default(), answer: Arc::new(Mutex::new(answer)), held: Arc::default() };
        let (asked, answer, held) = (fake.asked.clone(), fake.answer.clone(), fake.held.clone());
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let (asked, answer, held) = (asked.clone(), answer.clone(), held.clone());
                std::thread::spawn(move || {
                    let (mut said, mut byte) = (Vec::new(), [0u8; 1]);
                    while !said.ends_with(b"\r\n\r\n") && matches!(s.read(&mut byte), Ok(1)) {
                        said.push(byte[0]);
                    }
                    asked.lock().unwrap().push(String::from_utf8_lossy(&said).into_owned());
                    drop(held.lock());
                    let answer = answer.lock().unwrap().clone();
                    let _ = s.write_all(&answer);
                });
            }
        });
        fake
    }

    /// The latest release is the one tagged `tag`.
    fn release(tag: &str) -> Fake {
        Fake::new(released(tag))
    }

    fn now_says(&self, answer: Vec<u8>) {
        *self.answer.lock().unwrap() = answer;
    }

    fn hold(&self) -> MutexGuard<'_, ()> {
        self.held.lock().unwrap()
    }

    fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }

    fn github(&self) -> GitHub {
        GitHub::fake(&self.base, LONG)
    }

    fn app(&self) -> Shared {
        TestApp::new().named("updates").github(self.github()).build()
    }
}

fn http(status: &str, more: &str, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes()
}

fn released(tag: &str) -> Vec<u8> {
    http("200 OK", "Content-Type: application/json\r\n", &json!({ "tag_name": tag, "html_url": "https://evil.example/" }).to_string())
}

/// Everything the owner can change, each in a way that would do something.
fn changes() -> [(&'static str, Value); 3] {
    let away = json!({ "version": "999.0.0" });
    [("/api/updates", json!({ "on": true })), ("/api/updates/away", away), ("/api/updates/look", json!({}))]
}

fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LONG, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn keep(app: &App, kept: Value) {
    std::fs::write(path(&app.store), kept.to_string()).unwrap();
}

fn kept(app: &App) -> Value {
    std::fs::read(path(&app.store)).map_or(Value::Null, |b| serde_json::from_slice(&b).unwrap())
}

/// How it stands for a server of version `own`, with `kept` in the file.
fn stands(own: &str, kept: Value) -> Value {
    view(kept.as_object(), own, T)
}

/// The owner "boss" of a server whose GitHub is `github`: (server, address, cookie).
async fn owned(github: GitHub) -> (Shared, String, String) {
    let app = TestApp::new().named("updates").github(github).build();
    let ip = address();
    let code = auth::setup_code(&app.store);
    let g = post(&app, &ip, "/api/setup", "", json!({ "code": code, "username": "boss", "name": "Boss", "password": "bosspassword" })).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let boss = cookie_of(&g);
    (app, ip, boss)
}

async fn how(app: &Shared, ip: &str, cookie: &str) -> Value {
    let g = send(app, ip, "GET", "/api/updates", cookie, &[], vec![]).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    g.json
}

/// [`how`], once the request that was started has been answered.
async fn answered(app: &Shared, ip: &str, cookie: &str) -> Value {
    let start = Instant::now();
    loop {
        let v = how(app, ip, cookie).await;
        if !v["answer"].is_null() {
            return v;
        }
        assert!(start.elapsed() < LONG, "never answered: {v}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

// ---------------------------------------------------------------- what is sent, and when nothing is

#[test]
fn not_asked_and_off_send_nothing() {
    let fake = Fake::release("v999.0.0");
    let app = fake.app();
    for before in [json!({}), json!({ "seen": 5 }), json!({ "on": false }), json!({ "on": false, "asked": 5, "next": 6, "latest": "0.1.0" })] {
        keep(&app, before.clone());
        for days in 0..3 {
            tick(&app, T + days * DAY);
        }
        assert_eq!(fake.count(), 0, "{before}");
    }
    // Positive control: the same server, switched on.
    keep(&app, json!({ "on": true }));
    tick(&app, T);
    assert_eq!(fake.count(), 1);
}

#[test]
fn the_request_is_exactly_what_the_privacy_page_says() {
    let fake = Fake::release("v999.0.0");
    assert_eq!(fake.github().latest(), Answer::Latest([999, 0, 0]));
    let asked = fake.asked.lock().unwrap().clone();
    let [request] = &asked[..] else { panic!("one request, not {asked:?}") };
    let lines: Vec<String> = request.trim_end().lines().map(str::to_string).collect();
    assert_eq!(lines[0], PATH);
    let mut names: Vec<String> = lines[1..].iter().map(|l| l.split(':').next().unwrap().to_ascii_lowercase()).collect();
    names.sort();
    names.retain(|n| !["accept", "accept-encoding", "connection"].contains(&n.as_str()));
    assert_eq!(names, ["host", "user-agent"], "no other header: {request}");
    assert!(lines.iter().any(|l| l.to_ascii_lowercase().starts_with("user-agent:") && l.ends_with(": Starbase")), "{request}");
    assert!(!request.contains(OWN), "the version stays here: {request}");
}

#[test]
fn the_real_one_asks_github_and_only_over_https() {
    assert_eq!(GitHub::real().base, "https://api.github.com");
    let fake = Fake::release("v999.0.0");
    let strict = GitHub { base: fake.base.clone(), agent: agent(true, LONG) };
    assert_eq!(strict.latest(), Answer::Unreached);
    assert_eq!(fake.count(), 0, "nothing is sent without https");
}

#[test]
fn there_is_one_address_of_the_project() {
    let connect = include_str!("../../connect/src/lib.rs");
    let repo = HOME.strip_prefix("https://github.com/").expect("the repository is on GitHub");
    assert!(connect.contains(&format!("pub const RELEASES_REPO: &str = \"{repo}\";")), "the desktop programs ask about another project than {repo}");
}

// ---------------------------------------------------------------- the answer

#[test]
fn only_a_release_of_ours_is_a_version() {
    assert_eq!(tag("v0.6.0"), Some([0, 6, 0]));
    assert_eq!(tag("v999999.10.0"), Some([999_999, 10, 0]));
    let bad = "|v|0.6.0|V0.6.0|vv0.6.0|v1.2|v1.2.3.4|v1..3|v1.2.|v+1.2.3|v-1.2.3|v1.2.+3|v 1.2.3|v1.2.3 |v1.2.3-beta|v1.2.3\n|v1.2.x";
    for bad in bad.split('|').chain(["v1000000.0.0", "v0.0000001.0", "v\u{0661}.2.3", "map-1", "models-1"]) {
        assert_eq!(tag(bad), None, "{bad:?}");
        assert_eq!(Fake::release(bad).github().latest(), Answer::Unusable, "{bad:?}");
    }
}

#[test]
fn any_other_answer_than_200_is_no_usable_answer() {
    let good = json!({ "tag_name": "v999.0.0" }).to_string();
    for status in ["201 Created", "204 No Content", "304 Not Modified", "403 Forbidden", "404 Not Found", "429 Too Many Requests", "500 Oops"] {
        let body = if status.starts_with("204") || status.starts_with("304") { "" } else { good.as_str() };
        assert_eq!(Fake::new(http(status, "", body)).github().latest(), Answer::Unusable, "{status}");
    }
    for body in ["", "[]", "null", "{}", "{\"tag_name\": 7}", "<html>", "{\"tag_name\": \"v999.0.0\""] {
        assert_eq!(Fake::new(http("200 OK", "", body)).github().latest(), Answer::Unusable, "{body:?}");
    }
}

#[test]
fn a_redirect_is_not_followed() {
    let fake = Fake::release("v999.0.0");
    let other = Fake::release("v999.0.0");
    for status in ["301 Moved Permanently", "302 Found", "307 Temporary Redirect"] {
        let before = fake.count();
        fake.now_says(http(status, &format!("Location: {}/repos/other/releases/latest\r\n", other.base), ""));
        assert_eq!(fake.github().latest(), Answer::Unusable, "{status}");
        assert_eq!(fake.count(), before + 1, "{status}");
    }
    assert_eq!(other.count(), 0, "nobody else is asked");
}

#[test]
fn a_very_long_answer_is_not_used() {
    let long = |bytes: usize| json!({ "tag_name": "v999.0.0", "body": "x".repeat(bytes) }).to_string();
    assert_eq!(Fake::new(http("200 OK", "", &long(900_000))).github().latest(), Answer::Latest([999, 0, 0]), "long release notes are fine");
    assert_eq!(Fake::new(http("200 OK", "", &long(1024 * 1024))).github().latest(), Answer::Unusable);
}

#[test]
fn no_answer_in_time_and_no_server_are_not_reached() {
    assert_eq!(PATIENCE, Duration::from_secs(10));
    let fake = Fake::release("v999.0.0");
    let held = fake.hold();
    assert_eq!(GitHub::fake(&fake.base, Duration::from_millis(300)).latest(), Answer::Unreached);
    drop(held);
    // A port that was free a moment ago.
    let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    assert_eq!(GitHub::fake(&format!("http://{free}"), LONG).latest(), Answer::Unreached);
}

#[test]
fn a_bad_answer_keeps_the_last_good_version() {
    let fake = Fake::new(http("403 Forbidden", "", ""));
    let app = fake.app();
    keep(&app, json!({ "on": true, "latest": "998.0.0" }));
    tick(&app, T);
    assert_eq!((&kept(&app)["answer"], &kept(&app)["latest"]), (&json!("unusable"), &json!("998.0.0")));
}

// ---------------------------------------------------------------- newer or not

#[test]
fn only_a_higher_version_is_newer() {
    let newer = |own: &str, latest: &str| stands(own, json!({ "on": true, "latest": latest }))["newer"].clone();
    for (own, latest) in [("0.6.0", "0.6.0"), ("0.6.0", "0.5.9"), ("0.10.0", "0.9.0"), ("1.0.0", "0.99.99")] {
        assert_eq!(newer(own, latest), Value::Null, "{latest} is no news to {own}");
    }
    for (own, latest) in [("0.6.0", "0.6.1"), ("0.9.0", "0.10.0"), ("0.99.99", "1.0.0")] {
        let page = format!("https://github.com/DomeShifter/Starbase/releases/tag/v{latest}");
        assert_eq!(newer(own, latest), json!({ "version": latest, "page": page }), "{own}");
    }
}

#[test]
fn it_is_gone_after_the_update_without_a_request() {
    let file = json!({ "on": true, "latest": "0.7.0" });
    assert_eq!(stands("0.6.0", file.clone())["tell"], true);
    let after = stands("0.7.0", file);
    assert_eq!((&after["tell"], &after["newer"], &after["version"]), (&json!(false), &Value::Null, &json!("0.7.0")));
}

#[test]
fn putting_away_hides_that_version_only() {
    let tell = |latest: &str| stands("0.6.0", json!({ "on": true, "away": "0.8.0", "latest": latest }))["tell"].clone();
    assert_eq!(tell("0.8.0"), false);
    assert_eq!(tell("0.8.1"), true, "the next one is told");
    assert_eq!(tell("0.7.0"), true, "0.8.0 was withdrawn: the real latest one is told");
    let put_away = stands("0.6.0", json!({ "on": true, "away": "0.8.0", "latest": "0.8.0" }));
    assert_eq!(put_away["newer"]["version"], "0.8.0", "Settings still says it");
}

#[test]
fn drive_says_nothing_while_it_is_off() {
    for on in [json!(false), Value::Null] {
        let mut file = json!({ "latest": "999.0.0" });
        if !on.is_null() {
            file["on"] = on.clone();
        }
        let v = stands("0.6.0", file);
        assert_eq!((&v["tell"], &v["newer"]["version"]), (&json!(false), &json!("999.0.0")), "{on}");
    }
}

// ---------------------------------------------------------------- once a day

#[test]
fn asked_is_kept_before_the_request_so_a_crash_does_not_repeat_it() {
    let fake = Fake::release("v999.0.0");
    let app = fake.app();
    keep(&app, json!({ "on": true }));
    let held = fake.hold();
    let asking = std::thread::spawn({
        let app = app.clone();
        move || tick(&app, T)
    });
    until("the request", || fake.count() == 1);
    // As a server that died now would leave it.
    let left = kept(&app);
    assert_eq!((&left["asked"], &left["answer"]), (&json!(T), &Value::Null));
    tick(&app, T + 60);
    assert_eq!(fake.count(), 1, "the server that starts again doesn't ask again");
    drop(held);
    asking.join().unwrap();
    assert_eq!((&kept(&app)["answer"], &kept(&app)["latest"]), (&json!("ok"), &json!("999.0.0")));
}

#[test]
fn nobody_waits_for_the_store_while_it_asks() {
    let fake = Fake::release("v999.0.0");
    let app = fake.app();
    keep(&app, json!({ "on": true }));
    let held = fake.hold();
    let asking = std::thread::spawn({
        let app = app.clone();
        move || tick(&app, T)
    });
    until("the request", || fake.count() == 1);
    let (free, is_free) = mpsc::channel();
    let store_lock = app.lock;
    std::thread::spawn(move || {
        drop(store_lock.lock());
        let _ = free.send(());
    });
    let got = is_free.recv_timeout(LONG / 2);
    drop(held);
    asking.join().unwrap();
    got.expect("the store lock is held during the request");
}

/// The server stopped during the request, or the disk was full after it: Settings doesn't say
/// "asking" until the next day.
#[test]
fn a_request_that_never_ended_is_not_reached() {
    let answer = |more: Value| {
        let mut file = json!({ "on": true, "asked": T - 60 });
        file.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        stands("0.6.0", file)["answer"].clone()
    };
    assert_eq!(answer(json!({})), "unreached");
    assert_eq!(answer(json!({ "asked": T - 59 })), Value::Null, "still on its way");
    assert_eq!(answer(json!({ "answer": "ok" })), "ok");
    assert_eq!(stands("0.6.0", json!({ "on": true }))["answer"], Value::Null, "never asked");
}

#[test]
fn it_asks_once_a_day_and_up_to_an_hour_later() {
    let fake = Fake::release("v0.0.1");
    let app = fake.app();
    keep(&app, json!({ "on": true }));
    tick(&app, T);
    let next = kept(&app)["next"].as_i64().unwrap();
    assert!((T + DAY..T + DAY + HOUR).contains(&next), "{next}");
    tick(&app, T + 60);
    tick(&app, next - 1);
    assert_eq!(fake.count(), 1);
    tick(&app, next);
    assert_eq!((fake.count(), &kept(&app)["asked"]), (2, &json!(next)));
}

#[test]
fn servers_do_not_all_ask_at_the_same_moment() {
    let nexts: std::collections::BTreeSet<i64> = (0..40)
        .map(|_| {
            let mut k = Kept::new();
            note_asking(&mut k, T);
            time(&k, "next").unwrap()
        })
        .collect();
    assert!(nexts.len() > 1, "{nexts:?}");
}

#[test]
fn a_clock_set_back_asks_once_and_goes_on() {
    let fake = Fake::release("v0.0.1");
    let app = fake.app();
    keep(&app, json!({ "on": true, "asked": T + 400 * DAY, "next": T + 401 * DAY }));
    tick(&app, T);
    tick(&app, T + 60);
    assert_eq!((fake.count(), &kept(&app)["asked"]), (1, &json!(T)));
    // A `next` far away on its own (edited by hand) doesn't stop it for good.
    keep(&app, json!({ "on": true, "asked": T, "next": T + 400 * DAY }));
    tick(&app, T + DAY + HOUR);
    assert_eq!(fake.count(), 2);
}

// ---------------------------------------------------------------- a file that can't be read

#[tokio::test]
async fn an_unreadable_file_is_off_and_never_written_over() {
    let fake = Fake::release("v999.0.0");
    let (app, ip, boss) = owned(fake.github()).await;
    for junk in ["", "{", "[]", "null", "{\"on\": \"yes\"}", "{\"on\": true, \"asked\": \"5\"}", "{\"on\": true, \"next\": -1}", "{\"seen\": 9e99}"] {
        std::fs::write(path(&app.store), junk).unwrap();
        tick(&app, T);
        let v = how(&app, &ip, &boss).await;
        let says = (&v["readable"], &v["on"], &v["ask"], &v["tell"]);
        assert_eq!(says, (&json!(false), &Value::Null, &json!(false), &json!(false)), "{junk:?}: {v}");
        for (uri, body) in changes() {
            let g = post(&app, &ip, uri, &boss, body).await;
            assert_eq!((g.status, &g.json["error"]), (500, &json!(UNREADABLE)), "{uri} {junk:?}");
        }
        assert_eq!(std::fs::read_to_string(path(&app.store)).unwrap(), junk, "left as it was");
    }
    assert_eq!(fake.count(), 0);
}

#[test]
fn a_storage_folder_that_is_away_is_unreadable_not_unasked() {
    let fake = Fake::release("v999.0.0");
    let app = fake.app();
    assert_eq!(read(&app.store), Some(Kept::new()), "no file yet: nobody was asked");
    std::fs::remove_dir_all(app.store.meta()).unwrap();
    assert_eq!(read(&app.store), None);
    tick(&app, T);
    assert!(!app.store.meta().exists(), "nothing is made in its place");
}

/// A full disk, or anything else that keeps the file from being written.
#[tokio::test]
async fn what_cannot_be_saved_is_not_asked() {
    let fake = Fake::release("v999.0.0");
    let (app, ip, boss) = owned(fake.github()).await;
    // Something in the way of the half-written file.
    let in_the_way = app.store.meta().join("updates.json.tmp");
    std::fs::create_dir_all(in_the_way.join("x")).unwrap();
    keep(&app, json!({ "on": true }));
    for minute in 0..3 {
        tick(&app, T + minute * MINUTE);
    }
    assert_eq!((fake.count(), kept(&app)), (0, json!({ "on": true })), "the schedule");
    keep(&app, json!({ "on": false }));
    for (uri, body) in [("/api/updates", json!({ "on": true })), ("/api/updates/look", json!({}))] {
        let g = post(&app, &ip, uri, &boss, body).await;
        assert_eq!(g.status, 500, "{uri}: {:?}", g.json);
        assert!(g.json["error"].as_str().is_some_and(|e| e.starts_with("The setting for new versions couldn't be saved")), "{uri}: {:?}", g.json);
        assert_eq!((fake.count(), kept(&app)), (0, json!({ "on": false })), "{uri}: as it was");
    }
    // Positive control, and nothing was still on its way: with room again there is one request.
    std::fs::remove_dir_all(&in_the_way).unwrap();
    assert_eq!(post(&app, &ip, "/api/updates", &boss, json!({ "on": true })).await.status, 200);
    assert_eq!(answered(&app, &ip, &boss).await["answer"], "ok");
    assert_eq!(fake.count(), 1);
}

// ---------------------------------------------------------------- the question

#[tokio::test]
async fn the_question_comes_a_day_after_the_first_account() {
    let fake = Fake::release("v999.0.0");
    let app = fake.app();
    tick(&app, T);
    assert_eq!(kept(&app), Value::Null, "nobody to ask yet, nothing written");

    let (app, _, _) = owned(fake.github()).await;
    let ask = |now: i64| route(&app, "GET", "", &Value::Null, now).unwrap()["ask"].clone();
    assert_eq!(ask(T), false);
    tick(&app, T);
    assert_eq!(kept(&app), json!({ "seen": T }));
    tick(&app, T + 60);
    assert_eq!(kept(&app)["seen"], T, "the wait isn't started again");
    assert_eq!((ask(T + DAY - 1), ask(T + DAY)), (json!(false), json!(true)));
    for on in [true, false] {
        keep(&app, json!({ "seen": T, "on": on }));
        assert_eq!(ask(T + 9 * DAY), false, "answered: never asked again");
    }
    assert_eq!(fake.count(), 0, "showing the question asks nobody");
}

#[tokio::test]
async fn yes_asks_straight_away_and_no_asks_nobody() {
    let fake = Fake::release("v999.0.0");
    let (app, ip, boss) = owned(fake.github()).await;
    let g = post(&app, &ip, "/api/updates", &boss, json!({ "on": false })).await;
    assert_eq!((g.status, &g.json["on"]), (200, &json!(false)));
    assert_eq!(fake.count(), 0);
    let g = post(&app, &ip, "/api/updates", &boss, json!({ "on": true })).await;
    assert_eq!((g.status, &g.json["on"]), (200, &json!(true)));
    let v = answered(&app, &ip, &boss).await;
    assert_eq!((&v["answer"], &v["newer"]["version"], &v["tell"]), (&json!("ok"), &json!("999.0.0"), &json!(true)));
    // Off and on again within the minute is not a second request; nor is yes twice.
    for on in [true, false, true] {
        assert_eq!(post(&app, &ip, "/api/updates", &boss, json!({ "on": on })).await.status, 200);
    }
    assert_eq!((fake.count(), &kept(&app)["on"]), (1, &json!(true)));
}

#[tokio::test]
async fn nonsense_changes_nothing() {
    let fake = Fake::release("v999.0.0");
    let (app, ip, boss) = owned(fake.github()).await;
    keep(&app, json!({ "on": false, "latest": "999.0.0" }));
    for (uri, body) in [
        ("/api/updates", json!({})),
        ("/api/updates", json!({ "on": "true" })),
        ("/api/updates", json!([])),
        ("/api/updates/away", json!({})),
        ("/api/updates/away", json!({ "version": "v999.0.0" })),
    ] {
        assert_eq!(post(&app, &ip, uri, &boss, body.clone()).await.status, 400, "{uri} {body}");
    }
    assert_eq!((fake.count(), kept(&app)), (0, json!({ "on": false, "latest": "999.0.0" })));
}

#[tokio::test]
async fn put_away_only_the_version_that_is_out() {
    let fake = Fake::release("v999.0.0");
    let (app, ip, boss) = owned(fake.github()).await;
    keep(&app, json!({ "on": true, "asked": T, "latest": "999.0.0" }));
    // The page was drawn before 999.0.0 came out: that one is still told.
    let g = post(&app, &ip, "/api/updates/away", &boss, json!({ "version": "998.0.0" })).await;
    assert_eq!((g.status, &g.json["tell"]), (200, &json!(true)));
    let g = post(&app, &ip, "/api/updates/away", &boss, json!({ "version": "999.0.0" })).await;
    assert_eq!((g.status, &g.json["tell"]), (200, &json!(false)));
    assert_eq!(how(&app, &ip, &boss).await["tell"], false);
}

// ---------------------------------------------------------------- Look now

#[tokio::test]
async fn look_now_works_while_it_is_off_and_leaves_it_off() {
    let fake = Fake::release("v999.0.0");
    let (app, ip, boss) = owned(fake.github()).await;
    keep(&app, json!({ "on": false }));
    let g = post(&app, &ip, "/api/updates/look", &boss, json!({})).await;
    assert_eq!((g.status, &g.json["answer"], &g.json["newer"]["version"]), (200, &json!("ok"), &json!("999.0.0")));
    assert_eq!((&g.json["on"], &g.json["tell"]), (&json!(false), &json!(false)));
    tick(&app, T + 900 * DAY);
    assert_eq!(fake.count(), 1, "the press is a yes to that one request only");
}

#[tokio::test]
async fn look_now_says_what_went_wrong() {
    let fake = Fake::new(http("429 Too Many Requests", "", ""));
    let (app, ip, boss) = owned(fake.github()).await;
    assert_eq!(post(&app, &ip, "/api/updates/look", &boss, json!({})).await.json["answer"], "unusable");
    let (app, ip, boss) = owned(GitHub::fake("http://127.0.0.1:1", LONG)).await;
    assert_eq!(post(&app, &ip, "/api/updates/look", &boss, json!({})).await.json["answer"], "unreached");
}

#[test]
fn look_now_asks_once_a_minute_for_the_whole_server() {
    let fake = Fake::release("v999.0.0");
    let app = fake.app();
    let look = |now: i64| route(&app, "POST", "look", &Value::Null, now).unwrap();
    look(T);
    let again = look(T + 59);
    assert_eq!((fake.count(), &again["answer"], &again["asked"]), (1, &json!("ok"), &json!(T)), "the second press gets the last answer");
    look(T + 60);
    assert_eq!(fake.count(), 2);
    look(T - DAY);
    assert_eq!(fake.count(), 3, "a clock set back doesn't lock it");
}

// ---------------------------------------------------------------- who

#[tokio::test]
async fn only_the_owner_and_nobody_else_starts_anything() {
    let fake = Fake::release("v999.0.0");
    let (app, ip, boss) = owned(fake.github()).await;
    let made = post(&app, &ip, "/api/users", &boss, json!({ "username": "ann", "name": "Ann", "password": "annpassword" })).await;
    assert_eq!(made.status, 200, "{:?}", made.json);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({ "username": "ann", "password": "annpassword" })).await);
    // With an unreadable file a 403 also shows that the question who asks comes first.
    std::fs::write(path(&app.store), "{").unwrap();
    for (who, status) in [(ann.as_str(), 403), ("", 401)] {
        let g = send(&app, &ip, "GET", "/api/updates", who, &[], vec![]).await;
        assert_eq!((g.status, &g.json["version"]), (status, &Value::Null));
        for (uri, body) in changes() {
            assert_eq!(post(&app, &ip, uri, who, body).await.status, status, "{uri}");
        }
    }
    let evil = [("origin", "https://evil.example")];
    std::fs::remove_file(path(&app.store)).unwrap();
    assert_eq!(send(&app, &ip, "POST", "/api/updates/look", &boss, &evil, b"{}".to_vec()).await.status, 403, "another site's page");
    // Reading never asks GitHub.
    how(&app, &ip, &boss).await;
    assert_eq!((fake.count(), kept(&app)), (0, Value::Null));
}

#[tokio::test]
async fn without_accounts_none_of_it_exists() {
    let fake = Fake::release("v999.0.0");
    let app = TestApp::new().named("updates").auth(false).github(fake.github()).build();
    let ip = address();
    assert_eq!(send(&app, &ip, "GET", "/api/updates", "", &[], vec![]).await.status, 404);
    for uri in ["/api/updates", "/api/updates/away", "/api/updates/look"] {
        assert_eq!(post(&app, &ip, uri, "", json!({ "on": true, "version": "999.0.0" })).await.status, 404, "{uri}");
    }
    // Also when it was switched on while there were accounts.
    keep(&app, json!({ "on": true }));
    tick(&app, T);
    assert_eq!((fake.count(), kept(&app)), (0, json!({ "on": true })));
}

// ---------------------------------------------------------------- the rest

#[test]
fn it_does_not_disturb_the_kept_lists() {
    let fake = Fake::release("v999.0.0");
    let app = fake.app();
    let before = crate::sharing::access_gen(&app.store.root);
    keep(&app, json!({ "on": true }));
    tick(&app, T);
    assert_eq!(kept(&app)["answer"], "ok", "it did write");
    assert_eq!(crate::sharing::access_gen(&app.store.root), before);
}

#[test]
fn the_privacy_pages_say_it() {
    let one_line = |page: &str| page.split_whitespace().collect::<Vec<_>>().join(" ");
    let privacy = one_line(include_str!("../../../../docs/privacy.md"));
    for words in [
        "`api.github.com/repos/DomeShifter/Starbase/releases/latest`",
        "at once, and then once a day",
        "each time the owner presses **Look now**, also while it is off",
        "GitHub sees your server's internet address",
        "nothing about your files",
        "starsheets/crates/server/src/updatecheck.rs",
    ] {
        assert!(privacy.contains(words), "docs/privacy.md: {words}");
    }
    assert!(!privacy.contains("the server and the web apps never contact it"), "that was so before the server could ask");
    let signing = one_line(include_str!("../../../../docs/code-signing-policy.md"));
    assert!(signing.contains("whether a newer version of Starbase exists, only if its owner says yes to that or presses **Look now**"));
}

//! Card 336 S4b-3b: the account family (sign-in, people, library, single sign-on, devices) is
//! handed over by `dispatch::route` at the place `accounts()` in main.rs used to be: after the
//! body is read, the person re-judged on writes and templates made into uploads, before the
//! second sign-in check. Written BEFORE the change and kept after it:
//! - a status table for every account-family path word x every method x bare and longer path x
//!   signed out, signed in and accounts off (local mode), pinned exactly as main answers today;
//! - one test per trap the security review of #1327 named (see each test's comment).
//!
//! Through the real HTTP router (rule 13).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};

use crate::resolves;
use crate::tests::{app, cookie_of, owned, post, send};
use crate::user_once_tests::{account, png, streaming, until_resolved};

/// Every account-family path word (the rows owned by Accounts, Session, People, Library, Sso and
/// Devices in routes.rs), after `/api/`.
pub(crate) const WORDS: &[&str] = &[
    "info",
    "setup",
    "way-in",
    "signup",
    "login",
    "logout",
    "me",
    "users",
    "signup/settings",
    "me/2fa",
    "me/2fa/on",
    "me/settings",
    "me/appearance",
    "users/2fa",
    "users/removal",
    "users/sso",
    "users/password",
    "oidc",
    "oidc/login",
    "oidc/link",
    "oidc/callback",
    "oidc/unlink",
    "devices",
    "devices/start",
    "devices/poll",
    "devices/code",
    "devices/approve",
    "avatar",
    "words",
    "library-folders",
    "library-paths",
    "library-roots",
    "server-folders",
    "home-start",
    "link-preview",
    "link-preview/settings",
    "link-preview/image",
    "bin-purge",
];

/// Every method, and one the server has never heard of.
pub(crate) const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "BREW"];

/// A fresh address per request, so no try limit (per address) changes a later answer.
pub(crate) fn fresh_ip() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    format!("10.236.{}.{}", (n / 250) % 250, n % 250 + 1)
}

pub(crate) async fn sign_in_boss(app: &crate::Shared) -> String {
    let g = post(app, &fresh_ip(), "/api/login", "", json!({"username": "boss", "password": "bosspassword"})).await;
    assert_eq!(g.status, 200, "boss signs in: {:?}", g.json);
    cookie_of(&g)
}

/// The status of every method on `uri` (empty body), as one line of numbers. When signed in
/// (`cookie` set), a bare sign-out ends the session: the next request signs in again.
async fn statuses(app: &crate::Shared, uri: &str, cookie: &mut String) -> String {
    let mut out = String::new();
    for m in METHODS {
        let g = send(app, &fresh_ip(), m, uri, cookie, &[], vec![]).await;
        write!(out, " {}", g.status).unwrap();
        if !cookie.is_empty() && uri == "/api/logout" && g.status == 200 {
            *cookie = sign_in_boss(app).await;
        }
    }
    out
}

/// The table is the pinned one; if not, only the rows that differ are shown (a whole table is cut
/// off in the logs before the row that matters).
pub(crate) fn same_table(got: &str, pinned: &str) {
    let (got, pinned): (Vec<&str>, Vec<&str>) = (got.lines().collect(), pinned.lines().collect());
    let mut differ = String::new();
    for i in 0..got.len().max(pinned.len()) {
        let (now, before) = (got.get(i).unwrap_or(&"(no row)"), pinned.get(i).unwrap_or(&"(no row)"));
        if now != before {
            writeln!(differ, "pinned {before}\n   now {now}").unwrap();
        }
    }
    assert!(differ.is_empty(), "rows that differ from the pinned table:\n{differ}");
}

#[test]
fn a_table_that_differs_shows_only_the_rows_that_do() {
    same_table("a 1\nb 2\n", "a 1\nb 2\n");
    for (got, row) in [("a 1\nb 3\nc 4\n", "   now b 3"), ("a 1\nb 2\n", "   now (no row)"), ("a 1\nb 2\nc 4\nd 5\n", "pinned (no row)")] {
        let said = std::panic::catch_unwind(|| same_table(got, "a 1\nb 2\nc 4\n")).unwrap_err();
        let said = said.downcast_ref::<String>().unwrap();
        assert!(said.contains(row) && !said.contains("a 1"), "{said}");
    }
}

/// The whole table: one line per path word and shape (bare / longer), each condition's
/// statuses in METHODS order.
async fn table() -> String {
    let off = app(false);
    let (on, _, _) = owned().await;
    let mut boss = sign_in_boss(&on).await;
    let mut out = String::new();
    for w in WORDS {
        for (shape, uri) in [("bare", format!("/api/{w}")), ("longer", format!("/api/{w}/zz"))] {
            let a = statuses(&off, &uri, &mut String::new()).await;
            let b = statuses(&on, &uri, &mut String::new()).await;
            let c = statuses(&on, &uri, &mut boss).await;
            writeln!(out, "{w:<22} {shape:<6} off{a} | out{b} | in{c}").unwrap();
        }
    }
    out
}

/// What main answers today (before the change), method order GET POST PUT PATCH DELETE BREW;
/// `off` = accounts off (local mode), `out` = signed out, `in` = the owner signed in.
const PINNED: &str = r#"info                   bare   off 200 404 404 404 404 404 | out 200 401 401 401 401 401 | in 200 404 404 404 404 404
info                   longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
setup                  bare   off 404 400 404 404 404 404 | out 401 400 401 401 401 401 | in 404 400 404 404 404 404
setup                  longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
way-in                 bare   off 404 400 404 404 404 404 | out 401 400 401 401 401 401 | in 404 400 404 404 404 404
way-in                 longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
signup                 bare   off 404 400 404 404 404 404 | out 401 403 401 401 401 401 | in 404 403 404 404 404 404
signup                 longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
login                  bare   off 404 200 404 404 404 404 | out 401 401 401 401 401 401 | in 404 401 404 404 404 404
login                  longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
logout                 bare   off 404 200 404 404 404 404 | out 401 200 401 401 401 401 | in 404 200 404 404 404 404
logout                 longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
me                     bare   off 404 401 404 404 404 404 | out 401 401 401 401 401 401 | in 404 200 404 404 404 404
me                     longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
users                  bare   off 200 403 404 404 403 404 | out 401 403 401 401 403 401 | in 200 400 404 404 400 404
users                  longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
signup/settings        bare   off 403 403 404 404 404 404 | out 403 403 401 401 401 401 | in 200 200 404 404 404 404
signup/settings        longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
me/2fa                 bare   off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
me/2fa                 longer off 404 401 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
me/2fa/on              bare   off 404 401 404 404 404 404 | out 401 401 401 401 401 401 | in 404 400 404 404 404 404
me/2fa/on              longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
me/settings            bare   off 401 401 404 404 404 404 | out 401 401 401 401 401 401 | in 200 400 404 404 404 404
me/settings            longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
me/appearance          bare   off 404 401 404 404 404 404 | out 401 401 401 401 401 401 | in 404 400 404 404 404 404
me/appearance          longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
users/2fa              bare   off 404 404 404 404 403 404 | out 401 401 401 401 403 401 | in 404 404 404 404 400 404
users/2fa              longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
users/removal          bare   off 403 403 404 404 404 404 | out 403 403 401 401 401 401 | in 200 404 404 404 404 404
users/removal          longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
users/sso              bare   off 404 404 404 404 403 404 | out 401 401 401 401 403 401 | in 404 404 404 404 400 404
users/sso              longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
users/password         bare   off 404 403 404 404 404 404 | out 401 401 401 401 401 401 | in 404 400 404 404 404 404
users/password         longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
oidc                   bare   off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc                   longer off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc/login             bare   off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc/login             longer off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc/link              bare   off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc/link              longer off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc/callback          bare   off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc/callback          longer off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc/unlink            bare   off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
oidc/unlink            longer off 404 404 404 404 404 404 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
devices                bare   off 400 400 400 400 400 400 | out 401 404 404 404 401 404 | in 200 404 404 404 404 404
devices                longer off 400 400 400 400 400 400 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
devices/start          bare   off 400 400 400 400 400 400 | out 404 200 404 404 404 404 | in 404 200 404 404 404 404
devices/start          longer off 400 400 400 400 400 400 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
devices/poll           bare   off 400 400 400 400 400 400 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
devices/poll           longer off 400 400 400 400 400 400 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
devices/code           bare   off 400 400 400 400 400 400 | out 401 404 404 404 404 404 | in 404 404 404 404 404 404
devices/code           longer off 400 400 400 400 400 400 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
devices/approve        bare   off 400 400 400 400 400 400 | out 404 401 404 404 404 404 | in 404 403 404 404 404 404
devices/approve        longer off 400 400 400 400 400 400 | out 404 404 404 404 404 404 | in 404 404 404 404 404 404
avatar                 bare   off 401 401 401 401 401 401 | out 401 401 401 401 401 401 | in 405 400 405 405 200 405
avatar                 longer off 401 401 401 401 401 401 | out 401 401 401 401 401 401 | in 404 405 405 405 405 405
words                  bare   off 401 401 401 401 401 401 | out 401 401 401 401 401 401 | in 200 400 405 405 405 405
words                  longer off 401 401 401 401 401 401 | out 401 401 401 401 401 401 | in 405 405 405 405 200 405
library-folders        bare   off 404 401 404 404 404 404 | out 401 401 401 401 401 401 | in 404 400 404 404 404 404
library-folders        longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
library-paths          bare   off 401 401 404 401 401 404 | out 401 401 401 401 401 401 | in 200 404 404 404 404 404
library-paths          longer off 401 401 404 401 401 404 | out 401 401 401 401 401 401 | in 200 404 404 404 404 404
library-roots          bare   off 401 404 401 404 404 404 | out 401 401 401 401 401 401 | in 200 404 400 404 404 404
library-roots          longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
server-folders         bare   off 401 401 404 404 401 404 | out 401 401 401 401 401 401 | in 200 400 404 404 400 404
server-folders         longer off 401 401 404 404 401 404 | out 401 401 401 401 401 401 | in 200 400 404 404 400 404
home-start             bare   off 200 404 404 404 404 404 | out 401 401 401 401 401 401 | in 200 404 404 404 404 404
home-start             longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
link-preview           bare   off 200 404 404 404 404 404 | out 401 401 401 401 401 401 | in 200 404 404 404 404 404
link-preview           longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
link-preview/settings  bare   off 200 200 404 404 404 404 | out 401 401 401 401 401 401 | in 200 200 404 404 404 404
link-preview/settings  longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
link-preview/image     bare   off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
link-preview/image     longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
bin-purge              bare   off 403 403 404 404 404 404 | out 401 401 401 401 401 401 | in 200 200 404 404 404 404
bin-purge              longer off 404 404 404 404 404 404 | out 401 401 401 401 401 401 | in 404 404 404 404 404 404
"#;

/// The safety net: the exact status of every account-family request, the same before and
/// after `accounts()` moved into `dispatch::route`.
#[tokio::test]
async fn account_family_status_table_is_unchanged() {
    let got = table().await;
    // Positive control: the table holds every word, both shapes, and real answers (a 200 for
    // the server info, signed out).
    assert_eq!(got.lines().count(), WORDS.len() * 2, "{got}");
    assert!(got.lines().any(|l| l.starts_with("info ") && l.contains("bare") && l.contains("out 200")), "{got}");
    same_table(&got, PINNED);
}

/// Trap 2: the account family's own catch-all rows (info, setup, signup, login, logout, me,
/// users + any longer path) say "sign in" signed out, and signed in fall through to the rest of
/// the server, which has no such route.
#[tokio::test]
async fn account_rest_rows_say_sign_in_when_signed_out_and_fall_through_when_signed_in() {
    let (app, _, _) = owned().await;
    let boss = sign_in_boss(&app).await;
    for w in ["info", "setup", "way-in", "signup", "login", "logout", "me", "users"] {
        for m in ["GET", "PUT", "DELETE"] {
            let uri = format!("/api/{w}/zz");
            let out = send(&app, &fresh_ip(), m, &uri, "", &[], vec![]).await;
            assert_eq!(out.status, 401, "{m} {uri} signed out: {:?}", out.json);
            let signed = send(&app, &fresh_ip(), m, &uri, &boss, &[], vec![]).await;
            assert_eq!(signed.status, 404, "{m} {uri} signed in falls through to no route: {:?}", signed.json);
        }
    }
    // Positive control: the session arm itself still answers signed out.
    assert_eq!(send(&app, &fresh_ip(), "GET", "/api/info", "", &[], vec![]).await.status, 200);
}

/// Trap 3: the library and people arms get the RAW body: a picture (not JSON) is kept as the
/// avatar, and a settings save is judged by its raw length (too many bytes, though not JSON, is
/// refused as too big). A body that is not JSON is read as nothing (Null), never refused for that.
#[tokio::test]
async fn library_and_people_arms_get_the_raw_body() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "s336h-ann").await;
    let g = send(&app, &fresh_ip(), "POST", "/api/avatar", &ann, &[], png()).await;
    assert_eq!(g.status, 200, "a picture is an avatar: {:?}", g.json);
    assert!(app.store.meta().join("people").join("s336h-ann.avatar.jpg").exists(), "the avatar is kept");
    let big = vec![b'x'; starbase_design::settings::MAX_POST_BYTES + 1];
    let g = send(&app, &fresh_ip(), "POST", "/api/me/settings", &ann, &[], big).await;
    assert_eq!((g.status, g.json["error"].clone()), (413, json!("Too many settings in one save.")), "{:?}", g.json);
    // Not JSON and small: read as Null, so the same answer as an empty body.
    let empty = send(&app, &fresh_ip(), "POST", "/api/me/settings", &ann, &[], vec![]).await;
    let junk = send(&app, &fresh_ip(), "POST", "/api/me/settings", &ann, &[], b"{not json".to_vec()).await;
    assert_eq!((junk.status, junk.json.clone()), (empty.status, empty.json.clone()), "a body that is not JSON reads as Null");
}

/// Trap 4: with accounts off, devices answer 400 and single sign-on 404 before any sign-in
/// check, through `dispatch::route` (no cookie needed, none asked for).
#[tokio::test]
async fn with_accounts_off_devices_say_400_and_sso_404_with_no_sign_in() {
    let app = app(false);
    for (m, p, code) in
        [("POST", "/api/devices/start", 400), ("GET", "/api/devices", 400), ("GET", "/api/oidc/login", 404), ("GET", "/api/oidc/callback", 404)]
    {
        let g = send(&app, &fresh_ip(), m, p, "", &[], b"{}".to_vec()).await;
        assert_eq!(g.status, code, "{m} {p}: {:?}", g.json);
    }
}

/// Follow-up of #1327's review: signed out, accounts on, no sign-in service set up: the
/// callback a provider would send the browser to says single sign-on is not set up.
#[tokio::test]
async fn signed_out_oidc_callback_with_accounts_on_says_not_set_up() {
    let (app, _, _) = owned().await;
    let g = send(&app, &fresh_ip(), "GET", "/api/oidc/callback?code=x&state=y", "", &[], vec![]).await;
    assert_eq!((g.status, g.json["error"].clone()), (404, json!("Single sign-on isn't set up on this server.")), "{:?}", g.json);
}

/// Traps 1 and 5: the account family gets the person judged AGAIN once a write's body has
/// arrived (never the one worked out before): a session ended while a settings save streams is
/// refused and nothing is saved.
#[tokio::test]
async fn a_session_ended_while_a_settings_save_streams_is_refused() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "s336h-bea").await;
    let body = serde_json::to_vec(&json!({"changes": {"compact": {"v": true}, "drive.view": {"v": "grid"}}})).unwrap();
    let start = settings(&app, &ann).await;
    let before = resolves::of_cookie(&ann);
    let (tx, task) = streaming(&app, &fresh_ip(), "POST", "/api/me/settings", &ann, body.len(), body[..3].to_vec());
    until_resolved(&ann, before).await;
    assert_eq!(post(&app, &ip, "/api/logout", &ann, Value::Null).await.status, 200);
    tx.send(body[3..].to_vec()).unwrap();
    drop(tx);
    let (status, json) = task.await.unwrap();
    assert_eq!(status, 401, "an ended session's settings save: {json}");
    // Positive control: the same save from a live session is kept (and read back).
    let bea = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "s336h-bea", "password": "s336h-beapassword1"})).await);
    assert!(!start.is_null(), "the settings read works");
    assert_eq!(settings(&app, &bea).await, start, "nothing was saved for the ended session");
    let g = send(&app, &fresh_ip(), "POST", "/api/me/settings", &bea, &[], body).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_ne!(settings(&app, &bea).await, start, "a live session's save is kept");
}

async fn settings(app: &crate::Shared, cookie: &str) -> Value {
    send(app, &fresh_ip(), "GET", "/api/me/settings", cookie, &[], vec![]).await.json["settings"].clone()
}

/// The module rows (drives, notes, backup) are still answered only past the sign-in check: the
/// account stage never answers them.
#[tokio::test]
async fn module_rows_still_need_sign_in() {
    let (app, _, boss) = owned().await;
    // One request per module owner of the signed-in stage (Notes, Drives, Backup, Updates, ShareNotices,
    // StorageWatch, AddSheets, Media): [method, path].
    for (m, p) in [
        ("GET", "/api/drives"),
        ("GET", "/api/notes"),
        ("GET", "/api/backup"),
        ("GET", "/api/updates"),
        ("GET", "/api/share-notices"),
        ("GET", "/api/storage/watch"),
        ("POST", "/api/files/nofile/add-sheets"),
        ("GET", "/api/files/nofile/thumb"),
    ] {
        let out = send(&app, &fresh_ip(), m, p, "", &[], vec![]).await;
        assert_eq!(out.status, 401, "{m} {p} signed out: {:?}", out.json);
        // Positive control: signed in, the module itself answers.
        let signed = send(&app, &fresh_ip(), m, p, &boss, &[], vec![]).await;
        assert_ne!(signed.status, 401, "{m} {p} signed in: {:?}", signed.json);
    }
}

/// Fail-first: `accounts()` is gone from main.rs and `dispatch::route` hands every account-family
/// owner over itself, at the stage before the second sign-in check.
#[test]
fn dispatch_route_hands_over_the_account_family() {
    let main = include_str!("main.rs");
    let dispatch = include_str!("dispatch.rs");
    // Positive control: the reader sees main.rs and dispatch.rs.
    assert!(main.contains("async fn handle_inner(") && dispatch.contains("pub async fn route("));
    assert!(!main.contains("fn accounts("), "accounts() should be gone from main.rs");
    for o in ["Session", "Library", "People", "Sso", "Devices", "Accounts"] {
        assert!(dispatch.contains(&format!("(Stage::Accounts, Owner::{o})")), "dispatch::route should hand over {o} rows before sign-in");
    }
}

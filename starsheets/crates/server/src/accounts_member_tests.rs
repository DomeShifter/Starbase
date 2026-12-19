//! Card 336 S4b-4: the follow-ups the security reviewers of #1327 and #1331 asked for, as status
//! tables pinned exactly as main answered BEFORE the `(stage, owner)` match in `dispatch::route`
//! lost its wildcard arms (generated from that code, then the tidy changed nothing):
//! - the member table: a signed-in person who is NOT the owner, every account-family path word x
//!   both shapes x every method;
//! - the HEAD / OPTIONS table: the same words and shapes, accounts off, signed out, the owner and
//!   the member;
//! - the body table: POST / PUT / PATCH / DELETE on every word with a non-empty body (valid JSON,
//!   invalid JSON, not JSON), signed out and the owner.
//!
//! Through the real HTTP router (rule 13).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::fmt::Write as _;

use serde_json::json;

use crate::accounts_handover_tests::{METHODS, WORDS, fresh_ip, sign_in_boss};
use crate::tests::{app, cookie_of, owned, post, send};
use crate::user_once_tests::account;

/// Sign `who` in again (the owner "boss" or the member "ann").
async fn sign_in(app: &crate::Shared, who: &str) -> String {
    if who == "boss" {
        return sign_in_boss(app).await;
    }
    let g = post(app, &fresh_ip(), "/api/login", "", json!({"username": who, "password": format!("{who}password1")})).await;
    assert_eq!(g.status, 200, "{who} signs in: {:?}", g.json);
    cookie_of(&g)
}

/// One person at a time: who they are (for signing in again) and their cookie ("" = signed out).
struct Who<'a> {
    app: &'a crate::Shared,
    name: &'static str,
    cookie: String,
}

impl Who<'_> {
    /// The status of `method uri` with `body`. A sign-out that worked ends the session: the next
    /// request signs in again.
    async fn status(&mut self, method: &str, uri: &str, body: &[u8]) -> u16 {
        let g = send(self.app, &fresh_ip(), method, uri, &self.cookie, &[], body.to_vec()).await;
        if !self.cookie.is_empty() && uri == "/api/logout" && g.status == 200 {
            self.cookie = sign_in(self.app, self.name).await;
        }
        g.status
    }

    async fn line(&mut self, methods: &[&str], uri: &str, body: &[u8]) -> String {
        let mut out = String::new();
        for m in methods {
            write!(out, " {}", self.status(m, uri, body).await).unwrap();
        }
        out
    }
}

fn shapes(w: &str) -> [(&'static str, String); 2] {
    [("bare", format!("/api/{w}")), ("longer", format!("/api/{w}/zz"))]
}

/// The member table: signed in as "ann", who is not the owner. GET POST PUT PATCH DELETE BREW.
async fn member_table() -> String {
    let (on, ip, boss) = owned().await;
    let ann = account(&on, &ip, &boss, "ann").await;
    let mut who = Who { app: &on, name: "ann", cookie: ann };
    let mut out = String::new();
    for w in WORDS {
        for (shape, uri) in shapes(w) {
            let a = who.line(METHODS, &uri, &[]).await;
            writeln!(out, "{w:<22} {shape:<6} member{a}").unwrap();
        }
    }
    out
}

/// HEAD and OPTIONS in every state: `off` = accounts off, `out` = signed out, `boss` = the
/// owner, `ann` = a member.
async fn head_options_table() -> String {
    let off = app(false);
    let (on, ip, boss_cookie) = owned().await;
    let ann = account(&on, &ip, &boss_cookie, "ann").await;
    let mut boss = Who { app: &on, name: "boss", cookie: sign_in_boss(&on).await };
    let mut ann = Who { app: &on, name: "ann", cookie: ann };
    let mut local = Who { app: &off, name: "", cookie: String::new() };
    let mut out_ = Who { app: &on, name: "", cookie: String::new() };
    let mut out = String::new();
    for w in WORDS {
        for (shape, uri) in shapes(w) {
            let m = ["HEAD", "OPTIONS"];
            let (a, b, c, d) =
                (local.line(&m, &uri, &[]).await, out_.line(&m, &uri, &[]).await, boss.line(&m, &uri, &[]).await, ann.line(&m, &uri, &[]).await);
            writeln!(out, "{w:<22} {shape:<6} off{a} | out{b} | boss{c} | ann{d}").unwrap();
        }
    }
    out
}

/// The bodies: valid JSON, invalid JSON, not JSON at all.
const BODIES: &[&[u8]] = &[br#"{"a":1}"#, br#"{"a":"#, b"plain words"];

/// The body table: per word (bare), each of POST PUT PATCH DELETE x the three bodies, signed out
/// and as the owner.
async fn body_table() -> String {
    let (on, _, _) = owned().await;
    let mut boss = Who { app: &on, name: "boss", cookie: sign_in_boss(&on).await };
    let mut out_ = Who { app: &on, name: "", cookie: String::new() };
    let mut out = String::new();
    for w in WORDS {
        let uri = format!("/api/{w}");
        let (mut a, mut b) = (String::new(), String::new());
        for body in BODIES {
            a += &out_.line(&["POST", "PUT", "PATCH", "DELETE"], &uri, body).await;
            a.push(',');
            b += &boss.line(&["POST", "PUT", "PATCH", "DELETE"], &uri, body).await;
            b.push(',');
        }
        writeln!(out, "{w:<22} out{a} | in{b}").unwrap();
    }
    out
}

const MEMBER: &str = r#"@@MEMBER@@"#;
const HEAD_OPTIONS: &str = r#"@@HEADOPT@@"#;
const BODIES_PINNED: &str = r#"@@BODIES@@"#;

/// A member (signed in, not the owner) gets the same answers as before the tidy.
#[tokio::test]
async fn member_status_table_is_unchanged() {
    let got = member_table().await;
    // Positive control: every word and shape, and a real member answer (who-am-I says 200).
    assert_eq!(got.lines().count(), WORDS.len() * 2, "{got}");
    assert!(got.lines().any(|l| l.starts_with("me ") && l.contains("bare") && l.contains("member 404 200")), "{got}");
    assert_eq!(got, MEMBER, "\n--- the table now ---\n{got}");
}

/// HEAD and OPTIONS answer the same as before the tidy, in every state.
#[tokio::test]
async fn head_and_options_status_table_is_unchanged() {
    let got = head_options_table().await;
    assert_eq!(got.lines().count(), WORDS.len() * 2, "{got}");
    // Positive control: the server info answers HEAD for a signed-out person.
    assert!(got.lines().any(|l| l.starts_with("info ") && l.contains("bare") && l.contains("out ")), "{got}");
    assert_eq!(got, HEAD_OPTIONS, "\n--- the table now ---\n{got}");
}

/// Writes with a body (JSON, broken JSON, not JSON) answer the same as before the tidy.
#[tokio::test]
async fn account_body_status_table_is_unchanged() {
    let got = body_table().await;
    assert_eq!(got.lines().count(), WORDS.len(), "{got}");
    // Positive control: signing in with a JSON body that is not a login is answered, not skipped.
    assert!(got.lines().any(|l| l.starts_with("login ")), "{got}");
    assert_eq!(got, BODIES_PINNED, "\n--- the table now ---\n{got}");
}

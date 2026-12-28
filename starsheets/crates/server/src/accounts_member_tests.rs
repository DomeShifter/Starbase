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

use crate::accounts_handover_tests::{METHODS, WORDS, fresh_ip, same_table, sign_in_boss};
use crate::tests::{app, cookie_of, owned, post, send};
use crate::user_once_tests::account;

/// Sign `who` in again (the owner "boss" or the member "mara").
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

/// The member table: signed in as "mara" (a name of its own: the try limits per name are shared by every test), who is not the owner. GET POST PUT PATCH DELETE BREW.
async fn member_table() -> String {
    let (on, ip, boss) = owned().await;
    let ann = account(&on, &ip, &boss, "mara").await;
    let mut who = Who { app: &on, name: "mara", cookie: ann };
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
    let ann = account(&on, &ip, &boss_cookie, "mara").await;
    let mut boss = Who { app: &on, name: "boss", cookie: boss_cookie.clone() };
    let mut ann = Who { app: &on, name: "mara", cookie: ann };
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
    let (on, _, boss_cookie) = owned().await;
    let mut boss = Who { app: &on, name: "boss", cookie: boss_cookie };
    let mut out_ = Who { app: &on, name: "", cookie: String::new() };
    let mut out = String::new();
    for w in WORDS {
        let uri = format!("/api/{w}");
        let (mut a, mut b) = (String::new(), String::new());
        for body in BODIES {
            a += &out_.line(&["POST", "PUT", "PATCH", "DELETE"], &uri, body).await;
            a.push(',');
            if *w == "me/2fa/on" {
                // A wrong code counts against the username, and the try limit per name is shared
                // by every test in the process (too_many_wrong_passwords counts boss's): the
                // owner's POST here is not asked (the owner's bare POST is in the first status
                // table, the member's in the member table); the other methods are.
                b += " -";
                b += &boss.line(&["PUT", "PATCH", "DELETE"], &uri, body).await;
            } else {
                b += &boss.line(&["POST", "PUT", "PATCH", "DELETE"], &uri, body).await;
            }
            b.push(',');
        }
        writeln!(out, "{w:<22} out{a} | in{b}").unwrap();
    }
    out
}

const MEMBER: &str = r#"info                   bare   member 200 404 404 404 404 404
info                   longer member 404 404 404 404 404 404
setup                  bare   member 404 400 404 404 404 404
setup                  longer member 404 404 404 404 404 404
way-in                 bare   member 404 400 404 404 404 404
way-in                 longer member 404 404 404 404 404 404
signup                 bare   member 404 403 404 404 404 404
signup                 longer member 404 404 404 404 404 404
login                  bare   member 404 401 404 404 404 404
login                  longer member 404 404 404 404 404 404
logout                 bare   member 404 200 404 404 404 404
logout                 longer member 404 404 404 404 404 404
me                     bare   member 404 200 404 404 404 404
me                     longer member 404 404 404 404 404 404
users                  bare   member 200 403 404 404 403 404
users                  longer member 404 404 404 404 404 404
signup/settings        bare   member 403 403 404 404 404 404
signup/settings        longer member 404 404 404 404 404 404
me/2fa                 bare   member 404 404 404 404 404 404
me/2fa                 longer member 404 404 404 404 404 404
me/2fa/on              bare   member 404 400 404 404 404 404
me/2fa/on              longer member 404 404 404 404 404 404
me/settings            bare   member 200 400 404 404 404 404
me/settings            longer member 404 404 404 404 404 404
me/appearance          bare   member 404 400 404 404 404 404
me/appearance          longer member 404 404 404 404 404 404
users/2fa              bare   member 404 404 404 404 403 404
users/2fa              longer member 404 404 404 404 404 404
users/removal          bare   member 403 403 404 404 404 404
users/removal          longer member 404 404 404 404 404 404
users/sso              bare   member 404 404 404 404 403 404
users/sso              longer member 404 404 404 404 404 404
users/password         bare   member 404 403 404 404 404 404
users/password         longer member 404 404 404 404 404 404
oidc                   bare   member 404 404 404 404 404 404
oidc                   longer member 404 404 404 404 404 404
oidc/login             bare   member 404 404 404 404 404 404
oidc/login             longer member 404 404 404 404 404 404
oidc/link              bare   member 404 404 404 404 404 404
oidc/link              longer member 404 404 404 404 404 404
oidc/callback          bare   member 404 404 404 404 404 404
oidc/callback          longer member 404 404 404 404 404 404
oidc/unlink            bare   member 404 404 404 404 404 404
oidc/unlink            longer member 404 404 404 404 404 404
devices                bare   member 200 404 404 404 404 404
devices                longer member 404 404 404 404 404 404
devices/start          bare   member 404 200 404 404 404 404
devices/start          longer member 404 404 404 404 404 404
devices/poll           bare   member 404 404 404 404 404 404
devices/poll           longer member 404 404 404 404 404 404
devices/code           bare   member 404 404 404 404 404 404
devices/code           longer member 404 404 404 404 404 404
devices/approve        bare   member 404 403 404 404 404 404
devices/approve        longer member 404 404 404 404 404 404
avatar                 bare   member 405 400 405 405 200 405
avatar                 longer member 404 405 405 405 405 405
words                  bare   member 200 400 405 405 405 405
words                  longer member 405 405 405 405 200 405
library-folders        bare   member 404 400 404 404 404 404
library-folders        longer member 404 404 404 404 404 404
library-paths          bare   member 200 404 404 404 404 404
library-paths          longer member 200 404 404 404 404 404
library-roots          bare   member 200 404 400 404 404 404
library-roots          longer member 404 404 404 404 404 404
server-folders         bare   member 403 403 404 404 403 404
server-folders         longer member 403 403 404 404 403 404
home-start             bare   member 200 404 404 404 404 404
home-start             longer member 404 404 404 404 404 404
link-preview           bare   member 200 404 404 404 404 404
link-preview           longer member 404 404 404 404 404 404
link-preview/settings  bare   member 200 403 404 404 404 404
link-preview/settings  longer member 404 404 404 404 404 404
link-preview/image     bare   member 404 404 404 404 404 404
link-preview/image     longer member 404 404 404 404 404 404
bin-purge              bare   member 403 403 404 404 404 404
bin-purge              longer member 404 404 404 404 404 404
"#;
const HEAD_OPTIONS: &str = r#"info                   bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
info                   longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
setup                  bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
setup                  longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
way-in                 bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
way-in                 longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
signup                 bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
signup                 longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
login                  bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
login                  longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
logout                 bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
logout                 longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me                     bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me                     longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users                  bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users                  longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
signup/settings        bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
signup/settings        longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me/2fa                 bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me/2fa                 longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me/2fa/on              bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me/2fa/on              longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me/settings            bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me/settings            longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me/appearance          bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
me/appearance          longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users/2fa              bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users/2fa              longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users/removal          bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users/removal          longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users/sso              bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users/sso              longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users/password         bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
users/password         longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
oidc                   bare   off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc                   longer off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc/login             bare   off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc/login             longer off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc/link              bare   off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc/link              longer off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc/callback          bare   off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc/callback          longer off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc/unlink            bare   off 404 404 | out 404 404 | boss 404 404 | ann 404 404
oidc/unlink            longer off 404 404 | out 404 404 | boss 404 404 | ann 404 404
devices                bare   off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices                longer off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices/start          bare   off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices/start          longer off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices/poll           bare   off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices/poll           longer off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices/code           bare   off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices/code           longer off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices/approve        bare   off 400 400 | out 404 404 | boss 404 404 | ann 404 404
devices/approve        longer off 400 400 | out 404 404 | boss 404 404 | ann 404 404
avatar                 bare   off 401 401 | out 401 401 | boss 405 405 | ann 405 405
avatar                 longer off 401 401 | out 401 401 | boss 405 405 | ann 405 405
words                  bare   off 401 401 | out 401 401 | boss 405 405 | ann 405 405
words                  longer off 401 401 | out 401 401 | boss 405 405 | ann 405 405
library-folders        bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
library-folders        longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
library-paths          bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
library-paths          longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
library-roots          bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
library-roots          longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
server-folders         bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
server-folders         longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
home-start             bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
home-start             longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
link-preview           bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
link-preview           longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
link-preview/settings  bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
link-preview/settings  longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
link-preview/image     bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
link-preview/image     longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
bin-purge              bare   off 404 404 | out 401 401 | boss 404 404 | ann 404 404
bin-purge              longer off 404 404 | out 401 401 | boss 404 404 | ann 404 404
"#;
const BODIES_PINNED: &str = r#"info                   out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
setup                  out 400 401 401 401, 400 401 401 401, 400 401 401 401, | in 400 404 404 404, 400 404 404 404, 400 404 404 404,
way-in                 out 400 401 401 401, 400 401 401 401, 400 401 401 401, | in 400 404 404 404, 400 404 404 404, 400 404 404 404,
signup                 out 403 401 401 401, 403 401 401 401, 403 401 401 401, | in 403 404 404 404, 403 404 404 404, 403 404 404 404,
login                  out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 401 404 404 404, 401 404 404 404, 401 404 404 404,
logout                 out 200 401 401 401, 200 401 401 401, 200 401 401 401, | in 200 404 404 404, 200 404 404 404, 200 404 404 404,
me                     out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 200 404 404 404, 200 404 404 404, 200 404 404 404,
users                  out 403 401 401 403, 403 401 401 403, 403 401 401 403, | in 400 404 404 400, 400 404 404 400, 400 404 404 400,
signup/settings        out 403 401 401 401, 403 401 401 401, 403 401 401 401, | in 200 404 404 404, 200 404 404 404, 200 404 404 404,
me/2fa                 out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
me/2fa/on              out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in - 404 404 404, - 404 404 404, - 404 404 404,
me/settings            out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 400 404 404 404, 400 404 404 404, 400 404 404 404,
me/appearance          out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 400 404 404 404, 400 404 404 404, 400 404 404 404,
users/2fa              out 401 401 401 403, 401 401 401 403, 401 401 401 403, | in 404 404 404 400, 404 404 404 400, 404 404 404 400,
users/removal          out 403 401 401 401, 403 401 401 401, 403 401 401 401, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
users/sso              out 401 401 401 403, 401 401 401 403, 401 401 401 403, | in 404 404 404 400, 404 404 404 400, 404 404 404 400,
users/password         out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 400 404 404 404, 400 404 404 404, 400 404 404 404,
oidc                   out 404 404 404 404, 404 404 404 404, 404 404 404 404, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
oidc/login             out 404 404 404 404, 404 404 404 404, 404 404 404 404, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
oidc/link              out 404 404 404 404, 404 404 404 404, 404 404 404 404, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
oidc/callback          out 404 404 404 404, 404 404 404 404, 404 404 404 404, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
oidc/unlink            out 404 404 404 404, 404 404 404 404, 404 404 404 404, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
devices                out 404 404 404 401, 404 404 404 401, 404 404 404 401, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
devices/start          out 200 404 404 404, 200 404 404 404, 200 404 404 404, | in 200 404 404 404, 200 404 404 404, 200 404 404 404,
devices/poll           out 404 404 404 404, 404 404 404 404, 404 404 404 404, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
devices/code           out 404 404 404 404, 404 404 404 404, 404 404 404 404, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
devices/approve        out 401 404 404 404, 401 404 404 404, 401 404 404 404, | in 403 404 404 404, 403 404 404 404, 403 404 404 404,
avatar                 out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 400 405 405 200, 400 405 405 200, 400 405 405 200,
words                  out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 400 405 405 405, 400 405 405 405, 400 405 405 405,
library-folders        out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 400 404 404 404, 400 404 404 404, 400 404 404 404,
library-paths          out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
library-roots          out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 404 400 404 404, 404 400 404 404, 404 400 404 404,
server-folders         out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 400 404 404 400, 400 404 404 400, 400 404 404 400,
home-start             out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
link-preview           out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
link-preview/settings  out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 200 404 404 404, 200 404 404 404, 200 404 404 404,
link-preview/image     out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 404 404 404 404, 404 404 404 404, 404 404 404 404,
bin-purge              out 401 401 401 401, 401 401 401 401, 401 401 401 401, | in 200 404 404 404, 200 404 404 404, 200 404 404 404,
"#;

/// A member (signed in, not the owner) gets the same answers as before the tidy.
#[tokio::test]
async fn member_status_table_is_unchanged() {
    let got = member_table().await;
    // Positive control: every word and shape, and a real member answer (who-am-I says 200).
    assert_eq!(got.lines().count(), WORDS.len() * 2, "{got}");
    assert!(got.lines().any(|l| l.starts_with("me ") && l.contains("bare") && l.contains("member 404 200")), "{got}");
    same_table(&got, MEMBER);
}

/// HEAD and OPTIONS answer the same as before the tidy, in every state.
#[tokio::test]
async fn head_and_options_status_table_is_unchanged() {
    let got = head_options_table().await;
    assert_eq!(got.lines().count(), WORDS.len() * 2, "{got}");
    // Positive control: the server info answers HEAD for a signed-out person.
    assert!(got.lines().any(|l| l.starts_with("info ") && l.contains("bare") && l.contains("out ")), "{got}");
    same_table(&got, HEAD_OPTIONS);
}

/// Writes with a body (JSON, broken JSON, not JSON) answer the same as before the tidy.
#[tokio::test]
async fn account_body_status_table_is_unchanged() {
    let got = body_table().await;
    assert_eq!(got.lines().count(), WORDS.len(), "{got}");
    // Positive control: signing in with a JSON body that is not a login is answered, not skipped.
    assert!(got.lines().any(|l| l.starts_with("login ")), "{got}");
    same_table(&got, BODIES_PINNED);
}

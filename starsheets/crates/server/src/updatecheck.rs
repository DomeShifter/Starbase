//! STUB, only for the tests: the real module comes with the next commit.
//! Card 713: the owner is told when a new Starbase is out. Off until the owner says yes; then the
//! server asks GitHub once a day which release is the latest. It never updates anything.
//!
//! - **Sent:** one GET ([`GitHub::latest`]) with the name "Starbase", no version and nothing about
//!   this server. GitHub sees the server's address. docs/privacy.md says all of it: keep them alike.
//! - **Used of the answer:** three numbers ([`tag`]). The page's address is made here from them.
//! - **Kept** in `.starsheets/updates.json`: `seen` (when the first account was first noticed),
//!   `on` (missing = never answered), `asked` and `next` (seconds), `answer` (how it went), `latest`
//!   (the last good version) and `away` (the version put away). "There is a newer one" is never
//!   kept: it is worked out at every read, so it is gone after the update.
//! - **A file that can't be read** is off: no question, no request, and nothing is written over it.
//! - `asked` is written BEFORE the request, so a server that stops and starts again doesn't repeat it.
//! - The store lock is held for reading and writing the file, never while asking.
//! - Without accounts (STARBASE_AUTH=off) there is no owner to tell, and none of this exists.

#![allow(dead_code, unused_imports, unused_variables, unused_mut)]

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::store::Store;
use crate::{App, Shared, auth, store};

/// Where Starbase and its releases live (Cargo.toml's `repository`: a fork changes it there).
const HOME: &str = env!("CARGO_PKG_REPOSITORY");
/// This server's own version.
const OWN: &str = env!("CARGO_PKG_VERSION");
/// The longest answer read (bytes) and the longest wait for it.
const MOST: u64 = 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(10);
const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const UNREADABLE: &str = "The setting for new versions can't be read, so nothing was changed.";

type Kept = Map<String, Value>;
type Version = [u32; 3];

// ---------------------------------------------------------------- versions

/// "0.6.0" as numbers: exactly three parts of one to six digits.
fn version(s: &str) -> Option<Version> {
    let parts = s.split('.').map(|p| if (1..=6).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None });
    parts.collect::<Option<Vec<u32>>>()?.try_into().ok()
}

/// A release's tag: "v" and a [`version`]. The world map's and the models' releases are none.
fn tag(s: &str) -> Option<Version> {
    None
}

fn text([a, b, c]: Version) -> String {
    format!("{a}.{b}.{c}")
}

// ---------------------------------------------------------------- asking GitHub

/// What came of one request.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Latest(Version),
    /// Any answer that isn't a release of ours: refused, too many requests, a redirect, nonsense.
    Unusable,
    /// No answer at all.
    Unreached,
}

/// How the server reaches GitHub; the tests put a server of their own in its place.
pub(crate) struct GitHub {
    base: String,
    agent: ureq::Agent,
}

impl GitHub {
    pub(crate) fn real() -> GitHub {
        GitHub { base: "https://api.github.com".into(), agent: agent(true, PATIENCE) }
    }

    /// A server on this computer that answers without https.
    #[cfg(test)]
    pub(crate) fn fake(base: &str, patience: Duration) -> GitHub {
        GitHub { base: base.into(), agent: agent(false, patience) }
    }

    /// The latest release. It leaves out drafts and pre-releases.
    fn latest(&self) -> Answer {
        Answer::Unreached
    }
}

/// Not the client of the other downloads: those send Starbase's version and follow redirects.
fn agent(https_only: bool, patience: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .https_only(https_only)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(patience))
            .user_agent("Starbase")
            .tls_config(tls)
            .build(),
    )
}

// ---------------------------------------------------------------- what is kept

fn path(store: &Store) -> PathBuf {
    store.meta().join("updates.json")
}

/// What is kept: empty when there is no file yet, `None` when it can't be read (damaged, not
/// allowed, or the storage folder isn't there).
fn read(store: &Store) -> Option<Kept> {
    Some(Kept::new())
}

/// Seconds since 1970, below the year 30000 (so nothing worked out from it overflows).
fn sound_time(v: &Value) -> bool {
    v.as_i64().is_some_and(|secs| (0..=900_000_000_000).contains(&secs))
}

/// Under the store lock. Not `save_json`: that makes every kept photo list start again.
fn save(store: &Store, kept: Kept) -> Result<(), String> {
    store.save_json_unrelated(&path(store), &Value::Object(kept)).map_err(|e| format!("The setting for new versions couldn't be saved: {e}"))
}

fn on(kept: &Kept) -> Option<bool> {
    kept.get("on").and_then(Value::as_bool)
}

fn time(kept: &Kept, key: &str) -> Option<i64> {
    kept.get(key).and_then(Value::as_i64)
}

fn kept_version(kept: &Kept, key: &str) -> Option<Version> {
    kept.get(key).and_then(Value::as_str).and_then(version)
}

/// Whether the day's request is to be made now. A last time in the future (the clock was set back)
/// counts as now, once: asking writes the right time.
fn due(kept: &Kept, now: i64) -> bool {
    let Some(asked) = time(kept, "asked") else { return on(kept) == Some(true) };
    let next = time(kept, "next").unwrap_or(asked + DAY).min(asked + DAY + HOUR);
    on(kept) == Some(true) && (asked > now || now >= next)
}

/// At most one request a minute for the whole server, whoever asks for it.
fn asked_just_now(kept: &Kept, now: i64) -> bool {
    time(kept, "asked").is_some_and(|asked| (0..MINUTE).contains(&(now - asked)))
}

/// Before the request. The part of an hour keeps servers from all asking at the same moment.
fn note_asking(kept: &mut Kept, now: i64) {
    kept.insert("next".into(), json!(now));
}

/// Whether the wait for the owner's question has yet to begin (or began in the future).
fn unseen(kept: &Kept, now: i64) -> bool {
    on(kept).is_none() && time(kept, "seen").is_none_or(|seen| seen > now)
}

// ---------------------------------------------------------------- the work

fn tick(app: &App, now: i64) {}

pub(crate) fn route(app: &Shared, m: &str, what: &str, body: &Value, now: i64) -> Result<Value, (u16, String)> {
    Ok(view(None, OWN, now))
}

fn view(kept: Option<&Kept>, own: &str, now: i64) -> Value {
    json!({})
}

#[cfg(test)]
#[path = "updatecheck_tests.rs"]
mod tests;

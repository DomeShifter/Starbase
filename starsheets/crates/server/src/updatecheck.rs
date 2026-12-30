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
    s.strip_prefix('v').and_then(version)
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
        let repo = HOME.trim_start_matches("https://github.com/");
        let mut resp = match self.agent.get(format!("{}/repos/{repo}/releases/latest", self.base)).call() {
            Ok(r) => r,
            Err(ureq::Error::Protocol(_)) => return Answer::Unusable,
            Err(_) => return Answer::Unreached,
        };
        if resp.status().as_u16() != 200 {
            return Answer::Unusable;
        }
        let body = resp.body_mut().with_config().limit(MOST).read_to_vec().unwrap_or_default();
        let said: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        said["tag_name"].as_str().and_then(tag).map_or(Answer::Unusable, Answer::Latest)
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
    let kept = match std::fs::read(path(store)) {
        Ok(bytes) => serde_json::from_slice::<Kept>(&bytes).ok()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && store.meta().is_dir() => Kept::new(),
        Err(_) => return None,
    };
    let sound = kept.get("on").is_none_or(Value::is_boolean) && ["seen", "asked", "next"].iter().all(|k| kept.get(*k).is_none_or(sound_time));
    sound.then_some(kept)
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
    kept.insert("asked".into(), json!(now));
    kept.insert("next".into(), json!(now + DAY + i64::from(rand::random::<u32>()) % HOUR));
    kept.remove("answer");
}

/// Whether the wait for the owner's question has yet to begin (or began in the future).
fn unseen(kept: &Kept, now: i64) -> bool {
    on(kept).is_none() && time(kept, "seen").is_none_or(|seen| seen > now)
}

// ---------------------------------------------------------------- the work

/// The request itself, already noted ([`note_asking`]), then what came of it. The latest good
/// version stays when there is no good answer.
fn ask(app: &App) {
    let answer = app.github.latest();
    let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut kept) = read(&app.store) else { return };
    let how = match answer {
        Answer::Latest(v) => {
            kept.insert("latest".into(), json!(text(v)));
            "ok"
        }
        Answer::Unusable => "unusable",
        Answer::Unreached => "unreached",
    };
    kept.insert("answer".into(), json!(how));
    if let Err(e) = save(&app.store, kept) {
        eprintln!("{e}");
    }
}

/// Once a minute: starts the wait for the question once there is an account, and makes the day's
/// request when it is due.
fn tick(app: &App, now: i64) {
    if !app.auth || !read(&app.store).is_some_and(|k| unseen(&k, now) || due(&k, now)) {
        return;
    }
    let asking = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut kept) = read(&app.store) else { return };
        let asking = due(&kept, now);
        if asking {
            note_asking(&mut kept, now);
        } else if unseen(&kept, now) && auth::load_to_change(&app.store).is_ok_and(|people| !people.is_empty()) {
            kept.insert("seen".into(), json!(now));
        } else {
            return;
        }
        // Not saved: not asked, or a full disk would mean a request a minute.
        save(&app.store, kept).is_ok() && asking
    };
    if asking {
        ask(app);
    }
}

/// [`tick`] for as long as the server runs, off the async threads.
pub(crate) async fn schedule(app: Shared) {
    let mut minute = tokio::time::interval(Duration::from_secs(60));
    loop {
        minute.tick().await;
        let app = app.clone();
        let _ = crate::lockstat::spawn_blocking(move || tick(&app, store::now() as i64)).await;
    }
}

// ---------------------------------------------------------------- the owner's route

/// `/api/updates` for the owner (dispatch.rs lets nobody else in): GET says how it stands; POST
/// {on} answers the question or turns the switch; POST away {version} puts that version away; POST
/// look asks now, also while it is off (the press is the consent). Each answers how it stands then.
pub(crate) fn route(app: &Shared, m: &str, what: &str, body: &Value, now: i64) -> Result<Value, (u16, String)> {
    if m == "POST" {
        match what {
            "away" => put_away(app, body)?,
            "look" => look_now(app, now)?,
            _ => turn(app, body, now)?,
        }
    }
    Ok(view(read(&app.store).as_ref(), OWN, now))
}

/// How it stands, for a server of version `own`:
/// `ask`: show the question. `newer`: the version that is out, and its page. `tell`: say so in Drive
/// (on, and not put away). `answer`: how the last request went; null while it is on its
/// way (a minute at most: the server may have stopped meanwhile) or when there was none.
fn view(kept: Option<&Kept>, own: &str, now: i64) -> Value {
    let none = Kept::new();
    let k = kept.unwrap_or(&none);
    let newer = kept_version(k, "latest").filter(|latest| version(own).is_some_and(|own| *latest > own));
    let lost = time(k, "asked").is_some() && !asked_just_now(k, now);
    json!({
        "version": own,
        "readable": kept.is_some(),
        "on": on(k),
        "ask": on(k).is_none() && time(k, "seen").is_some_and(|seen| now - seen >= DAY),
        "asked": time(k, "asked"),
        "answer": k.get("answer").and_then(Value::as_str).or(lost.then_some("unreached")),
        "newer": newer.map(|v| json!({ "version": text(v), "page": format!("{HOME}/releases/tag/v{}", text(v)) })),
        // Only that very version: "everything up to it" would let one false release hide all real ones.
        "tell": on(k) == Some(true) && newer.is_some() && newer != kept_version(k, "away"),
    })
}

fn turn(app: &Shared, body: &Value, now: i64) -> Result<(), (u16, String)> {
    let to = body["on"].as_bool().ok_or_else(|| (400u16, "Expected on: true or false.".to_string()))?;
    let asking = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut kept = read(&app.store).ok_or_else(|| (500u16, UNREADABLE.to_string()))?;
        if on(&kept) == Some(to) {
            return Ok(());
        }
        kept.insert("on".into(), json!(to));
        let asking = to && !asked_just_now(&kept, now);
        if asking {
            note_asking(&mut kept, now);
        }
        save(&app.store, kept).map_err(|e| (500u16, e))?;
        asking
    };
    if asking {
        let app = app.clone();
        // The owner doesn't wait for GitHub. No thread: asked again tomorrow.
        let _ = std::thread::Builder::new().name("new-version".into()).spawn(move || ask(&app));
    }
    Ok(())
}

fn put_away(app: &App, body: &Value) -> Result<(), (u16, String)> {
    let away = body["version"].as_str().and_then(version).ok_or_else(|| (400u16, "Which version?".to_string()))?;
    let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
    let mut kept = read(&app.store).ok_or_else(|| (500u16, UNREADABLE.to_string()))?;
    // Another one came out since the page was drawn: that one is still told.
    if kept_version(&kept, "latest") != Some(away) || kept_version(&kept, "away") == Some(away) {
        return Ok(());
    }
    kept.insert("away".into(), json!(text(away)));
    save(&app.store, kept).map_err(|e| (500, e))
}

fn look_now(app: &App, now: i64) -> Result<(), (u16, String)> {
    {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut kept = read(&app.store).ok_or_else(|| (500u16, UNREADABLE.to_string()))?;
        if asked_just_now(&kept, now) {
            return Ok(());
        }
        note_asking(&mut kept, now);
        save(&app.store, kept).map_err(|e| (500u16, e))?;
    }
    ask(app);
    Ok(())
}

#[cfg(test)]
#[path = "updatecheck_tests.rs"]
mod tests;

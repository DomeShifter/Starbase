//! The Locked folder in Photos (docs/photos-api.md, "Locked").
//!
//! A person can move pictures they own into Locked. A locked picture is hidden by the server from
//! every listing, album, place, memory, search, Drive list, share and public link (the one choke
//! point is `sharing::Access`, which leaves it out for everybody, the owner included). Only the
//! owner sees it, in Locked, after typing their password again; the unlock lasts 5 minutes after
//! the last use of Locked. Nothing is encrypted on disk: this hides, it does not protect against
//! someone with access to the server's files.
//!
//! TODO: when two-step sign-in exists, ask for the code here too.
//!
//! - `GET /api/photos/locked`: `{"unlocked": false}`, or when unlocked
//!   `{"unlocked": true, "photos": [...], "waiting"}` (401 if not signed in).
//! - `POST /api/photos/locked/unlock` `{"password"}`: `{"unlocked": true, "minutes": 5}`; a wrong
//!   password is refused (401) and counts against the sign-in limits.
//! - `POST /api/photos/locked/lock`: relock now.
//! - `POST /api/photos/locked/add` `{"files": [ids]}`: move in (my own pictures; no unlock needed).
//! - `POST /api/photos/locked/remove` `{"files": [ids]}`: move out (needs the unlock).
//! - `GET /api/photos/locked/ids`: just the ids (needs the unlock), for the Info panel.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::Response;
use serde_json::{Map, Value, json};

use super::routes::{mark_stars, photo_json, stars_of};
use crate::store::{Store, failed_reads};
use crate::{Shared, auth, blocking, error, guard, send_json, sharing};

/// How long Locked stays open after it was last used.
pub const IDLE: Duration = Duration::from_secs(300);

/// Who has Locked open, per server folder and username: every store has its own accounts.
static OPEN: LazyLock<Mutex<HashMap<(PathBuf, String), Instant>>> = LazyLock::new(Mutex::default);

pub fn file(store: &Store) -> std::path::PathBuf {
    store.meta().join("locked.json")
}

/// What the person is told while nobody can tell which pictures are locked.
pub(crate) const UNKNOWN_NOW: &str = "Pictures can't be shown right now: Starbase couldn't read which ones are locked. Try again in a moment.";

/// The server folders whose list couldn't be read at the last look ([`all`]).
static UNKNOWN: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

/// Locked file id -> its owner (username; `removed:<username>` once that account is gone). Nothing
/// is locked only when the file is MISSING. One that can't be read or is damaged is an error, never
/// an empty list: it counts as a failed read (what is worked out meanwhile is used once, never
/// kept), and this request writes nothing over it (store/failed_reads.rs).
pub fn all(store: &Store) -> std::io::Result<HashMap<String, String>> {
    let path = file(store);
    let got = failed_reads::of_locks(|| crate::spaces::try_json_strict(store, &path).and_then(|m| entries(&m)));
    let mut unknown = UNKNOWN.lock().unwrap_or_else(|e| e.into_inner());
    match &got {
        Ok(_) => {
            if unknown.remove(&store.root) {
                // Lists kept from before it could be read again lack every picture: none is used again.
                sharing::bump_access_gen(&store.root);
                crate::listcache::changed();
            }
        }
        Err(e) => {
            failed_reads::note(&path);
            if unknown.insert(store.root.clone()) {
                eprintln!("{} can't be read ({e}): no picture is shown until it can.", path.display());
            }
        }
    }
    got
}

fn entries(m: &Map<String, Value>) -> std::io::Result<HashMap<String, String>> {
    let read = match m.get("files") {
        None if m.is_empty() => Some(HashMap::new()),
        Some(Value::Object(files)) => files.iter().map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect(),
        _ => None,
    };
    read.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "the list of locked pictures is damaged"))
}

/// Whether the file at `path` can be in Locked at all: only pictures and videos go in. While the
/// list can't be read, these are the files nobody is shown.
pub fn lockable(path: &str) -> bool {
    super::media_of(path).is_some()
}

fn unavailable() -> Response<Body> {
    error(503, UNKNOWN_NOW)
}

/// A request to Photos; closing Locked needs no list and always works.
fn needs_the_list(path: &str) -> bool {
    (path == "/api/photos" || path.starts_with("/api/photos/")) && path != "/api/photos/locked/lock"
}

/// Before a request to Photos is answered: 503 while the list still can't be read. A list kept
/// meanwhile is empty and must not be given as "no pictures".
pub(crate) async fn closed(app: &Shared, path: &str) -> Option<Response<Body>> {
    if !needs_the_list(path) || !UNKNOWN.lock().unwrap_or_else(|e| e.into_inner()).contains(&app.store.root) {
        return None;
    }
    let app = app.clone();
    let read = crate::lockstat::spawn_blocking(move || all(&app.store).is_ok()).await.unwrap_or(false);
    (!read).then(unavailable)
}

/// The answer to a look at Photos: 503 when the list couldn't be read at some point while it was
/// worked out, since pictures may be left out of it. (A change that was made keeps its own answer.)
pub(crate) fn checked(store: &Store, looks: bool, path: &str, request: &crate::lockstat::Acc, out: Response<Body>) -> Response<Body> {
    if looks && needs_the_list(path) && request.had_failed_read(&file(store)) { unavailable() } else { out }
}

fn save(store: &Store, m: &HashMap<String, String>) -> std::io::Result<()> {
    store.save_json(&file(store), &json!({ "files": m }))
}

/// Whether the file `id`, at `path`, is in anyone's Locked, or may be (the list can't be read).
pub fn may_be_locked(store: &Store, id: &str, path: &str) -> bool {
    all(store).map_or_else(|_| lockable(path), |m| m.contains_key(id))
}

/// Whether `user` has Locked open right now; `touch` restarts the idle time.
pub fn is_open(store: &Store, user: &str, touch: bool) -> bool {
    let key = (store.root.clone(), user.to_string());
    let mut o = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    match o.get(&key) {
        Some(t) if t.elapsed() < IDLE => {
            if touch {
                o.insert(key, Instant::now());
            }
            true
        }
        Some(_) => {
            o.remove(&key);
            false
        }
        None => false,
    }
}

fn set_open(store: &Store, user: &str, on: bool) {
    let key = (store.root.clone(), user.to_string());
    let mut o = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if on {
        o.insert(key, Instant::now());
    } else {
        o.remove(&key);
    }
}

/// `user`'s account was removed: Locked is closed, and their pictures in it stay hidden from
/// everybody but are no username's any more, so a later account of that name has none of them.
pub fn release(store: &Store, user: &str) -> std::io::Result<()> {
    set_open(store, user, false);
    let mut all = crate::spaces::try_json_strict(store, &file(store))?;
    let Some(Value::Object(files)) = all.get_mut("files") else { return Ok(()) };
    let mut changed = false;
    for owner in files.values_mut().filter(|o| *o == user) {
        *owner = json!(super::removed::nobody(user));
        changed = true;
    }
    if changed { store.save_json(&file(store), &Value::Object(all)) } else { Ok(()) }
}

/// The locked ids that stay out of `user`'s view: all of them, except the user's own while Locked is open.
/// None: not known now, so everything [`lockable`] stays out.
pub fn hidden_for(store: &Store, user: Option<&str>, with_mine: bool) -> Option<HashSet<String>> {
    let open = with_mine && user.is_some_and(|u| is_open(store, u, true));
    let all = all(store).ok()?;
    Some(all.into_iter().filter(|(_, owner)| !(open && Some(owner.as_str()) == user)).map(|(id, _)| id).collect())
}

fn mine(store: &Store, me: &str) -> std::io::Result<Vec<String>> {
    Ok(all(store)?.into_iter().filter(|(_, owner)| owner == me).map(|(id, _)| id).collect())
}

fn ids_of(b: &Value) -> Vec<String> {
    b["files"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).take(20_000).collect()).unwrap_or_default()
}

pub async fn route(app: &Shared, m: &str, p: &[String], me: Option<auth::User>, ip: Option<IpAddr>, body: &[u8]) -> Option<Response<Body>> {
    if p.len() < 2 || p[0] != "photos" || p[1] != "locked" || p.len() > 3 {
        return None;
    }
    let Some(me) = me else { return Some(error(401, "Locked needs a signed-in account.")) };
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let act = p.get(2).map(String::as_str);
    Some(match (m, act) {
        ("GET", None) => list(app, me).await,
        ("GET", Some("ids")) => {
            if !is_open(&app.store, &me.username, true) {
                return Some(error(403, "Locked is closed: type your password."));
            }
            match blocking(app, move |a| mine(&a.store, &me.username)).await {
                Some(Ok(mine)) => send_json(&json!({ "ids": mine }), 200),
                Some(Err(_)) => unavailable(),
                None => error(500, "server error"),
            }
        }
        ("POST", Some("unlock")) => unlock(app, me, ip, &b).await,
        ("POST", Some("lock")) => {
            set_open(&app.store, &me.username, false);
            send_json(&json!({ "unlocked": false }), 200)
        }
        ("POST", Some("add")) => change(app, me, &b, true).await,
        ("POST", Some("remove")) => change(app, me, &b, false).await,
        _ => error(404, "not found"),
    })
}

async fn unlock(app: &Shared, me: auth::User, ip: Option<IpAddr>, b: &Value) -> Response<Body> {
    let password = b["password"].as_str().unwrap_or_default().to_string();
    let user_key = format!("login-user:{}", me.username.to_lowercase());
    if !guard::LIMITS.can(&user_key, guard::LOGIN_USER) || !guard::LIMITS.take(&guard::ip_key("login", ip), guard::LOGIN_IP) {
        return crate::too_many();
    }
    let name = me.username.clone();
    // Card 518: "nobody can tell" is not a wrong password, and no try is counted for it.
    let Some(Ok(hash)) = blocking(app, move |a| auth::password_now(&a.store, &name)).await else { return crate::unread(crate::NO_RECORDS) };
    let Some(right) = crate::slow(move || auth::verify(&password, hash.as_deref())).await else { return crate::unread(crate::NO_RECORDS) };
    if !right {
        guard::LIMITS.take(&user_key, guard::LOGIN_USER);
        return crate::wrong(401, "That password isn't right.").await;
    }
    set_open(&app.store, &me.username, true);
    send_json(&json!({ "unlocked": true, "minutes": IDLE.as_secs() / 60 }), 200)
}

async fn change(app: &Shared, me: auth::User, b: &Value, into: bool) -> Response<Body> {
    if !into && !is_open(&app.store, &me.username, true) {
        return error(403, "Locked is closed: type your password.");
    }
    let ids = ids_of(b);
    let r = blocking(app, move |a| -> Result<usize, Response<Body>> {
        let mut m = all(&a.store).map_err(|_| unavailable())?;
        let mut n = 0;
        if into {
            let acc = sharing::Access::new(&a.store, a.auth, Some(&me));
            for id in ids {
                let ok = acc.file_paths.get(&id).is_some_and(|p| lockable(p)) && acc.file_role(&id) >= sharing::Role::Owner && !m.contains_key(&id);
                if ok {
                    m.insert(id, me.username.clone());
                    n += 1;
                }
            }
        } else {
            for id in ids {
                if m.get(&id) == Some(&me.username) {
                    m.remove(&id);
                    n += 1;
                }
            }
        }
        save(&a.store, &m).map_err(|e| error(if failed_reads::is_not_saved(&e) { 503 } else { 500 }, &e.to_string()))?;
        Ok(n)
    })
    .await;
    match r {
        Some(Ok(n)) => send_json(&json!({ "changed": n }), 200),
        Some(Err(e)) => e,
        None => error(500, "server error"),
    }
}

async fn list(app: &Shared, me: auth::User) -> Response<Body> {
    if !is_open(&app.store, &me.username, true) {
        return send_json(&json!({ "unlocked": false }), 200);
    }
    let stars = stars_of(app, Some(&me)).await;
    let vis = match blocking(app, move |a| -> std::io::Result<Vec<_>> {
        #[cfg(test)]
        super::albums::die_if_asked(&a.store);
        let acc = sharing::Access::with_locked(&a.store, a.auth, Some(&me));
        Ok(mine(&a.store, &me.username)?.iter().filter_map(|id| super::albums::seen(a, &acc, id)).collect())
    })
    .await
    {
        Some(Ok(vis)) => vis,
        Some(Err(_)) => return unavailable(),
        None => return error(500, "server error"),
    };
    let app = app.clone();
    // Card 364 slice 4c-1: a failed index read is 503, never an empty Locked folder.
    let (rows, waiting) = match super::albums::rows_reply(crate::lockstat::spawn_blocking(move || super::albums::rows_of(&app, vis)).await) {
        Ok(got) => got,
        Err(e) => return e,
    };
    let mut photos: Vec<Value> = rows.iter().map(|(id, r, g)| photo_json(r, id, *g)).collect();
    mark_stars(&mut photos, &stars);
    send_json(&json!({ "unlocked": true, "photos": photos, "waiting": waiting }), 200)
}

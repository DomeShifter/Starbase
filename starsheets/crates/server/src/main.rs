//! StarSheets server: stores spreadsheets as ordinary .xlsx files in a folder tree (STORE) and,
//! with SITE set, serves the web app too. Replaces server/files.py with the same API and the
//! same files on disk (see docs/server.md), as the base for live editing.
//!
//! Settings (environment): STORE (folder, default /data), KEEP (most earlier versions kept per file, 100; store.rs thin), PORT (8080),
//! LOCATION (how people are told where files are kept), STARBASE_AUTH (off = no login),
//! STARBASE_PASSWORD, SITE (a built StarSheets site to serve), the security settings in
//! guard.rs (STARBASE_PUBLIC_URL, STARBASE_ALLOWED_HOSTS, STARBASE_TRUSTED_PROXY,
//! STARBASE_SECURE_COOKIE), single sign-on's STARBASE_OIDC_* (oidc.rs, docs/oidc.md) and the
//! photo index's STARBASE_PHOTOS_WORKERS, STARBASE_PHOTOS_RESCAN and STARBASE_PHOTOS_CACHE (photos/).

// Request handlers return a ready HTTP response as their error (axum's usual way); boxing it to
// make the error smaller would only add an allocation on the error path.
#![allow(clippy::result_large_err)]

#[cfg(test)]
mod access_sweep_tests;
mod activity;
#[cfg(test)]
mod activity_tests;
mod audiotags;
mod auth;
mod avatar;
mod backup;
#[cfg(test)]
mod bin_roles_tests;
#[cfg(test)]
mod binpurge_route_tests;
mod changesource;
mod commenting;
mod compress;
mod contentsearch;
mod devices;
mod docx_comments;
mod drive_activity;
#[cfg(test)]
mod drive_activity_tests;
#[cfg(test)]
mod drive_comment_role_tests;
mod drives;
#[cfg(test)]
mod drives_bin_tests;
#[cfg(test)]
mod drives_moves_tests;
#[cfg(test)]
mod drives_preview_tests;
#[cfg(test)]
mod drives_recent_tests;
#[cfg(test)]
mod drives_sweep_tests;
#[cfg(test)]
mod drives_tests;
mod findpath;
#[cfg(test)]
mod folder_leak_tests;
mod folderlive;
mod grammar;
mod guard;
mod hidepath;
#[cfg(test)]
mod home_start_tests;
mod imports;
mod kanbanbin;
mod linkpreview;
mod listcache;
mod live;
#[cfg(test)]
mod live_drives_tests;
mod lockstat;
#[cfg(test)]
mod lockstat_route_tests;
mod log;
mod members;
mod mounts;
mod newfile;
#[cfg(test)]
mod noapp_literal_tests;
mod notes;
mod oidc;
mod photos;
mod place;
mod playable;
mod preview;
mod publicdeck;
mod publiclink;
#[cfg(test)]
mod role_first_tests;
mod routes;
#[cfg(test)]
mod routes_tests;
mod sharenotices;
mod sharing;
mod spaces;
mod store;
mod storemove;
#[cfg(test)]
mod storemove_tests;
mod summary;
#[cfg(test)]
mod testapp;
#[cfg(test)]
mod testapp_tests;
mod thumbs;
mod twostep;
#[cfg(test)]
mod user_once_socket_tests;
#[cfg(test)]
mod user_once_tests;
#[cfg(test)]
mod watcher_leak_tests;
mod words;
mod zipdl;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, Response, header};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};

use store::{Bad, Reply, Store};

/// The biggest file that can be sent (uploads, saves); live.rs uses it for its messages too.
const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// The biggest body of any other request (sign-in, sharing, settings: all small JSON).
const SMALL_BYTES: u64 = 1024 * 1024;
/// How long reading a request's body may take (a slow upload of a big file gets longer).
const SMALL_WAIT: Duration = Duration::from_secs(30);
const BIG_WAIT: Duration = Duration::from_secs(600);
/// Big bodies read at once (each can be MAX_BYTES in memory); more wait their turn.
static BIG_AT_ONCE: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| tokio::sync::Semaphore::new(3));
/// Password hashes worked out at once (Argon2 is slow and uses memory on purpose).
static ARGON_AT_ONCE: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| tokio::sync::Semaphore::new(4));
/// The wait after a wrong password or code, to slow down guessing.
#[cfg(not(test))]
const WRONG_WAIT: Duration = Duration::from_millis(1500);
#[cfg(test)]
const WRONG_WAIT: Duration = Duration::from_millis(10);
/// The session cookie over plain HTTP (a home network), and over HTTPS: the `__Host-` prefix
/// means only this exact site can set it (not a sibling or parent domain). Over HTTPS the plain
/// name isn't read at all (guard::drop_plain_cookies), so a session from before the prefix
/// means signing in once more.
const COOKIE: &str = "starsheets_session";
const HOST_COOKIE: &str = "__Host-starsheets_session";
/// Linking an account that has no password needs a single sign-on sign-in this recent.
const LINK_FRESH_SECS: f64 = 600.0;

struct App {
    store: Store,
    /// The folder the server was given (STORE); files are kept in a folder inside it that the
    /// owner can choose (`.starsheets-root` in here, see storage()).
    base: PathBuf,
    /// The store lock: one process-wide lock (store::LOCK), so a Bin copy can finish on its own thread.
    lock: &'static lockstat::TimedMutex,
    location: String,
    auth: bool,
    site: Option<PathBuf>,
    rooms: live::Rooms,
    /// Which files import from which source (built from meta/imports.json at start).
    imports: imports::ImportIndex,
    /// Single sign-on through the owner's identity provider (STARBASE_OIDC_ISSUER set).
    oidc: Option<Arc<oidc::Oidc>>,
    /// Card 380: a test App's own temporary folder, deleted when the App goes (after Drop below
    /// has stopped its Photos service; fields drop after `drop()`, this one last). Errors on the
    /// way out are ignored (a file still open on Windows). The shipped server has no such field.
    /// Never read: it is kept only so that dropping it deletes the folder.
    #[cfg(test)]
    #[allow(dead_code)]
    tmp: Option<tempfile::TempDir>,
}

/// Card 185: an App that goes away takes its Photos service (threads, file watcher) with it.
impl Drop for App {
    fn drop(&mut self) {
        photos::release(&self.store.root);
    }
}

type Shared = Arc<App>;

fn env(name: &str, default: &str) -> String {
    setting(name).unwrap_or_else(|| default.to_string())
}

/// A setting from the environment. Every `STARBASE_*` setting may also be given by its
/// older name, `STARSHEETS_*`; when both are set the new name wins.
pub(crate) fn setting(name: &str) -> Option<String> {
    setting_from(name, |k| std::env::var(k).ok())
}

fn setting_from(name: &str, get: impl Fn(&str) -> Option<String>) -> Option<String> {
    match name.strip_prefix("STARBASE_").or_else(|| name.strip_prefix("STARSHEETS_")) {
        Some(rest) => get(&format!("STARBASE_{rest}")).or_else(|| get(&format!("STARSHEETS_{rest}"))),
        None => get(name),
    }
}

// ---------------------------------------------------------------- responses

/// JSON text with every non-ASCII character escaped, so it can go in an HTTP header
/// (what Python's json.dumps does by default).
fn json_ascii(s: &str) -> String {
    let mut out = String::new();
    for c in serde_json::to_string(s).unwrap_or_default().chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut buf = [0u16; 2];
            for u in c.encode_utf16(&mut buf) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

fn send_json(v: &Value, code: u16) -> Response<Body> {
    send_json_bytes(serde_json::to_vec(v).unwrap_or_default(), code)
}

/// JSON already written out (e.g. with kept text put in as it is).
fn send_json_bytes(body: impl Into<axum::body::Bytes>, code: u16) -> Response<Body> {
    Response::builder()
        .status(code)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(body.into()))
        .unwrap()
}

fn error(code: u16, msg: &str) -> Response<Body> {
    send_json(&json!({"error": msg}), code)
}

fn reply(r: Result<Reply, Bad>) -> Response<Body> {
    match r {
        Ok(Reply::Json(v, code)) => send_json(&v, code),
        Ok(Reply::List(list, code)) => send_json_bytes(list.to_bytes(), code),
        Ok(Reply::File { data, name, version, folder, modified }) => {
            let mut b = Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .header(header::CACHE_CONTROL, "no-store")
                .header("X-File-Name", json_ascii(&name))
                .header("X-Folder", json_ascii(&folder))
                .header("X-Modified", modified.to_string());
            if !version.is_empty() {
                b = b.header(header::ETAG, version);
            }
            // The apps read files with fetch(); a browser sent here directly saves the file
            // rather than showing it.
            b.header(header::CONTENT_DISPOSITION, "attachment").body(Body::from(data)).unwrap()
        }
        Err(e) => error(e.code, &e.msg),
    }
}

// ---------------------------------------------------------------- sign-in

/// The browser session's token. A request that carries a desktop app's device token
/// (`Authorization: Bearer sbd_…`) is signed in by that alone: its cookies aren't read, so a token
/// can never be mixed with someone's browser session. Other Authorization headers (a proxy's own
/// Basic password, which browsers resend by themselves) don't change anything.
fn cookie_token(headers: &HeaderMap) -> Option<String> {
    if guard::device_token(headers).is_some() {
        return None;
    }
    named_cookie(headers, HOST_COOKIE).or_else(|| named_cookie(headers, COOKIE))
}

/// Who is asking (`None`: not signed in, or sign-in is off): a browser session, or a desktop
/// app's device token (devices.rs), with exactly the same rights.
fn current_user(app: &App, headers: &HeaderMap) -> Option<auth::User> {
    if !app.auth {
        return None;
    }
    #[cfg(test)]
    resolves::bump(headers);
    if let Some(token) = guard::device_token(headers) {
        let username = devices::user_of(&app.store, &token)?;
        return auth::users(&app.store).into_iter().find(|u| u.username == username);
    }
    cookie_token(headers).and_then(|t| auth::session_user(&app.store, &t))
}

/// Card 334 slice 2: who is asking, worked out ONCE per request by `handle` (hide_paths_in) and
/// carried in the request's extensions, so the routes behind it don't each read the session and
/// account again. Only the server puts it there (a client can't send an extension). A request
/// that reaches a route without it (not under `/api/`, sign-in off) is worked out afresh by
/// `me_of`, never given a default person.
#[derive(Clone)]
pub(crate) struct Me(pub(crate) Option<auth::User>);

/// The person `handle` worked out for this request, or (when it didn't) worked out now.
pub(crate) fn me_of(app: &App, ext: &axum::http::Extensions, headers: &HeaderMap) -> Option<auth::User> {
    match ext.get::<Me>() {
        Some(Me(u)) => u.clone(),
        None => current_user(app, headers),
    }
}

/// Test-only count of how often `current_user` ran, per session cookie or device token (each
/// test signs in its own people, so parallel tests never share a key).
#[cfg(test)]
pub(crate) mod resolves {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};

    use axum::http::{HeaderMap, header};

    static COUNT: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Default::default);

    fn key(headers: &HeaderMap) -> String {
        let auth = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("");
        let cookie = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("");
        format!("{auth}|{cookie}")
    }

    pub(crate) fn bump(headers: &HeaderMap) {
        *COUNT.lock().unwrap_or_else(|e| e.into_inner()).entry(key(headers)).or_default() += 1;
    }

    /// How often a request carrying this cookie (and no Authorization header) was resolved.
    pub(crate) fn of_cookie(cookie: &str) -> usize {
        COUNT.lock().unwrap_or_else(|e| e.into_inner()).get(&format!("|{cookie}")).copied().unwrap_or(0)
    }
}

/// The request's person (`me`, worked out once) only when they asked through a browser session,
/// never a device token: approving a new device needs the person themselves, in their browser.
fn browser_only(me: Option<auth::User>, headers: &HeaderMap) -> Option<auth::User> {
    if guard::device_token(headers).is_some() { None } else { me }
}

/// The answer to a request that needs sign-in. `renew`: the session was made through single
/// sign-on and has ended, so the app renews it at the provider without asking (docs/oidc.md)
/// rather than showing the sign-in box.
fn please_sign_in(app: &App, headers: &HeaderMap) -> Response<Body> {
    let renew = app.oidc.is_some() && cookie_token(headers).is_some_and(|t| auth::session_renewable(&app.store, &t));
    send_json(&json!({ "error": "please sign in", "renew": renew }), 401)
}

/// What the request says about who sent it: their address (for the try limits) and whether
/// it came over HTTPS (the sign-in cookie is then Secure). See guard.rs.
#[derive(Clone, Copy, Debug, Default)]
struct Ask {
    ip: Option<IpAddr>,
    secure: bool,
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn session_cookie(value: &str, max_age: u64, secure: bool) -> String {
    if secure {
        format!("{HOST_COOKIE}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict; Secure")
    } else {
        format!("{COOKIE}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict")
    }
}

/// The Set-Cookie lines for a session (the first is the session itself): over HTTPS the old
/// name is cleared too; signing out (`value` empty) clears both names.
fn session_cookies(value: &str, max_age: u64, secure: bool) -> Vec<String> {
    let mut v = vec![session_cookie(value, max_age, secure)];
    if secure {
        v.push(session_cookie("", 0, false));
    } else if value.is_empty() {
        v.push(session_cookie("", 0, true));
    }
    v
}

/// A JSON answer that sets cookies.
fn json_with_cookies(body: Value, cookies: &[String]) -> Response<Body> {
    let mut b = Response::builder().status(200).header(header::CONTENT_TYPE, "application/json").header(header::CACHE_CONTROL, "no-store");
    for c in cookies {
        b = b.header(header::SET_COOKIE, c);
    }
    b.body(Body::from(serde_json::to_vec(&body).unwrap_or_default())).unwrap()
}

fn cookie_reply(value: &str, max_age: u64, body: Value, secure: bool) -> Response<Body> {
    json_with_cookies(body, &session_cookies(value, max_age, secure))
}

/// Sends the browser on to `location` (single sign-on), setting `cookies`.
fn see_other(location: &str, cookies: &[String]) -> Response<Body> {
    // Built without a fallible builder: an address a header can't hold (only visible ASCII can)
    // goes to "/" instead of panicking (safe_next already refuses such addresses).
    let mut r = Response::new(Body::empty());
    *r.status_mut() = axum::http::StatusCode::SEE_OTHER;
    let h = r.headers_mut();
    h.insert(header::LOCATION, header::HeaderValue::from_str(location).unwrap_or(header::HeaderValue::from_static("/")));
    h.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    for c in cookies {
        if let Ok(v) = header::HeaderValue::from_str(c) {
            h.append(header::SET_COOKIE, v);
        }
    }
    r
}

/// The cookie that ties a sign-in at the identity provider to this browser. SameSite=Lax: the
/// provider sends the browser back from its own site, and a Strict cookie wouldn't come along.
/// Over HTTPS it has the `__Host-` prefix, so a sibling subdomain can't plant its own (which
/// would sign this browser in as someone else).
fn oidc_cookie(value: &str, max_age: u64, secure: bool) -> String {
    if secure {
        format!("{}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax; Secure", oidc::HOST_COOKIE)
    } else {
        format!("{}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax", oidc::COOKIE)
    }
}

fn named_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookies = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).collect::<Vec<_>>().join(";");
    cookies.split(';').find_map(|part| {
        let (n, value) = part.trim().split_once('=')?;
        (n == name && !value.is_empty()).then(|| value.to_string())
    })
}

/// Card 187: requests use the file ids kept in memory, so files put in or taken out by hand (over
/// the network share) are found by a walk every few minutes (`STARBASE_REWALK_SECS`, default 180,
/// 0 = never). The walk and its checks run WITHOUT the store lock and at idle disk priority; only
/// a merge no write overtook is applied under it ([`store::Store::rewalk_unlocked`], card 344).
fn rewalk_in_background(app: Shared) {
    let secs = std::env::var("STARBASE_REWALK_SECS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(180);
    if secs == 0 {
        return;
    }
    let _ = std::thread::Builder::new().name("rewalk".into()).spawn(move || {
        // Idle I/O class for this thread only (ioprio_set, IOPRIO_WHO_PROCESS with tid 0 = me).
        // SAFETY: a plain syscall with integer arguments; failure only leaves the default priority.
        unsafe {
            libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(secs));
            // Card 344 S1: the walk and every disk check run without the store lock; under it
            // only "did the ids change meanwhile?" and, if something changed, the saves.
            match app.store.rewalk_unlocked(app.lock) {
                Ok(true) => {
                    // After the lock is let go (the merge's saves are on disk by then): a list
                    // built in that instant is only as old as the hand change it missed.
                    listcache::changed();
                    // Files added, moved or gone by hand: the kept Look-alikes answers too.
                    photos::lookalike_cache::changed(&app.store.root);
                }
                Ok(false) => {}
                Err(e) => eprintln!("background walk: {e}"),
            }
        }
    });
}

/// Runs account work (Argon2 is slow) off the async threads, under the store lock. The caller's
/// file:line goes with the take, so the lock log names who held it (card 312 S2b). Nothing runs
/// until the answer is awaited, as with the `async fn` this was.
#[track_caller]
fn blocking<T: Send + 'static, F: FnOnce(&App) -> T + Send + 'static>(
    app: &Shared,
    f: F,
) -> impl std::future::Future<Output = Option<T>> + use<T, F> {
    let app = app.clone();
    let at = std::panic::Location::caller();
    async move {
        crate::lockstat::spawn_blocking(move || {
            let _g = app.lock.lock_at(at).unwrap_or_else(|e| e.into_inner());
            f(&app)
        })
        .await
        .ok()
    }
}

/// Runs password hashing or checking (Argon2: slow on purpose) off the async threads and NOT
/// under the store lock, a few at a time, so sign-in tries can't hold up everyone's files.
pub(crate) async fn slow<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let _turn = ARGON_AT_ONCE.acquire().await.ok()?;
    crate::lockstat::spawn_blocking(f).await.ok()
}

pub(crate) fn too_many() -> Response<Body> {
    error(429, "Too many tries. Wait a few minutes, then try again.")
}

fn session_reply(app: &App, user: &auth::User, secure: bool) -> Response<Body> {
    match auth::new_session(&app.store, &user.username) {
        Ok(t) => cookie_reply(&t, auth::SESSION_DAYS * 86400, json!({ "ok": true, "user": user.json() }), secure),
        Err(_) => error(500, "storage error"),
    }
}

fn field(body: &Value, key: &str) -> String {
    body.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn opt_field(body: &Value, key: &str) -> Option<String> {
    body.get(key).and_then(Value::as_str).map(str::to_string)
}

/// Waits a moment after a wrong password or code (slows down guessing), then says so.
pub(crate) async fn wrong(code: u16, why: &str) -> Response<Body> {
    tokio::time::sleep(WRONG_WAIT).await;
    error(code, why)
}

/// /api/info, /api/setup, /api/signup, /api/login, /api/logout, /api/me and /api/users; `None` for other paths.
/// Password hashes are made and checked outside the store lock (slow()); sign-in, sign-up and
/// setup tries are limited per address and per username (guard.rs).
#[allow(clippy::too_many_arguments, reason = "card 334: the request's person, worked out once, passed in")]
async fn accounts(
    app: &Shared,
    me: Option<auth::User>,
    m: &str,
    p: &[String],
    q: &HashMap<String, String>,
    headers: &HeaderMap,
    body: &[u8],
    ask: Ask,
) -> Option<Response<Body>> {
    use guard::{LIMITS, ip_key};
    let path: Vec<&str> = p.iter().map(String::as_str).collect();
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    // Card 334 slice 2: worked out once for the request by `handle` (handle_inner passes it).
    let signed = !app.auth || me.is_some();
    let on = app.auth;
    let secure = ask.secure;
    Some(match (path.as_slice(), m) {
        (["library-folders"], "POST") => {
            let Some(user) = me else { return Some(error(401, "Sign in first.")) };
            let (Some(files), Some(folder)) = (json.get("my_files"), json["folder"].as_str()) else {
                return Some(error(400, "Choose a folder in My files."));
            };
            let Ok(mount) = serde_json::from_value::<Option<String>>(files.clone()) else {
                return Some(error(400, "Choose a location in My files."));
            };
            let folder = folder.to_string();
            blocking(app, move |a| match mounts::browse(&a.store, &user, mount.as_deref(), &folder) {
                Ok(folders) => send_json(&json!(folders), 200),
                Err(why) if why.kind() == std::io::ErrorKind::InvalidInput => error(400, &why.to_string()),
                Err(_) => error(403, "This folder cannot be browsed."),
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        // A person's own picture (avatar.rs): anyone signed in sees anyone's, and each person
        // sets or removes only their own (there is no route that names someone else's).
        (["avatar", ..], _) => {
            let Some(user) = me else { return Some(please_sign_in(app, headers)) };
            let (of, many) = (path.get(1).map(|s| (*s).to_owned()), path.len() > 2);
            // The picture is made first, outside the store's lock (it can take a moment).
            let made = if m == "POST" && of.is_none() {
                let (crop, body) = (avatar::Crop::from_query(q), body.to_vec());
                match crate::lockstat::spawn_blocking(move || avatar::make(&body, crop)).await {
                    Ok(Ok(jpeg)) => Some(jpeg),
                    Ok(Err(why)) => return Some(error(400, &why)),
                    Err(_) => return Some(error(500, "server error")),
                }
            } else {
                None
            };
            let m = m.to_string();
            blocking(app, move |app| {
                let store = &app.store;
                match (m.as_str(), of, made) {
                    _ if many => error(404, "not found"),
                    ("POST", None, Some(jpeg)) => match avatar::keep(store, &user.username, &jpeg) {
                        Ok(()) => send_json(&json!({ "ok": true }), 200),
                        Err(why) => error(500, &why),
                    },
                    ("DELETE", None, _) => {
                        avatar::remove(store, &user.username);
                        send_json(&json!({ "ok": true }), 200)
                    }
                    ("GET", Some(of), _) => {
                        if !auth::users(store).iter().any(|u| u.username == of) {
                            return error(404, "No such person.");
                        }
                        let b =
                            Response::builder().header(header::CACHE_CONTROL, "private, no-cache").header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
                        let made = match avatar::get(store, &of) {
                            Some(jpeg) => b.status(200).header(header::CONTENT_TYPE, "image/jpeg").body(Body::from(jpeg)),
                            None => b.status(204).body(Body::empty()),
                        };
                        made.unwrap_or_else(|_| error(500, "server error"))
                    }
                    _ => error(405, "method not allowed"),
                }
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        (["words", ..], _) => {
            // Needs an account: the list belongs to the signed-in person.
            let Some(user) = me else { return Some(please_sign_in(app, headers)) };
            let (rest, user, word, list) =
                (path[1..].join("/"), user.username, field(&json, "word"), json.get("words").and_then(Value::as_array).cloned());
            let m = m.to_string();
            let r = blocking(app, move |app| -> Result<Value, (u16, String)> {
                let store = &app.store;
                match (rest.as_str(), m.as_str()) {
                    ("", "GET") => Ok(json!({ "words": words::list(store, &user) })),
                    ("", "POST") => words::add(store, &user, &word).map(|w| json!({ "words": w })).map_err(|e| (400, e)),
                    ("import", "POST") => {
                        let list: Vec<String> = list
                            .ok_or((400, "Send {\"words\": [...]}.".to_string()))?
                            .iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect();
                        words::import(store, &user, &list).map(|(w, added)| json!({ "words": w, "added": added })).map_err(|e| (400, e))
                    }
                    (w, "DELETE") if !w.is_empty() && w != "import" => {
                        words::remove(store, &user, w).map(|w| json!({ "words": w })).map_err(|e| (400, e))
                    }
                    _ => Err((405, "method not allowed".to_string())),
                }
            })
            .await;
            match r {
                Some(Ok(v)) => send_json(&v, 200),
                Some(Err((code, why))) => error(code, &why),
                None => error(500, "server error"),
            }
        }
        (["library-paths", ..], "GET" | "POST" | "PATCH" | "DELETE") => {
            // Each account lists its own Drive and Photos folders and controls them itself. My files
            // is always there and never listed; a list holds only added folders (card 170).
            let Some(user) = me else { return Some(error(401, "Sign in first.")) };
            let mode = (path.get(1) == Some(&"photos-mode")).then(|| json["mode"].as_str().and_then(mounts::PhotosMode::parse));
            let (kind, id) = (path.get(1).and_then(|k| mounts::Kind::parse(k)), path.get(2).map(|id| id.to_string()));
            let m = m.to_string();
            let (folder, label) = (json["path"].as_str().map(str::to_string), json["label"].as_str().map(str::to_string));
            let remove_inside = json["remove_inside"].as_bool().unwrap_or(false);
            let check = json["check"].as_bool().unwrap_or(false);
            let (restore_id, at) = (json["id"].as_str().map(str::to_string), json["at"].as_u64().map(|n| n as usize));
            blocking(app, move |a| {
                let store = &a.store;
                let listed = |user: &auth::User| -> Result<Value, std::io::Error> {
                    let one = |kind| -> Result<Value, std::io::Error> {
                        Ok(json!(mounts::library_paths(store, user, kind)?
                            .into_iter()
                            .map(|(entry, root)| json!({"id": entry.id, "path": entry.path, "label": entry.label, "available": matches!(root, mounts::Root::Available(_))}))
                            .collect::<Vec<_>>()))
                    };
                    Ok(json!({
                        "drive": one(mounts::Kind::Drive)?,
                        "photos": one(mounts::Kind::Photos)?,
                        "photos_mode": mounts::photos_mode(store, user).name(),
                        "photos_only": one(mounts::Kind::PhotosOnly)?,
                    }))
                };
                let done = match (m.as_str(), kind, id, mode) {
                    ("GET", None, None, None) => return listed(&user).map_or_else(|e| error(403, &e.to_string()), |v| send_json(&v, 200)),
                    ("POST", None, None, Some(mode)) => mode
                        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Send {\"mode\": \"all\"} or {\"mode\": \"only\"}."))
                        .and_then(|mode| mounts::set_photos_mode(store, &user, mode))
                        .map(|_| None),
                    // Card 170: `"check": true` runs the same rules without saving (the picker asks on every pick).
                    ("POST", Some(kind), check_id, None) if check => folder
                        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Send {\"path\": …}."))
                        .and_then(|f| mounts::check_only(store, &user, kind, check_id.as_deref(), &f))
                        .map(|_| None),
                    ("POST", Some(kind), None, None) => folder
                        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Send {\"path\": ...}."))
                        .and_then(|f| {
                            let label = label.as_deref().unwrap_or("");
                            mounts::add_path_with_options(store, &user, kind, mounts::Add { path: &f, label, remove_inside, id: restore_id.as_deref(), at })
                        })
                        .map(Some),
                    ("PATCH" | "POST", Some(kind), Some(id), None) => {
                        mounts::update_path_with_options(store, &user, kind, &id, folder.as_deref(), label.as_deref(), remove_inside).map(Some)
                    }
                    ("DELETE", Some(kind), Some(id), None) => mounts::remove_path(store, &user, kind, &id).map(|_| None),
                    _ => return error(404, "not found"),
                };
                match done {
                    Ok(changed) => {
                        // Photos follow the list: new folders are scanned, removed ones are only hidden.
                        if !check && (mode.is_some() || kind.is_some_and(mounts::Kind::photos))
                            && let Some(service) = photos::service(store)
                        {
                            service.request_scan(&user.username, true, true);
                        }
                        listed(&user).map_or_else(
                            |e| error(500, &e.to_string()),
                            |mut v| {
                                if let Some(changed) = changed {
                                    v["entry"] = json!(changed.entry);
                                    v["removed"] = json!(changed.removed.iter().map(|(at, e)| json!({"id": e.id, "path": e.path, "label": e.label, "at": at})).collect::<Vec<_>>());
                                }
                                send_json(&v, 200)
                            },
                        )
                    }
                    Err(why) => match (why.kind(), mounts::refusal(&why)) {
                        (std::io::ErrorKind::AlreadyExists, Some(r)) => send_json(
                            &json!({"error": why.to_string(), "would_remove": r.would_remove.iter().map(|e| json!({"id": e.id, "path": e.path, "label": e.label})).collect::<Vec<_>>()}),
                            409,
                        ),
                        (std::io::ErrorKind::InvalidInput, Some(r)) => send_json(&json!({"error": why.to_string(), "inside": r.inside}), 400),
                        (std::io::ErrorKind::InvalidInput, None) => error(400, &why.to_string()),
                        (std::io::ErrorKind::NotFound, _) => error(404, &why.to_string()),
                        (std::io::ErrorKind::PermissionDenied, _) => error(403, &why.to_string()),
                        _ => error(500, "server error"),
                    },
                }
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        (["server-folders", ..], "GET" | "POST" | "DELETE") => {
            // Card 116: the owner gives the folders the server was given (bind mounts at
            // <account>/starbase-mounts/<name>) to their accounts. `notice`: anyone's own one-time note.
            let Some(user) = me else { return Some(error(401, "Sign in first.")) };
            let notice = path.get(1) == Some(&"notice");
            if !notice && !user.owner {
                return Some(error(403, "Only the owner of this server can give out server folders."));
            }
            let m = m.to_string();
            let folder = json["path"].as_str().map(str::to_string);
            let access = json["access"].as_str().unwrap_or("change").to_string();
            // Card 116 step 3: one folder can go to several accounts ("to" / "from" an account).
            let to = json["to"].as_str().map(str::to_string);
            let from = json["from"].as_str().map(str::to_string);
            blocking(app, move |a| {
                let store = &a.store;
                let listed = || send_json(&json!({"folders": mounts::server_folders(store)}), 200);
                let done = match (m.as_str(), notice, folder) {
                    ("GET", true, _) => return send_json(&json!({"folders": mounts::notices(store, &user.username)}), 200),
                    ("DELETE", true, _) => mounts::clear_notices(store, &user.username).map(|_| ()),
                    ("GET", false, _) => return listed(),
                    ("POST", false, Some(f)) => mounts::give_folder(store, &f, &access, &user.username, to.as_deref()).map(|_| ()),
                    ("DELETE", false, Some(f)) => mounts::take_folder(store, &f, from.as_deref()),
                    _ => return error(400, "Send {\"path\": ...}."),
                };
                match done {
                    Ok(()) if notice => send_json(&json!({"folders": []}), 200),
                    Ok(()) => listed(),
                    Err(why) => match why.kind() {
                        std::io::ErrorKind::InvalidInput => error(400, &why.to_string()),
                        std::io::ErrorKind::NotFound => error(404, "That isn't one of the server's folders."),
                        _ => error(500, "server error"),
                    },
                }
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        // Card 312 S5b: what the home screen needs to open Photos (whose space, the library roots),
        // the same fields /api/files gives (`start_fields`) without the file tree, so Photos starts
        // before the full list is there. Same sign-in as /api/files; no accounts: no fields, as there.
        (["home-start"], "GET") => {
            let Some(user) = me else {
                return Some(if on { please_sign_in(app, headers) } else { send_json(&json!({}), 200) });
            };
            blocking(app, move |a| send_json(&Value::Object(start_fields(&a.store, &user)), 200)).await.unwrap_or_else(|| error(500, "server error"))
        }
        (["library-roots"], "GET" | "PUT") => {
            let Some(user) = me else { return Some(error(401, "Sign in first.")) };
            let update = if m == "PUT" {
                let parsed = json.get("my_files").zip(json.get("photos")).and_then(|(files, photos)| {
                    Some((
                        serde_json::from_value::<Option<String>>(files.clone()).ok()?,
                        serde_json::from_value::<Option<mounts::PhotosChoice>>(photos.clone()).ok()?,
                    ))
                });
                let Some(parsed) = parsed else { return Some(error(400, "Choose both My files and Photos.")) };
                Some(parsed)
            } else {
                None
            };
            blocking(app, move |a| {
                if let Some((files, photos)) = update {
                    if let Err(why) = mounts::set_roots(&a.store, &user, files.as_deref(), photos) {
                        let status = if why.kind() == std::io::ErrorKind::InvalidInput { 400 } else { 500 };
                        return error(status, &why.to_string());
                    }
                    if let Some(service) = photos::service(&a.store) {
                        service.request_scan(&user.username, true, true);
                    }
                }
                send_json(&mounts::settings(&a.store, &user), 200)
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        (["info"], "GET") => {
            let setup = on && !auth::any_users(&app.store);
            let s = auth::signup(&app.store);
            let sso = app.oidc.as_ref().filter(|_| on).map(|o| {
                let linked = me.as_ref().is_some_and(|u| auth::is_linked(&app.store, &u.username));
                let password = me.as_ref().is_some_and(|u| auth::has_password(&app.store, &u.username));
                // A session made through single sign-on that has ended: the app renews it at the
                // provider without asking.
                let renew = me.is_none() && cookie_token(headers).is_some_and(|t| auth::session_renewable(&app.store, &t));
                // Signed in through single sign-on just now, with the provider asking who it was
                // (an account with no password may then link another sign-in).
                let fresh = cookie_token(headers)
                    .and_then(|t| auth::fresh_sso_session_made(&app.store, &t))
                    .is_some_and(|made| store::now() - made < LINK_FRESH_SECS);
                // Seconds until this session (made through single sign-on) ends: the app renews it
                // at the provider shortly before, at a quiet moment, so nothing is interrupted.
                let expires_in = cookie_token(headers).and_then(|t| auth::sso_session_expires(&app.store, &t)).map(|e| (e - store::now()).max(0.0).floor());
                json!({ "label": o.cfg.label, "only": o.cfg.only, "owner_group": o.cfg.owner_group.is_some(), "linked": linked, "password": password, "renew": renew, "fresh": fresh, "expires_in": expires_in })
            });
            let only = app.oidc.as_ref().is_some_and(|o| o.cfg.only);
            let signup = on && !setup && s.on && !only;
            send_json(
                &json!({ "location": app.location, "auth": on, "signed_in": !on || me.is_some(), "setup": setup, "signup": signup, "signup_code": signup && !s.code.is_empty(), "user": me.as_ref().map(|u| u.json()), "two_step": me.as_ref().is_some_and(|u| twostep::is_on(&app.store, &u.username)), "appearance": me.as_ref().and_then(|u| spaces::appearance(&app.store, u)), "settings": me.as_ref().and_then(|u| spaces::settings(&app.store, u).ok()), "sso": sso }),
                200,
            )
        }
        (["setup"], "POST") => {
            if !on {
                return Some(error(400, "Sign-in is off on this server."));
            }
            if !LIMITS.take(&ip_key("setup", ask.ip), guard::SETUP_IP) {
                return Some(too_many());
            }
            let (username, name, password, code) = (field(&json, "username"), field(&json, "name"), field(&json, "password"), field(&json, "code"));
            let (u2, n2) = (username.clone(), name.clone());
            let r = blocking(app, move |app| {
                if auth::any_users(&app.store) {
                    return Err((400, "This server already has an owner. Sign in instead.".to_string()));
                }
                if !same(code.trim().as_bytes(), auth::setup_code(&app.store).as_bytes()) {
                    return Err((401, "That setup code isn't right.".to_string()));
                }
                auth::check_new(&app.store, &u2, &n2).map_err(|e| (400, e))
            })
            .await;
            match r {
                Some(Ok(())) => {}
                Some(Err((401, why))) => return Some(wrong(401, &why).await),
                Some(Err((code, why))) => return Some(error(code, &why)),
                None => return Some(error(500, "server error")),
            }
            let hash = match slow(move || auth::hash_new(&password)).await {
                Some(Ok(h)) => h,
                Some(Err(why)) => return Some(error(400, &why)),
                None => return Some(error(500, "server error")),
            };
            let r = blocking(app, move |app| {
                if auth::any_users(&app.store) {
                    return Err((400, "This server already has an owner. Sign in instead.".to_string()));
                }
                let user = auth::add_hashed(&app.store, &username, &name, hash).map_err(|e| (400, e))?;
                let _ = std::fs::remove_file(app.store.meta().join("setup-code"));
                // Files already in the folder become the new owner's.
                spaces::migrate(&app.store).map_err(|e| (500, e.to_string()))?;
                Ok(session_reply(app, &user, secure))
            })
            .await;
            match r {
                Some(Ok(resp)) => resp,
                Some(Err((code, why))) => error(code, &why),
                None => error(500, "server error"),
            }
        }
        (["signup"], "POST") => {
            if !on {
                return Some(error(400, "Sign-in is off on this server."));
            }
            if app.oidc.as_ref().is_some_and(|o| o.cfg.only) {
                return Some(error(403, "This server signs people in through single sign-on only."));
            }
            if !LIMITS.take(&ip_key("signup", ask.ip), guard::SIGNUP_IP) {
                return Some(too_many());
            }
            let (username, name, password, code) = (field(&json, "username"), field(&json, "name"), field(&json, "password"), field(&json, "code"));
            let (u2, n2) = (username.clone(), name.clone());
            let r = blocking(app, move |app| {
                auth::signup_allowed(&app.store, &code)?;
                auth::check_new(&app.store, &u2, &n2).map_err(|e| (400, e))
            })
            .await;
            match r {
                Some(Ok(())) => {}
                Some(Err((401, why))) => return Some(wrong(401, &why).await),
                Some(Err((code, why))) => return Some(error(code, &why)),
                None => return Some(error(500, "server error")),
            }
            let hash = match slow(move || auth::hash_new(&password)).await {
                Some(Ok(h)) => h,
                Some(Err(why)) => return Some(error(400, &why)),
                None => return Some(error(500, "server error")),
            };
            let r = blocking(app, move |app| {
                // Sign-up could have been turned off meanwhile.
                auth::signup(&app.store).on.then_some(()).ok_or((403, "This server doesn't let people make their own account.".to_string()))?;
                let user = auth::add_hashed(&app.store, &username, &name, hash).map_err(|e| (400, e))?;
                let _ = spaces::ensure_space(&app.store, &user.username);
                Ok(session_reply(app, &user, secure))
            })
            .await;
            match r {
                Some(Ok(resp)) => resp,
                Some(Err((code, why))) => error(code, &why),
                None => error(500, "server error"),
            }
        }
        (["link-preview", "settings"], "GET" | "POST") => {
            // Anyone signed in may read it (the card asks); only the owner changes it.
            let posting = m == "POST";
            if (on && me.is_none()) || (posting && on && me.as_ref().is_none_or(|u| !u.owner)) {
                return Some(error(403, "Only the owner can do that."));
            }
            let want = json.get("on").and_then(Value::as_bool).unwrap_or(false);
            let r =
                blocking(app, move |app| if posting { auth::set_link_preview(&app.store, want) } else { Ok(auth::link_preview(&app.store)) }).await;
            match r {
                Some(Ok(on)) => send_json(&json!({ "on": on }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        (["link-preview"] | ["link-preview", "image"], "GET") => {
            if on && me.is_none() {
                return Some(error(401, "Sign in first."));
            }
            let url = q.get("url").cloned().unwrap_or_default();
            if url.len() > 2048 {
                return Some(error(400, "That address is too long."));
            }
            let enabled = blocking(app, |app| auth::link_preview(&app.store)).await.unwrap_or(false);
            if path.len() == 2 {
                let kind = q.get("kind").cloned().unwrap_or_default();
                let got = if enabled { crate::lockstat::spawn_blocking(move || linkpreview::image(&url, &kind)).await.ok().flatten() } else { None };
                return Some(match got {
                    Some(b) => Response::builder()
                        .status(200)
                        .header(header::CONTENT_TYPE, "image/png")
                        .header(header::CACHE_CONTROL, "private, max-age=86400")
                        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                        .body(Body::from(b))
                        .unwrap(),
                    None => error(404, "no picture"),
                });
            }
            if !enabled {
                return Some(send_json(&json!({ "state": "off" }), 200));
            }
            let who = me.as_ref().map_or_else(|| ip_key("link-preview", ask.ip), |u| format!("link-preview:{}", u.username));
            if !LIMITS.take(&who, guard::LINK_PREVIEW_USER) {
                return Some(send_json(&json!({ "state": "busy" }), 200));
            }
            let v = crate::lockstat::spawn_blocking(move || linkpreview::preview(&url)).await.unwrap_or_else(|_| json!({ "state": "none" }));
            send_json(&v, 200)
        }
        // The hourly Bin clean-up (card 148 step 0), owner only: GET its state (`paused` after a
        // clock jump, `now` = server time), POST resumes it. Settings > Storage shows these in a later step.
        (["bin-purge"], "GET" | "POST") => {
            if me.as_ref().is_none_or(|u| !u.owner) {
                return Some(error(403, "Only the owner can do that."));
            }
            let posting = m == "POST";
            let r = blocking(app, move |app| {
                let st = if posting { app.store.resume_purge().map(|()| app.store.purge_status()) } else { Ok(app.store.purge_status()) };
                // The server's own time, shown next to Resume (a clock still wrong is visible).
                st.map(|mut st| {
                    st.insert("now".into(), json!(store::now() as i64));
                    st
                })
            })
            .await;
            match r {
                Some(Ok(st)) => send_json(&Value::Object(st), 200),
                Some(Err(e)) => error(500, &e.to_string()),
                None => error(500, "server error"),
            }
        }
        (["signup", "settings"], "GET" | "POST") => {
            if me.as_ref().is_none_or(|u| !u.owner) {
                return Some(error(403, "Only the owner can do that."));
            }
            let posting = m == "POST";
            let r = blocking(app, move |app| {
                if posting {
                    auth::set_signup(&app.store, json.get("on").and_then(Value::as_bool).unwrap_or(false), &field(&json, "code"))
                } else {
                    Ok(auth::signup(&app.store))
                }
            })
            .await;
            match r {
                Some(Ok(s)) => send_json(&json!({ "on": s.on, "code": s.code }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        (["login"], "POST") => {
            if !on {
                return Some(send_json(&json!({ "ok": true }), 200));
            }
            let (username, password) = (field(&json, "username"), field(&json, "password"));
            let user_key = format!("login-user:{}", username.trim().to_lowercase());
            // Every try counts for the address; only wrong ones for the username.
            if !LIMITS.can(&user_key, guard::LOGIN_USER) || !LIMITS.take(&ip_key("login", ask.ip), guard::LOGIN_IP) {
                return Some(too_many());
            }
            let found = blocking(app, move |app| auth::login_hash(&app.store, &username)).await.flatten();
            let (hash, user) = found.map_or((None, None), |(u, h)| (Some(h), Some(u)));
            let right = slow(move || auth::verify(&password, hash.as_deref())).await.unwrap_or(false);
            // STARBASE_OIDC_ONLY: passwords only for owners (a way in when the provider is down).
            // A right password for anyone else gets exactly the answer a wrong one gets, so the
            // sign-in box can't be used to check passwords.
            let only = app.oidc.as_ref().is_some_and(|o| o.cfg.only);
            let code = field(&json, "code");
            match user.filter(|u| right && (u.owner || !only)) {
                Some(user) => {
                    // Two-step sign-in: a right password is not enough. No code yet is not a wrong
                    // try (the sign-in box then asks for it); a wrong code counts like a wrong password.
                    let who = user.username.clone();
                    if blocking(app, move |app| twostep::is_on(&app.store, &who)).await.unwrap_or(false) {
                        if code.trim().is_empty() {
                            return Some(send_json(
                                &json!({ "error": "Enter the 6-digit code from your authenticator app (or a backup code).", "two_step": true }),
                                401,
                            ));
                        }
                        let who = user.username.clone();
                        if !blocking(app, move |app| twostep::check(&app.store, &who, &code)).await.unwrap_or(false) {
                            LIMITS.take(&user_key, guard::LOGIN_USER);
                            return Some(wrong(401, "That code isn't right.").await);
                        }
                    }
                    blocking(app, move |app| session_reply(app, &user, secure)).await.unwrap_or_else(|| error(500, "server error"))
                }
                None => {
                    LIMITS.take(&user_key, guard::LOGIN_USER);
                    let why = if only {
                        "That username or password isn't right. This server signs people in through single sign-on: use the button above."
                    } else {
                        "That username or password isn't right."
                    };
                    wrong(401, why).await
                }
            }
        }
        (["logout"], "POST") => {
            let mut answer = json!({ "ok": true });
            if let Some(t) = cookie_token(headers) {
                let id_token = blocking(app, move |app| {
                    let id_token = auth::session_id_token(&app.store, &t);
                    auth::end_session(&app.store, &t);
                    id_token
                })
                .await
                .flatten();
                // Signed in through single sign-on: sign out at the provider too, when it can.
                if let (Some(id_token), Some(o)) = (id_token, app.oidc.clone())
                    && let Ok(Some(url)) = crate::lockstat::spawn_blocking(move || o.logout_url(&id_token)).await
                {
                    answer["logout_url"] = json!(url);
                }
            }
            cookie_reply("", 0, answer, secure)
        }
        (["me", "2fa", what], "POST") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            let user_key = format!("login-user:{}", me.username);
            let code = field(&json, "code");
            let who = me.username.clone();
            match *what {
                "start" => match blocking(app, move |app| twostep::start(&app.store, &who, "Starbase")).await {
                    Some(Ok(s)) => send_json(&json!({ "ok": true, "secret": s.secret, "uri": s.uri, "qr": s.qr }), 200),
                    Some(Err(why)) => error(400, &why),
                    None => error(500, "server error"),
                },
                "on" | "off" => {
                    if !LIMITS.can(&user_key, guard::LOGIN_USER) {
                        return Some(too_many());
                    }
                    let on = *what == "on";
                    let r = blocking(app, move |app| {
                        if on {
                            return twostep::turn_on(&app.store, &who, &code).map(Some);
                        }
                        if !twostep::check(&app.store, &who, &code) {
                            return Err("That code isn't right.".to_string());
                        }
                        twostep::turn_off(&app.store, &who).map(|_| None)
                    })
                    .await;
                    match r {
                        Some(Ok(codes)) => send_json(&json!({ "ok": true, "backup_codes": codes }), 200),
                        Some(Err(why)) => {
                            LIMITS.take(&user_key, guard::LOGIN_USER);
                            wrong(400, &why).await
                        }
                        None => error(500, "server error"),
                    }
                }
                _ => error(404, "No such thing."),
            }
        }
        (["users", "2fa"], "DELETE") => {
            if me.as_ref().is_none_or(|u| !u.owner) {
                return Some(error(403, "Only the owner can do that."));
            }
            let who = q.get("username").cloned().unwrap_or_default();
            match blocking(app, move |app| twostep::turn_off(&app.store, &who)).await {
                Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        (["oidc", ..], _) => sso(app, me, &path, m, q, headers, &json, ask).await,
        (["devices", ..], _) => device_api(app, me, &path, m, q, headers, &json, ask).await,
        // Settings that follow the account (card 142 slice 1). Only the signed-in person's own:
        // no route names anyone else, and the server owner has no way to read others'.
        (["me", "settings"], "GET") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            match blocking(app, move |app| spaces::settings(&app.store, &me)).await {
                Some(Ok(all)) => send_json(&json!({ "settings": all, "now": spaces::now_millis() }), 200),
                Some(Err(why)) => error(503, why.message()),
                None => error(500, "server error"),
            }
        }
        (["me", "settings"], "POST") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            if body.len() > starbase_design::settings::MAX_POST_BYTES {
                return Some(error(413, "Too many settings in one save."));
            }
            // The one place that stops a tab left open from saving one person's choices into
            // another person's account: a save stamped for someone else writes nothing.
            if let Some(owner) = json.get("for").and_then(Value::as_str)
                && owner != me.username
            {
                return Some(error(409, "signed in as someone else"));
            }
            let Some(changes) = json.get("changes").cloned() else {
                return Some(error(400, "Send {\"changes\": {\"name\": {\"v\": value}}}."));
            };
            let now = spaces::now_millis();
            match blocking(app, move |app| spaces::change_settings(&app.store, &me, &changes, now)).await {
                Some(Ok(all)) => send_json(&json!({ "settings": all, "now": now }), 200),
                Some(Err(why @ spaces::SettingsError::Refused(_))) => error(400, why.message()),
                Some(Err(why)) => error(503, why.message()),
                None => error(500, "server error"),
            }
        }
        (["me", "appearance"], "POST") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            let word = json.get("scheme").and_then(Value::as_str).unwrap_or("").to_string();
            match blocking(app, move |app| spaces::set_appearance(&app.store, &me, &word)).await {
                Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "Could not save."),
            }
        }
        (["me"], "POST") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            let mut new_hash = None;
            // A save from older name/colour values (If-Match) is refused: the account was changed on another device.
            if let Some(v) = headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok())
                && (opt_field(&json, "name").is_some() || opt_field(&json, "colour").is_some())
                && v.trim_matches('"') != me.version()
            {
                return Some(send_json(&json!({ "error": "Changed on another device", "user": me.json() }), 409));
            }
            if let Some(new_password) = opt_field(&json, "password") {
                let user_key = format!("login-user:{}", me.username);
                if !LIMITS.can(&user_key, guard::LOGIN_USER) {
                    return Some(too_many());
                }
                let (current, who, token) = (field(&json, "current_password"), me.username.clone(), cookie_token(headers).unwrap_or_default());
                let found = blocking(app, move |app| {
                    let stored = auth::login_hash(&app.store, &who).map(|(_, h)| h).filter(|h| !h.is_empty());
                    let fresh = auth::fresh_sso_session_made(&app.store, &token).is_some_and(|made| store::now() - made < LINK_FRESH_SECS);
                    (stored, fresh)
                })
                .await;
                let Some((stored, fresh)) = found else { return Some(error(500, "server error")) };
                if stored.is_none() {
                    // An account made through single sign-on has no password: setting its first
                    // one needs a fresh sign-in at the provider (as linking another sign-in does),
                    // so a stolen session can't add a password that outlives it.
                    if !fresh {
                        return Some(error(
                            403,
                            "To set a password, first confirm who you are at the sign-in service (Your profile › Confirm who you are), then set it within 10 minutes.",
                        ));
                    }
                } else if !slow(move || auth::verify(&current, stored.as_deref())).await.unwrap_or(false) {
                    LIMITS.take(&user_key, guard::LOGIN_USER);
                    return Some(wrong(400, "Your current password isn't right.").await);
                }
                new_hash = match slow(move || auth::hash_new(&new_password)).await {
                    Some(Ok(h)) => Some(h),
                    Some(Err(why)) => return Some(error(400, &why)),
                    None => return Some(error(500, "server error")),
                };
            }
            let token = cookie_token(headers).unwrap_or_default();
            let r = blocking(app, move |app| {
                let changed_password = new_hash.is_some();
                // A password changed in a session made through single sign-on keeps the link
                // (whoever did it can sign in at the provider); otherwise the link goes, so
                // someone who learned the old password and linked their own sign-in is cut off.
                let via_sso = auth::sso_session_made(&app.store, &token).is_some();
                auth::update_hashed(&app.store, &me.username, opt_field(&json, "name").as_deref(), opt_field(&json, "colour").as_deref(), new_hash)
                    .and_then(|u| {
                        if changed_password {
                            if !via_sso {
                                auth::drop_links(&app.store, &u.username)?;
                            }
                            auth::new_session(&app.store, &u.username).map(|t| (u, Some(t))).map_err(|e| e.to_string())
                        } else {
                            Ok((u, None))
                        }
                    })
            })
            .await;
            match r {
                // A new password signs out everywhere else; this tab gets a new session.
                Some(Ok((u, Some(t)))) => cookie_reply(&t, auth::SESSION_DAYS * 86400, json!({ "ok": true, "user": u.json() }), secure),
                Some(Ok((u, None))) => send_json(&json!({ "ok": true, "user": u.json() }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        (["users"], "GET") => {
            if !signed {
                return Some(please_sign_in(app, headers));
            }
            // The owner also sees whom each account is linked to at the identity provider.
            // The provider by name (STARBASE_OIDC_LABEL, else its host) and what it calls the
            // person (email, else username, as at their last sign-in); the raw ids for a tooltip.
            let owner = me.as_ref().is_some_and(|u| u.owner);
            let (issuer, provider) = app.oidc.as_ref().map(|o| (o.cfg.issuer.clone(), o.cfg.provider.clone())).unwrap_or_default();
            let list = blocking(app, move |app| {
                auth::users(&app.store)
                    .iter()
                    .map(|u| {
                        let mut v = u.json();
                        if owner && let Some(l) = auth::link_of(&app.store, &u.username) {
                            let name = if l.iss == issuer { provider.clone() } else { oidc::host_of(&l.iss) };
                            let known = if l.email.is_empty() { l.username.clone() } else { l.email.clone() };
                            v["sso"] = json!({ "issuer": l.iss, "subject": l.sub, "provider": name, "who": known });
                        }
                        if owner {
                            v["password"] = json!(auth::has_password(&app.store, &u.username));
                            v["two_step"] = json!(twostep::is_on(&app.store, &u.username));
                        }
                        v
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            send_json(&Value::Array(list), 200)
        }
        (["users", "sso"], "DELETE") => {
            if me.as_ref().is_none_or(|u| !u.owner) {
                return Some(error(403, "Only the owner can do that."));
            }
            let who = q.get("username").cloned().unwrap_or_default();
            let only = app.oidc.as_ref().is_some_and(|o| o.cfg.only);
            let r = blocking(app, move |app| {
                let target = auth::users(&app.store).into_iter().find(|u| u.username == who);
                // With STARBASE_OIDC_ONLY only owners may sign in with a password: anyone else
                // unlinked couldn't sign in at all.
                if only && target.as_ref().is_some_and(|u| !u.owner) {
                    return Err(format!(
                        "This server signs people in through single sign-on only, so {who}'s account must stay linked: without the link they couldn't sign in at all."
                    ));
                }
                if target.is_some() && !auth::has_password(&app.store, &who) {
                    return Err(format!(
                        "{who} has no password, so they sign in only through single sign-on: removing the link would lock them out. They can set a password themselves first (your picture › Sign-in and security › Set a password), then the link can go."
                    ));
                }
                auth::unlink(&app.store, &who)
            })
            .await;
            match r {
                Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        (["users"] | ["users", "password"], "POST" | "DELETE") => {
            let Some(me) = me.filter(|u| u.owner) else { return Some(error(403, "Only the owner can do that.")) };
            let (reset, deleting) = (path.len() == 2, m == "DELETE");
            let who = q.get("username").cloned().unwrap_or_default();
            // A new or reset password is hashed first, outside the store lock.
            let hash = if deleting {
                None
            } else {
                let password = field(&json, "password");
                match slow(move || auth::hash_new(&password)).await {
                    Some(Ok(h)) => Some(h),
                    Some(Err(why)) => return Some(error(400, &why)),
                    None => return Some(error(500, "server error")),
                }
            };
            let r = blocking(app, move |app| {
                if deleting {
                    if who == me.username {
                        return Err("You can't remove your own account.".to_string());
                    }
                    if app.store.spaces
                        && auth::clean_username(&who).is_ok_and(|name| name == who)
                        && app.store.full(&mounts::account_mount_dir(&who)).symlink_metadata().is_ok()
                    {
                        return Err("Detach and remove the account mount directory before removing this account.".to_string());
                    }
                    // Shared drives first (card 303 D13): the name is retired before anything else, so a
                    // retired.json that can't be written stops the removal with the account still there.
                    crate::drives::retire_name(&app.store, &who).map_err(|e| e.to_string())?;
                    // Their notebooks come to the server owner first; if that can't finish, the account stays.
                    // Card 303 1b: a later step that fails says the drive memberships are already gone.
                    let after = |e: String| format!("{e} Their shared drive memberships were already removed.");
                    spaces::notes_to_owner(&app.store, &who).map_err(|e| after(e.to_string()))?;
                    auth::remove(&app.store, &who).map_err(after)?;
                    // Their folder goes to the owner as "Removed – <username>"; their shares go.
                    let moved = spaces::retire(&app.store, &who).map_err(|e| e.to_string())?;
                    app.rooms.recheck_access();
                    app.rooms.reread_imports();
                    if let Some(to) = &moved {
                        log::note(&app.store, &format!("account {who:?} removed; their folder is now {to:?}"));
                    }
                    Ok(json!({ "ok": true, "folder": moved }))
                } else if reset {
                    // A password set by the owner removes the person's single sign-on link: they
                    // link again themselves if they want it.
                    let u = auth::update_hashed(&app.store, &field(&json, "username"), None, None, hash)?;
                    auth::drop_links(&app.store, &u.username)?;
                    Ok(u.json())
                } else {
                    let hash = hash.unwrap_or_default();
                    auth::add_hashed(&app.store, &field(&json, "username"), &field(&json, "name"), hash).map(|u| {
                        let _ = spaces::ensure_space(&app.store, &u.username);
                        u.json()
                    })
                }
            })
            .await;
            match r {
                Some(Ok(v)) => send_json(&v, 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------- single sign-on

/// /api/oidc/login, /api/oidc/link, /api/oidc/callback and /api/oidc/unlink (oidc.rs). The
/// browser comes to login and callback itself (links and redirects), so problems are shown by
/// sending it back to StarSheets with `?sso=<what happened>`, which the sign-in box explains.
/// `me`: the request's person, worked out once (card 334 slice 3).
#[allow(clippy::too_many_arguments, reason = "card 334: the request's person, worked out once, passed in")]
async fn sso(
    app: &Shared,
    me: Option<auth::User>,
    path: &[&str],
    m: &str,
    q: &HashMap<String, String>,
    headers: &HeaderMap,
    json: &Value,
    ask: Ask,
) -> Response<Body> {
    use guard::{LIMITS, ip_key};
    let Some(o) = app.oidc.clone().filter(|_| app.auth) else { return error(404, "Single sign-on isn't set up on this server.") };
    let secure = ask.secure || o.cfg.https();
    let who = |next: String| oidc::Start {
        next,
        from: ask.ip.map_or_else(|| "?".to_string(), guard::ip_prefix),
        net: ask.ip.map_or_else(|| "?".to_string(), guard::ip_network),
        ..Default::default()
    };
    let back = |next: &str, what: &str| see_other(&oidc::with_param(next, "sso", what), &[oidc_cookie("", 0, secure)]);
    match (path, m) {
        // ?silent=1: renewing an ended session without asking; ?fresh=1: the provider asks who
        // it is again (oidc.rs, Start).
        (["oidc", "login"], "GET") => {
            let next = q.get("next").and_then(|n| oidc::safe_next(n)).unwrap_or_else(|| o.cfg.base_path());
            if !LIMITS.take(&ip_key("oidc", ask.ip), guard::OIDC_IP) {
                return back(&next, "busy");
            }
            let mut start = who(next.clone());
            start.silent = q.get("silent").is_some_and(|v| v == "1");
            start.fresh = !start.silent && q.get("fresh").is_some_and(|v| v == "1");
            // The session being renewed: this request is a same-site navigation, so its cookie
            // comes along (the provider's redirect back won't bring it).
            start.renew = cookie_token(headers).filter(|_| start.silent);
            let o2 = o.clone();
            match crate::lockstat::spawn_blocking(move || o2.start(start)).await {
                Ok(Ok((url, binding))) => see_other(&url, &[oidc_cookie(&binding, oidc::PENDING_FOR.as_secs(), secure)]),
                Ok(Err(why)) => {
                    eprintln!("Single sign-on: {why}");
                    back(&next, "unreachable")
                }
                Err(_) => back(&next, "failed"),
            }
        }
        // Linking the signed-in account: a POST (so guard.rs's cross-site checks apply) with the
        // account's current password, or, for an account with no password, a fresh sign-in
        // (?fresh=1) through single sign-on in the last LINK_FRESH_SECS. Answers where to send
        // the browser.
        (["oidc", "link"], "POST") => {
            let Some(me) = me else { return please_sign_in(app, headers) };
            let next = json.get("next").and_then(Value::as_str).and_then(oidc::safe_next).unwrap_or_else(|| o.cfg.base_path());
            let user_key = format!("login-user:{}", me.username);
            if !LIMITS.can(&user_key, guard::LOGIN_USER) || !LIMITS.take(&ip_key("oidc", ask.ip), guard::OIDC_IP) {
                return too_many();
            }
            let (name, token) = (me.username.clone(), cookie_token(headers).unwrap_or_default());
            let found = blocking(app, move |app| {
                let hash = auth::login_hash(&app.store, &name).map(|(_, h)| h).filter(|h| !h.is_empty());
                let fresh = auth::fresh_sso_session_made(&app.store, &token).is_some_and(|made| store::now() - made < LINK_FRESH_SECS);
                (hash, fresh)
            })
            .await;
            let Some((hash, fresh)) = found else { return error(500, "server error") };
            match hash {
                Some(h) => {
                    let current = field(json, "current_password");
                    if !slow(move || auth::verify(&current, Some(&h))).await.unwrap_or(false) {
                        LIMITS.take(&user_key, guard::LOGIN_USER);
                        return wrong(400, "Your current password isn't right.").await;
                    }
                }
                None if !fresh => {
                    return error(403, "To link a different sign-in, first confirm who you are at the sign-in service, then link within 10 minutes.");
                }
                None => {}
            }
            let mut start = who(next);
            start.link = Some(me.username);
            let o2 = o.clone();
            match crate::lockstat::spawn_blocking(move || o2.start(start)).await {
                Ok(Ok((url, binding))) => json_with_cookies(json!({ "url": url }), &[oidc_cookie(&binding, oidc::PENDING_FOR.as_secs(), secure)]),
                Ok(Err(why)) => {
                    eprintln!("Single sign-on: {why}");
                    error(502, "The sign-in service couldn't be reached. Try again in a moment.")
                }
                Err(_) => error(500, "server error"),
            }
        }
        (["oidc", "callback"], "GET") => {
            let home = o.cfg.base_path();
            if !LIMITS.take(&ip_key("oidc-back", ask.ip), guard::LOGIN_IP) {
                return back(&home, "busy");
            }
            let state = q.get("state").cloned().unwrap_or_default();
            // Over HTTPS only the __Host- cookie: a sibling site can set the plain one.
            let binding = named_cookie(headers, if secure { oidc::HOST_COOKIE } else { oidc::COOKIE }).unwrap_or_default();
            let Some(pending) = o.take(&state, &binding) else { return back(&home, "expired") };
            // Renewing: the ended session goes, whatever the provider answers (a new one is
            // made if it says yes).
            if let Some(t) = pending.start.renew.clone() {
                blocking(app, move |app| {
                    if auth::session_user(&app.store, &t).is_none() {
                        auth::end_session(&app.store, &t);
                    }
                })
                .await;
            }
            if let Some(e) = q.get("error") {
                // Renewing and the provider needs to ask something (signed out there, say): the
                // sign-in box is shown.
                let what = if pending.start.silent {
                    "renew"
                } else if e == "access_denied" {
                    "denied"
                } else {
                    "failed"
                };
                return back(&pending.start.next, what);
            }
            let code = q.get("code").cloned().unwrap_or_default();
            let o2 = o.clone();
            let found = crate::lockstat::spawn_blocking(move || {
                let r = o2.finish(&pending, &code);
                (r, pending)
            })
            .await;
            let (who, id_token, pending) = match found {
                Ok((Ok((who, id_token)), pending)) => (who, id_token, pending),
                Ok((Err(why), pending)) => {
                    eprintln!("Single sign-on failed: {why}");
                    return back(&pending.start.next, "failed");
                }
                Err(_) => return back(&home, "failed"),
            };
            let (next, link, fresh, renewed) =
                (pending.start.next.clone(), pending.start.link.clone(), pending.start.fresh, pending.start.renew.clone());
            let cfg = o.cfg.clone();
            let r = blocking(app, move |app| {
                let user = oidc::account(&app.store, &cfg, &who, link.as_deref())?;
                let sso = auth::SsoSession { id_token: &id_token, secs: cfg.session_hours * 3600, fresh };
                let token = auth::new_session_with(&app.store, &user.username, Some(sso)).map_err(|_| "failed")?;
                // Renewed before it ended (the app does that at a quiet moment): the new session
                // replaces it.
                if let Some(t) = renewed {
                    auth::end_session(&app.store, &t);
                }
                Ok(token)
            })
            .await;
            match r {
                Some(Ok(token)) => {
                    let mut cookies = vec![oidc_cookie("", 0, secure)];
                    cookies.extend(session_cookies(&token, auth::SESSION_DAYS * 86400, secure));
                    see_other(&next, &cookies)
                }
                Some(Err(what)) => back(&next, what),
                None => back(&next, "failed"),
            }
        }
        (["oidc", "unlink"], "POST") => {
            let Some(me) = me else { return please_sign_in(app, headers) };
            // With STARBASE_OIDC_ONLY only owners may use passwords: anyone else unlinked
            // couldn't sign in at all.
            if o.cfg.only && !me.owner {
                return error(400, "This server signs people in through single sign-on only, so your account must stay linked.");
            }
            match blocking(app, move |app| auth::unlink(&app.store, &me.username)).await {
                Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        _ => error(404, "not found"),
    }
}

// ---------------------------------------------------------------- desktop apps

/// The page a person opens to let a desktop app in (devices.rs).
const CONNECT_PAGE: &str = include_str!("connect.html");

/// The connect page's address as the person's browser reaches this server: STARBASE_PUBLIC_URL
/// when set, else the address the app used. Never with the code in it: the person types the code
/// the app shows, so a link someone else sends can't take them straight to "Allow".
fn connect_url(headers: &HeaderMap, ask: Ask) -> String {
    let base = setting("STARBASE_PUBLIC_URL").map(|u| u.trim().trim_end_matches('/').to_string()).filter(|u| !u.is_empty()).unwrap_or_else(|| {
        let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("localhost");
        format!("{}://{host}", if ask.secure { "https" } else { "http" })
    });
    format!("{base}/api/connect")
}

/// /api/devices…: desktop sign-in (start, poll; the connect page's code and approve) and the
/// list of connected desktop apps (GET, DELETE). `me`: the request's person, worked out once
/// (card 334 slice 3).
#[allow(clippy::too_many_arguments, reason = "card 334: the request's person, worked out once, passed in")]
async fn device_api(
    app: &Shared,
    me: Option<auth::User>,
    path: &[&str],
    m: &str,
    q: &HashMap<String, String>,
    headers: &HeaderMap,
    json: &Value,
    ask: Ask,
) -> Response<Body> {
    use guard::{LIMITS, ip_key};
    if !app.auth {
        return error(400, "Sign-in is off on this server, so there is nothing to connect to: open files without signing in.");
    }
    match (path, m) {
        (["devices", "start"], "POST") => {
            if !LIMITS.take(&ip_key("device", ask.ip), guard::DEVICE_IP) {
                return too_many();
            }
            let from = ask.ip.map_or_else(|| "?".to_string(), guard::ip_prefix);
            match devices::WAITING.start(&field(json, "name"), &from, store::now()) {
                Ok((device_code, user_code)) => send_json(
                    &json!({
                        "device_code": device_code,
                        "user_code": devices::show_code(&user_code),
                        "verify_url": connect_url(headers, ask),
                        "expires_in": devices::CODE_SECS,
                        "interval": devices::INTERVAL,
                    }),
                    200,
                ),
                Err(why) => error(429, why),
            }
        }
        (["devices", "poll"], "POST") => {
            if !LIMITS.take(&ip_key("device-poll", ask.ip), guard::DEVICE_POLL_IP) {
                return send_json(&json!({ "error": "slow down", "status": "slow_down" }), 429);
            }
            match devices::WAITING.poll(&field(json, "device_code"), store::now()) {
                devices::Poll::Waiting => send_json(&json!({ "status": "pending", "interval": devices::INTERVAL }), 200),
                devices::Poll::Allowed(token) => {
                    // Made when it was allowed: if the account's devices were removed since (a new
                    // password, the account removed), it no longer works and isn't handed out.
                    let user = blocking(app, move |app| {
                        let username = devices::user_of(&app.store, &token)?;
                        auth::users(&app.store).into_iter().find(|u| u.username == username).map(|u| (u, token))
                    })
                    .await
                    .flatten();
                    match user {
                        Some((user, token)) => send_json(&json!({ "status": "ok", "token": token, "user": user.json() }), 200),
                        None => send_json(&json!({ "status": "denied", "error": "The sign-in was cancelled on the server. Start again." }), 403),
                    }
                }
                devices::Poll::Denied => send_json(&json!({ "status": "denied", "error": "The sign-in wasn't allowed." }), 403),
                devices::Poll::Expired => send_json(&json!({ "status": "expired", "error": "The code ran out. Start again." }), 410),
                devices::Poll::Unknown => send_json(&json!({ "status": "unknown", "error": "No such sign-in. Start again." }), 404),
            }
        }
        // The connect page: what is asking (a signed-in browser session only).
        (["devices", "code"], "GET") => {
            let Some(me) = browser_only(me, headers) else { return please_sign_in(app, headers) };
            let key = format!("device-code:{}", me.username);
            if !LIMITS.can(&key, guard::DEVICE_CODE_USER) {
                return too_many();
            }
            let code = q.get("code").cloned().unwrap_or_default();
            match devices::WAITING.about(&code, store::now()) {
                // Where the request came from and when, so a request someone else started (and
                // sent the code for) stands out: another address than this browser's.
                Some((name, from, made)) => {
                    let here = ask.ip.map_or_else(|| "?".to_string(), guard::ip_prefix);
                    send_json(
                        &json!({
                            "name": name,
                            "code": devices::show_code(&devices::clean_code(&code)),
                            "user": me.json(),
                            "from": from,
                            "same_place": from == here && from != "?",
                            "secs_ago": (store::now() - made).max(0.0).floor(),
                        }),
                        200,
                    )
                }
                None => {
                    LIMITS.take(&key, guard::DEVICE_CODE_USER);
                    wrong(404, "That code isn't right, or it has run out. Start again in the app.").await
                }
            }
        }
        // Allowing (or not) a desktop app: a browser session, from this server's own page (the
        // Origin header must be there; guard.rs checks it is this site's).
        (["devices", "approve"], "POST") => {
            let Some(me) = browser_only(me, headers) else { return please_sign_in(app, headers) };
            if !headers.contains_key(header::ORIGIN) {
                return error(403, "Allow the app from the connect page in your browser.");
            }
            let key = format!("device-code:{}", me.username);
            if !LIMITS.can(&key, guard::DEVICE_CODE_USER) {
                return too_many();
            }
            let allow = json.get("allow").and_then(Value::as_bool).unwrap_or(false);
            // Allowed from a single sign-on session: the device goes when those do.
            let via_sso = cookie_token(headers).is_some_and(|t| auth::sso_session_made(&app.store, &t).is_some());
            let (app2, who) = (app.clone(), me.username.clone());
            let mint = move |name: &str| devices::new_token(&app2.store, &who, name, via_sso).ok();
            match devices::WAITING.answer(&field(json, "code"), store::now(), allow.then_some(&mint as devices::Mint)) {
                Ok(name) => {
                    // Never the token itself.
                    let (who, what) = (me.username.clone(), if allow { "allowed" } else { "refused" });
                    blocking(app, move |a| log::note(&a.store, &format!("{who} {what} a desktop app ({name:?})"))).await;
                    send_json(&json!({ "ok": true }), 200)
                }
                Err(why) => {
                    LIMITS.take(&key, guard::DEVICE_CODE_USER);
                    wrong(404, why).await
                }
            }
        }
        // Connected desktop apps: your own, or (the owner) someone else's (?username=).
        (["devices"], "GET" | "DELETE") => {
            let Some(me) = me else { return please_sign_in(app, headers) };
            let who = q.get("username").cloned().filter(|u| !u.is_empty()).unwrap_or_else(|| me.username.clone());
            if who != me.username && !me.owner {
                return error(403, "Only the owner can do that.");
            }
            let current = guard::device_token(headers).map(|t| devices::hash(&t));
            let token = guard::device_token(headers);
            let (id, deleting) = (q.get("id").cloned().unwrap_or_default(), m == "DELETE");
            let r = blocking(app, move |app| {
                if !deleting {
                    return Ok(Value::Array(devices::list(&app.store, &who, current.as_deref())));
                }
                // "this": the app disconnecting itself.
                let gone = if id == "this" {
                    token.is_some_and(|t| devices::remove_token(&app.store, &t).unwrap_or(false))
                } else {
                    devices::remove(&app.store, &who, &id).unwrap_or(false)
                };
                if !gone {
                    return Err("There's no such device.");
                }
                log::note(&app.store, &format!("{} removed a desktop app of {who}", me.username));
                Ok(json!({ "ok": true }))
            })
            .await;
            match r {
                Some(Ok(v)) => send_json(&v, 200),
                Some(Err(why)) => error(404, why),
                None => error(500, "server error"),
            }
        }
        _ => error(404, "not found"),
    }
}

// ---------------------------------------------------------------- sharing

/// Checks a files/folders/bin request against what the person may do, fills in where things go
/// by default (their own folder), and answers sharing and star requests itself. Returns the
/// query to use, or the answer to send.
async fn gate(
    app: &Shared,
    m: &str,
    p: &[String],
    mut q: HashMap<String, String>,
    me: Option<auth::User>,
    body: &[u8],
) -> Result<HashMap<String, String>, Response<Body>> {
    if !app.auth {
        // Card 310: with sign-in off the place route still answers (one space, "My files").
        if m == "GET" && p.len() == 3 && p[0] == "files" && p[2] == "place" {
            let id = p[1].clone();
            let r = blocking(app, move |app| {
                let a = sharing::Access::new(&app.store, false, None);
                match a.file_paths.get(&id) {
                    Some(path) => send_json(&place::describe(&app.store, &a, path, sharing::Role::Owner), 200),
                    None => error(404, "File not found."),
                }
            })
            .await;
            return Err(r.unwrap_or_else(|| error(503, "busy")));
        }
        return Ok(q);
    }
    let Some(me) = me else { return Err(error(401, "please sign in")) };
    let (p, m) = (p.to_vec(), m.to_string());
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let r = blocking(app, move |app| -> Result<HashMap<String, String>, Response<Body>> {
        use sharing::{Item, Role};
        let store = &app.store;
        let _ = spaces::ensure_space(store, &me.username);
        // Card 312 S2: the kept view, not a new build per request (a walk of every id, 100-200 ms
        // on a big library). It is keyed on the access count and the mount table, so a share,
        // member, account or move saved before this request is already in it.
        let a = sharing::Access::cached(store, true, Some(&me), false);
        let need = |have: Role, want: Role| -> Result<(), Response<Body>> {
            if have >= want {
                Ok(())
            } else if have == Role::None {
                Err(error(403, "You don't have access to that."))
            } else if want == Role::Owner {
                Err(error(403, "Only its owner can do that."))
            } else if have == Role::Comment {
                Err(error(403, "You can only comment on that."))
            } else {
                Err(error(403, "You can only view that."))
            }
        };
        let home = me.username.clone();
        // Who started a transfer job (Move/Copy across disks): only they see and cancel it.
        q.insert("who".into(), home.clone());
        let rest: Vec<&str> = p.iter().map(String::as_str).collect();
        let path_q = |q: &HashMap<String, String>, k: &str| store::rel(q.get(k).map(String::as_str)).map_err(|b| error(b.code, &b.msg));
        match (rest.as_slice(), m.as_str()) {
            (["files"], "GET") => {}
            // An upload in pieces (card 193) is checked as an upload when it starts...
            (["files"], "POST") | (["files", "uploads"], "POST") => {
                let mut folder = path_q(&q, "folder")?;
                if folder.is_empty() {
                    folder = home.clone();
                }
                need(a.folder_role(&folder), Role::Edit)?;
                // A picture put into My files under "all of My files" (card 170) shows in the
                // Library straight away (card 181 V1): Photos is switched on for that folder,
                // as opening it would, instead of the upload staying unread until then.
                if q.get("name").is_some_and(|n| photos::media_of(n).is_some_and(|(_, ok)| ok))
                    && mounts::photos_whole_space(store, &me, &folder)
                    && let Some(svc) = photos::service(store)
                    && !svc.covers_own(&folder)
                {
                    // A switch made only for a share is not hers: hers takes it over (card 292).
                    let _ = svc.enable(&folder, &me.username);
                }
                q.insert("folder".into(), folder);
            }
            // Many files as one job (card 189): every id checked here with this one Access. One the
            // person may not change, or one that is gone, fails alone with its reason (the job
            // reports it); the rest go on. `refused` is always set here, never from the request.
            (["files", "batch"], "POST") => {
                let mut refused = serde_json::Map::new();
                // A move (slice 4): every item's folder too, as one Move checks it.
                let (move_ids, moves) = if json["op"] == "move" { store::batch_move_items(&json) } else { Default::default() };
                let ids: Vec<&str> = if json["op"] == "move" {
                    move_ids.iter().map(String::as_str).collect()
                } else {
                    json["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
                };
                for id in ids {
                    // Card 303 review 4: a drive file one is not in is judged as a made-up id
                    // (the same rule as sharing::hide_unseen_ids for path and query ids), and if
                    // that passes it fails as a made-up id does in the job, under the asked id.
                    let unseen = sharing::unseen_drive_file(store, Some(&me), id);
                    let fake = if unseen { sharing::no_file_id(store, id) } else { id.to_string() };
                    let role = a.file_role(&fake);
                    if role < Role::Edit {
                        let why =
                            if role == Role::None { "There is no such file, or you don't have access to it." } else { "You can only view that." };
                        refused.insert(id.to_string(), json!(why));
                        continue;
                    }
                    let gone = || json!("It is no longer there.");
                    let Some(folder) = moves.get(id).and_then(|m| m["folder"].as_str()) else {
                        if unseen {
                            refused.insert(id.to_string(), gone());
                        }
                        continue;
                    };
                    let path = a.file_paths.get(&fake).cloned().unwrap_or_default();
                    let why = match store::rel(Some(folder)) {
                        Err(_) => Some("There is no such folder."),
                        Ok(f) if a.folder_role(&f) < Role::Edit => Some("You can't add files to that folder."),
                        // Into someone else's folder: it becomes theirs, so only its owner may.
                        Ok(f) if store::space_of(&f) != store::space_of(&path) && role < Role::Owner => {
                            Some("Only its owner can move it into someone else's folder.")
                        }
                        // Card 303 S2: shared drive rules (the refusal only). Shares end when the
                        // move lands, in the store (sharing::after_move_landed, I2).
                        Ok(f) => a.drive_move(&path, &f),
                    };
                    if let Some(why) = why {
                        refused.insert(id.to_string(), json!(why));
                    } else if unseen {
                        refused.insert(id.to_string(), gone());
                    }
                }
                q.insert("refused".into(), Value::Object(refused).to_string());
                // Restore-many (card 189 slice 3): names in the person's own Bin, as `bin/restore`.
                if json["op"] == "restore" {
                    q.insert("space".into(), home.clone());
                }
            }
            // Status and cancel: only the person who started the job (`who`, set above).
            (["files", "batch", ..], _) => {}
            // ...and each piece again (access taken away meanwhile stops it). Only the person who
            // started it may add to it (`who`, set above; store/uploads.rs).
            // The list of one's own unfinished uploads (card 193 S4): `who` (set above) filters it.
            (["files", "uploads"], "GET") => {}
            (["files", "uploads", id], _) => {
                if let Some(folder) = store.upload_folder(id) {
                    need(a.folder_role(&folder), Role::Edit)?;
                }
            }
            (["files", id, sub @ ..], _) => {
                let mut role = a.file_role(id);
                let mut path = a.file_paths.get(*id).cloned().unwrap_or_default();
                // Card 303 S2 (I9, index lag): a file moved by hand on the NAS still has its old
                // stored path; it is judged where `path_of` finds it now. In a drive I'm not in:
                // no such file (the server owner too); in one I'm in: my member role there.
                if !path.is_empty() && store.safe_file(&path).is_none() {
                    match sharing::Access::path_for(store, true, Some(&me), id) {
                        None => return Err(error(404, "no such file")),
                        Some(now) if a.in_drive(&now) => {
                            role = a.folder_role(&now);
                            path = now;
                        }
                        _ => {}
                    }
                }
                // Card 303 8b: the server owner holds Owner on an id the index does not list for
                // them (a drive they are not in, or no file at all). Refuse it like a missing
                // file, so they cannot share, mark or read members' files or learn that one exists.
                if path.is_empty() && role > Role::None {
                    return Err(error(404, "no such file"));
                }
                match (sub, m.as_str()) {
                    ([], "GET") => {
                        need(role, Role::View)?;
                        let _ = spaces::note_opened(store, &me, id);
                    }
                    // Viewers see the history and preview versions (James 2026-11-30, card 151);
                    // only editors name or restore. `can_restore` is set here, never from the request.
                    (["versions", ..] | ["history"], "GET") => {
                        need(role, Role::View)?;
                        q.insert("can_restore".into(), if role >= Role::Edit { "1" } else { "0" }.into());
                    }
                    (["versions", _, "name" | "restore"], "POST") => need(role, Role::Edit)?,
                    ([], "PUT") | (["rename"], "POST") | ([], "DELETE") => need(role, Role::Edit)?,
                    // Card 148 step 2f: a Kanban card's Bin ops: editors bin and restore; delete forever
                    // is the owner's (the store also checks it is the caller's own space).
                    (["kanban", _, "bin" | "restore"], "POST") => need(role, Role::Edit)?,
                    (["kanban", _, "forget"], "POST") => need(role, Role::Owner)?,
                    (["copy"], "POST") => {
                        need(role, Role::View)?;
                        let parent = store::parent_of(&path);
                        let target = match q.get("folder") {
                            Some(f) => store::rel(Some(f)).map_err(|b| error(b.code, &b.msg))?,
                            None if a.folder_role(&parent) >= Role::Edit && !parent.is_empty() => parent,
                            None => home.clone(),
                        };
                        need(a.folder_role(&target), Role::Edit)?;
                        q.insert("folder".into(), target);
                    }
                    (["move"], "POST") => {
                        let target = path_q(&q, "folder")?;
                        need(a.folder_role(&target), Role::Edit)?;
                        // Into someone else's folder: it becomes theirs, so only its owner may.
                        need(role, if store::space_of(&target) == store::space_of(&path) { Role::Edit } else { Role::Owner })?;
                        // Card 303 S2: shared drive rules (the refusal only). Shares end when the
                        // move lands, under the store lock (sharing::after_move_landed, I2).
                        if let Some(why) = a.drive_move(&path, &target) {
                            return Err(error(403, why));
                        }
                    }
                    // Activity: anyone who can see the file may read what happened to it.
                    (["activity"], "GET") => {
                        need(role, Role::View)?;
                        // Card 252: a folder it was moved to that this person can't see is not named.
                        let mut all = activity::list(store, id);
                        activity::hide_moves(&mut all, |f| hidepath::shown_folder(store, Some(&me), f));
                        return Err(send_json(&all, 200));
                    }
                    // Card 310: where the file is, in this person's own words (place.rs); the
                    // 252 layer swaps each crumb's `folder` for a stand-in on the way out.
                    (["place"], "GET") => {
                        // A file id is never a path: `..`, `.` or a slash is a bad request.
                        if id.is_empty() || id.contains(['.', '/', '\\']) {
                            return Err(error(400, "That is not a file id."));
                        }
                        need(role, Role::View)?;
                        return Err(send_json(&place::describe(store, &a, &path, role), 200));
                    }
                    (["sharing"], "GET") => {
                        need(role, Role::View)?;
                        let mut reply = sharing::describe(store, Item::File(id), &path, role);
                        // Card 177 B4: a file inside a folder being moved: editors pause and say so.
                        if store.moving_to(&path).is_some() {
                            reply["moving"] = json!(true);
                        }
                        return Err(send_json(&reply, 200));
                    }
                    // "@Name" in a comment: the people named who may open the file get a marker.
                    (["mentions"], "POST") => {
                        need(role, Role::Comment)?;
                        let named: Vec<String> = json
                            .get("users")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(|u| u.as_str().map(str::to_string))
                            .take(20)
                            .collect();
                        let (mut recorded, mut no_access) = (Vec::new(), Vec::new());
                        for u in named {
                            if u == me.username {
                                continue;
                            }
                            let Some(user) = auth::users(store).into_iter().find(|x| x.username == u) else { continue };
                            if sharing::file_role(store, true, Some(&user), id) >= Role::View {
                                let _ = spaces::note_mention(store, &u, id, &me.username);
                                recorded.push(u);
                            } else {
                                no_access.push(u);
                            }
                        }
                        return Err(send_json(&json!({ "recorded": recorded, "no_access": no_access }), 200));
                    }
                    // Anyone who can change it may share it; the rules are in sharing::update (card 159).
                    (["sharing"], "POST") => {
                        need(role, Role::View)?;
                        if let Err(b) = store.not_busy(&path) {
                            return Err(error(409, &place::worded_for(&a, b).msg));
                        }
                        return Err(match sharenotices::update_and_tell(store, Item::File(id), &path, &json, role, &me.username) {
                            Ok(skipped) => send_json(&sharing::saved(store, Item::File(id), &path, role, skipped), 200),
                            Err((code, why)) => error(code, &why),
                        });
                    }
                    // External content (IMAGE pictures from the web): blocked in files that
                    // aren't the person's own until they allow it (docs/privacy.md).
                    (["external"], "GET") => {
                        need(role, Role::View)?;
                        let own = store::space_of(&path) == home && spaces::last_change(store, id).is_none_or(|(by, _)| by == home);
                        return Err(send_json(&json!({ "allowed": spaces::external_allowed(store, &me, id, own) }), 200));
                    }
                    (["external"], "POST") => {
                        need(role, Role::View)?;
                        let on = json.get("allow").and_then(Value::as_bool).unwrap_or(false);
                        return Err(match spaces::set_external(store, &me, id, on) {
                            Ok(()) => send_json(&json!({ "allowed": on }), 200),
                            Err(e) => error(500, &e.to_string()),
                        });
                    }
                    // IMPORTRANGE: which sources this file may import from (and who allowed
                    // each); POST {source}: allow one. Only someone who can edit this file and
                    // can at least view the source may (docs/privacy.md).
                    (["imports"], "GET") => {
                        need(role, Role::View)?;
                        let list: Vec<Value> = imports::allows(store, id).into_iter().map(|(s, by)| json!({ "source": s, "by": by })).collect();
                        return Err(send_json(&json!({ "allowed": list }), 200));
                    }
                    (["imports"], "POST") => {
                        need(role, Role::Edit)?;
                        let text = json.get("source").and_then(Value::as_str).unwrap_or_default();
                        let Some(source) = imports::may_allow(store, &me, id, text) else {
                            return Err(error(404, "File not found or you can't open it."));
                        };
                        return Err(match imports::set_allowed(&app.imports, store, id, &source, &me.username) {
                            Ok(()) => {
                                app.rooms.refresh_imports(id, &source);
                                send_json(&json!({ "allowed": true, "source": source }), 200)
                            }
                            Err(e) => error(500, &e.to_string()),
                        });
                    }
                    (["star"], "POST") => {
                        need(role, Role::View)?;
                        let on = json.get("on").and_then(Value::as_bool).unwrap_or(true);
                        return Err(match spaces::set_star(store, &me, &format!("f:{id}"), on) {
                            Ok(()) => send_json(&json!({ "ok": true }), 200),
                            Err(e) => error(500, &e.to_string()),
                        });
                    }
                    _ => need(role, Role::Owner)?,
                }
            }
            (["folders", sub @ ..], _) => {
                let mut path = path_q(&q, "path")?;
                match (sub, m.as_str()) {
                    ([], "POST") => {
                        if path.is_empty() {
                            path = home.clone();
                            q.insert("path".into(), path.clone());
                        }
                        need(a.folder_role(&path), Role::Edit)?;
                    }
                    (["rename"], "POST") | ([], "DELETE") => {
                        need(a.folder_role(&path), Role::Edit)?;
                        // Card 303 S2 (I8): only the drive routes act on a drive's own folder.
                        if a.drive_fixed(&path) {
                            return Err(error(403, sharing::DRIVE_FIXED));
                        }
                    }
                    (["move"], "POST") => {
                        let to = path_q(&q, "to")?;
                        need(a.folder_role(&to), Role::Edit)?;
                        need(a.folder_role(&path), if store::space_of(&to) == store::space_of(&path) { Role::Edit } else { Role::Owner })?;
                        // Card 303 S2: shared drive rules (the refusal only). Shares end when the
                        // move lands, under the store lock (sharing::after_move_landed, I2).
                        if let Some(why) = a.drive_move(&path, &to) {
                            return Err(error(403, why));
                        }
                    }
                    (["copy"], "POST") => {
                        need(a.folder_role(&path), Role::View)?;
                        if !q.contains_key("to") {
                            q.insert("to".into(), home.clone());
                        }
                        need(a.folder_role(&path_q(&q, "to")?), Role::Edit)?;
                    }
                    (["sharing" | "star" | "colour"], _) => {
                        // Card 356 S1b (and 303 1b for drives): a folder I can't see answers exactly like one
                        // that doesn't exist, through the one folder check.
                        let found = a.folder_for(sharing::FolderBy::Path(&path), Role::View);
                        let sharing::Folder { id, role, .. } = found.map_err(|sharing::NotFound(why)| error(404, why))?;
                        if sub == ["sharing"] && (path == home || (!path.contains('/') && !path.is_empty())) {
                            return Err(error(400, "Share the folders inside it instead."));
                        }
                        return Err(match (sub, m.as_str()) {
                            (["sharing"], "GET") => {
                                need(role, Role::View)?;
                                send_json(&sharing::describe(store, Item::Folder(&id), &path, role), 200)
                            }
                            (["sharing"], "POST") => {
                                need(role, Role::View)?;
                                if let Err(b) = store.not_busy(&path) {
                                    return Err(error(409, &place::worded_for(&a, b).msg));
                                }
                                match sharenotices::update_and_tell(store, Item::Folder(&id), &path, &json, role, &me.username) {
                                    Ok(skipped) => {
                                        // Card 292: people with Photos on see the newly shared folder's pictures now,
                                        // and an un-share takes back what only the share switched on. On its own
                                        // thread: this runs under the store lock (gate), and the switch, recursive
                                        // watch and scan must not; share_changed waits for this lock to be released
                                        // before it reads the share, and this reply does not wait for it.
                                        if let Some(service) = photos::service(store) {
                                            let (id, path) = (id.clone(), path.clone());
                                            std::thread::spawn(move || service.share_changed(&id, &path));
                                        }
                                        send_json(&sharing::saved(store, Item::Folder(&id), &path, role, skipped), 200)
                                    }
                                    Err((code, why)) => error(code, &why),
                                }
                            }
                            (["colour"], "POST") => {
                                need(role, Role::View)?;
                                match spaces::set_colour(store, &me, &id, json.get("colour").and_then(Value::as_str).unwrap_or("")) {
                                    Ok(()) => send_json(&json!({ "ok": true }), 200),
                                    Err(e) => error(500, &e.to_string()),
                                }
                            }
                            (["star"], "POST") => {
                                need(role, Role::View)?;
                                let on = json.get("on").and_then(Value::as_bool).unwrap_or(true);
                                match spaces::set_star(store, &me, &format!("d:{id}"), on) {
                                    Ok(()) => send_json(&json!({ "ok": true }), 200),
                                    Err(e) => error(500, &e.to_string()),
                                }
                            }
                            _ => error(404, "not found"),
                        });
                    }
                    _ => need(a.folder_role(&path), Role::Owner)?,
                }
            }
            // The Bin of the space named in the call (card 148 step 1; the item's space comes back
            // with the delete, so a co-editor's Undo finds it), else the person's own. Whose Bin it is
            // decides what they may do there (store/binroles.rs); the one rule that needs no look at
            // the Bin is here: only the owner of a space deletes in its Bin for good.
            (["bin", ..], _) => {
                // Card 303 S3: `drive=<id>` names a shared drive's Bin (the same as `space=+<id>`);
                // the drive role is checked in the store (Store::bin_who), under the lock.
                let drive = q.get("drive").filter(|d| !d.is_empty()).map(|d| format!("+{d}"));
                let space = match q.get("space").map(String::as_str) {
                    _ if drive.is_some() => {
                        let s = drive.clone().unwrap_or_default();
                        if s.contains('/') {
                            return Err(error(400, "which bin?"));
                        }
                        s
                    }
                    Some(s) if !s.is_empty() => {
                        let s = path_q(&q, "space")?;
                        if s.is_empty() || s.contains('/') {
                            return Err(error(400, "which bin?"));
                        }
                        s
                    }
                    _ => home.clone(),
                };
                let forever = m == "DELETE" || (p.get(1).map(String::as_str) == Some("batch") && json["op"] == "forget");
                if space != home && forever && !drives::is_drive_space(&space) {
                    return Err(error(403, "Only its owner can delete things there for good."));
                }
                q.insert("space".into(), space);
            }
            (["usage", ..], _) => {
                q.insert("space".into(), home.clone());
            }
            _ => {}
        }
        Ok(q)
    })
    .await;
    r.unwrap_or_else(|| Err(error(500, "server error")))
}

// ---------------------------------------------------------------- where files are kept

/// The folder (inside the base folder) chosen to keep files in, from `<base>/.starsheets-root`;
/// None or "" = the base folder itself.
fn chosen_root(base: &Path) -> Option<String> {
    let s = std::fs::read_to_string(base.join(".starsheets-root")).ok()?;
    store::rel(Some(s.trim())).ok()
}

/// Folders inside the base folder someone could choose (not hidden ones), three levels deep.
fn storage_folders(base: &Path) -> Vec<String> {
    fn walk(base: &Path, here: &str, depth: usize, out: &mut Vec<String>) {
        if depth > 3 || out.len() > 500 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(if here.is_empty() { base.to_path_buf() } else { base.join(here) }) else { return };
        let mut dirs: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.') && n != mounts::DIRECTORY)
            .collect();
        dirs.sort_by_key(|d| d.to_lowercase());
        for d in dirs {
            let p = store::join(here, &d);
            out.push(p.clone());
            walk(base, &p, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(base, "", 1, &mut out);
    out
}

/// Whether a folder already holds StarSheets files (people's accounts).
fn has_starsheets(dir: &Path) -> bool {
    dir.join(".starsheets").join("users.json").is_file()
}

/// GET/POST /api/storage: where files are kept. The server's owner (or, while the server is
/// being set up, whoever has the setup code: `code` in the query or the body; or anyone with
/// sign-in off) can choose another folder inside the base folder: "move" takes everything there
/// (files, versions, bin, accounts), "use" switches to StarSheets files already there. Refused
/// while a spreadsheet is open. The server then restarts itself (exit; Docker starts it again)
/// so nothing still points at the old place.
async fn storage(app: &Shared, m: &str, me: Option<auth::User>, body: &[u8], q: &HashMap<String, String>, ask: Ask) -> Response<Body> {
    let setting_up = app.auth && !auth::any_users(&app.store);
    if app.auth && !setting_up && !me.as_ref().is_some_and(|u| u.owner) {
        return error(403, "Only the owner of this server can choose where files are kept.");
    }
    let current = chosen_root(&app.base).unwrap_or_default();
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    if setting_up {
        let code = if m == "GET" { q.get("code").cloned().unwrap_or_default() } else { field(&json, "code") };
        let right = !code.trim().is_empty()
            && blocking(app, move |a| same(code.trim().as_bytes(), auth::setup_code(&a.store).as_bytes())).await.unwrap_or(false);
        if !right {
            let tried = !q.get("code").is_none_or(|c| c.trim().is_empty()) || !field(&json, "code").trim().is_empty();
            if tried && !guard::LIMITS.take(&guard::ip_key("setup", ask.ip), guard::SETUP_IP) {
                return too_many();
            }
            if m == "GET" {
                // The setup page asks again once the code is typed; until then, no folder list.
                return send_json(
                    &json!({ "location": app.location, "current": current, "folders": [], "has_files": [], "top_has_files": false, "locked": true }),
                    200,
                );
            }
            return wrong(401, "That setup code isn't right.").await;
        }
    }
    if m == "GET" {
        let base = app.base.clone();
        let mut folders = crate::lockstat::spawn_blocking(move || storage_folders(&base)).await.unwrap_or_default();
        // People's own folders (and what's in them) are StarSheets' own: never a place to choose.
        let spaces: Vec<String> = auth::users(&app.store).into_iter().map(|u| store::join(&current, &u.username)).collect();
        folders.retain(|f| !spaces.iter().any(|s| f == s || f.starts_with(&format!("{s}/"))));
        // Card 303: shared drives (`+<id>` beside the spaces) are StarSheets' own too, and their
        // names are only for members (D7): never listed here, not even to the server owner.
        folders.retain(|f| {
            let rel = f.strip_prefix(current.as_str()).unwrap_or(f).trim_start_matches('/');
            !rel.split('/').next().is_some_and(|top| top.starts_with('+'))
        });
        let ready: Vec<String> = folders.iter().filter(|f| has_starsheets(&app.base.join(f))).cloned().collect();
        return send_json(
            &json!({ "location": app.location, "current": current, "folders": folders, "has_files": ready, "top_has_files": has_starsheets(&app.base) }),
            200,
        );
    }
    let Ok(to) = store::rel(json.get("folder").and_then(Value::as_str)) else { return error(400, "That isn't a folder name.") };
    let mode = field(&json, "mode");
    if to == current {
        return send_json(&json!({ "ok": true, "restarting": false }), 200);
    }
    let app2 = app.clone();
    let r = blocking(app, move |_| -> Result<(), String> {
        if app2.rooms.open_count() > 0 {
            return Err("A spreadsheet is open right now (in some tab, maybe someone else's). Close it and try again in a minute.".into());
        }
        // Review round 2: no switch of any kind while a move is not finished (storemove.rs).
        storemove::busy(&app2.base)?;
        let old = app2.store.root.clone();
        let new = if to.is_empty() { app2.base.clone() } else { app2.base.join(&to) };
        std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        match mode.as_str() {
            "use" => {
                if !has_starsheets(&new) && auth::any_users(&app2.store) {
                    return Err("There are no Starbase files in that folder to switch to. Choose \"Move my files there\" instead.".into());
                }
            }
            _ => {
                // A folder inside the one in use is fine unless it is StarSheets' own (someone's
                // folder, the bin, the hidden data).
                if let Ok(rest) = new.strip_prefix(&old) {
                    let first = rest.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
                    if first.is_empty() || first.starts_with('.') || auth::users(&app2.store).iter().any(|u| u.username == first) {
                        return Err("That folder belongs to Starbase itself. Pick another one.".into());
                    }
                }
                // Card 331 B4: copy everything, check the copy, switch; the next start checks it
                // again and removes the old copy (storemove.rs). A failure or a stop leaves the old
                // folder whole and in use.
                let n = std::sync::atomic::AtomicUsize::new(0);
                let base = app2.base.clone();
                return storemove::move_store(&app2.base, &old, &new, &to, &|s: &storemove::Stage| storemove::injected(&base, s, &n));
            }
        }
        storemove::write_root(&app2.base, &to).map_err(|e| e.to_string())
    })
    .await
    .unwrap_or_else(|| Err("server error".into()));
    match r {
        Ok(()) => {
            log::note(
                &app.store,
                &format!(
                    "files now kept in {:?}; restarting",
                    if json["folder"].as_str().unwrap_or("").is_empty() { "the top folder" } else { json["folder"].as_str().unwrap_or("") }
                ),
            );
            tokio::spawn(async {
                tokio::time::sleep(Duration::from_millis(600)).await;
                std::process::exit(0);
            });
            send_json(&json!({ "ok": true, "restarting": true }), 200)
        }
        Err(why) => error(400, &why),
    }
}

// ---------------------------------------------------------------- backups

/// /api/backup… (the owner only; anyone with sign-in off): scheduled, encrypted backups in
/// restic's format (see backup.rs).
/// GET backup: settings and how the last one went. GET backup/key: the recovery key.
/// GET backup/list: the backups kept. POST backup {to, on, hour, key?}: choose the folder (an empty
/// one is set up; one with backups in it opens with the key given, or this server's key).
/// POST backup {enabled}: turn all new backups on or off, keeping settings and restore access.
/// POST backup/folder {path, included}: put an extra folder (mounts.rs) in the backups or leave it out
/// (GET backup lists them as `folders`). POST backup/run: one now. GET backup/people: whose folders the backups hold. POST
/// backup/restore {id, whose?}: copies a folder out of backup ID into a new folder "Restored from
/// backup <when>" (backup::whose_folder, restore_into): the asker's own, or (the owner) anyone's
/// or "" everyone's.
async fn backup_api(app: &Shared, m: &str, p: &[String], me: Option<auth::User>, body: &[u8], if_match: Option<String>) -> Response<Body> {
    if app.auth && !me.as_ref().is_some_and(|u| u.owner) {
        return error(403, "Only the owner of this server can look after backups.");
    }
    let base = app.base.clone();
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let what = p.get(1).map(String::as_str).unwrap_or("");
    let work = {
        let app = app.clone();
        let m = m.to_string();
        let what = what.to_string();
        move || -> Result<Value, (u16, String)> {
            let bad = |e: String| (400u16, e);
            match (m.as_str(), what.as_str()) {
                ("GET", "") => Ok(backup_settings(&app, &base)),
                ("POST", "folder") => {
                    let path = json.get("path").and_then(Value::as_str).ok_or_else(|| bad("Which folder?".into()))?;
                    let included = json.get("included").and_then(Value::as_bool).ok_or_else(|| bad("Expected included: true or false.".into()))?;
                    let folder = mounts::set_backup(&app.store, path, included).map_err(|e| match e.kind() {
                        std::io::ErrorKind::NotFound => (404, "That folder isn't one of the extra folders.".to_string()),
                        _ => (500, e.to_string()),
                    })?;
                    log::note(
                        &app.store,
                        &format!("backups: extra folder {} {} the backup", folder.path, if included { "included in" } else { "left out of" }),
                    );
                    Ok(json!({ "ok": true, "folder": folder }))
                }
                ("GET", "key") => Ok(json!({ "key": backup::load(&base).get("key").cloned().unwrap_or(Value::Null) })),
                ("GET", "list") => backup::list(&base).map(|l| json!(l)).map_err(bad),
                ("POST", "") if json.get("enabled").is_some() => {
                    backup_unchanged(&base, &if_match)?;
                    let enabled = json["enabled"].as_bool().ok_or_else(|| bad("Expected a boolean backup setting.".into()))?;
                    backup::update(&base, |s| {
                        s.insert("enabled".into(), json!(enabled));
                    })
                    .map_err(|e| (500, e.to_string()))?;
                    Ok(json!({ "ok": true, "enabled": enabled }))
                }
                ("POST", "") => {
                    backup_unchanged(&base, &if_match)?;
                    let to = json.get("to").and_then(Value::as_str).unwrap_or("").trim().trim_end_matches('/').to_string();
                    let s = backup::load(&base);
                    let mut key = s.get("key").and_then(Value::as_str).map(str::to_string);
                    let given = json.get("key").and_then(Value::as_str).map(backup::clean_key).filter(|k| !k.is_empty());
                    if given.is_some() {
                        key = given;
                    }
                    let key = key.unwrap_or_else(backup::new_key);
                    let hour = json.get("hour").and_then(Value::as_i64).unwrap_or(3).clamp(0, 23);
                    let on = json.get("on").and_then(Value::as_bool).unwrap_or(true);
                    let mut said = "saved";
                    if s.get("to").and_then(Value::as_str) != Some(to.as_str()) || s.get("key").and_then(Value::as_str) != Some(key.as_str()) {
                        if to.is_empty() {
                            return Err(bad("Choose a folder for the backups.".into()));
                        }
                        said = backup::prepare(&to, &key).map_err(bad)?;
                    }
                    backup::update(&base, |s| {
                        s.insert("to".into(), json!(to));
                        s.insert("key".into(), json!(key));
                        s.insert("hour".into(), json!(hour));
                        s.insert("on".into(), json!(on));
                        // The disk the folder is on: an emptied folder starts again only there (card 212).
                        if let Some(d) = backup::device(std::path::Path::new(&to)) {
                            s.insert("dev".into(), json!(d));
                        }
                        if said == "made" {
                            s.remove("damaged");
                        }
                    })
                    .map_err(|e| (500, e.to_string()))?;
                    log::note(&app.store, &format!("backups: {said} in {to}, daily at {hour}:00, {}", if on { "on" } else { "off" }));
                    Ok(json!({ "ok": true, "result": said }))
                }
                ("POST", "run") => {
                    let run = backup::start(&base).map_err(bad)?;
                    let app2 = app.clone();
                    std::thread::spawn(move || {
                        let r = run.run(&app2.base, &app2.store.root, "now");
                        log::note(&app2.store, &format!("backup (asked for): {}", r.unwrap_or_else(|e| format!("FAILED: {e}"))));
                    });
                    Ok(json!({ "ok": true, "running": true }))
                }
                ("POST", "restore") => {
                    let id = json.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    let list = backup::list(&base).map_err(bad)?;
                    let Some(snap) = list.iter().find(|s| s["id"].as_str() == Some(id.as_str())) else {
                        return Err(bad("That backup isn't there any more.".into()));
                    };
                    let asker = me.as_ref().map(|u| u.username.as_str());
                    let owner = me.as_ref().is_none_or(|u| u.owner);
                    let whose = backup::whose_folder(asker, owner, json.get("whose").and_then(Value::as_str)).map_err(|e| (403, e))?;
                    let label = snap["label"].as_str().unwrap_or("");
                    let rel = backup::restore_into(label, &whose, asker, |p| app.store.full(p).exists());
                    let (files, skipped) = backup::restore_skipping(&base, &id, &whose, &app.store.full(&rel)).map_err(bad)?;
                    log::note(
                        &app.store,
                        &format!("backup {}: restored {files} files into {rel:?}, {} left out", snap["short"].as_str().unwrap_or(""), skipped.len()),
                    );
                    Ok(
                        json!({ "ok": true, "folder": rel, "files": files, "skipped": skipped.iter().take(10).collect::<Vec<_>>(), "skipped_count": skipped.len() }),
                    )
                }
                // Card 212: how much deleting a backup frees, deleting it (no Undo), and starting
                // again in a folder whose backups were deleted outside Starbase.
                ("POST", "frees") => {
                    let id = json.get("id").and_then(Value::as_str).unwrap_or("");
                    let bytes = backup::frees(&base, id).map_err(bad)?;
                    Ok(json!({ "bytes": bytes, "size": backup::human(bytes) }))
                }
                ("POST", "fresh") => {
                    backup::fresh(&base).map_err(|e| (if e == backup::BUSY { 409 } else { 400 }, e))?;
                    log::note(&app.store, "backups: started a new set of backups (the old ones were deleted outside Starbase)");
                    Ok(json!({ "ok": true }))
                }
                ("DELETE", id) if !id.is_empty() => {
                    let freed = backup::delete(&base, id).map_err(|e| (if e == backup::BUSY { 409 } else { 400 }, e))?;
                    let who = me.as_ref().map_or("someone", |u| u.username.as_str());
                    log::note(
                        &app.store,
                        &format!("backup {}: deleted by {who}, {} freed", id.chars().take(8).collect::<String>(), backup::human(freed)),
                    );
                    Ok(json!({ "ok": true, "freed": freed, "size": backup::human(freed) }))
                }
                // Whose files the backups hold (one folder each), and which of them have an account.
                ("GET", "people") => {
                    let have: Vec<String> = auth::users(&app.store).into_iter().map(|u| u.username).collect();
                    let people = backup::people(&base).map_err(bad)?;
                    Ok(json!(people.iter().map(|p| json!({ "name": p, "account": have.contains(p) })).collect::<Vec<_>>()))
                }
                _ => Err((404, "not found".into())),
            }
        }
    };
    // Backups can be slow (a big NAS folder): off the async threads, and not under the store lock.
    match crate::lockstat::spawn_blocking(work).await {
        Ok(Ok(v)) => send_json(&v, 200),
        // Another device changed the settings first: say so and hand back what is there now.
        // A busy slot is also 409 (card 212), but a plain error: no `current`, so the page never
        // mistakes it for a save refused because another device changed the settings.
        Ok(Err((409, why))) if why != backup::BUSY => {
            let mut v = json!({ "error": why, "current": backup_settings(app, &app.base) });
            v["version"] = v["current"]["version"].clone();
            send_json(&v, 409)
        }
        Ok(Err((code, why))) => error(code, &why),
        Err(_) => error(500, "server error"),
    }
}

/// What GET backup answers; `version` is what a save must send back as `If-Match`.
fn backup_settings(app: &App, base: &Path) -> Value {
    let s = backup::load(base);
    let suggest = ["/backups", "/backup"].into_iter().find(|d| Path::new(d).is_dir()).unwrap_or("");
    json!({
        "version": backup_version(&s),
        "set_up": s.get("to").and_then(Value::as_str).is_some_and(|t| !t.is_empty()),
        "enabled": backup::enabled(&s),
        "on": s.get("on").and_then(Value::as_bool).unwrap_or(false),
        "to": s.get("to").cloned().unwrap_or(json!("")),
        "hour": s.get("hour").and_then(Value::as_i64).unwrap_or(3),
        "timezone": jiff::Zoned::now().time_zone().iana_name().unwrap_or("UTC"),
        "running": backup::running(),
        "last": s.get("last").cloned().unwrap_or(Value::Null),
        "last_ok": s.get("last_ok").cloned().unwrap_or(Value::Null),
        "suggest": suggest,
        // Card 303: never a folder inside a shared drive (its `+<id>` is for members only).
        "folders": mounts::extra_folders(&app.store).into_iter().filter(|f| !sharing::drive_top(&f.path)).collect::<Vec<_>>(),
    })
}

/// The version of the backup choices a window can save (on/off, folder, hour, master switch).
fn backup_version(s: &serde_json::Map<String, Value>) -> String {
    let to = s.get("to").and_then(Value::as_str).unwrap_or("");
    let on = s.get("on").and_then(Value::as_bool).unwrap_or(false).to_string();
    let hour = s.get("hour").and_then(Value::as_i64).unwrap_or(3).to_string();
    auth::fingerprint(&[to, &on, &hour, &backup::enabled(s).to_string()])
}

/// A save that names the version it was made from (`If-Match`) is refused (409) when the settings
/// have changed since. No header = an older client: let it through.
fn backup_unchanged(base: &Path, if_match: &Option<String>) -> Result<(), (u16, String)> {
    match if_match {
        Some(v) if v.trim_matches('"') != backup_version(&backup::load(base)) => Err((409, "Changed on another device".into())),
        _ => Ok(()),
    }
}

/// Card 148 step 0: the Bin clean-up, once an hour (first at start-up), on its own thread so its
/// idle disk priority never sticks to a shared worker. Each run is logged.
async fn bin_purge_schedule(app: Shared) {
    let mut tick = tokio::time::interval(store::purge::PURGE_EVERY);
    loop {
        tick.tick().await;
        let app2 = app.clone();
        let _ = crate::lockstat::spawn_blocking(move || {
            let run = app2.store.purge_bins(store::now() as i64);
            if run.first || run.paused || !run.purged.is_empty() || !run.failed.is_empty() {
                log::note(&app2.store, &run.summary());
            }
        })
        .await;
    }
}

/// Checks once a minute whether a scheduled backup is due (backup::due) and makes it.
async fn backup_schedule(app: Shared) {
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        tick.tick().await;
        let app2 = app.clone();
        let _ = crate::lockstat::spawn_blocking(move || {
            if backup::running() || !backup::due(&backup::load(&app2.base), &jiff::Zoned::now()) {
                return;
            }
            let Ok(run) = backup::start(&app2.base) else { return };
            let r = run.run(&app2.base, &app2.store.root, "daily");
            log::note(&app2.store, &format!("backup (daily): {}", r.unwrap_or_else(|e| format!("FAILED: {e}"))));
        })
        .await;
    }
}

/// POST /api/files/ID/add-sheets: copies the sheets of the spreadsheet in the body (?name= gives
/// its type) to the end of file ID, through its live room. Needs edit rights on ID.
async fn add_sheets(app: &Shared, me: Option<auth::User>, file: String, q: &HashMap<String, String>, body: Bytes) -> Response<Body> {
    let (app2, f2, me2) = (app.clone(), file.clone(), me.clone());
    let (role, path) = blocking(app, move |a| {
        (sharing::file_role(&a.store, a.auth, me2.as_ref(), &f2), sharing::Access::path_for(&a.store, a.auth, me2.as_ref(), &f2).unwrap_or_default())
    })
    .await
    .unwrap_or_default();
    // Card 356 S2: the role first (no access answers like a made-up file), then the file type.
    if role == sharing::Role::None {
        return error(404, "no such file");
    }
    if role < sharing::Role::Edit {
        return error(403, "You can only view that spreadsheet.");
    }
    // A .csv (or other one-sheet type) can't hold another tab.
    if !matches!(path.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref(), Some("xlsx" | "xlsm" | "ods")) {
        return error(400, "That file can only hold one sheet (it's a .csv or similar). Pick an .xlsx spreadsheet, or copy to a new spreadsheet.");
    }
    let name = q.get("name").cloned().unwrap_or_else(|| "sheet.xlsx".into());
    let by = me.map(|u| u.username).unwrap_or_default();
    let r = crate::lockstat::spawn_blocking(move || app2.rooms.add_sheets(&app2, &file, name, body.to_vec(), by)).await;
    match r {
        Ok(Ok(names)) => send_json(&json!({ "ok": true, "sheets": names }), 200),
        Ok(Err(why)) => error(400, &why),
        Err(_) => error(500, "server error"),
    }
}

/// Card 312 S3: one Drive tile drawing at a time per file version (server folder, id, version):
/// twenty tiles asked for at once make one picture, the rest wait for it here (never on the
/// store lock) and then find it kept. The entry goes when the last one waiting is done.
fn one_drawing<T>(root: &Path, id: &str, version: &str, f: impl FnOnce() -> T) -> T {
    type Turns = std::sync::Mutex<HashMap<(PathBuf, String, String), Arc<std::sync::Mutex<()>>>>;
    static TURNS: LazyLock<Turns> = LazyLock::new(Default::default);
    let key = (root.to_path_buf(), id.to_string(), version.to_string());
    let turn = TURNS.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default().clone();
    let out = {
        let _mine = turn.lock().unwrap_or_else(|e| e.into_inner());
        f()
    };
    // Turns are cloned and let go only under the table's lock, so the count is exact here:
    // ours and the table's means nobody else is waiting for this one.
    let mut all = TURNS.lock().unwrap_or_else(|e| e.into_inner());
    if Arc::strong_count(&turn) == 2 {
        all.remove(&key);
    }
    drop(turn);
    drop(all);
    out
}

/// Tests (card 312 S3): how many Drive tiles were drawn per file id.
#[cfg(test)]
static TILE_DRAWS: LazyLock<std::sync::Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);

/// GET /api/files/ID/thumb: the file's preview picture (thumbs.rs), drawn if there isn't one for
/// this version yet (a document's is the one StarDocs sent, if it shows this version). Outside the store lock while drawing. 404: no picture (the app shows an icon).
/// `?dark=1`: a document's dark picture when StarDocs sent one (dark paper, light text, its
/// pictures untouched: card 258), else the light one.
async fn thumb(app: &Shared, me: Option<auth::User>, file: String, headers: &HeaderMap, dark: bool) -> Response<Body> {
    /// Draws one picture (run on a blocking thread).
    type DrawJob = Box<dyn FnOnce(&App) -> Result<Vec<u8>, String> + Send>;
    enum Got {
        Have(Vec<u8>, String),
        Draw(String, PathBuf, String),
        Photo(String, String),
        Video(String, String),
        Pdf(PathBuf, String),
    }
    // Card 312 S3: who may see it is judged on the kept view (`Access::cached`, built again the
    // moment a share, account, mount or settings file changes) and the file is read WITHOUT the
    // store lock, so Drive tiles never wait behind a walk or a save. `None`: the view doesn't
    // have the file where it is now (moved by hand a moment ago): the old way, under the lock.
    let (a, me2, f2) = (app.clone(), me.clone(), file.clone());
    let quick = crate::lockstat::spawn_blocking(move || -> Option<Result<Got, Response<Body>>> {
        let acc = sharing::Access::cached(&a.store, a.auth, me2.as_ref(), false);
        if acc.file_role(&f2) < sharing::Role::View {
            return Some(Err(error(403, "You don't have access to that.")));
        }
        let path = acc.file_paths.get(&f2).cloned()?;
        if a.auth && sharing::in_a_drive(&a.store, &path) && acc.folder_role(&path) == sharing::Role::None {
            return Some(Err(error(404, "no such file")));
        }
        a.store.safe_file(&path)?;
        Some(look(&a, &f2, path, dark))
    })
    .await;
    let got = match quick {
        Ok(Some(got)) => got,
        Ok(None) => {
            let f2 = file.clone();
            blocking(app, move |app| -> Result<Got, Response<Body>> {
                if sharing::file_role(&app.store, app.auth, me.as_ref(), &f2) < sharing::Role::View {
                    return Err(error(403, "You don't have access to that."));
                }
                let path = sharing::Access::path_for(&app.store, app.auth, me.as_ref(), &f2).ok_or_else(|| error(404, "no such file"))?;
                look(app, &f2, path, dark)
            })
            .await
            .unwrap_or_else(|| Err(error(500, "server error")))
        }
        Err(_) => Err(error(500, "server error")),
    };
    /// What there is to show for `path` (id `f2`): a kept picture, or what to draw it from.
    fn look(app: &App, f2: &str, path: String, dark: bool) -> Result<Got, Response<Body>> {
        let full = app.store.full(&path);
        let version = app.store.version_of(&full).map_err(|_| error(404, "no such file"))?;
        let media = photos::media_of(&path);
        if media.is_some_and(|(kind, _)| photos::video::is_video(kind)) {
            return Ok(Got::Video(path, version));
        }
        if let Some(png) = dark.then(|| thumbs::cached_look(&app.store, f2, &version, true)).flatten() {
            return Ok(Got::Have(png, format!("{version}/dark")));
        }
        if let Some(png) = thumbs::cached(&app.store, f2, &version) {
            return Ok(Got::Have(png, version));
        }
        // Photos use their thumbnail as a tile. PDFs show the top of page 1.
        if media.is_some_and(|(_, thumbs)| thumbs) {
            return Ok(Got::Photo(path, version));
        }
        if path.to_ascii_lowercase().ends_with(".pdf") {
            if std::fs::metadata(&full).map(|m| m.len()).unwrap_or(u64::MAX) > thumbs::MAX_PDF {
                return Err(error(404, "too big for a picture"));
            }
            return Ok(Got::Pdf(full, version));
        }
        if !store::is_editable(&path) && !store::is_board(&path) {
            return Err(error(404, "no picture for this kind of file"));
        }
        // A document's picture comes from StarDocs (put_thumb); none for this version yet.
        if store::is_doc(&path) {
            // The last picture is kept until the new one arrives (card 266).
            if let Some((png, old)) = thumbs::stale_look(&app.store, f2, dark) {
                return Ok(Got::Have(png, old));
            }
            return Err(error(404, "no picture of this version yet"));
        }
        if std::fs::metadata(&full).map(|m| m.len()).unwrap_or(0) > thumbs::MAX_READ {
            return Err(error(404, "too big for a picture"));
        }
        Ok(Got::Draw(store::base_of(&path), full, version))
    }
    let (png, version) = match got {
        Err(resp) => return resp,
        Ok(Got::Have(png, v)) => (png, v),
        Ok(Got::Video(path, v)) => {
            let app = app.clone();
            let wanted = v.clone();
            match crate::lockstat::spawn_blocking(move || thumbs::video_poster(&app.store, &file, &path, &wanted)).await {
                Ok(Ok(png)) => (png, v),
                _ => return error(404, "no poster"),
            }
        }
        Ok(got) => {
            let (store_root, f3) = (app.clone(), file.clone());
            let read = |full: &Path| std::fs::read(full).map_err(|_| "no such file".to_string());
            let (job, v): (DrawJob, String) = match got {
                Got::Draw(name, full, v) => (Box::new(move |_| thumbs::from_bytes(&name, &read(&full)?)), v),
                Got::Photo(path, v) => (Box::new(move |a| thumbs::tile(&photos::drive_thumb(&a.store, &path)?)), v),
                Got::Pdf(full, v) => (Box::new(move |_| thumbs::from_pdf(read(&full)?)), v),
                Got::Have(..) | Got::Video(..) => unreachable!(),
            };
            let v2 = v.clone();
            let drawn = crate::lockstat::spawn_blocking(move || {
                // Card 312 S3: one drawing per file version; the others that asked meanwhile
                // wait for it and send the picture it kept.
                one_drawing(&store_root.store.root, &f3, &v2, || {
                    if let Some(png) = thumbs::cached(&store_root.store, &f3, &v2) {
                        return Ok(png);
                    }
                    #[cfg(test)]
                    {
                        *TILE_DRAWS.lock().unwrap_or_else(|e| e.into_inner()).entry(f3.clone()).or_insert(0) += 1;
                    }
                    let png = job(&store_root)?;
                    let _ = thumbs::keep(&store_root.store, &f3, &v2, &png);
                    Ok::<_, String>(png)
                })
            })
            .await;
            match drawn {
                Ok(Ok(png)) => (png, v),
                _ => return error(404, "no picture"),
            }
        }
    };
    let etag = format!("\"{}/{version}\"", thumbs::DRAW_TAG);
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return Response::builder().status(304).header(header::ETAG, etag).body(Body::empty()).unwrap();
    }
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "private, no-cache")
        .header(header::ETAG, etag)
        .body(Body::from(png))
        .unwrap()
}

/// GET /api/files/ID/picture: a picture's 1024-pixel version (JPEG, or PNG when it has
/// transparency), what the Drive's viewer shows of pictures the browser can't read (TIFF).
/// `?size=256` gives the small one, still the whole picture (never cropped like /thumb's card tile:
/// Photos' My Files tiles). 404: not a picture thumbnails are made of.
async fn picture(app: &Shared, me: Option<auth::User>, file: String, size: u32) -> Response<Body> {
    let got = blocking(app, move |app| -> Result<String, Response<Body>> {
        if sharing::file_role(&app.store, app.auth, me.as_ref(), &file) < sharing::Role::View {
            return Err(error(403, "You don't have access to that."));
        }
        let path = sharing::Access::path_for(&app.store, app.auth, me.as_ref(), &file).ok_or_else(|| error(404, "no such file"))?;
        if !photos::media_of(&path).is_some_and(|(_, thumbs)| thumbs) {
            return Err(error(404, "no picture for this kind of file"));
        }
        Ok(path)
    })
    .await
    .unwrap_or_else(|| Err(error(500, "server error")));
    let path = match got {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let a = app.clone();
    let made = crate::lockstat::spawn_blocking(move || photos::drive_picture(&a.store, &path, size)).await;
    let Ok(Ok(bytes)) = made else {
        return error(404, "no picture");
    };
    let kind = if bytes.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" };
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, kind)
        .header(header::CACHE_CONTROL, "private, no-cache")
        .body(Body::from(bytes))
        .unwrap()
}

/// PUT /api/files/ID/thumb?version=V: StarDocs' picture of the top of page 1 of document ID,
/// taken right after saving version V (thumbs::take says what's refused). `&dark=1`: the same
/// picture drawn for dark mode, kept beside the light one.
async fn put_thumb(app: &Shared, me: Option<auth::User>, file: String, q: &HashMap<String, String>, body: Bytes) -> Response<Body> {
    let version = q.get("version").cloned().unwrap_or_default();
    let dark = q.get("dark").is_some_and(|v| v == "1");
    let r = blocking(app, move |a| {
        let role = sharing::file_role(&a.store, a.auth, me.as_ref(), &file);
        let path = sharing::Access::path_for(&a.store, a.auth, me.as_ref(), &file);
        match path {
            // Card 356 S2: no access answers like a made-up file.
            None => Err(Bad::new(404, "no such file")),
            Some(path) => thumbs::take(&a.store, role, &file, &path, &version, &body, dark),
        }
    })
    .await;
    match r {
        Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
        Some(Err(b)) => error(b.code, &b.msg),
        None => error(500, "server error"),
    }
}

/// After a files request, with accounts: the file list shows only what the person may see, with
/// who owns each thing, their role, stars and when they last opened it, and the tops of "Shared
/// with me".
fn after_files(app: &App, me: &auth::User, m: &str, p: &[String], r: Result<Reply, Bad>) -> Result<Reply, Bad> {
    if !(p.len() == 1 && p[0] == "files" && m == "GET") {
        return r;
    }
    // Card 364 slice 3: the full list comes as rows (`Reply::List`), a folder listing as a value;
    // both get the same marks from `marks` below.
    let (v, rows, code) = match r {
        Ok(Reply::Json(v, code)) => (v, None, code),
        Ok(Reply::List(list, code)) => {
            let store::FileList { files, rest } = *list;
            (Value::Object(rest), Some(files), code)
        }
        other => return other,
    };
    let a = sharing::Access::new(&app.store, true, Some(me));
    let starred = spaces::starred(&app.store, me);
    let opened = spaces::opened(&app.store, me);
    let colours = spaces::colours(&app.store, me);
    let changed = spaces::changed_by(&app.store);
    let mentioned = spaces::mentions(&app.store, me);
    // One read of publiclinks.json per file list (card 237).
    let public_days = publiclink::dates(&app.store);
    let public: std::collections::HashSet<String> = public_days.keys().cloned().collect();
    // card 246: a file shared with me from someone's linked folder is never in the walk; the full
    // list (not a folder listing) still carries its row, so "Shared with me" shows it.
    let mut v = v;
    let mut rows = rows;
    if v.get("lazy").is_none() {
        let have: std::collections::HashSet<String> = match &rows {
            Some(rows) => rows.iter().map(|f| f.id.clone()).collect(),
            None => v["files"].as_array().into_iter().flatten().filter_map(|f| f["id"].as_str().map(str::to_string)).collect(),
        };
        let extra: Vec<store::FileRow> = a
            .shared_roots()
            .1
            .into_iter()
            .filter(|id| !have.contains(id))
            .filter_map(|id| {
                a.file_paths.get(&id).filter(|p| mounts::private_path(p)).and_then(|p| {
                    // Its folder shows as the owner's space only: the linked folder's path stays hidden.
                    app.store.file_row(&id, p).map(|mut row| {
                        row.folder = store::space_of(p).to_string();
                        row
                    })
                })
            })
            .collect();
        match (&mut rows, v["files"].as_array_mut()) {
            (Some(rows), _) => rows.extend(extra),
            (None, Some(list)) => list.extend(extra.iter().map(|r| serde_json::to_value(r).unwrap_or(Value::Null))),
            (None, None) => {}
        }
    }
    // This person's marks on one file; None = not listed for them.
    let marks = |id: &str, folder: &str| -> Option<FileMarks> {
        if !a.file_listed(id) {
            return None;
        }
        let sharing = a.my_file_share(id, public.contains(id)).map(|mut mine| {
            if let Some((since, ends)) = public_days.get(id) {
                mine["public_since"] = json!(since);
                mine["public_ends"] = json!(ends);
            }
            mine
        });
        Some(FileMarks {
            owner: store::space_of(folder).to_string(),
            role: a.file_role(id).name(),
            starred: starred.contains(&format!("f:{id}")),
            shared: a.file_shared(id),
            sharing,
            changed_by: changed.get(id).cloned(),
            opened: opened.get(id).cloned(),
            mentioned_by: mentioned.get(id).and_then(|m| m.get("by")).cloned(),
        })
    };
    // Rows: marked in place, never turned into values (card 364 slice 3).
    let rows: Option<Vec<store::FileRow>> = rows.map(|rows| {
        rows.into_iter()
            .filter_map(|mut f| {
                marks(&f.id, &f.folder)?.onto_row(&mut f);
                Some(f)
            })
            .collect()
    });
    // Taken, not copied: a 46k-file list is never held twice (card 273).
    let files: Vec<Value> = match v["files"].take() {
        Value::Array(a) => a,
        _ => Vec::new(),
    }
    .into_iter()
    .filter_map(|mut f| {
        let id = f["id"].as_str()?.to_string();
        let folder = f["folder"].as_str().unwrap_or("").to_string();
        marks(&id, &folder)?.onto_value(&mut f);
        Some(f)
    })
    .collect();
    let folders: Vec<String> = v["folders"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| f.as_str().map(str::to_string))
        .filter(|f| a.folder_listed(f))
        .collect();
    let info: serde_json::Map<String, Value> = folders
        .iter()
        .map(|f| {
            let id = a.folder_ids.get(f).cloned().unwrap_or_default();
            (f.clone(), json!({ "id": id, "owner": store::space_of(f), "role": a.folder_role(f).name(), "shared": a.folder_shared(f), "sharing": a.my_folder_share(f), "starred": starred.contains(&format!("d:{id}")), "colour": colours.get(&id).cloned().unwrap_or(json!("")) }))
        })
        .collect();
    let (shared_folders, shared_files) = a.shared_roots();
    let shared_roles: serde_json::Map<String, Value> = shared_folders.iter().map(|f| (f.clone(), json!(a.given_folder_role(f).name()))).collect();
    let people: Vec<Value> = auth::users(&app.store).iter().map(|u| json!({ "username": u.username, "name": u.name, "colour": u.colour })).collect();
    let mut result = json!({
        "files": files, "folders": folders, "folder_info": info,
        "shared": { "roles": shared_roles, "folders": shared_folders, "files": shared_files }, "people": people,
    });
    // The Drive folders this account lists in Settings besides My files, in the order listed
    // (Drive shows each as its own top-level entry; each is read only when opened, with
    // ?folder=). Mounted folders that were not added are not listed here: Settings offers them.
    let mut extra: Vec<String> = Vec::new();
    if let Ok(list) = mounts::library_paths(&app.store, me, mounts::Kind::Drive) {
        for (_, root) in list {
            if let mounts::Root::Available(path) = root
                && mounts::private_path(&path)
                && !extra.contains(&path)
            {
                extra.push(path);
            }
        }
    }
    // Card 177 B2: big moves running now that this person can see, as {what: the folder it is
    // going to}. Drive greys these (and all inside them) with "Moving to ..."; the store refuses
    // any change to them (409) until the move ends.
    let moving: serde_json::Map<String, Value> = app
        .store
        .moves_running()
        .into_iter()
        .filter(|(src, _)| a.folder_listed(src) || a.folder_listed(&store::parent_of(src)))
        .map(|(src, to)| (src, json!(to)))
        .collect();
    result["moving"] = Value::Object(moving);
    result["extra_folders"] = json!(extra);
    for key in ["lazy", "q", "capped"] {
        if let Some(x) = v.get(key) {
            result[key] = x.clone();
        }
    }
    for (k, x) in start_fields(&app.store, me) {
        result[k] = x;
    }
    match (rows, result) {
        (Some(files), Value::Object(mut rest)) => {
            rest.remove("files");
            Ok(Reply::List(Box::new(store::FileList { files, rest }), code))
        }
        (_, result) => Ok(Reply::Json(result, code)),
    }
}

/// One person's marks on one file of the list (`after_files`): set the same way on a row of the
/// full list and on a folder listing's value.
struct FileMarks {
    owner: String,
    role: &'static str,
    starred: bool,
    shared: bool,
    sharing: Option<Value>,
    changed_by: Option<Value>,
    opened: Option<Value>,
    mentioned_by: Option<Value>,
}

impl FileMarks {
    fn onto_row(self, f: &mut store::FileRow) {
        f.owner = Some(self.owner);
        f.role = Some(self.role);
        f.starred = Some(self.starred);
        f.shared = Some(self.shared);
        f.sharing = self.sharing;
        f.changed_by = self.changed_by;
        f.opened = self.opened;
        f.mentioned_by = self.mentioned_by;
    }

    fn onto_value(self, f: &mut Value) {
        f["owner"] = json!(self.owner);
        f["role"] = json!(self.role);
        f["starred"] = json!(self.starred);
        f["shared"] = json!(self.shared);
        let optional = [("sharing", self.sharing), ("changed_by", self.changed_by), ("opened", self.opened), ("mentioned_by", self.mentioned_by)];
        for (k, x) in optional {
            if let Some(x) = x {
                f[k] = x;
            }
        }
    }
}

/// Card 312 S5b: the fields of the full file list that say whose space it is, whether they own the
/// server and where My files and Photos are. `/api/files` and `/api/home-start` (what a Photos start
/// asks first, without the file tree) both take them from here, so the two never differ.
fn start_fields(store: &Store, me: &auth::User) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    out.insert("space".into(), json!(me.username));
    out.insert("admin".into(), json!(me.owner));
    if let Some(roots) = mounts::configured_roots(store, me) {
        let path = |root| match root {
            mounts::Root::Available(path) => json!(path),
            mounts::Root::Unavailable => Value::Null,
        };
        out.insert("my_files_library".into(), path(roots.my_files));
        out.insert("photo_library".into(), path(roots.photos));
    }
    out
}

// ---------------------------------------------------------------- the web app's files

fn is_hashed(name: &str) -> bool {
    let b = name.as_bytes();
    (0..b.len()).any(|i| {
        b[i] == b'-'
            && b.len() > i + 17
            && b[i + 1..i + 17].iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
            && matches!(b[i + 17], b'.' | b'_')
    })
}

/// The 16-hex-digit hash segment of a versioned dictionary URL.
fn is_spell_hash(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// The app page of a public link's viewer (`?view=public`, card 355 S3a): the browser sends no
/// request to another site (a tracking picture in a shared file, a stray fetch), so the link,
/// which the page holds, goes nowhere else. No `script-src`/`default-src`: the app's WebAssembly
/// and inline start-up script keep working.
const PUBLIC_VIEWER_CSP: &str = "connect-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; frame-src 'none'; form-action 'none'; frame-ancestors 'none'; base-uri 'self'";

async fn serve_site(site: &Path, path: &str, query: Option<&str>, headers: &HeaderMap) -> Response<Body> {
    let mut rel = PathBuf::new();
    let mut escapes = false;
    // `/spell/<hash>/<lang>/...`: the dictionary files under a URL with the build's hash in it,
    // kept by the browser for good. The hash is dropped here; the plain `/spell/<lang>/...` still works.
    let mut versioned = false;
    for (i, c) in Path::new(path.trim_start_matches('/')).components().enumerate() {
        match c {
            Component::Normal(p) if i == 1 && rel.as_os_str() == "spell" && is_spell_hash(&p.to_string_lossy()) => versioned = true,
            Component::Normal(p) => rel.push(p),
            Component::ParentDir => escapes = true,
            _ => {}
        }
    }
    if rel.as_os_str().is_empty() {
        rel.push("index.html");
    }
    let mut full = site.join(&rel);
    // A folder with its own page (StarDocs in docs/) serves that page.
    if !escapes && full.is_dir() && full.join("index.html").is_file() {
        // `/docs` → `docs/`: the page's files are relative to its folder. The redirect is
        // relative too, so a proxy serving everything under a path of its own still works.
        if !path.ends_with('/') {
            let name = rel.file_name().unwrap_or_default().to_string_lossy();
            let to = format!("{name}/{}", query.map(|q| format!("?{q}")).unwrap_or_default());
            return Response::builder().status(308).header(header::LOCATION, to).body(Body::empty()).unwrap();
        }
        full = full.join("index.html");
    }
    if escapes || !full.is_file() {
        let base = rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if base.contains('.') {
            return error(404, "not found");
        }
        full = site.join("index.html");
        if !full.is_file() {
            return error(404, "not found");
        }
    }
    let name = full.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let kind = match full.extension().and_then(|e| e.to_str()) {
        Some("wasm") => "application/wasm".to_string(),
        Some("ttf") => "font/ttf".to_string(),
        Some("otf") => "font/otf".to_string(),
        Some("woff2") => "font/woff2".to_string(),
        _ => mime_guess::from_path(&full).first_or_octet_stream().to_string(),
    };
    // Pre-compressed copies sit next to the file (release workflow): brotli first, then gzip.
    let accepted = accepted_encodings(headers);
    let mut served = full.clone();
    let mut encoding = None;
    for (token, ext) in [("br", "br"), ("gzip", "gz")] {
        let cand = PathBuf::from(format!("{}.{ext}", full.display()));
        if accepted.iter().any(|a| a == token) && cand.is_file() {
            served = cand;
            encoding = Some(token);
            break;
        }
    }
    let Ok(file) = tokio::fs::File::open(&served).await else {
        return error(404, "not found");
    };
    let Ok(meta) = file.metadata().await else {
        return error(404, "not found");
    };
    let mut b = Response::builder().status(200).header(header::CONTENT_TYPE, kind).header("X-Content-Type-Options", "nosniff");
    b = b.header(header::VARY, "Accept-Encoding");
    if let Some(e) = encoding {
        b = b.header(header::CONTENT_ENCODING, e);
    }
    if query == Some("view=public") {
        b = b.header(header::CONTENT_SECURITY_POLICY, PUBLIC_VIEWER_CSP);
    }
    if name == "index.html" || name == "build.json" {
        b = b.header(header::CACHE_CONTROL, "no-cache");
    } else if versioned || is_hashed(&name) {
        b = b.header(header::CACHE_CONTROL, "public, max-age=31536000, immutable");
    } else {
        // Fonts and other files without a hash in the name: kept by the browser but checked
        // on every use (ETag, a 304 costs a few bytes), so an update is never stale.
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
        let tag = format!("\"{:x}-{:x}-{}\"", meta.len(), mtime, encoding.unwrap_or("id"));
        if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(',').any(|t| t.trim() == tag)) {
            return Response::builder()
                .status(304)
                .header(header::ETAG, tag)
                .header(header::CACHE_CONTROL, "no-cache")
                .header(header::VARY, "Accept-Encoding")
                .body(Body::empty())
                .unwrap();
        }
        b = b.header(header::ETAG, tag).header(header::CACHE_CONTROL, "no-cache");
    }
    // Streamed from disk in 64 KiB pieces, never the whole file in memory.
    let stream = futures_util::stream::unfold(file, |mut f| async move {
        use tokio::io::AsyncReadExt;
        let mut buf = vec![0u8; 64 * 1024];
        match f.read(&mut buf).await {
            Ok(0) | Err(_) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(axum::body::Bytes::from(buf)), f))
            }
        }
    });
    // fuse(): the compression layer polls the body once more after its end, and a bare unfold
    // panics then (the app's own .js/.html came out cut short, so the page never started: card 202).
    b.header(header::CONTENT_LENGTH, meta.len()).body(Body::from_stream(futures_util::StreamExt::fuse(stream))).unwrap()
}

/// The content codings a request accepts (`gzip, br;q=0.5`; a coding with q=0 is refused).
fn accepted_encodings(headers: &HeaderMap) -> Vec<String> {
    let v = headers.get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()).unwrap_or("");
    v.split(',')
        .filter_map(|part| {
            let mut it = part.split(';');
            let name = it.next()?.trim().to_ascii_lowercase();
            let refused = it.any(|p| p.trim().strip_prefix("q=").is_some_and(|q| q.trim().parse::<f32>().is_ok_and(|q| q <= 0.0)));
            (!name.is_empty() && !refused).then_some(name)
        })
        .collect()
}

// ---------------------------------------------------------------- requests

/// Requests whose body can be a whole file (up to MAX_BYTES); every other body is small JSON.
/// A Notes answer as a response: JSON, or a notebook's bytes with its version (ETag).
fn notes_reply(a: Option<notes::Answer>) -> Response<Body> {
    let Some(a) = a else { return error(500, "server error") };
    let mut b = Response::builder().status(a.code).header(header::CACHE_CONTROL, "no-store");
    if let Some(v) = &a.etag {
        b = b.header(header::ETAG, format!("\"{v}\""));
    }
    match a.bytes {
        Some(bytes) => b.header(header::CONTENT_TYPE, "application/json").body(Body::from(bytes)).unwrap(),
        None => b.header(header::CONTENT_TYPE, "application/json").body(Body::from(a.json.to_string())).unwrap(),
    }
}

fn takes_a_file(m: &str, p: &[String]) -> bool {
    let p: Vec<&str> = p.iter().map(String::as_str).collect();
    // A piece of an upload (card 193) is at most this big too.
    matches!(
        (m, p.as_slice()),
        ("POST", ["files"]) | ("PUT", ["files", _]) | ("POST", ["files", _, "add-sheets"]) | ("PUT", ["files", "uploads", _]) | ("PUT", ["notes", _])
    )
}

/// Paths answered before (or without) sign-in: accounts (single sign-on too) and, while
/// setting up, storage.
/// The request after "New from a template": `POST api/templates/<key>?folder=…` becomes
/// `POST api/files?name=<name> (copy).<ext>&folder=…` with the template's file as the body.
type Upload = (Vec<String>, HashMap<String, String>, Bytes);

/// See [`Upload`]; any other request passes through unchanged.
fn template_upload(m: &str, p: Vec<String>, mut q: HashMap<String, String>, body: Bytes) -> Result<Upload, Response<Body>> {
    if p.first().map(String::as_str) != Some("templates") {
        return Ok((p, q, body));
    }
    let t = match (m, p.as_slice()) {
        ("POST", [_, key]) => starbase_templates::find(key).ok_or_else(|| error(404, "no such template"))?,
        _ => return Err(error(404, "not found")),
    };
    let bytes = starbase_templates::bytes(t.key).ok_or_else(|| error(404, "no such template"))?;
    q.insert("name".into(), starbase_templates::upload_name(t));
    q.remove("as_is");
    Ok((vec!["files".into()], q, Bytes::from_static(bytes)))
}

fn before_sign_in(p: &[String]) -> bool {
    matches!(p.first().map(String::as_str), Some("info" | "setup" | "signup" | "login" | "logout" | "me" | "users" | "storage" | "oidc" | "devices"))
}

/// Which body limit a request (past the public links) is read with. Card 336 S1: the route
/// table's `body` column must give the same answer (routes_tests.rs).
fn body_kind(m: &str, p: &[String]) -> routes::Body {
    // Nothing big is read before we know who is asking: accounts and setup bodies are small.
    if !before_sign_in(p) && takes_a_file(m, p) {
        return routes::Body::File;
    }
    // Picture edits and exports: their own, smaller limit, before anything is buffered.
    if p.len() == 3 && p[0] == "photos" && (p[1] == "edits" || p[1] == "export") {
        return routes::Body::PhotosEdit;
    }
    // A new avatar: the picture as chosen (avatar.rs keeps only a small copy).
    if m == "POST" && p.len() == 1 && p[0] == "avatar" {
        return routes::Body::Avatar;
    }
    routes::Body::Small
}

/// Reads a request's body: at most `limit` bytes, within `wait`.
async fn read_body(body: Body, headers: &HeaderMap, limit: u64, wait: Duration) -> Result<Bytes, Response<Body>> {
    let length: u64 = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let too_big = || error(413, if limit == MAX_BYTES { "file too large" } else { "request too large" });
    if length > limit {
        return Err(too_big());
    }
    match tokio::time::timeout(wait, axum::body::to_bytes(body, limit as usize)).await {
        Ok(Ok(b)) => Ok(b),
        Ok(Err(_)) => Err(too_big()),
        Err(_) => Err(error(408, "The request took too long to arrive.")),
    }
}

/// Every request but the live WebSocket. Whatever can change the Drive's file list tells the
/// list cache once it is done (listcache.rs).
async fn handle(State(app): State<Shared>, req: Request) -> Response<Body> {
    // Card 252: someone who was shared a folder or file never sees the owner's folders above it.
    // Card 252 (fail closed): when the stand-ins can't be worked out or the request can't be
    // read, the answer is an error, never an unhidden one.
    // Card 312: how long this request waited for the store lock and held it (lockstat.rs).
    let label = lockstat::route_label(req.method().as_str(), req.uri().path());
    let t0 = std::time::Instant::now();
    let (out, acc) = lockstat::scope(async move {
        let (req, aliases) = match hide_paths_in(&app, req).await {
            Ok(x) => x,
            Err(resp) => return resp,
        };
        let out = handle_paths(State(app), req).await;
        match aliases {
            Some(a) => hide_paths_out(a, out).await,
            None => out,
        }
    })
    .await;
    lockstat::finish(&label, &acc, t0.elapsed().as_millis());
    out
}

/// Card 252: who is asking, and (when they are not the server's owner and something is shared
/// with them) the stand-ins for the shared items' real paths; the request with every stand-in
/// it carries swapped back to the real path (hidepath.rs).
async fn hide_paths_in(app: &Shared, req: Request) -> Result<(Request, Option<Arc<hidepath::Aliases>>), Response<Body>> {
    if !app.auth || !req.uri().path().starts_with("/api/") || req.uri().path().starts_with("/api/public/") {
        return Ok((req, None));
    }
    let a2 = app.clone();
    let headers = req.headers().clone();
    // Card 334 slice 2: the person is worked out here, once, and carried to the routes (`Me`).
    // An inner request made by the server itself (newfile.rs) already carries its outer one's.
    let known = req.extensions().get::<Me>().cloned();
    let (me, aliases) = crate::lockstat::spawn_blocking(move || {
        let me = known.map_or_else(|| current_user(&a2, &headers), |Me(u)| u);
        let aliases = me.as_ref().and_then(|u| hidepath::Aliases::for_user(&a2.store, u));
        (me, aliases)
    })
    .await
    .map_err(|_| error(500, "server error"))?;
    let mut req = req;
    req.extensions_mut().insert(Me(me));
    let Some(aliases) = aliases else { return Ok((req, None)) };
    let (mut parts, body) = req.into_parts();
    if let Some(uri) = aliases.inbound_uri(&parts.uri) {
        parts.uri = uri;
    }
    let json = parts.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|c| c.contains("json"));
    let small =
        parts.headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).is_some_and(|n| n <= 4 << 20);
    let body = if json && small {
        match axum::body::to_bytes(body, 4 << 20).await {
            Ok(b) => match aliases.inbound_json(&b) {
                Some(nb) => {
                    parts.headers.insert(header::CONTENT_LENGTH, nb.len().into());
                    Body::from(nb)
                }
                None => Body::from(b),
            },
            Err(_) => return Err(error(400, "the request couldn't be read")),
        }
    } else {
        body
    };
    Ok((Request::from_parts(parts, body), Some(Arc::new(aliases))))
}

/// Card 252: an answer to someone shared a folder or file: the real paths of what was shared
/// with them swapped for their stand-ins, in JSON and text answers and in the download name.
async fn hide_paths_out(aliases: Arc<hidepath::Aliases>, resp: Response<Body>) -> Response<Body> {
    let (mut parts, body) = resp.into_parts();
    for name in [header::CONTENT_DISPOSITION, header::LOCATION] {
        if let Some(v) = parts.headers.get(&name).and_then(|v| v.to_str().ok()).map(str::to_string)
            && let Some(nv) = aliases.outbound_text(&v)
            && let Ok(h) = header::HeaderValue::from_str(&nv)
        {
            parts.headers.insert(name, h);
        }
    }
    // A file's own folder (read by the apps with the file).
    if let Some(v) = parts.headers.get("x-folder").and_then(|v| v.to_str().ok())
        && let Ok(folder) = serde_json::from_str::<String>(v)
        && let Some(shown) = aliases.shown_path(&folder)
        && let Ok(h) = header::HeaderValue::from_str(&json_ascii(&shown))
    {
        parts.headers.insert("x-folder", h);
    }
    let kind = parts.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    // Only JSON answers carry paths in fields; text answers (file previews) are the file's own
    // content and are sent as they are.
    if !kind.contains("json") || parts.headers.contains_key(header::CONTENT_ENCODING) || parts.status == axum::http::StatusCode::SWITCHING_PROTOCOLS {
        return Response::from_parts(parts, body);
    }
    let Ok(b) = axum::body::to_bytes(body, usize::MAX).await else {
        return error(500, "server error");
    };
    match crate::lockstat::spawn_blocking(move || aliases.outbound(&b).map(Bytes::from).unwrap_or(b)).await {
        Ok(nb) => {
            if parts.headers.contains_key(header::CONTENT_LENGTH) {
                parts.headers.insert(header::CONTENT_LENGTH, nb.len().into());
            }
            Response::from_parts(parts, Body::from(nb))
        }
        Err(_) => error(500, "server error"),
    }
}

async fn handle_paths(State(app): State<Shared>, req: Request) -> Response<Body> {
    // A new file from the "New" popup (card 293): made through the upload path below.
    if req.method() == Method::POST && req.uri().path() == "/api/new" {
        return newfile::handle(app, req).await;
    }
    let parts: Vec<String> = req.uri().path().split('/').filter(|x| !x.is_empty()).map(str::to_string).collect();
    let touches = parts.first().is_some_and(|a| a == "api") && listcache::may_change(req.method().as_str(), &parts[1..]);
    // Card 312 P2: any finished API write (stars, albums, Keep, marks, moves...) dates the kept
    // Look-alikes answers of this server folder; a GET never does.
    let writes = parts.first().is_some_and(|a| a == "api") && !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let root = writes.then(|| app.store.root.clone());
    // Card 346 S3: who the request is for (with accounts), so a change drops only the kept lists
    // it can change (listcache::scope_of; no person = every list).
    let me = req.extensions().get::<Me>().and_then(|m| m.0.as_ref()).map(|u| u.username.clone());
    let method = req.method().as_str().to_string();
    let out = handle_inner(State(app), req).await;
    if let Some(root) = root {
        photos::lookalike_cache::changed(&root);
    }
    if touches {
        if listcache::keeps_visibility(&parts[1..]) {
            listcache::changed_not_visibility();
        } else {
            listcache::touched(listcache::scope_of(&method, &parts[1..], me.as_deref()));
        }
    }
    out
}

async fn handle_inner(State(app): State<Shared>, req: Request) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let (method, uri, headers) = (parts.method, parts.uri, parts.headers);
    let peer = guard::peer(&parts.extensions);
    // Card 334 slice 2: who `handle` worked out for this request (read below, after the routes
    // that never need it).
    let known_me = parts.extensions.get::<Me>().cloned();
    // The inner upload of `api/new`: the server's own content (newfile.rs).
    let made_here = parts.extensions.get::<newfile::MadeHere>().is_some();
    let ask = Ask { ip: guard::client_ip(peer, &headers, guard::config()), secure: guard::secure(peer, &headers, guard::config()) };
    let path = uri.path().to_string();
    if path == "/healthz" {
        return Response::builder().header(header::CONTENT_TYPE, "text/plain").body(Body::from("ok")).unwrap();
    }
    // The page where a desktop app is allowed in (devices.rs), with or without the web app.
    if path == "/api/connect" && (method == Method::GET || method == Method::HEAD) {
        return Response::builder()
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-store")
            .body(Body::from(CONNECT_PAGE))
            .unwrap();
    }
    if let Some(site) = &app.site
        && !path.starts_with("/api/")
        // HEAD too (status checks use it); hyper leaves the body out of a HEAD reply.
        && (method == Method::GET || method == Method::HEAD)
    {
        return serve_site(site, &path, uri.query(), &headers).await;
    }
    let parts: Vec<String> = path.split('/').filter(|x| !x.is_empty()).map(|x| percent_decode_str(x).decode_utf8_lossy().into_owned()).collect();
    if parts.first().map(String::as_str) != Some("api") {
        return error(404, "not found");
    }
    let p: Vec<String> = parts[1..].to_vec();
    let mut q = HashMap::new();
    for (k, v) in form_urlencoded::parse(uri.query().unwrap_or("").as_bytes()) {
        q.entry(k.into_owned()).or_insert_with(|| v.into_owned());
    }
    // A public link (publiclink.rs): no account needed.
    if p.first().map(String::as_str) == Some("public") && p.len() >= 2 {
        let token = p[1].clone();
        let mut held: Option<publiclink::Place> = None;
        let reply = if method == Method::POST && p.len() == 2 {
            // The password page's form: a small body, no account.
            let b = match read_body(body, &headers, 4096, SMALL_WAIT).await {
                Ok(b) => b,
                Err(resp) => return resp,
            };
            let pw = form_urlencoded::parse(&b).find(|(k, _)| k == "pw").map(|(_, v)| v.into_owned()).unwrap_or_default();
            // Card 355 S3a: wrong passwords per link are limited (the right one waits too once
            // they run out), and the slow check runs outside the store lock.
            let key = format!("public-link:{token}");
            if !guard::LIMITS.can(&key, guard::PUBLIC_LINK_PASSWORD) {
                return too_many();
            }
            let t = token.clone();
            match blocking(&app, move |a| publiclink::unlock_start(&a.store, &t)).await {
                None => None,
                Some(publiclink::Unlock::Done(r)) => Some(r),
                Some(publiclink::Unlock::Check(hash)) => {
                    let h = hash.clone();
                    let Some(right) = slow(move || auth::verify(&pw, Some(&h))).await else { return error(500, "server error") };
                    if !right {
                        guard::LIMITS.take(&key, guard::PUBLIC_LINK_PASSWORD);
                    }
                    blocking(&app, move |a| publiclink::unlock_finish(&a.store, &token, &hash, right)).await
                }
            }
        } else if method == Method::GET || method == Method::HEAD {
            let what = p.get(2..).map(|r| r.join("/")).unwrap_or_default();
            let cookies = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).collect::<Vec<_>>().join(";");
            let what2 = what.clone();
            let viewer = headers.get("x-starbase-viewer").is_some_and(|v| v.as_bytes() == b"1");
            // The checks run under the store lock; the file's bytes are read after it is dropped
            // (card 355 S3a2), so an anonymous download never holds up anyone's files.
            let planned = blocking(&app, move |a| {
                let visit = publiclink::Visit { site: a.site.as_deref(), viewer };
                publiclink::serve_plan(&a.store, &token, &what, &publiclink::grant_in(&cookies, &token), visit)
            })
            .await;
            match planned {
                Some(publiclink::Served::Done(r)) => Some(r),
                Some(publiclink::Served::Read(read)) => {
                    // Card 355 S3a4: only so many anonymous reads at once, in all and per address.
                    // A HEAD reads nothing, so it needs no place.
                    let head = method == Method::HEAD;
                    let who = ask.ip.map_or_else(|| "?".to_string(), guard::ip_prefix);
                    let place = if head { None } else { publiclink::Reads::of(&app.store).enter(&who) };
                    if !head && place.is_none() {
                        Some(publiclink::busy(&what2))
                    } else {
                        let app2 = app.clone();
                        // The place moves INTO the blocking read: if the client goes away while it runs,
                        // the read still finishes and only then frees the place.
                        let r = crate::lockstat::spawn_blocking(move || {
                            let place = place;
                            let r = read.run(&app2.store, head);
                            (r, place)
                        })
                        .await
                        .ok();
                        r.map(|(r, p)| {
                            held = p;
                            r
                        })
                    }
                }
                None => None,
            }
        } else {
            return error(405, "method not allowed");
        };
        return match reply {
            Some(r) => {
                let csp = if r.script {
                    "sandbox allow-scripts allow-same-origin; default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; script-src 'self'"
                } else if r.form {
                    "sandbox allow-forms allow-same-origin; default-src 'none'; style-src 'unsafe-inline'; form-action 'self'"
                } else {
                    "sandbox allow-same-origin; default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; frame-src 'self'"
                };
                let mut b = Response::builder()
                    .status(r.code)
                    .header(header::CONTENT_TYPE, r.content_type)
                    .header(header::CACHE_CONTROL, "no-store")
                    .header("x-content-type-options", "nosniff")
                    .header("content-security-policy", csp);
                if let Some(d) = r.disposition {
                    b = b.header(header::CONTENT_DISPOSITION, d);
                }
                if let Some(c) = r.set_cookie {
                    b = b.header(header::SET_COOKIE, c);
                }
                if let Some(l) = r.location {
                    b = b.header(header::LOCATION, l);
                }
                // HEAD answers as GET does, without the body. A streamed file keeps its length.
                if let Some(st) = &r.stream {
                    b = b.header(header::CONTENT_LENGTH, st.len);
                }
                if r.code == 503 {
                    b = b.header(header::RETRY_AFTER, "5");
                }
                let content = match r.stream {
                    _ if method == Method::HEAD => Body::empty(),
                    Some(st) => st.into_body(),
                    None => {
                        if held.is_some() {
                            b = b.header(header::CONTENT_LENGTH, r.body.len());
                        }
                        Body::from(r.body)
                    }
                };
                // The place in the read queue is kept until the body has been sent (or dropped).
                let content = match held {
                    Some(place) => publiclink::holding(content, place),
                    None => content,
                };
                b.body(content).unwrap()
            }
            None => error(500, "server error"),
        };
    }
    let m = method.as_str().to_string();
    // Nothing is read (a body can be big) before we know who is asking: only the account and
    // setup requests come before sign-in, with small bodies.
    let early = before_sign_in(&p);
    // Card 334 slice 2: the person `handle` worked out for this request (`Me`), not read again
    // by every check below.
    let mut me = match known_me {
        Some(Me(u)) => u,
        None => current_user(&app, &headers),
    };
    if !early && app.auth && me.is_none() {
        return please_sign_in(&app, &headers);
    }
    let kind = body_kind(&m, &p);
    let body: Bytes = if kind == routes::Body::File {
        let Ok(_turn) = BIG_AT_ONCE.acquire().await else { return error(503, "server busy") };
        let b = match read_body(body, &headers, MAX_BYTES, BIG_WAIT).await {
            Ok(b) => b,
            Err(resp) => return resp,
        };
        // A file can take minutes to arrive: whoever signed out or was removed meanwhile is
        // judged again before it is kept (as before this card).
        me = current_user(&app, &headers);
        b
    } else {
        let avatar = kind == routes::Body::Avatar;
        let limit = match kind {
            routes::Body::PhotosEdit => photos::edits::MAX_BODY as u64,
            routes::Body::Avatar => avatar::MAX_UPLOAD as u64,
            _ => SMALL_BYTES,
        };
        let b = match read_body(body, &headers, limit, if avatar { BIG_WAIT } else { SMALL_WAIT }).await {
            Ok(b) => b,
            Err(resp) => return resp,
        };
        // Card 334 slice 3 (review of #963): any write is judged again once its body has arrived
        // (an avatar can take minutes, a small body up to SMALL_WAIT), so a person signed out or
        // removed meanwhile is refused before anything is written. Reads keep the one lookup.
        if m != "GET" && m != "HEAD" {
            me = current_user(&app, &headers);
        }
        b
    };
    // New from a template: made exactly like an upload of the template's file, so the folder
    // checks, naming ("CV (copy).docx", then "(2)") and reply are the Drive's own.
    let (p, q, body) = match template_upload(&m, p, q, body) {
        Ok(x) => x,
        Err(resp) => return resp,
    };
    if let Some(resp) = accounts(&app, me.clone(), &m, &p, &q, &headers, &body, ask).await {
        return resp;
    }
    if p.first().map(String::as_str) == Some("storage") && p.len() == 1 && (m == "GET" || m == "POST") {
        return storage(&app, &m, me, &body, &q, ask).await;
    }
    if app.auth && me.is_none() {
        return please_sign_in(&app, &headers);
    }
    // How each storage folder hears about outside changes (Settings > Storage, card 26-A).
    if m == "GET" && p.len() == 2 && p[0] == "storage" && p[1] == "watch" {
        if app.auth && !me.as_ref().is_some_and(|u| u.owner) {
            return error(403, "Only the owner of this server can see this.");
        }
        // Card 303: a drive's `+<id>` is for its members only, never in this list.
        let roots: Vec<_> = changesource::status().into_iter().filter(|r| !sharing::drive_top(&r.label)).collect();
        return send_json(&json!({ "roots": roots }), 200);
    }
    // Card 303 sweep, in one place: reading a file in a shared drive one is not in (the server
    // owner too) answers exactly as an id with no file does: status, body and headers, every route.
    // Every method (review M1) and every route (review 4: photos info/edits/rotate/export missed
    // it): each id in the path or query is judged here, once, by sharing::hide_unseen_ids.
    // Review 5: the rule itself lives in sharing::Access (a drive file one is not in is not in
    // one's view at all), which every route, body ids included, judges ids by; this rewrite stays
    // as belt and braces for routes that look a path up from the store, not from the view.
    // Only a request naming a drive file's id pays for it (the index snapshot decides, no store
    // lock, no blocking hop); if the check can't run, the request is refused, never let through.
    let (mut p, mut q) = (p, q);
    if app.auth && sharing::names_a_drive_file(&app.store, &p, &q) {
        let (app2, me2) = (app.clone(), me.clone());
        match crate::lockstat::spawn_blocking(move || {
            sharing::hide_unseen_ids(&app2.store, me2.as_ref(), &mut p, &mut q);
            (p, q)
        })
        .await
        {
            Ok((p2, q2)) => (p, q) = (p2, q2),
            Err(_) => return error(503, "the server is busy"),
        }
    }
    // Notes' own store (card 311): never through Drive's routes.
    if p.first().map(String::as_str) == Some("notes") {
        let space = match (&me, app.auth) {
            (Some(u), true) => u.username.clone(),
            (None, true) => return please_sign_in(&app, &headers),
            _ => String::new(),
        };
        let if_match = headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()).map(str::to_string);
        let (m, p, q, body) = (m.clone(), p.clone(), q.clone(), body.clone());
        let a = blocking(&app, move |a| notes::route(&a.store, &space, &m, &p, &q, if_match.as_deref(), &body)).await;
        return notes_reply(a);
    }
    // Card 355 S2: "Ada shared Budget.xlsx with you" notices, the signed-in person's own only.
    if p.len() == 1 && p[0] == "share-notices" {
        let who = match (&me, app.auth) {
            (Some(u), true) => u.clone(),
            (None, true) => return please_sign_in(&app, &headers),
            _ => return error(404, "There are no share notices without accounts."),
        };
        let (m, body) = (m.clone(), body.clone());
        return blocking(&app, move |a| sharenotices::route(&a.store, &who, &m, &body))
            .await
            .unwrap_or_else(|| error(500, "Something went wrong. Please try again."));
    }
    // Shared drives (card 303): their own records; one "not available" answer for missing and not mine.
    if p.first().map(String::as_str) == Some("drives") {
        let who = match (&me, app.auth) {
            (Some(u), true) => u.username.clone(),
            _ => String::new(),
        };
        let changes = m != "GET";
        let (m, p, q, body) = (m.clone(), p.clone(), q.clone(), body.clone());
        let resp = blocking(&app, move |a| drives::route(&a.store, &who, &m, &p, &q, &body))
            .await
            .unwrap_or_else(|| error(500, "Something went wrong. Please try again."));
        // Card 303 8a (G1): members changed, someone left or the drive went: open live files check
        // at once who may still edit (a demoted Editor gets the view-only file, a removed one goes).
        if changes && resp.status().is_success() {
            app.rooms.recheck_access();
        }
        return resp;
    }
    // A second grammar pass by LanguageTool, when one is set up (grammar.rs).
    if let Some(resp) = grammar::route(&m, &p, app.auth, me.as_ref(), ask.ip, &body).await {
        return resp;
    }
    // The file list and the storage total: kept a few seconds per person (listcache.rs).
    let cache_key =
        (!app.auth || me.is_some()).then(|| listcache::key(&app.store.root, me.as_ref().map_or("", |u| u.username.as_str()), &m, &p, &q)).flatten();
    if let Some(b) = cache_key.as_deref().and_then(listcache::get) {
        return send_json_bytes(b, 200);
    }
    // One build at a time per key: those that come meanwhile wait here (not on the store lock)
    // and use its answer, which already has every change finished before they came.
    let came_at = listcache::start();
    let _turn = match cache_key.as_deref() {
        Some(k) => Some(listcache::turn(k).await),
        None => None,
    };
    if let Some(b) = cache_key.as_deref().and_then(|k| listcache::get_since(k, came_at)) {
        return send_json_bytes(b, 200);
    }
    // Two builds in a row just failed: don't make every waiter try (and fail) in turn.
    if cache_key.as_deref().is_some_and(listcache::failing) {
        return error(503, "the list could not be worked out, try again in a moment");
    }
    let cache_gen = listcache::start();
    if let Some(resp) = contentsearch::route(&app, &m, &p, &q, me.clone()).await {
        return resp;
    }
    if let Some(resp) = findpath::route(&app, &m, &p, &q, me.clone()).await {
        return resp;
    }
    if let Some(resp) = photos::locked::route(&app, &m, &p, me.clone(), ask.ip, &body).await {
        return resp;
    }
    // Photos: folder listings with EXIF dates, thumbnails, edits, the index's status (photos/).
    if let Some(resp) = photos::routes::route(&app, &m, &p, &q, me.clone(), &headers, &body).await {
        return resp;
    }
    if p.first().map(String::as_str) == Some("backup") && p.len() <= 2 {
        return backup_api(&app, &m, &p, me, &body, headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()).map(str::to_string)).await;
    }
    if m == "POST" && p.len() == 3 && p[0] == "files" && p[2] == "add-sheets" {
        return add_sheets(&app, me, p[1].clone(), &q, body).await;
    }
    if m == "GET" && p.len() == 3 && p[0] == "files" && p[2] == "thumb" {
        return thumb(&app, me, p[1].clone(), &headers, q.get("dark").is_some_and(|v| v == "1")).await;
    }
    if m == "GET" && p.len() == 3 && p[0] == "files" && p[2] == "picture" {
        let size = if q.get("size").is_some_and(|v| v == "256") { 256 } else { 1024 };
        return picture(&app, me, p[1].clone(), size).await;
    }
    if m == "PUT"
        && p.len() == 2
        && p[0] == "files"
        && let Some(resp) = commenting::put(
            &app,
            me.clone(),
            p[1].clone(),
            headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()).map(str::to_string),
            headers.get("x-comment-ids").and_then(|v| v.to_str().ok()).map(str::to_string),
            body.clone(),
        )
        .await
    {
        if resp.status().is_success()
            && let Some(me) = &me
        {
            let (who, id) = (me.username.clone(), p[1].clone());
            blocking(&app, move |a| activity::note(&a.store, &id, &who, "commented", "")).await;
        }
        return resp;
    }
    if m == "PUT" && p.len() == 3 && p[0] == "files" && p[2] == "thumb" {
        return put_thumb(&app, me, p[1].clone(), &q, body).await;
    }
    // Files that aren't spreadsheets or documents: previews, and downloads streamed from disk
    // (preview.rs says how they are kept safe).
    if m == "GET" && p.len() == 3 && p[0] == "files" && p[2] == "preview" {
        return preview::preview(&app, me, p[1].clone(), &headers).await;
    }
    // A playable copy of a video the browser can't play as it is (playable.rs).
    if (m == "GET" || m == "POST") && p.len() == 3 && p[0] == "files" && p[2] == "playable" {
        return playable::route(&app, me, p[1].clone(), m == "POST").await;
    }
    // Tags and cover of a sound file (audiotags.rs).
    if m == "GET" && p.len() == 3 && p[0] == "files" && p[2] == "tags" {
        return audiotags::tags(&app, me, p[1].clone()).await;
    }
    if m == "GET" && p.len() == 3 && p[0] == "files" && p[2] == "cover" {
        return audiotags::cover(&app, me, p[1].clone()).await;
    }
    if m == "GET" && p.len() == 4 && p[0] == "files" && p[2] == "playable" && p[3] == "raw" {
        return playable::raw(&app, me, p[1].clone(), &headers).await;
    }
    if m == "GET" && p.len() == 1 && p[0] == "zip" {
        return zipdl::zip(&app, me, &q).await;
    }
    if m == "POST" && p.len() == 1 && p[0] == "zip" {
        return zipdl::zip_post(&app, me, &body).await;
    }
    if m == "GET" && p.len() == 3 && p[0] == "files" && p[2] == "raw" {
        return preview::raw(&app, me, p[1].clone(), &headers).await;
    }
    if m == "GET" && p.len() == 2 && p[0] == "files" && preview::is_other(&app, p[1].clone()).await {
        return preview::download(&app, me, p[1].clone(), &headers).await;
    }
    // StarDocs reads a document with a plain GET (spreadsheets open through their live room,
    // which notes this itself): it counts as opened, for Recent.
    if m == "GET"
        && p.len() == 2
        && p[0] == "files"
        && let Some(u) = me.clone()
    {
        let id = p[1].clone();
        blocking(&app, move |a| {
            if sharing::Access::path_for(&a.store, a.auth, Some(&u), &id).is_some_and(|path| store::is_doc(&path)) {
                let _ = spaces::note_opened(&a.store, &u, &id);
            }
        })
        .await;
    }
    let q = match gate(&app, &m, &p, q, me.clone(), &body).await {
        Ok(q) => q,
        Err(resp) => {
            // Sharing is answered inside the gate: open live rooms check access straight away.
            if m == "POST" && p.last().is_some_and(|l| l == "sharing") && resp.status().is_success() {
                app.rooms.recheck_access();
                app.rooms.reread_imports();
                if let (Some(me), true) = (&me, p.len() == 3 && p[0] == "files") {
                    let (who, id) = (me.username.clone(), p[1].clone());
                    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
                    blocking(&app, move |a| {
                        for (kind, detail) in activity::from_sharing(&body) {
                            activity::note(&a.store, &id, &who, kind, &detail);
                        }
                    })
                    .await;
                }
            }
            return resp;
        }
    };
    let if_match = headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()).map(str::to_string);
    // A file replaced through the API (a version restored) is read again by its live room.
    let restored = m == "POST" && p.len() == 5 && p[0] == "files" && p[2] == "versions" && p[4] == "restore";
    let replaced = ((m == "PUT" && p.len() == 2 && p[0] == "files") || restored).then(|| p[1].clone());
    // A file uploaded from this computer, or a copy, came from outside: its external content
    // stays blocked for the person who brought it in until they allow it.
    let from_outside = !made_here
        && ((m == "POST"
            && ((p.len() == 1 && p[0] == "files" && (q.get("as_is").is_some_and(|v| v == "1") || q.get("imported").is_some_and(|v| v == "1")))
                || (p.len() == 3 && p[0] == "files" && p[2] == "copy")))
            // The last piece of an upload in pieces (card 193): a file from outside, as an upload.
            || (m == "PUT" && p.len() == 3 && p[0] == "files" && p[1] == "uploads"));
    let (m2, p2) = (m.clone(), p.clone());
    let act_q = q.clone();
    let app2 = app.clone();
    let me2 = me.clone();
    #[cfg(test)]
    let inject_fault = cache_key.as_deref().is_some_and(listcache::test_should_fail);
    let out = crate::lockstat::spawn_blocking(move || {
        // A folder inside an extra folder is read only for someone that extra folder is granted to.
        if m == "GET" && p.len() == 1 && p[0] == "files" && q.contains_key("folder") && app2.store.spaces {
            let folder = q.get("folder").map(String::as_str).unwrap_or("");
            // ...or for someone a folder at or above it is shared with (card 246); the listing is
            // then cut down to what they may see like any other (`after_files`).
            let granted = me2.as_ref().is_some_and(|u| {
                mounts::choices(&app2.store, u).values().any(|root| mounts::within(folder, root))
                    || (mounts::private_path(folder) && sharing::Access::new(&app2.store, true, Some(u)).folder_listed(folder))
            });
            if !granted {
                return Err(store::Bad::new(404, "no such folder"));
            }
        }
        // The full list (card 273): reading 46k files' sizes and dates needs no store lock, so a
        // new folder or a save never waits for a big library's list.
        if m == "GET" && p.len() == 1 && p[0] == "files" && !q.contains_key("folder") {
            #[cfg(test)]
            if inject_fault {
                return Err(store::Bad::new(500, "test: the build failed"));
            }
            // Card 312 S1: not even the walk does now; it is applied under the lock only if no
            // write to the ids came in meanwhile (Store::list_snapshot_unlocked).
            // Card 364 slice 3: one whole-tree build at a time per store (the kept-list turn is per
            // person); each build is rows written straight into the reply, no value per file.
            let _one = listcache::whole_tree_turn(&app2.store.root);
            let snap = app2.store.list_snapshot_unlocked(app2.lock);
            return snap.map(|s| Reply::List(Box::new(app2.store.list_rows(s)), 200));
        }
        // The Bin page: its bins (server folders may be slow shares) are listed before the store
        // lock, with a time limit per share, so a hung share never holds up everyone's files.
        if m == "GET"
            && p.len() == 1
            && p[0] == "bin"
            && let Some(listing) = app2.store.bin_page_listing(&q)
        {
            let _g = app2.lock.lock().unwrap_or_else(|e| e.into_inner());
            return app2.store.bin_page(&q, listing);
        }
        // The Delete forever / Empty Bin confirm's count and size (card 148 step 1): picked under
        // the store lock, measured after it.
        if p.len() == 2 && p[0] == "bin" && p[1] == "summary" && (m == "GET" || m == "POST") {
            let listing = app2.store.bin_page_listing(&q).ok_or_else(|| store::Bad::new(400, "which bin?"))?;
            let pick = {
                let _g = app2.lock.lock().unwrap_or_else(|e| e.into_inner());
                app2.store.bin_summary_pick(&q, &body, listing)?
            };
            return Ok(Reply::Json(app2.store.bin_summary_size(pick), 200));
        }
        let _g = app2.lock.lock().unwrap_or_else(|e| e.into_inner());
        let r = app2.store.route(&m, &p, &q, if_match.as_deref(), &body);
        drop(_g);
        // Card 318: a "being moved" refusal names what moves only to someone who may see it.
        r.map_err(|b| place::worded_for_user(&app2.store, app2.auth, me2.as_ref(), b))
    })
    .await;
    match out {
        Ok(mut r) => {
            if let (Some(id), Ok(Reply::Json(_, 200))) = (&replaced, &r) {
                app.rooms.replaced(id);
            }
            if let (Some(id), Ok(Reply::Json(_, 409))) = (&replaced, &r) {
                let who = me.as_ref().map_or_else(|| "a guest".to_string(), |u| u.username.clone());
                let id = id.clone();
                blocking(&app, move |a| log::note(&a.store, &format!("CONFLICT: {who} saved file {id} from an older copy (the tab wasn't live); the tab keeps their changes as a conflicted copy"))).await;
            }
            // Who changed it last (Details): a save through the API, or a new file / copy.
            if let Some(me) = &me {
                let made = match (&r, m2.as_str(), p2.as_slice()) {
                    (Ok(Reply::Json(_, 200)), "PUT", [_, id]) => Some(id.clone()),
                    (Ok(Reply::Json(_, 200)), "POST", [_, id, _, _, _]) if restored => Some(id.clone()),
                    (Ok(Reply::Json(v, 200 | 201)), "POST", [_] | [_, _, _]) if p2[0] == "files" => {
                        v.get("id").and_then(Value::as_str).map(str::to_string)
                    }
                    // The last piece of an upload (card 193): a new file, like POST files.
                    (Ok(Reply::Json(v, 201)), "PUT", [_, u, _]) if u == "uploads" => v.get("id").and_then(Value::as_str).map(str::to_string),
                    _ => None,
                };
                // Activity (Details): what was done, by whom.
                if let (Ok(Reply::Json(v, 200 | 201)), true) = (&r, p2.first().is_some_and(|f| f == "files")) {
                    let ev: Option<(String, &str, String)> = match (m2.as_str(), p2.as_slice()) {
                        ("PUT", [_, id]) => Some((id.clone(), "edited", String::new())),
                        ("POST", [_]) => v.get("id").and_then(Value::as_str).map(|i| (i.to_string(), "created", String::new())),
                        ("PUT", [_, u, _]) if u == "uploads" => {
                            v.get("id").and_then(Value::as_str).map(|i| (i.to_string(), "created", String::new()))
                        }
                        ("POST", [_, _, c]) if c == "copy" => {
                            v.get("id").and_then(Value::as_str).map(|i| (i.to_string(), "created", "a copy".to_string()))
                        }
                        ("POST", [_, id, c]) if c == "rename" => Some((id.clone(), "renamed", act_q.get("name").cloned().unwrap_or_default())),
                        ("POST", [_, id, c]) if c == "move" => Some((id.clone(), "moved", act_q.get("folder").cloned().unwrap_or_default())),
                        ("POST", [_, id, _, v, c]) if c == "restore" => Some((id.clone(), "restored", v.clone())),
                        ("DELETE", [_, id]) => Some((id.clone(), "trashed", String::new())),
                        _ => None,
                    };
                    if let Some((fid, kind, detail)) = ev {
                        let who = me.username.clone();
                        blocking(&app, move |a| activity::note(&a.store, &fid, &who, kind, &detail)).await;
                    }
                }
                if let Some(id) = made {
                    let who = me.username.clone();
                    if from_outside {
                        let (u, id) = (me.clone(), id.clone());
                        blocking(&app, move |a| spaces::set_external(&a.store, &u, &id, false)).await;
                    }
                    blocking(&app, move |a| spaces::note_changed(&a.store, &id, &who)).await;
                }
            }
            // Sharing changed, or something moved (ownership follows the folder): open live rooms
            // check everyone's access again now, rather than at their next 30-second check.
            if r.is_ok()
                && (m2 == "DELETE" || m2 == "POST")
                && p2.last().is_some_and(|l| m2 == "DELETE" || matches!(l.as_str(), "sharing" | "move" | "rename" | "restore"))
            {
                app.rooms.recheck_access();
            }
            // IMPORTRANGE (card #73): a file replaced whole (saved or uploaded through the API, a
            // version restored) or binned: the open files importing from it read it again. Other
            // changes that can take access away (sharing, a move, a folder binned or put back):
            // every open file reads its imports again with the allower's rights now.
            if matches!(r, Ok(Reply::Json(_, 200))) && p2.first().is_some_and(|f| f == "files" || f == "folders" || f == "bin") {
                match (m2.as_str(), p2.as_slice()) {
                    ("PUT" | "DELETE", [f, id]) if f == "files" => app.rooms.source_replaced(&app, id),
                    ("POST", [f, id, _, _, _]) if f == "files" && restored => app.rooms.source_replaced(&app, id),
                    ("DELETE", _) => app.rooms.reread_imports(),
                    ("POST", [.., l]) if matches!(l.as_str(), "sharing" | "move" | "restore") => app.rooms.reread_imports(),
                    _ => {}
                }
            }
            if app.auth
                && let Some(me) = me
            {
                // The list's sharing marks only read (files written whole, by rename): no store lock,
                // so writers don't wait for 46k rows to be marked (card 273).
                let a2 = app.clone();
                r = if m2 == "GET" {
                    crate::lockstat::spawn_blocking(move || after_files(&a2, &me, &m2, &p2, r)).await.unwrap_or(Err(Bad::new(500, "server error")))
                } else {
                    blocking(&app, move |app| after_files(app, &me, &m2, &p2, r)).await.unwrap_or(Err(Bad::new(500, "server error")))
                };
            }
            let kept = match (&cache_key, &r) {
                (Some(_), Ok(Reply::Json(v, 200))) => Some(serde_json::to_vec(v).unwrap_or_default()),
                (Some(_), Ok(Reply::List(list, 200))) => Some(list.to_bytes()),
                _ => None,
            };
            if let (Some(k), Some(b)) = (&cache_key, kept) {
                let b = axum::body::Bytes::from(b);
                let k = k.clone();
                drop(r);
                listcache::put(k, cache_gen, b.clone());
                return send_json_bytes(b, 200);
            }
            // Only server failures count: a correct 400/404 answer must not make the next asker get a 503.
            let server_failure = match &r {
                Ok(Reply::Json(_, c)) => *c >= 500,
                Ok(_) => false,
                Err(b) => b.code >= 500,
            };
            if server_failure && let Some(k) = &cache_key {
                listcache::failed(k);
            }
            reply(r)
        }
        Err(_) => error(500, "server error"),
    }
}

/// Every route, behind the checks in guard.rs (cross-site requests, host names, how many at
/// once, safety headers). Bodies are read and limited by handle() itself.
/// Starts the folder change source (changesource.rs) for My files and every server folder: a
/// change reported in one drops the kept file lists of the store (listcache.rs).
fn start_change_source(store: &Store) {
    let mut specs = vec![changesource::RootSpec { label: "My files".into(), path: store.root.clone(), must_be_mount: false }];
    let mut rel = vec![String::new()];
    for f in mounts::server_folders(store) {
        specs.push(changesource::RootSpec { label: f.path.clone(), path: store.root.join(&f.path), must_be_mount: true });
        rel.push(f.path);
    }
    let root = store.root.clone();
    let on_change: changesource::OnChange = Arc::new(move |i: usize, folder: &str| {
        let base = rel.get(i).map_or("", String::as_str);
        let full = if base.is_empty() {
            folder.to_string()
        } else if folder.is_empty() {
            base.to_string()
        } else {
            store::join(base, folder)
        };
        listcache::folder_changed(&root, &full);
        // Card 296: open tabs showing that folder read it again.
        folderlive::folder_changed(&root, &full);
    });
    // Watching a big local tree folder by folder takes a while: not before the server answers.
    let started = std::thread::Builder::new().name("changesource-start".into()).spawn(move || {
        let source = changesource::ChangeSource::start(specs, changesource::Config::default(), changesource::probe, on_change);
        for r in source.status() {
            println!("Folder changes: {}: {:?} ({})", r.label, r.method, r.reason);
        }
        let _ = changesource::SOURCE.set(source);
    });
    if let Err(e) = started {
        eprintln!("Folder changes: not watched ({e})");
    }
}

fn router(app: Shared) -> Router {
    Router::new()
        .route("/api/live", axum::routing::get(live::ws))
        .route("/api/folders/live", axum::routing::get(folderlive::ws))
        .fallback(handle)
        .with_state(app)
        .layer(axum::extract::DefaultBodyLimit::disable())
        .layer(axum::middleware::from_fn(guard::middleware))
        .layer(compress::layer())
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}

/// `starsheets-server healthcheck`: exits 0 when the server on PORT answers /healthz
/// (for Docker's HEALTHCHECK; the image has no curl or wget).
fn healthcheck() -> ! {
    use std::io::{Read, Write};
    let port = env("PORT", "8080");
    let ok = std::net::TcpStream::connect_timeout(&format!("127.0.0.1:{port}").parse().expect("port"), Duration::from_secs(4))
        .and_then(|mut s| {
            s.set_read_timeout(Some(Duration::from_secs(4)))?;
            s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
            let mut buf = [0u8; 16];
            let n = s.read(&mut buf)?;
            Ok(buf[..n].starts_with(b"HTTP/1.1 200") || buf[..n].starts_with(b"HTTP/1.0 200"))
        })
        .unwrap_or(false);
    std::process::exit(if ok { 0 } else { 1 })
}

/// `starsheets-server photos-decisions --dry-run --index PATH` (card 332): the decision move's
/// export and check on an in-memory copy of a photo index file; prints the counts, skipped items
/// and the result, writes nothing. Exit 0 = the check passed, 1 = it failed or couldn't run.
fn photos_decisions() -> ! {
    let a: Vec<String> = std::env::args().skip(2).collect();
    let path = a.iter().position(|x| x == "--index").and_then(|i| a.get(i + 1));
    let Some(path) = path.filter(|_| a.iter().any(|x| x == "--dry-run")) else {
        eprintln!(
            "usage: starsheets-server photos-decisions --dry-run --index PATH  (PATH: a checkpointed COPY of the photo index; nothing is written)"
        );
        std::process::exit(2)
    };
    match photos::decisions_move::dry_run(std::path::Path::new(path)) {
        Ok(r) => {
            print!("{}", r.text());
            std::process::exit(if r.ok() { 0 } else { 1 })
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1)
        }
    }
}

fn main() {
    // A child that reads one picture for the photo index (photos/decode.rs), before anything
    // else starts: no async runtime, no threads, its own limits.
    if std::env::args().nth(1).as_deref() == Some("photo-worker") {
        photos::decode::child_main();
    }
    if std::env::args().nth(1).as_deref() == Some("photos-decisions") {
        photos_decisions();
    }
    serve();
}

#[tokio::main]
async fn serve() {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        healthcheck();
    }
    let base = PathBuf::from(env("STORE", "/data"));
    // Card 331 B4: finishes or rolls back a storage-folder move from its journal phase (the
    // state table at the top of storemove.rs).
    if let Some(said) = storemove::recover(&base) {
        println!("{said}");
    }
    let root = match chosen_root(&base) {
        Some(sub) if !sub.is_empty() => base.join(sub),
        _ => base.clone(),
    };
    let _ = std::fs::create_dir_all(&root);
    let store = Store {
        root,
        keep: env("KEEP", "100").parse().unwrap_or(100),
        spaces: !matches!(env("STARBASE_AUTH", "on").trim().to_lowercase().as_str(), "off" | "false" | "0" | "no"),
    };
    // Moves/copies a restart cut off: finished or rolled back by their recorded state (card 179).
    {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Card 276: id-list lines a crash left in a journal go into the file before anything reads it.
        match store.fold_journals() {
            Ok(0) => {}
            Ok(n) => println!("Folded {n} journal(s) into their files."),
            Err(e) => eprintln!("Could not fold the journals: {e}"),
        }
        // Card 277: empty name placeholders a stop left (journaled, still untouched) go first.
        match store.sweep_claims() {
            0 => {}
            n => println!("Removed {n} empty placeholder(s) a stop left behind."),
        }
        store.recover_transfers();
        // Card 303 S3: a shared drive delete a stop cut short is finished.
        drives::finish_deletes(&store);
        // Many-file jobs (card 189) carry on from the chunk a restart cut off.
        store.recover_batches();
        // Uploads in pieces nobody carried on for a day (card 193).
        let n = store.sweep_upload_records();
        if n > 0 {
            println!("Removed {n} unfinished upload(s) left for over a day.");
        }
    }
    let port: u16 = env("PORT", "8080").parse().unwrap_or(8080);
    let auth = !matches!(env("STARBASE_AUTH", "on").trim().to_lowercase().as_str(), "off" | "false" | "0" | "no");
    if let Some(why) = auth::given_setup_code().and_then(|c| auth::weak_setup_code(&c)) {
        eprintln!("{why}");
        std::process::exit(1);
    }
    let site = Some(env("SITE", "")).filter(|s| !s.is_empty()).map(PathBuf::from);
    let oidc = match oidc::Config::from(setting) {
        Ok(c) => c.map(|c| Arc::new(oidc::Oidc::new(c))),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1);
        }
    };
    if let Some(o) = &oidc {
        for w in o.cfg.warnings() {
            eprintln!("{w}");
        }
        if auth {
            println!("Single sign-on: {}.", o.cfg.issuer);
            let o = o.clone();
            crate::lockstat::spawn_blocking(move || match o.check() {
                Ok(()) => println!("Single sign-on: the identity provider answered."),
                Err(why) => {
                    eprintln!("Single sign-on: {why}. Sign-in through it won't work until this is fixed (it is tried again at each sign-in).")
                }
            });
        } else {
            println!("Single sign-on is set, but sign-in is off (STARBASE_AUTH=off), so it isn't used.");
        }
    }
    let import_index = imports::ImportIndex::load(&store);
    let app = Arc::new(App {
        store,
        base,
        lock: &store::LOCK,
        location: env("LOCATION", "the server"),
        auth,
        site,
        rooms: live::Rooms::default(),
        imports: import_index,
        oidc,
        #[cfg(test)]
        tmp: None,
    });
    if let Err(e) = std::fs::create_dir_all(app.store.meta()) {
        eprintln!("Can't use the folder {}: {e}", app.store.root.display());
        std::process::exit(1);
    }
    rewalk_in_background(app.clone());
    println!("Starbase server {}: {} on :{port}, keeping {} versions", env!("CARGO_PKG_VERSION"), app.store.root.display(), app.store.keep);
    if !auth {
        println!("Sign-in is OFF (STARBASE_AUTH=off): anyone who can reach this port can read and change every file.");
    } else if !auth::any_users(&app.store) {
        if auth::given_setup_code().is_some() {
            println!("No accounts yet. Open Starbase and create the owner account with the setup code set in STARBASE_PASSWORD.");
        } else {
            println!("No accounts yet. Open Starbase and create the owner account with this setup code: {}", auth::setup_code(&app.store));
        }
    } else {
        println!("Sign-in is on ({} accounts).", auth::users(&app.store).len());
        match spaces::migrate(&app.store) {
            Ok(0) => {}
            Ok(n) => println!("Moved {n} files and folders into people's own folders (once, for accounts)."),
            Err(e) => {
                eprintln!("Couldn't move files into people's own folders: {e}");
                std::process::exit(1);
            }
        }
    }
    // The photo index starts now (its first rescan runs in the background); pictures are read in
    // child processes of this program, each with limits of its own.
    match std::env::current_exe() {
        Ok(exe) => photos::use_child_processes(exe),
        Err(e) => eprintln!("Photos: pictures are read in this process ({e})"),
    }
    if let Some(p) = photos::service(&app.store) {
        if p.cache_dir().starts_with(&app.store.root) {
            println!(
                "Photos: index and thumbnails in {} (inside the storage folder; set STARBASE_PHOTOS_CACHE or mount a volume at /cache to keep them on a local disk).",
                p.cache_dir().display()
            );
        } else {
            println!("Photos: index and thumbnails in {}.", p.cache_dir().display());
        }
        println!("Photos: {} workers, {} MB each.", p.cfg.workers, p.cfg.child_memory / 1024 / 1024);
    }
    start_change_source(&app.store);
    tokio::spawn(backup_schedule(app.clone()));
    tokio::spawn(bin_purge_schedule(app.clone()));
    // Card 193 (review 1 L7): once a day, uploads in pieces nobody carried on for a day go (the
    // records under the store lock; the walk for part files left in moved folders without it).
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(24 * 60 * 60)).await;
                let a = app.clone();
                let _ = crate::lockstat::spawn_blocking(move || {
                    let n = {
                        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                        a.store.sweep_upload_records()
                    };
                    let m = a.store.sweep_orphan_parts();
                    if n + m > 0 {
                        log::note(&a.store, &format!("uploads: removed {n} unfinished upload(s) and {m} left-over part file(s)"));
                    }
                })
                .await;
            }
        });
    }
    // Card 311: once an hour, notebooks that have been in a Notes Bin for 30 days go for good.
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(60 * 60)).await;
                let a = app.clone();
                let _ = crate::lockstat::spawn_blocking(move || {
                    let (n, k) = {
                        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                        notes::purge_all(&a.store)
                    };
                    if n + k > 0 {
                        log::note(&a.store, &format!("notes bin: {n} notebook(s) and {k} note(s) deleted after 30 days"));
                    }
                    // Card 148 step 2f: Kanban cards in a board's Bin for 30 days go too.
                    let c = {
                        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                        kanbanbin::purge_boards(&a.store, store::now() as i64)
                    };
                    if c > 0 {
                        log::note(&a.store, &format!("kanban bin: {c} card(s) deleted after 30 days"));
                    }
                })
                .await;
            }
        });
    }
    // Card 276: journal lines older than a minute go into their files (bounds what an older
    // version put back after a crash could miss).
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                let a = app.clone();
                if let Ok(Err(e)) = crate::lockstat::spawn_blocking(move || a.store.fold_if_due(store::FOLD_AGE)).await {
                    eprintln!("Could not fold the journals: {e}");
                }
            }
        });
    }
    let at_stop = app.clone();
    let router = router(app);
    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Can't listen on port {port}: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown()).await {
        eprintln!("server stopped: {e}");
    }
    // Card 276: a clean stop leaves every file as an older version reads it (no journal beside it).
    let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _c = spaces::CHANGED_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Err(e) = at_stop.store.fold_journals_at_stop() {
        eprintln!("Could not fold the journals: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    /// Card 305: closing or refreshing a new, untouched file's tab must not delete it, so no app
    /// page sends a discard on pagehide (a refresh fires pagehide too), and Drive no longer hands
    /// the new tab the `fresh`/`was` it needed for that.
    #[test]
    fn no_app_page_discards_a_new_file_when_its_tab_closes_or_refreshes() {
        let pages = [
            ("sheets", include_str!("../../../app/index.html")),
            ("docs", include_str!("../../../../stardocs/app/index.html")),
            ("slides", include_str!("../../../../slides/app/index.html")),
        ];
        for (app, html) in pages {
            assert!(!html.contains("/discard"), "{app}: index.html still asks the server to discard the file");
            assert!(!html.contains("pagehide"), "{app}: index.html still acts on pagehide");
        }
        let store = include_str!("../../../app/src/store.rs");
        assert!(!store.contains("&fresh="), "Drive still opens a new file with &fresh=");
    }

    #[tokio::test]
    async fn versioned_dictionary_urls_are_cached_for_good_and_plain_ones_still_work() {
        let dir = std::env::temp_dir().join(format!("sb-spell-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("spell/en-gb")).unwrap();
        std::fs::write(dir.join("spell/en-gb/spelling.dic"), "1\nword\n").unwrap();
        let h = HeaderMap::new();
        let v = serve_site(&dir, "/spell/0123456789abcdef/en-gb/spelling.dic", None, &h).await;
        assert_eq!(v.status(), 200);
        assert_eq!(v.headers()[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
        let plain = serve_site(&dir, "/spell/en-gb/spelling.dic", None, &h).await;
        assert_eq!(plain.status(), 200);
        assert_eq!(plain.headers()[header::CACHE_CONTROL], "no-cache");

        // The pre-compressed copies (precompress.sh makes .br and .gz of each .dic/.aff) are
        // served when the browser accepts them, under the versioned URL too; otherwise plain.
        std::fs::write(dir.join("spell/en-gb/spelling.dic.br"), b"brotlied").unwrap();
        std::fs::write(dir.join("spell/en-gb/spelling.dic.gz"), b"zipped").unwrap();
        let mut ae = HeaderMap::new();
        ae.insert(header::ACCEPT_ENCODING, "gzip, br".parse().unwrap());
        for url in ["/spell/0123456789abcdef/en-gb/spelling.dic", "/spell/en-gb/spelling.dic"] {
            let r = serve_site(&dir, url, None, &ae).await;
            assert_eq!(r.headers()[header::CONTENT_ENCODING], "br", "{url}");
            assert_eq!(r.headers()[header::VARY], "Accept-Encoding");
            assert_eq!(r.headers()[header::CONTENT_LENGTH], "8");
            assert_eq!(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().as_ref(), b"brotlied");
            let r = serve_site(&dir, url, None, &h).await;
            assert!(r.headers().get(header::CONTENT_ENCODING).is_none(), "{url}");
            assert_eq!(r.headers()[header::VARY], "Accept-Encoding");
            assert_eq!(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().as_ref(), b"1\nword\n");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_redirect_a_header_cant_hold_goes_home_instead_of_panicking() {
        // A line break can't be in a header ("/é" can, as raw bytes; safe_next refuses both).
        let r = see_other("/a\nb", &["a=b".into()]);
        assert_eq!((r.status().as_u16(), &r.headers()[header::LOCATION]), (303, &header::HeaderValue::from_static("/")));
        assert_eq!(r.headers()[header::SET_COOKIE], "a=b");
        assert_eq!(see_other("/docs/?file=1", &[]).headers()[header::LOCATION], "/docs/?file=1");
    }

    #[test]
    fn settings_take_the_new_name_and_the_old_one() {
        fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        }
        let old = env(&[("STARSHEETS_PASSWORD", "old")]);
        assert_eq!(setting_from("STARBASE_PASSWORD", &old).as_deref(), Some("old"), "the old name still works");
        let both = env(&[("STARSHEETS_PASSWORD", "old"), ("STARBASE_PASSWORD", "new")]);
        assert_eq!(setting_from("STARBASE_PASSWORD", &both).as_deref(), Some("new"), "the new name wins");
        assert_eq!(setting_from("STARSHEETS_PASSWORD", &both).as_deref(), Some("new"), "either name asks for the same setting");
        assert_eq!(setting_from("PORT", env(&[("PORT", "1")])).as_deref(), Some("1"), "other names are read as they are");
        assert_eq!(setting_from("STARBASE_AUTH", &both), None);
    }

    /// pub(crate) for place_tests.rs (card 310: the sign-in-off route).
    pub(crate) fn app(auth: bool) -> Shared {
        crate::testapp::TestApp::new().named("main").auth(auth).build()
    }

    /// A made-up address per call site, so the try limits of one test don't touch another's.
    fn address() -> String {
        let r = store::random_hex(3);
        let b = |i: usize| u8::from_str_radix(&r[i..i + 2], 16).unwrap();
        format!("10.{}.{}.{}", b(0), b(2), b(4))
    }

    pub(crate) struct Got {
        pub(crate) status: u16,
        pub(crate) headers: HeaderMap,
        pub(crate) json: Value,
        pub(crate) bytes: Vec<u8>,
    }

    pub(crate) async fn send(app: &Shared, ip: &str, method: &str, uri: &str, cookie: &str, extra: &[(&str, &str)], body: Vec<u8>) -> Got {
        let mut b = axum::http::Request::builder().method(method).uri(uri).header(header::HOST, "192.168.1.5:8080");
        if !cookie.is_empty() {
            b = b.header(header::COOKIE, cookie);
        }
        for (k, v) in extra {
            b = b.header(*k, *v);
        }
        let mut req = b.body(Body::from(body)).unwrap();
        req.extensions_mut().insert(axum::extract::ConnectInfo(SocketAddr::new(ip.parse().unwrap(), 50000)));
        let resp = router(app.clone()).oneshot(req).await.unwrap();
        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        Got { status, headers, json: serde_json::from_slice(&bytes).unwrap_or(Value::Null), bytes: bytes.to_vec() }
    }

    pub(crate) async fn post(app: &Shared, ip: &str, uri: &str, cookie: &str, v: Value) -> Got {
        send(app, ip, "POST", uri, cookie, &[], serde_json::to_vec(&v).unwrap()).await
    }

    pub(crate) fn cookie_of(g: &Got) -> String {
        g.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").to_string()
    }

    /// A server with its owner ("boss"), signed in: (app, address, owner's cookie).
    pub(crate) async fn owned() -> (Shared, String, String) {
        let app = app(true);
        let ip = address();
        let code = auth::setup_code(&app.store);
        let g = post(&app, &ip, "/api/setup", "", json!({"code": code, "username": "boss", "name": "Boss", "password": "bosspassword"})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        (app, ip, cookie_of(&g))
    }

    /// The code for a fixed 30-second step. A test takes `base` ONCE at its start and builds every code
    /// from it, so the clock rolling into the next window mid-test cannot change which step a code is for
    /// (the server accepts one step either side, so a code from `base` or `base + 1` stays valid).
    fn totp_for(secret: &str, base: u64, ahead: u64) -> String {
        format!("{:06}", twostep::code_at(&twostep::unbase32(secret), base + ahead))
    }

    #[tokio::test]
    async fn the_colour_scheme_is_saved_to_the_account_per_person() {
        let (app, ip, boss) = owned().await;
        for (u, pw) in [("ann", "annpassword"), ("bob", "bobpassword")] {
            assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": pw})).await.status, 200);
        }
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let bob = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword"})).await);
        assert_eq!(send(&app, &ip, "GET", "/api/info", &ann, &[], vec![]).await.json["appearance"], Value::Null, "nothing picked yet");
        assert_eq!(post(&app, &ip, "/api/me/appearance", &ann, json!({"scheme": "dark"})).await.status, 200);
        assert_eq!(post(&app, &ip, "/api/me/appearance", &ann, json!({"scheme": "purple"})).await.status, 400, "junk refused");
        assert_eq!(post(&app, &ip, "/api/me/appearance", "", json!({"scheme": "light"})).await.status / 100, 4, "signed out refused");
        // A second browser (a new session) gets the same choice; another person does not.
        let ann2 = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        assert_eq!(send(&app, &ip, "GET", "/api/info", &ann2, &[], vec![]).await.json["appearance"], "dark");
        assert_eq!(send(&app, &ip, "GET", "/api/info", &bob, &[], vec![]).await.json["appearance"], Value::Null);
    }

    #[tokio::test]
    async fn settings_follow_the_account_and_only_the_persons_own() {
        let (app, ip, boss) = owned().await;
        for (u, pw) in [("ann", "annpassword"), ("bob", "bobpassword")] {
            assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": pw})).await.status, 200);
        }
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let bob = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword"})).await);
        let get = |c: String| {
            let (app, ip) = (app.clone(), ip.clone());
            async move { send(&app, &ip, "GET", "/api/me/settings", &c, &[], vec![]).await }
        };
        assert_eq!(get(ann.clone()).await.json["settings"], json!({}), "nothing chosen yet");
        let r = post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"drive.view": {"v": "grid"}, "compact": {"v": true}}})).await;
        assert_eq!(r.status, 200, "{:?}", r.json);
        assert_eq!(r.json["settings"]["drive.view"]["v"], "grid");
        // A second browser for Ann sees them, at once and in /api/info for the first paint.
        let ann2 = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        assert_eq!(get(ann2.clone()).await.json["settings"]["compact"]["v"], true);
        assert_eq!(send(&app, &ip, "GET", "/api/info", &ann2, &[], vec![]).await.json["settings"]["drive.view"]["v"], "grid");
        // Nobody else does: not Bob, and not the server owner (no route names another person).
        assert_eq!(get(bob.clone()).await.json["settings"], json!({}));
        assert_eq!(get(boss.clone()).await.json["settings"], json!({}));
        let r = post(&app, &ip, "/api/me/settings?username=ann", &bob, json!({"username": "ann", "changes": {"compact": {"v": false}}})).await;
        assert_eq!(r.status, 200);
        assert_eq!(get(ann.clone()).await.json["settings"]["compact"]["v"], true, "Bob's save must not reach Ann's settings");
        assert_eq!(get(bob.clone()).await.json["settings"]["compact"]["v"], false);
        assert_eq!(send(&app, &ip, "GET", "/api/info", &bob, &[], vec![]).await.json["settings"]["drive.view"], Value::Null);
        // A save stamped for someone else (a tab left open across a sign-out) writes nothing.
        let r = post(&app, &ip, "/api/me/settings", &bob, json!({"for": "ann", "changes": {"compact": {"v": true}}})).await;
        assert_eq!(r.status, 409, "{:?}", r.json);
        assert_eq!(r.json["error"], "signed in as someone else");
        assert_eq!(get(bob.clone()).await.json["settings"]["compact"]["v"], false, "Bob's settings untouched");
        assert_eq!(post(&app, &ip, "/api/me/settings", &bob, json!({"for": "bob", "changes": {"compact": {"v": true}}})).await.status, 200);
        assert_eq!(get(bob.clone()).await.json["settings"]["compact"]["v"], true);
        assert_eq!(post(&app, &ip, "/api/me/settings", &bob, json!({"for": "bob", "changes": {"compact": {"v": false}}})).await.status, 200);
        // Signed out, refused names and values, and too much at once.
        assert_eq!(get(String::new()).await.status / 100, 4, "signed out refused");
        assert_eq!(post(&app, &ip, "/api/me/settings", "", json!({"changes": {"compact": {"v": true}}})).await.status / 100, 4);
        assert_eq!(post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"bank": {"v": "x"}}})).await.status, 400);
        // Sheets' formats: only a real locale and number style (card 142 7a review: 4 crashed typing).
        for (k, ok, bad) in [("locale", 11, 12), ("separators", 3, 4)] {
            let r = post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"sheets.formats": {"v": {k: ok}}}})).await;
            assert_eq!(r.status, 200, "{k} {ok}: {:?}", r.json);
            for b in [bad, 63, 1u64 << 40] {
                let r = post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"sheets.formats": {"v": {k: b}}}})).await;
                assert_eq!(r.status, 400, "{k} {b} refused");
            }
            assert_eq!(get(ann.clone()).await.json["settings"]["sheets.formats"]["v"][k], ok, "{k}: the stored value kept");
        }
        assert_eq!(post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"scheme": {"v": "purple"}}})).await.status, 400);
        assert_eq!(post(&app, &ip, "/api/me/settings", &ann, json!({"scheme": "dark"})).await.status, 400, "no changes object");
        let big = json!({"changes": {"author_name": {"v": "x".repeat(9000)}}});
        assert_eq!(post(&app, &ip, "/api/me/settings", &ann, big).await.status, 413);
        // The colour scheme route saves the same setting.
        assert_eq!(post(&app, &ip, "/api/me/appearance", &ann, json!({"scheme": "dark"})).await.status, 200);
        assert_eq!(get(ann.clone()).await.json["settings"]["scheme"]["v"], "dark");
        // A damaged settings area: GET says so (never an empty answer) and a save is refused.
        let path = app.store.meta().join("people").join("ann.json");
        let mut p: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        p["settings"] = json!("junk");
        std::fs::write(&path, p.to_string()).unwrap();
        assert_eq!(get(ann.clone()).await.status, 503);
        assert_eq!(send(&app, &ip, "GET", "/api/info", &ann, &[], vec![]).await.json["settings"], Value::Null, "unknown, not empty");
        assert_eq!(post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"compact": {"v": true}}})).await.status, 503);
        assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap()["settings"], "junk", "left untouched");
    }

    #[tokio::test]
    async fn two_step_sign_in() {
        let (app, ip, boss) = owned().await;
        let base = (store::now() / 30.0) as u64;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await.status, 200);
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "bob", "name": "Bob", "password": "bobpassword"})).await.status, 200);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let start = post(&app, &ip, "/api/me/2fa/start", &ann, json!({})).await;
        assert_eq!(start.status, 200, "{:?}", start.json);
        let secret = start.json["secret"].as_str().unwrap().to_string();
        assert!(start.json["uri"].as_str().unwrap().starts_with("otpauth://totp/Starbase:ann?secret="));
        assert!(start.json["qr"].as_array().unwrap().len() > 20, "a QR code comes with it");
        // Not on until a right code confirms it.
        assert_eq!(post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await.status, 200);
        assert_eq!(post(&app, &ip, "/api/me/2fa/on", &ann, json!({"code": "000000"})).await.status, 400, "wrong code refused");
        let on = post(&app, &ip, "/api/me/2fa/on", &ann, json!({"code": totp_for(&secret, base, 0)})).await;
        assert_eq!(on.status, 200, "{:?}", on.json);
        let backups: Vec<String> = on.json["backup_codes"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
        assert_eq!(backups.len(), 10);
        let users = std::fs::read_to_string(app.store.meta().join("users.json")).unwrap();
        assert!(!users.contains(&backups[0]), "backup codes are stored hashed");
        let login = |code: Option<String>| {
            let body = match code {
                Some(c) => json!({"username": "ann", "password": "annpassword", "code": c}),
                None => json!({"username": "ann", "password": "annpassword"}),
            };
            post(&app, &ip, "/api/login", "", body)
        };
        let g = login(None).await;
        assert_eq!((g.status, g.json["two_step"].as_bool()), (401, Some(true)), "password alone no longer signs in");
        assert!(g.headers.get(header::SET_COOKIE).is_none());
        assert_eq!(login(Some("123456".into())).await.status, 401, "wrong code");
        assert_eq!(login(Some(totp_for(&secret, base, 0))).await.status, 401, "the code used to turn it on is spent");
        let g = login(Some(totp_for(&secret, base, 1))).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        assert_eq!(login(Some(totp_for(&secret, base, 1))).await.status, 401, "replay in the same step refused");
        // A backup code works once.
        assert_eq!(login(Some(backups[0].clone())).await.status, 200);
        assert_eq!(login(Some(backups[0].clone())).await.status, 401, "a backup code is used up");
        // Someone without two-step sign-in is unaffected.
        assert_eq!(post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword"})).await.status, 200);
        // Turning off needs a code; the owner can do it for someone who lost their phone.
        assert_eq!(post(&app, &ip, "/api/me/2fa/off", &ann, json!({"code": "111111"})).await.status, 400);
        assert_eq!(post(&app, &ip, "/api/me/2fa/off", &ann, json!({"code": backups[1]})).await.status, 200);
        assert_eq!(login(None).await.status, 200, "off again");
        let ann = cookie_of(&login(None).await);
        let secret = post(&app, &ip, "/api/me/2fa/start", &ann, json!({})).await.json["secret"].as_str().unwrap().to_string();
        assert_eq!(post(&app, &ip, "/api/me/2fa/on", &ann, json!({"code": totp_for(&secret, base, 0)})).await.status, 200);
        assert_eq!(send(&app, &ip, "DELETE", "/api/users/2fa?username=ann", &ann, &[], vec![]).await.status, 403, "only the owner");
        assert_eq!(send(&app, &ip, "DELETE", "/api/users/2fa?username=ann", &boss, &[], vec![]).await.status, 200);
        assert_eq!(login(None).await.status, 200, "the owner turned it off");
    }

    /// Card 116: one server folder given to ada ("Can change") and bob ("Can view"). Bob may
    /// browse, open and download; every change is refused through the real router.
    #[tokio::test]
    async fn a_can_view_server_folder_refuses_every_change() {
        let (app, ip, boss) = owned().await;
        let mut cookies = HashMap::new();
        for n in ["ada", "bob"] {
            let pw = format!("{n}password");
            assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": n, "name": n, "password": pw})).await.status, 200);
            cookies.insert(n, cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": n, "password": pw})).await));
        }
        let (ada, bob) = (&cookies["ada"], &cookies["bob"]);
        let root = "ada/starbase-mounts/Shared";
        let pics = format!("{root}/Pics");
        std::fs::create_dir_all(app.store.full(&pics)).unwrap();
        std::fs::create_dir_all(app.store.full(&format!("{root}/Old"))).unwrap();
        let file = format!("{pics}/Note.txt");
        std::fs::write(app.store.full(&file), b"hello").unwrap();
        mounts::fake_mount(&app.store, root);
        mounts::give_folder(&app.store, root, "change", "boss", Some("ada")).unwrap();
        let given = mounts::give_folder(&app.store, root, "view", "boss", Some("bob")).unwrap();
        assert_eq!((given.viewers.clone(), given.access), (vec!["bob".to_string()], "change"));
        let id = app.store.give_id(&file);
        let enc = |s: &str| s.replace('/', "%2F");
        let (f, p, o) = (format!("/api/files/{id}"), enc(&pics), enc(&format!("{root}/Old")));

        // Looking works: the file opens and the folder lists it, marked "view".
        let got = send(&app, &ip, "GET", &f, bob, &[], vec![]).await;
        assert_eq!((got.status, got.bytes.as_slice()), (200, &b"hello"[..]));
        let list = send(&app, &ip, "GET", &format!("/api/files?folder={p}"), bob, &[], vec![]).await;
        assert_eq!(list.status, 200, "{:?}", list.json);
        let row = list.json["files"].as_array().unwrap().iter().find(|x| x["id"] == json!(id)).cloned().expect("bob sees the file");
        assert_eq!(row["role"], json!("view"));

        // Every change is refused, one by one.
        let refused: [(&str, String, Vec<u8>); 9] = [
            ("PUT", f.clone(), b"changed".to_vec()),
            ("POST", format!("{f}/rename?name=Other.txt"), vec![]),
            ("DELETE", f.clone(), vec![]),
            ("POST", format!("{f}/move?folder=bob"), vec![]),
            ("POST", format!("/api/files?folder={p}&name=New.txt"), b"new".to_vec()),
            ("POST", format!("/api/folders?path={}", enc(&format!("{root}/Made"))), vec![]),
            ("POST", format!("/api/folders/rename?path={o}&name=Renamed"), vec![]),
            ("DELETE", format!("/api/folders?path={o}"), vec![]),
            ("POST", format!("/api/folders/move?path={o}&to=bob"), vec![]),
        ];
        for (method, uri, body) in &refused {
            let g = send(&app, &ip, method, uri, bob, &[], body.clone()).await;
            assert_eq!(g.status, 403, "bob {method} {uri}: {:?}", g.json);
        }
        assert_eq!(std::fs::read(app.store.full(&file)).unwrap(), b"hello", "the file is unchanged");
        assert!(app.store.full(&format!("{root}/Old")).is_dir() && !app.store.full(&format!("{root}/Made")).exists());

        // Photos shows the Can view folder's pictures straight away, with no switch offered:
        // bob picks it in Settings > Photos (instead of his whole space), then opens it.
        let only = post(&app, &ip, "/api/library-paths/photos-mode", bob, json!({"mode": "only"})).await;
        assert_eq!((only.status, only.json["photos_mode"].as_str()), (200, Some("only")), "{:?}", only.json);
        let picked = post(&app, &ip, "/api/library-paths/photos", bob, json!({"path": pics})).await;
        assert_eq!(picked.status, 200, "{:?}", picked.json);
        let shown = send(&app, &ip, "GET", &format!("/api/photos?folder={p}"), bob, &[], vec![]).await;
        assert_eq!(shown.status, 200, "{:?}", shown.json);
        assert_eq!((shown.json["enabled"].as_bool(), shown.json["can_enable"].as_bool()), (Some(true), Some(false)), "{}", shown.json);
        let switch = send(&app, &ip, "POST", &format!("/api/photos/enable?folder={p}"), bob, &[], vec![]).await;
        assert_eq!(switch.status, 403, "bob may not turn Photos on himself");

        // Ada ("Can change") still can.
        assert_eq!(send(&app, &ip, "POST", &format!("/api/folders/rename?path={o}&name=Renamed"), ada, &[], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "POST", &format!("{f}/rename?name=Ada.txt"), ada, &[], vec![]).await.status, 200);
        // Back to "Can change" for bob: he may now rename it too.
        mounts::give_folder(&app.store, root, "change", "boss", Some("bob")).unwrap();
        assert_eq!(send(&app, &ip, "POST", &format!("{f}/rename?name=Other.txt"), bob, &[], vec![]).await.status, 200);
    }

    #[tokio::test]
    async fn my_dictionary_belongs_to_the_signed_in_account() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username":"ada", "name":"Ada", "password":"adapassword"})).await.status, 200);
        let ada = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username":"ada", "password":"adapassword"})).await);
        for (method, uri) in [("GET", "/api/words"), ("POST", "/api/words"), ("DELETE", "/api/words/x"), ("POST", "/api/words/import")] {
            assert_eq!(send(&app, &ip, method, uri, "", &[], vec![]).await.status, 401, "{method} {uri}");
        }
        assert_eq!(post(&app, &ip, "/api/words", &ada, json!({"word": "Kanban"})).await.status, 200);
        assert_eq!(post(&app, &ip, "/api/words", &ada, json!({"word": "kanban"})).await.json["words"], json!(["kanban"]));
        assert_eq!(post(&app, &ip, "/api/words", &ada, json!({"word": "  "})).await.status, 400);
        let imported = post(&app, &ip, "/api/words/import", &ada, json!({"words": ["zed", "Kanban", ""]})).await;
        assert_eq!((imported.json["words"].clone(), imported.json["added"].clone()), (json!(["kanban", "zed"]), json!(1)));
        assert_eq!(send(&app, &ip, "GET", "/api/words", &boss, &[], vec![]).await.json["words"], json!([]));
        assert_eq!(send(&app, &ip, "DELETE", "/api/words/zed", &boss, &[], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "GET", "/api/words", &ada, &[], vec![]).await.json["words"], json!(["kanban", "zed"]));
        assert_eq!(send(&app, &ip, "DELETE", "/api/words/zed", &ada, &[], vec![]).await.json["words"], json!(["kanban"]));
    }

    #[tokio::test]
    async fn library_roots_belong_to_the_signed_in_account() {
        let (app, ip, boss) = owned().await;
        let uri = "/api/library-roots";
        let add = post(&app, &ip, "/api/users", &boss, json!({"username":"vic", "name":"Vic", "password":"vicpassword"})).await;
        assert_eq!(add.status, 200);
        let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username":"vic", "password":"vicpassword"})).await);
        std::fs::create_dir_all(app.store.full("vic/Library")).unwrap();
        assert_eq!(send(&app, &ip, "GET", uri, "", &[], vec![]).await.status, 401);
        let put = |value: Value| send(&app, &ip, "PUT", uri, &vic, &[("Content-Type", "application/json")], value.to_string().into_bytes());
        let invalid = put(json!({"my_files": null, "photos": {"folder": "../boss"}})).await;
        assert_eq!(invalid.status, 400);
        std::fs::create_dir_all(app.store.full("vic/Library/Nested")).unwrap();
        std::fs::create_dir_all(app.store.full("vic/starbase-mounts/Private")).unwrap();
        std::os::unix::fs::symlink(app.store.full("boss"), app.store.full("vic/Link")).unwrap();
        let browse = post(&app, &ip, "/api/library-folders", &vic, json!({"my_files": null, "folder": ""})).await;
        assert_eq!(browse.status, 200);
        assert_eq!(browse.json, json!(["Library"]));
        let nested = post(&app, &ip, "/api/library-folders", &vic, json!({"my_files": null, "folder": "Library"})).await;
        assert_eq!(nested.json, json!(["Nested"]));
        for folder in ["../boss", "Link", "starbase-mounts"] {
            let denied = post(&app, &ip, "/api/library-folders", &vic, json!({"my_files": null, "folder": folder})).await;
            assert_eq!(denied.status, 400, "{folder}");
        }
        let selected = put(json!({"my_files": null, "photos": {"folder": "/Library"}})).await;
        assert_eq!(selected.status, 200);
        assert_eq!(selected.json["roots"]["photos"], "vic/Library");
        assert_eq!(send(&app, &ip, "GET", uri, &boss, &[], vec![]).await.json["roots"]["photos"], "boss");
        assert_eq!(put(json!({"my_files": null})).await.status, 400);
        let cleared = put(json!({"my_files": null, "photos": null})).await;
        assert_eq!(cleared.json["roots"]["photos"], "vic");
    }

    #[tokio::test]
    async fn each_account_keeps_its_own_library_paths() {
        let (app, ip, boss) = owned().await;
        for (n, pw) in [("ada", "adapassword"), ("bob", "bobpassword")] {
            assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": n, "name": n, "password": pw})).await.status, 200);
        }
        let login = |n: &'static str, pw: &'static str| {
            let (app, ip) = (app.clone(), ip.clone());
            async move { cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": n, "password": pw})).await) }
        };
        let (ada, bob) = (login("ada", "adapassword").await, login("bob", "bobpassword").await);
        for d in ["ada/Pics", "ada/Docs", "bob/Pics"] {
            std::fs::create_dir_all(app.store.full(d)).unwrap();
        }
        let h = [("Content-Type", "application/json")];
        let call = |m: &'static str, uri: String, who: String, v: Value| {
            let (app, ip) = (app.clone(), ip.clone());
            async move { send(&app, &ip, m, &uri, &who, &h, v.to_string().into_bytes()).await }
        };
        assert_eq!(send(&app, &ip, "GET", "/api/library-paths", "", &[], vec![]).await.status, 401);
        // Version 2: My files is never listed; Photos looks in all of it.
        let first = call("GET", "/api/library-paths".into(), ada.clone(), json!({})).await;
        assert_eq!(
            (first.json["drive"].as_array().map(Vec::len), first.json["photos"].as_array().map(Vec::len)),
            (Some(0), Some(0)),
            "{}",
            first.json
        );
        assert_eq!(first.json["photos_mode"], "all");
        // Inside My files: refused with the exact sentence, for Drive and Photos' added list.
        for list in ["drive", "photos"] {
            let r = call("POST", format!("/api/library-paths/{list}"), ada.clone(), json!({"path": "ada/Pics"})).await;
            assert_eq!(
                (r.status, r.json["error"].as_str(), r.json["inside"].as_str()),
                (400, Some("This is already in Folders, inside My files."), Some("me"))
            );
        }
        assert_eq!(call("POST", "/api/library-paths/photos-mode".into(), ada.clone(), json!({"mode": "sometimes"})).await.status, 400);
        let only = call("POST", "/api/library-paths/photos-mode".into(), ada.clone(), json!({"mode": "only"})).await;
        assert_eq!((only.status, only.json["photos_mode"].as_str()), (200, Some("only")));
        std::fs::create_dir_all(app.store.full("ada/Pics/Trip")).unwrap();
        let trip = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics/Trip"})).await;
        let trip_id = trip.json["entry"]["id"].as_str().unwrap().to_string();
        // A containing folder: 409 listing what it would remove, then confirmed with remove_inside.
        let r = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics"})).await;
        assert_eq!((r.status, r.json["would_remove"][0]["id"].as_str()), (409, Some(trip_id.as_str())), "{}", r.json);
        // Card 170 dry run: the same answers, nothing written.
        let dry = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics", "check": true})).await;
        assert_eq!((dry.status, dry.json["would_remove"][0]["id"].as_str()), (409, Some(trip_id.as_str())), "{}", dry.json);
        let dry = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics/Trip/x", "check": true})).await;
        assert_eq!(dry.status, 400, "{}", dry.json);
        let fine = call("POST", "/api/library-paths/drive".into(), ada.clone(), json!({"path": "bob", "check": true})).await;
        assert_ne!(fine.status, 500);
        let still = call("GET", "/api/library-paths".into(), ada.clone(), json!({})).await;
        assert_eq!(still.json["photos_only"].as_array().map(Vec::len), Some(1), "a check never writes: {}", still.json);
        let added = call(
            "POST",
            "/api/library-paths/photos-only".into(),
            ada.clone(),
            json!({"path": "ada/Pics", "label": "Pictures", "remove_inside": true}),
        )
        .await;
        assert_eq!(added.status, 200, "{:?}", added.json);
        assert_eq!((added.json["removed"][0]["id"].as_str(), added.json["removed"][0]["at"].as_u64()), (Some(trip_id.as_str()), Some(0)));
        let id = added.json["entry"]["id"].as_str().unwrap().to_string();
        let r = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics/Trip"})).await;
        assert_eq!(
            (r.status, r.json["error"].as_str(), r.json["inside"].as_str()),
            (400, Some("This is already in Folders, inside Pictures."), Some(id.as_str()))
        );
        // Someone else's folder, a path with .., My files itself and an unknown list are refused.
        for (list, path) in
            [("photos-only", "bob/Pics"), ("photos-only", "ada/../bob/Pics"), ("photos-only", "ada"), ("drive", "bob/Pics"), ("drive", "../bob")]
        {
            let r = call("POST", format!("/api/library-paths/{list}"), ada.clone(), json!({"path": path})).await;
            assert!(r.status == 400, "{path}: {} {:?}", r.status, r.json);
        }
        assert_eq!(call("POST", "/api/library-paths/nothing".into(), ada.clone(), json!({"path": "ada/Pics"})).await.status, 404);
        // Bob's lists are his own and unchanged.
        let theirs = call("GET", "/api/library-paths".into(), bob.clone(), json!({})).await;
        assert_eq!((theirs.json["photos_mode"].as_str(), theirs.json["photos_only"].as_array().map(Vec::len)), (Some("all"), Some(0)));
        assert_eq!(call("DELETE", format!("/api/library-paths/photos-only/{id}"), bob.clone(), json!({})).await.status, 404);
        let renamed = call("PATCH", format!("/api/library-paths/photos-only/{id}"), ada.clone(), json!({"label": "Holiday"})).await;
        assert_eq!(renamed.json["photos_only"][0]["label"], "Holiday");
        // Undo of the containing add: delete it, put Trip back with its id and place.
        let removed = call("DELETE", format!("/api/library-paths/photos-only/{id}"), ada.clone(), json!({})).await;
        assert_eq!(removed.status, 200);
        assert!(app.store.full("ada/Pics").is_dir());
        let back = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics/Trip", "id": trip_id, "at": 0})).await;
        assert_eq!(back.json["photos_only"][0]["id"].as_str(), Some(trip_id.as_str()), "{}", back.json);
    }

    #[tokio::test]
    async fn owner_lists_and_switches_extra_folders_in_backups() {
        let (app, ip, boss) = owned().await;
        std::fs::create_dir_all(app.store.full("boss/starbase-mounts/Docs")).unwrap();
        app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ "k1": { "docs": "boss/starbase-mounts/Docs" } })).unwrap();
        let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
        let folder = &read.json["folders"][0];
        assert_eq!((folder["account"].as_str(), folder["name"].as_str(), folder["included"].as_bool()), (Some("boss"), Some("Docs"), Some(true)));
        assert_eq!(folder["why"], "local", "not a mount in the test: local by default");

        let member = post(&app, &ip, "/api/users", &boss, json!({ "username": "vic", "name": "Vic", "password": "vicpassword" })).await;
        assert_eq!(member.status, 200);
        let login = post(&app, &ip, "/api/login", "", json!({ "username": "vic", "password": "vicpassword" })).await;
        let member = cookie_of(&login);
        let off = json!({ "path": "boss/starbase-mounts/Docs", "included": false });
        assert_eq!(post(&app, &ip, "/api/backup/folder", &member, off.clone()).await.status, 403);
        assert_eq!(post(&app, &ip, "/api/backup/folder", &boss, json!({ "path": "boss/Other", "included": false })).await.status, 404);
        assert_eq!(post(&app, &ip, "/api/backup/folder", &boss, json!({ "path": "boss/starbase-mounts/Docs" })).await.status, 400);
        let done = post(&app, &ip, "/api/backup/folder", &boss, off).await;
        assert_eq!((done.status, done.json["folder"]["included"].as_bool(), done.json["folder"]["why"].as_str()), (200, Some(false), Some("owner")));
        let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
        assert_eq!(read.json["folders"][0]["included"], false);
    }

    /// Card 133: an extra folder with 50,000 files must not slow the Drive's listing. It is
    /// never walked with the rest; it's read one folder at a time, with ids given then.
    #[tokio::test]
    async fn a_huge_extra_folder_is_listed_lazily_and_the_drive_stays_fast() {
        let (app, ip, boss) = owned().await;
        let enc = |s: &str| s.replace('/', "%2F").replace(' ', "%20");
        let big = "boss/starbase-mounts/Archive";
        for d in 0..50 {
            let dir = app.store.full(&format!("{big}/Set {d:02}"));
            std::fs::create_dir_all(&dir).unwrap();
            for f in 0..1000 {
                std::fs::write(dir.join(format!("rom {d:02}-{f:04}.bin")), b"x").unwrap();
            }
        }
        std::fs::write(app.store.full(&format!("{big}/Read me.txt")), b"hello").unwrap();
        let me = auth::users(&app.store).into_iter().find(|u| u.username == "boss").unwrap();
        let key = mounts::account_key(&app.store, &me).unwrap();
        app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ key: { "archive": big } })).unwrap();
        mounts::fake_mount(&app.store, big);

        // Fast = the 50,000 files are never walked for the root listing (card 185: checked by
        // what was listed and walked, not by a clock a busy build machine trips).
        let in_mounts = |j: &serde_json::Value| {
            j["files"].as_array().unwrap().iter().filter(|f| f["folder"].as_str().unwrap_or("").contains("starbase-mounts")).count()
        };
        let root = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
        assert_eq!(root.status, 200);
        assert_eq!(in_mounts(&root.json), 0, "the extra folder was walked for the root listing");
        assert!(app.store.walk().0.iter().all(|p| !p.contains("starbase-mounts")));
        // A mounted folder that was not added in Settings is not on Drive's list.
        assert_eq!(root.json["extra_folders"], json!([]));
        let added = send(
            &app,
            &ip,
            "POST",
            "/api/library-paths/drive",
            &boss,
            &[("Content-Type", "application/json")],
            serde_json::to_vec(&json!({"path": big})).unwrap(),
        )
        .await;
        assert_eq!(added.status, 200, "{:?}", added.json);
        let root = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
        assert_eq!(root.json["extra_folders"], json!([big]));
        let walked = root.json["files"].as_array().unwrap().iter().filter(|f| f["folder"].as_str().unwrap_or("").contains("starbase-mounts")).count();
        assert_eq!(walked, 0, "the extra folder was walked");
        let (files, folders) = app.store.walk();
        assert!(files.iter().chain(&folders).all(|p| !p.contains("starbase-mounts")));

        // Opening it lists one level, with ids, and the file opens by its id.
        let top = send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(big)), &boss, &[], vec![]).await;
        assert_eq!(top.status, 200, "{:?}", top.json);
        assert_eq!(top.json["files"].as_array().unwrap().len(), 1);
        assert_eq!(top.json["folders"].as_array().unwrap().len(), 51, "50 sets and the folder itself");
        assert!(top.json["folder_info"][big]["id"].as_str().is_some_and(|id| !id.is_empty()));
        let id = top.json["files"][0]["id"].as_str().unwrap().to_string();
        let got = send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await;
        assert_eq!(got.status, 200);
        let again = send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(big)), &boss, &[], vec![]).await;
        assert_eq!(again.json["files"][0]["id"], json!(id), "ids stay put");
        let inner = send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(&format!("{big}/Set 07"))), &boss, &[], vec![]).await;
        assert_eq!(inner.json["files"].as_array().unwrap().len(), 1000);

        // Search stays inside the folder and is capped.
        let hit = send(&app, &ip, "GET", &format!("/api/files?folder={}&q=rom%2033-0999", enc(big)), &boss, &[], vec![]).await;
        assert_eq!(hit.json["files"].as_array().unwrap().len(), 1, "{:?}", hit.json["capped"]);
        let many = send(&app, &ip, "GET", &format!("/api/files?folder={}&q=rom", enc(big)), &boss, &[], vec![]).await;
        assert_eq!((many.json["files"].as_array().unwrap().len(), many.json["capped"].as_bool()), (store::LAZY_HITS, Some(true)));

        // A zip of a folder inside it holds its files; the whole 50,000 is too many, said plainly.
        let zip = send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc(&format!("{big}/Set 07"))), &boss, &[], vec![]).await;
        assert_eq!(zip.status, 200);
        let names: Vec<String> = {
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(&zip.bytes[..])).unwrap();
            (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect()
        };
        assert_eq!(names.iter().filter(|n| n.starts_with("Set 07/rom 07-") && n.ends_with(".bin")).count(), 1000);
        let whole = send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc(big)), &boss, &[], vec![]).await;
        assert_eq!(whole.status, 413);
        assert!(whole.json.to_string().contains("too many for one zip"), "{:?}", whole.json);

        // The root listing stays fast with ids handed out, and the storage count leaves it out.
        let root = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
        assert_eq!(root.status, 200);
        assert_eq!(in_mounts(&root.json), 0, "the extra folder was walked once ids were handed out");
        assert!(app.store.walk().0.iter().all(|p| !p.contains("starbase-mounts")));
        let usage = send(&app, &ip, "GET", "/api/usage?space=boss", &boss, &[], vec![]).await;
        assert!(usage.json["files"].as_u64().unwrap() < 100);

        // Someone it isn't granted to can't read it, nor any made-up folder.
        let vic = post(&app, &ip, "/api/users", &boss, json!({ "username": "vic", "name": "Vic", "password": "vicpassword" })).await;
        assert_eq!(vic.status, 200);
        let login = post(&app, &ip, "/api/login", "", json!({ "username": "vic", "password": "vicpassword" })).await;
        let vic = cookie_of(&login);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(big)), &vic, &[], vec![]).await.status, 404);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &vic, &[], vec![]).await.status / 100, 4);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc(big)), &vic, &[], vec![]).await.status, 404);
        assert_eq!(send(&app, &ip, "GET", "/api/files?folder=boss%2FDocs", &boss, &[], vec![]).await.status, 404);
    }

    #[tokio::test]
    async fn settings_saved_from_older_values_get_409_with_the_current_ones() {
        let (app, ip, boss) = owned().await;
        backup::update(&app.base, |s| {
            s.extend(json!({ "to": "/existing", "key": "fixture", "on": true, "hour": 5 }).as_object().unwrap().clone());
        })
        .unwrap();
        let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
        let v1 = read.json["version"].as_str().unwrap().to_string();
        // Laptop A switches backups off with the version it read: fine, and the version moves on.
        let a = send(&app, &ip, "POST", "/api/backup", &boss, &[("if-match", &v1)], serde_json::to_vec(&json!({ "enabled": false })).unwrap()).await;
        assert_eq!(a.status, 200, "{:?}", a.json);
        // Laptop B still holds v1: its save is refused, nothing is overwritten, and it learns what is there now.
        let b = send(
            &app,
            &ip,
            "POST",
            "/api/backup",
            &boss,
            &[("if-match", &v1)],
            serde_json::to_vec(&json!({ "to": "/existing", "on": true, "hour": 9 })).unwrap(),
        )
        .await;
        assert_eq!(b.status, 409, "{:?}", b.json);
        assert_eq!(b.json["error"], "Changed on another device");
        assert_eq!(b.json["current"]["enabled"], false);
        assert_eq!(b.json["current"]["hour"], 5);
        assert_eq!(backup::load(&app.base)["hour"], 5);
        let v2 = b.json["version"].as_str().unwrap().to_string();
        assert_ne!(v1, v2);
        // With the fresh version B's save goes through.
        let ok = send(&app, &ip, "POST", "/api/backup", &boss, &[("if-match", &v2)], serde_json::to_vec(&json!({ "enabled": true })).unwrap()).await;
        assert_eq!(ok.status, 200);

        // The same for the account details (POST api/me).
        let info = send(&app, &ip, "GET", "/api/info", &boss, &[], vec![]).await;
        let u1 = info.json["user"]["version"].as_str().unwrap().to_string();
        let origin = ("origin", "http://192.168.1.5:8080");
        let a =
            send(&app, &ip, "POST", "/api/me", &boss, &[origin, ("if-match", &u1)], serde_json::to_vec(&json!({ "name": "Boss A" })).unwrap()).await;
        assert_eq!(a.status, 200, "{:?}", a.json);
        let b =
            send(&app, &ip, "POST", "/api/me", &boss, &[origin, ("if-match", &u1)], serde_json::to_vec(&json!({ "name": "Boss B" })).unwrap()).await;
        assert_eq!(b.status, 409, "{:?}", b.json);
        assert_eq!(b.json["user"]["name"], "Boss A");
        let u2 = b.json["user"]["version"].as_str().unwrap().to_string();
        let ok =
            send(&app, &ip, "POST", "/api/me", &boss, &[origin, ("if-match", &u2)], serde_json::to_vec(&json!({ "name": "Boss B" })).unwrap()).await;
        assert_eq!(ok.status, 200);
    }

    #[tokio::test]
    async fn only_the_owner_deletes_a_backup_in_plain_words() {
        let (app, ip, boss) = owned().await;
        let to = crate::testapp::temp_folder("starbase-c212-route");
        let key = backup::new_key();
        backup::prepare(to.to_str().unwrap(), &key).unwrap();
        backup::update(&app.base, |s| {
            s.extend(json!({ "to": to.to_str().unwrap(), "key": key }).as_object().unwrap().clone());
        })
        .unwrap();
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({ "username": "dee", "name": "Dee", "password": "deepassword" })).await.status, 200);
        let member = cookie_of(&post(&app, &ip, "/api/login", "", json!({ "username": "dee", "password": "deepassword" })).await);
        let gone = format!("/api/backup/{}", "ab".repeat(32));
        assert_eq!(send(&app, &ip, "DELETE", &gone, &member, &[], vec![]).await.status, 403);
        assert_eq!(post(&app, &ip, "/api/backup/frees", &member, json!({ "id": "x" })).await.status, 403);
        let got = send(&app, &ip, "DELETE", &gone, &boss, &[], vec![]).await;
        // 409: a backup in another test held the slot.
        assert!(matches!(got.status, 400 | 409), "{}", got.status);
        let said = got.json["error"].as_str().unwrap_or("").to_string();
        assert!(said == "That backup isn't there any more." || said == backup::BUSY, "{said}");
        assert!(got.json["current"].is_null(), "busy is never read as changed on another device");
    }

    #[tokio::test]
    async fn backup_master_switch_preserves_configuration_and_guards_runs() {
        let (app, ip, boss) = owned().await;
        backup::update(&app.base, |s| {
            s.extend(json!({ "to": "/existing", "key": "fixture", "on": true, "hour": 5 }).as_object().unwrap().clone());
        })
        .unwrap();
        let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
        assert_eq!(read.json["enabled"], true);

        let member = post(&app, &ip, "/api/users", &boss, json!({ "username": "vic", "name": "Vic", "password": "vicpassword" })).await;
        assert_eq!(member.status, 200);
        let login = post(&app, &ip, "/api/login", "", json!({ "username": "vic", "password": "vicpassword" })).await;
        assert_eq!(login.status, 200);
        let member = cookie_of(&login);
        assert_eq!(post(&app, &ip, "/api/backup", &member, json!({ "enabled": false })).await.status, 403);
        assert_eq!(post(&app, &ip, "/api/backup", &boss, json!({ "enabled": null })).await.status, 400);

        let before = backup::load(&app.base);
        let off = post(&app, &ip, "/api/backup", &boss, json!({ "enabled": false })).await;
        assert_eq!((off.status, off.json["enabled"].as_bool()), (200, Some(false)));
        let blocked = post(&app, &ip, "/api/backup/run", &boss, json!({})).await;
        assert_eq!((blocked.status, blocked.json["error"].as_str()), (400, Some(backup::DISABLED)));
        let mut after = backup::load(&app.base);
        assert_eq!(after.remove("enabled"), Some(json!(false)));
        assert_eq!(after, before);

        let on = post(&app, &ip, "/api/backup", &boss, json!({ "enabled": true })).await;
        assert_eq!((on.status, on.json["enabled"].as_bool()), (200, Some(true)));
        let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
        assert_eq!(read.json["enabled"], true);
        assert_eq!(read.json["on"], true);
        assert_eq!(read.json["hour"], 5);
    }

    #[tokio::test]
    async fn setup_needs_the_code_and_storage_does_too() {
        let app = app(true);
        let ip = address();
        // Storage while setting up: no folders, nothing moves, without the code.
        std::fs::create_dir_all(app.base.join("Elsewhere")).unwrap();
        let g = send(&app, &ip, "GET", "/api/storage", "", &[], vec![]).await;
        assert_eq!((g.status, g.json["locked"].as_bool(), g.json["folders"].as_array().map(Vec::len)), (200, Some(true), Some(0)));
        let g = post(&app, &ip, "/api/storage", "", json!({"folder": "Elsewhere", "mode": "move"})).await;
        assert_eq!(g.status, 401);
        let code = auth::setup_code(&app.store);
        let g = send(&app, &ip, "GET", &format!("/api/storage?code={code}"), "", &[], vec![]).await;
        assert_eq!(g.json["folders"], json!(["Elsewhere"]), "with the code: the folders");
        // Setup.
        let g = post(&app, &ip, "/api/setup", "", json!({"code": "wrong-code-here", "username": "boss", "name": "Boss", "password": "bosspassword"}))
            .await;
        assert_eq!(g.status, 401);
        let long = "x".repeat(auth::MAX_PASSWORD + 1);
        let g = post(&app, &ip, "/api/setup", "", json!({"code": code, "username": "boss", "name": "Boss", "password": long})).await;
        assert_eq!(g.status, 400, "a password over 1 KiB");
        let g = post(&app, &ip, "/api/setup", "", json!({"code": code, "username": "boss", "name": "Boss", "password": "bosspassword"})).await;
        assert_eq!(g.status, 200);
        let set = g.headers.get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
        assert!(set.contains("HttpOnly") && !set.contains("Secure"), "plain HTTP on a home network keeps working: {set}");
        // Now only the owner chooses where files are kept.
        assert_eq!(send(&app, &ip, "GET", &format!("/api/storage?code={code}"), "", &[], vec![]).await.status, 403);
        let g = send(&app, &ip, "GET", "/api/storage", &cookie_of(&g), &[], vec![]).await;
        assert_eq!((g.status, g.json.get("locked")), (200, None));
    }

    #[tokio::test]
    async fn too_many_wrong_passwords() {
        let (app, _, _) = owned().await;
        for i in 0..10 {
            let g = post(&app, &address(), "/api/login", "", json!({"username": "boss", "password": format!("wrong {i}")})).await;
            assert_eq!(g.status, 401);
        }
        let g = post(&app, &address(), "/api/login", "", json!({"username": "boss", "password": "bosspassword"})).await;
        assert_eq!(g.status, 429, "the username is resting, from any address");
        // Unknown usernames answer just like wrong passwords.
        let g = post(&app, &address(), "/api/login", "", json!({"username": "nobody", "password": "bosspassword"})).await;
        assert_eq!((g.status, g.json["error"].as_str()), (401, Some("That username or password isn't right.")));
        // One address can't try endlessly either.
        let ip = address();
        // Time stands still for this address, so a slow machine can't refill the bucket mid-test.
        guard::LIMITS.freeze_key_part(&ip);
        let mut statuses = Vec::new();
        for i in 0..21 {
            statuses.push(post(&app, &ip, "/api/login", "", json!({"username": format!("someone{i}"), "password": "whatever1"})).await.status);
        }
        assert!(statuses.iter().take(20).all(|s| *s == 401) && statuses[20] == 429, "{statuses:?}");
    }

    #[tokio::test]
    async fn sign_up_is_limited_per_address() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/signup/settings", &boss, json!({"on": true})).await.status, 200);
        let other = address();
        for i in 0..5 {
            let g = post(&app, &other, "/api/signup", "", json!({"username": format!("new{i}"), "name": "N", "password": "longenough"})).await;
            assert_eq!(g.status, 200, "{:?}", g.json);
        }
        let g = post(&app, &other, "/api/signup", "", json!({"username": "new9", "name": "N", "password": "longenough"})).await;
        assert_eq!(g.status, 429);
    }

    #[tokio::test]
    async fn external_content_is_blocked_in_files_from_outside_until_allowed() {
        let (app, ip, boss) = owned().await;
        let ext = |id: &str| format!("/api/files/{id}/external");
        let made = send(&app, &ip, "POST", "/api/files?name=Mine.xlsx", &boss, &[], b"one".to_vec()).await;
        let mine = made.json["id"].as_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "GET", &ext(&mine), &boss, &[], vec![]).await.json["allowed"], true, "own file: as before");
        let up = send(&app, &ip, "POST", "/api/files?name=From%20mail.xlsx&as_is=1", &boss, &[], b"two".to_vec()).await;
        let up = up.json["id"].as_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "GET", &ext(&up), &boss, &[], vec![]).await.json["allowed"], false, "uploaded: blocked");
        let copy = send(&app, &ip, "POST", &format!("/api/files/{mine}/copy"), &boss, &[], vec![]).await;
        let copy = copy.json["id"].as_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "GET", &ext(&copy), &boss, &[], vec![]).await.json["allowed"], false, "a copy: blocked");
        assert_eq!(post(&app, &ip, &ext(&up), &boss, json!({"allow": true})).await.status, 200);
        assert_eq!(send(&app, &ip, "GET", &ext(&up), &boss, &[], vec![]).await.json["allowed"], true, "remembered");
        assert_eq!(send(&app, &ip, "GET", &ext(&up), "", &[], vec![]).await.status, 401);
    }

    /// IMPORTRANGE's Allow access: only someone who can edit the destination and can view the
    /// source may allow; refusals read the same for a private file as for a missing one.
    #[tokio::test]
    async fn imports_are_allowed_only_by_someone_who_can_read_the_source() {
        let (app, ip, boss) = owned().await;
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await;
        assert_eq!(g.status, 200);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let make = |name: &'static str| {
            let (app, ip, boss) = (app.clone(), ip.clone(), boss.clone());
            async move {
                let r = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &boss, &[], b"a,b\n1,2\n".to_vec()).await;
                r.json["id"].as_str().unwrap().to_string()
            }
        };
        let (dest, source) = (make("Dest.csv").await, make("Budget.csv").await);
        let url = format!("/api/files/{dest}/imports");
        assert_eq!(send(&app, &ip, "GET", &url, &boss, &[], vec![]).await.json["allowed"], json!([]));
        assert_eq!(post(&app, &ip, &url, &ann, json!({"source": source})).await.status, 403, "ann can't edit the destination");
        assert_eq!(post(&app, &ip, &format!("/api/files/{dest}/sharing"), &boss, json!({"people": {"ann": "edit"}})).await.status, 200);
        let private = post(&app, &ip, &url, &ann, json!({"source": source})).await;
        let missing = post(&app, &ip, &url, &ann, json!({"source": "nosuchfile"})).await;
        assert_eq!((private.status, &private.json), (missing.status, &missing.json), "a private file answers like a missing one");
        assert_eq!(private.status, 404);
        assert_eq!(post(&app, &ip, &url, &boss, json!({"source": dest})).await.status, 404, "not the file itself");
        let link = format!("https://x.example/?file={source}");
        let ok = post(&app, &ip, &url, &boss, json!({"source": link})).await;
        assert_eq!((ok.status, ok.json["source"].as_str()), (200, Some(source.as_str())));
        assert_eq!(send(&app, &ip, "GET", &url, &ann, &[], vec![]).await.json["allowed"], json!([{"source": source, "by": "boss"}]));
        assert_eq!(send(&app, &ip, "GET", &url, "", &[], vec![]).await.status, 401);
    }

    /// Card #73: every other way a source changes reaches the open file importing it: a new copy
    /// uploaded, a version restored, the allower's share removed (needsAccess) and given back,
    /// the source binned (notFound).
    /// Someone who may only view a folder (and the file in it) cannot rename it or move it to the bin.
    #[tokio::test]
    async fn a_viewer_cannot_rename_or_bin() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "vic", "name": "vic", "password": "vicpassword"})).await.status, 200);
        let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
        let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username;
        let team = format!("{me}/Team");
        let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
        assert!(send(&app, &ip, "POST", &format!("/api/folders?path={}&name=Team", enc(&me)), &boss, &[], vec![]).await.status < 300);
        let r = send(&app, &ip, "POST", &format!("/api/files?name=Plan.csv&as_is=1&folder={}", enc(&team)), &boss, &[], b"a\n".to_vec()).await;
        let id = r.json["id"].as_str().unwrap().to_string();
        let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(&team)), &boss, json!({"people": {"vic": "view"}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        let refused = |s: u16| s == 403 || s == 404;
        let r = send(&app, &ip, "POST", &format!("/api/folders/rename?path={}&name=Mine", enc(&team)), &vic, &[], vec![]).await;
        assert!(refused(r.status), "folder rename: {}", r.status);
        let r = send(&app, &ip, "DELETE", &format!("/api/folders?path={}", enc(&team)), &vic, &[], vec![]).await;
        assert!(refused(r.status), "folder bin: {}", r.status);
        let r = send(&app, &ip, "POST", &format!("/api/files/{id}/rename?name=Mine.csv"), &vic, &[], vec![]).await;
        assert!(refused(r.status), "file rename: {}", r.status);
        let r = send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &vic, &[], vec![]).await;
        assert!(refused(r.status), "file bin: {}", r.status);
        // Still there, unchanged.
        let l = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
        assert!(l.json["files"].as_array().unwrap().iter().any(|f| f["id"] == id.as_str() && f["name"] == "Plan.csv"));
        assert_eq!(l.json["folder_info"][&team]["role"], "owner");
        let l = send(&app, &ip, "GET", "/api/files", &vic, &[], vec![]).await;
        // Card 252: vic sees the shared folder under its stand-in, never the owner's path.
        let shown = l.json["shared"]["folders"][0].as_str().unwrap_or_default().to_string();
        assert!(shown.starts_with('~') && shown.ends_with("/Team"), "{shown}");
        assert_eq!(l.json["folder_info"][&shown]["role"], "view", "{:?}", l.json["folder_info"]);
    }

    /// Card #124 (A1): a Kanban board is saved as a whole-file PUT. Someone who may only view the
    /// board (shared directly, or through its folder) is refused, with or without the current
    /// version, and the board is unchanged; an editor's save of the same kind goes through.
    #[tokio::test]
    async fn a_viewer_cannot_save_a_kanban_board() {
        let (app, ip, boss) = owned().await;
        let mut cookies = Vec::new();
        for name in ["vic", "val", "eve"] {
            let pw = format!("{name}password");
            assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": pw})).await.status, 200);
            cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": pw})).await));
        }
        let (vic, val, eve) = (cookies[0].clone(), cookies[1].clone(), cookies[2].clone());
        let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username;
        let team = format!("{me}/Team");
        let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
        assert!(send(&app, &ip, "POST", &format!("/api/folders?path={}&name=Team", enc(&me)), &boss, &[], vec![]).await.status < 300);
        let board = br#"{"columns":[{"name":"To do","cards":[{"title":"Keep me"}]}]}"#.to_vec();
        let up = |name: &str, folder: Option<&str>| {
            let url = match folder {
                Some(f) => format!("/api/files?name={name}&as_is=1&folder={}", enc(f)),
                None => format!("/api/files?name={name}&as_is=1"),
            };
            let (app, ip, boss, board) = (app.clone(), ip.clone(), boss.clone(), board.clone());
            async move {
                let r = send(&app, &ip, "POST", &url, &boss, &[], board).await;
                assert!(r.status < 300, "upload {url}: {} {:?}", r.status, r.json);
                r.json["id"].as_str().unwrap().to_string()
            }
        };
        let direct = up("Plan.kanban", None).await;
        let in_team = up("Team.kanban", Some(&team)).await;
        let g = post(&app, &ip, &format!("/api/files/{direct}/sharing"), &boss, json!({"people": {"vic": "view", "eve": "edit"}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(&team)), &boss, json!({"people": {"val": "view"}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);

        let changed = br#"{"columns":[]}"#.to_vec();
        let refused = |s: u16| s == 403 || s == 404;
        for (who, cookie, id) in [("vic", &vic, &direct), ("val", &val, &in_team)] {
            // The viewer can open the board and read its version (the ETag, unquoted), as the Kanban app does.
            let got = send(&app, &ip, "GET", &format!("/api/files/{id}"), cookie, &[], vec![]).await;
            assert_eq!(got.status, 200, "{who} opens the board");
            assert_eq!(got.bytes, board, "{who} reads the board");
            let etag = got.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).expect("an ETag").trim_matches('"').to_string();
            for if_match in [etag.as_str(), "*"] {
                let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), cookie, &[("if-match", if_match)], changed.clone()).await;
                assert!(refused(r.status), "{who} save with if-match {if_match}: {}", r.status);
            }
            let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), cookie, &[], changed.clone()).await;
            assert!(refused(r.status), "{who} save without if-match: {}", r.status);
            // Unchanged for the owner.
            let after = send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await;
            assert_eq!(after.bytes, board, "{who}'s refused save left the board as it was");
        }

        // An editor's identical save goes through, so the refusal above is about the role.
        let got = send(&app, &ip, "GET", &format!("/api/files/{direct}"), &eve, &[], vec![]).await;
        let etag = got.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).expect("an ETag").trim_matches('"').to_string();
        let r = send(&app, &ip, "PUT", &format!("/api/files/{direct}"), &eve, &[("if-match", &etag)], changed.clone()).await;
        assert_eq!(r.status, 200, "editor save: {:?}", r.json);
        let after = send(&app, &ip, "GET", &format!("/api/files/{direct}"), &boss, &[], vec![]).await;
        assert_eq!(after.bytes, changed, "the editor's save landed");
    }

    #[tokio::test]
    async fn importrange_follows_uploads_restores_sharing_and_the_bin() {
        use crate::live::tests::{Tab, edit, join_as, take_applied};
        use gridcraft_engine::core::{CellRef, Value as Cell};
        let (app, ip, boss) = owned().await;
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await;
        assert_eq!(g.status, 200);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let mut ids = Vec::new();
        for (name, body) in [("Dest.csv", &b"x\n"[..]), ("Budget.csv", &b"1,2\n3,4\n"[..])] {
            let r = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &boss, &[], body.to_vec()).await;
            ids.push(r.json["id"].as_str().unwrap().to_string());
        }
        let (dest, source) = (ids[0].clone(), ids[1].clone());
        let share = |id: &str, people: Value| {
            let (app, ip, boss, url) = (app.clone(), ip.clone(), boss.clone(), format!("/api/files/{id}/sharing"));
            async move { assert_eq!(post(&app, &ip, &url, &boss, json!({ "people": people })).await.status, 200) }
        };
        // Ann may edit the destination and view the source; she allows the pair.
        share(&dest, json!({"ann": "edit"})).await;
        share(&source, json!({"ann": "view"})).await;
        assert_eq!(post(&app, &ip, &format!("/api/files/{dest}/imports"), &ann, json!({"source": source})).await.status, 200);
        let ann_user = auth::users(&app.store).into_iter().find(|u| u.username == "ann");
        let mut d = join_as(&app, &dest, "c1", "tab-d", ann_user, true);
        let at = |t: &Tab| t.session.active().unwrap().wb.sheets[0].value(CellRef::parse("D1").unwrap());
        let error = |t: &mut Tab| {
            let list = t.session.execute("imports.list", json!({})).unwrap();
            list["imports"][0]["error"].as_str().unwrap_or_default().to_string()
        };
        edit(&app, &dest, &mut d, "cell.set", json!({"cell": "D1", "input": format!("=IMPORTRANGE(\"{source}\",\"A1:B2\")")}));
        take_applied(&mut d);
        take_applied(&mut d);
        assert_eq!(at(&d), Cell::number(1.0));

        // A new copy uploaded over the source (nobody has it open): read again from disk.
        let put = send(&app, &ip, "PUT", &format!("/api/files/{source}"), &boss, &[("if-match", "*")], b"7,2\n3,4\n".to_vec()).await;
        assert_eq!(put.status, 200);
        take_applied(&mut d);
        assert_eq!(at(&d), Cell::number(7.0), "upload");

        // The earlier version restored.
        let h = send(&app, &ip, "GET", &format!("/api/files/{source}/history"), &boss, &[], vec![]).await;
        let v = h.json["versions"][0]["v"].as_str().expect("a kept version").to_string();
        let r = send(
            &app,
            &ip,
            "POST",
            &format!("/api/files/{source}/versions/{}/restore", form_urlencoded::byte_serialize(v.as_bytes()).collect::<String>()),
            &boss,
            &[],
            vec![],
        )
        .await;
        assert_eq!(r.status, 200, "{:?}", r.json);
        take_applied(&mut d);
        assert_eq!(at(&d), Cell::number(1.0), "restore");

        // Ann, who allowed it, can no longer read the source: needsAccess at once; shared
        // again: the value comes back.
        share(&source, json!({"ann": "remove"})).await;
        take_applied(&mut d);
        assert_eq!(error(&mut d), "needsAccess");
        share(&source, json!({"ann": "view"})).await;
        take_applied(&mut d);
        assert_eq!((at(&d), error(&mut d)), (Cell::number(1.0), String::new()));

        // The source binned: notFound.
        assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{source}"), &boss, &[], vec![]).await.status, 200);
        take_applied(&mut d);
        assert_eq!(error(&mut d), "notFound");
    }

    #[tokio::test]
    async fn nothing_is_read_before_sign_in() {
        let (app, ip, boss) = owned().await;
        let big = vec![b'x'; 2 * 1024 * 1024];
        // Signed out: refused before the body is read, whatever its size.
        assert_eq!(send(&app, &ip, "PUT", "/api/files/abc", "", &[], big.clone()).await.status, 401);
        // Small requests: at most 1 MiB.
        assert_eq!(send(&app, &ip, "POST", "/api/login", "", &[], big.clone()).await.status, 413);
        assert_eq!(send(&app, &ip, "POST", "/api/folders?name=A", &boss, &[], big.clone()).await.status, 413);
        // A file: big is fine once signed in.
        let g = send(&app, &ip, "POST", "/api/files?name=Big.csv", &boss, &[], big).await;
        assert_eq!(g.status, 201, "{:?}", g.json);
        // Downloads are attachments; every answer has the safety headers.
        let g = send(&app, &ip, "GET", &format!("/api/files/{}", g.json["id"].as_str().unwrap()), &boss, &[], vec![]).await;
        assert_eq!(g.headers.get(header::CONTENT_DISPOSITION).unwrap(), "attachment");
        assert_eq!(g.headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(g.headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
        assert!(g.headers.get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap().contains("frame-ancestors 'none'"));
        assert_eq!(g.headers.get(header::REFERRER_POLICY).unwrap(), "same-origin");
    }

    #[tokio::test]
    async fn public_links_expire_hide_download_and_take_a_password() {
        let (app, ip, boss) = owned().await;
        let id = send(&app, &ip, "POST", "/api/files?name=Pic.png&as_is=1", &boss, &[], b"PNGDATA".to_vec()).await.json["id"]
            .as_str()
            .unwrap()
            .to_string();
        let sh = format!("/api/files/{id}/sharing");
        let g = post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "expires": "2999-01-01", "no_download": true}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        assert_eq!(g.json["public"]["expires"], "2999-01-01");
        let t = g.json["public"]["token"].as_str().unwrap().to_string();
        let page = send(&app, &ip, "GET", &format!("/api/public/{t}"), "", &[], vec![]).await;
        assert_eq!(page.status, 200, "signed out");
        let html = String::from_utf8_lossy(&page.bytes).to_string();
        assert!(html.contains("/view") && !html.contains("Download"), "view only: no download button");
        assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}/download"), "", &[], vec![]).await.status, 403);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}/view"), "", &[], vec![]).await.bytes, b"PNGDATA");
        // A public link shows no version history (card 151): not through its own pages, and not
        // through the file's history routes signed out.
        for url in [
            format!("/api/public/{t}/history"),
            format!("/api/public/{t}/versions"),
            format!("/api/files/{id}/history"),
            format!("/api/files/{id}/versions"),
        ] {
            let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
            assert!(g.status >= 400 && g.json.get("versions").is_none(), "{url}: {} {:?}", g.status, g.json);
        }
        // Download allowed again.
        post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "no_download": false}})).await;
        assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}/download"), "", &[], vec![]).await.bytes, b"PNGDATA");
        // Password.
        post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "password": "opensesame"}})).await;
        let dl = format!("/api/public/{t}/download");
        let get = |uri: String, cookie: String| {
            let (app, ip) = (app.clone(), ip.clone());
            async move { send(&app, &ip, "GET", &uri, &cookie, &[], vec![]).await }
        };
        assert_eq!(get(dl.clone(), String::new()).await.status, 200, "asks for the password");
        assert!(!get(dl.clone(), String::new()).await.bytes.starts_with(b"PNGDATA"));
        // The password goes in a form POST, never in the address.
        let unlock = |pw: &str| {
            let (app, ip, uri, body) = (app.clone(), ip.clone(), format!("/api/public/{t}"), format!("pw={pw}").into_bytes());
            async move { send(&app, &ip, "POST", &uri, "", &[("content-type", "application/x-www-form-urlencoded")], body).await }
        };
        let bad = unlock("nope").await;
        assert_eq!(bad.status, 401);
        assert!(bad.headers.get(header::SET_COOKIE).is_none());
        assert!(!get(format!("{dl}?pw=opensesame"), String::new()).await.bytes.starts_with(b"PNGDATA"), "?pw= no longer works");
        let ok = unlock("opensesame").await;
        assert_eq!(ok.status, 303);
        let set = ok.headers.get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
        assert!(set.contains("HttpOnly") && set.contains(&format!("Path=/api/public/{t}")), "{set}");
        let cookie = set.split(';').next().unwrap().to_string();
        assert_eq!(get(dl.clone(), cookie.clone()).await.bytes, b"PNGDATA");
        assert!(!get(dl.clone(), "pl_x=1".into()).await.bytes.starts_with(b"PNGDATA"), "a made-up cookie is not a key");
        // Expired.
        post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "expires": "2001-02-03"}})).await;
        let g = get(format!("/api/public/{t}"), cookie.clone()).await;
        assert_eq!(g.status, 410);
        assert!(String::from_utf8_lossy(&g.bytes).contains("This link has expired"));
        // Bad date refused; off removes it.
        assert_eq!(post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "expires": "soon"}})).await.status, 400);
        let g = post(&app, &ip, &sh, &boss, json!({"public": {"on": false}})).await;
        assert_eq!(g.json["public"]["on"], false);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}"), "", &[], vec![]).await.status, 404);
    }

    #[tokio::test]
    async fn other_sites_cant_send_requests() {
        let (app, ip, boss) = owned().await;
        let evil = [("origin", "https://evil.example")];
        let same = [("origin", "http://192.168.1.5:8080")];
        assert_eq!(send(&app, &ip, "POST", "/api/folders?name=A", &boss, &evil, vec![]).await.status, 403);
        assert_eq!(send(&app, &ip, "GET", "/api/live", &boss, &evil, vec![]).await.status, 403, "the live WebSocket");
        assert_eq!(send(&app, &ip, "POST", "/api/folders?name=A", &boss, &same, vec![]).await.status, 201);
        // StarDocs: a plain same-origin PUT of the file's bytes, no special headers.
        let g = send(&app, &ip, "POST", "/api/files?name=Doc.docx", &boss, &same, b"one".to_vec()).await;
        let id = g.json["id"].as_str().unwrap().to_string();
        let put = [("origin", "http://192.168.1.5:8080"), ("content-type", "application/octet-stream"), ("if-match", "*")];
        assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &boss, &put, b"two".to_vec()).await.status, 200);
    }

    /// Saving over an existing file must say which version it was made from: no header or an empty
    /// one is 428, `*` replaces on purpose, a stale version is 409, the current one is 200.
    #[tokio::test]
    async fn put_needs_if_match() {
        let (app, ip, boss) = owned().await;
        let g = send(&app, &ip, "POST", "/api/files?name=Doc.docx", &boss, &[], b"one".to_vec()).await;
        assert_eq!(g.status, 201);
        let id = g.json["id"].as_str().unwrap().to_string();
        let v1 = g.json["version"].as_str().unwrap().to_string();
        let uri = format!("/api/files/{id}");
        macro_rules! put {
            ($h:expr, $b:expr) => {
                send(&app, &ip, "PUT", &uri, &boss, &$h, $b.to_vec())
            };
        }
        assert_eq!(put!([], b"x").await.status, 428, "absent");
        let r = put!([("if-match", "")], b"x").await;
        assert_eq!(r.status, 428, "empty");
        assert!(r.json["error"].as_str().unwrap().contains("If-Match"));
        let get = send(&app, &ip, "GET", &uri, &boss, &[], vec![]).await;
        assert_eq!(get.bytes, b"one", "refused saves changed nothing");
        assert_eq!(put!([("if-match", "0-0")], b"x").await.status, 409, "mismatch");
        let h = [("if-match", v1.as_str())];
        let ok = put!(h, b"two").await;
        assert_eq!(ok.status, 200, "match");
        assert_ne!(ok.json["version"].as_str().unwrap(), v1);
        assert_eq!(put!(h, b"three").await.status, 409, "the old version is now stale");
        assert_eq!(put!([("if-match", "*")], b"three").await.status, 200, "explicit overwrite");
    }

    /// New from a template (every template): a copy "<name> (copy).<ext>" in the folder asked
    /// for, holding the template's file; again → "(copy) (2)"; the templates themselves are
    /// unchanged; someone without edit access to the folder can't; an unknown key is a 404.
    #[tokio::test]
    async fn new_from_template_copies_into_the_folder() {
        let (app, ip, boss) = owned().await;
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": "vic", "name": "vic", "password": "vicpassword"})).await;
        assert_eq!(g.status, 200);
        let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
        let folder = send(&app, &ip, "POST", "/api/folders?name=Work", &boss, &[], vec![]).await.json["path"].as_str().unwrap().to_string();
        let before: Vec<Vec<u8>> = starbase_templates::ALL.iter().map(|t| starbase_templates::bytes(t.key).unwrap().to_vec()).collect();
        for t in starbase_templates::ALL {
            let url = format!("/api/templates/{}?folder={folder}", t.key);
            let g = send(&app, &ip, "POST", &url, &boss, &[], vec![]).await;
            assert_eq!(g.status, 201, "{}: {:?}", t.key, g.json);
            assert_eq!(g.json["name"], format!("{} (copy).{}", t.name, t.kind.ext()), "{}", t.key);
            assert_eq!(g.json["folder"], folder.as_str(), "{}", t.key);
            let id = g.json["id"].as_str().unwrap().to_string();
            let got = send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await;
            assert_eq!(got.status, 200, "{}", t.key);
            assert_eq!(got.bytes, starbase_templates::bytes(t.key).unwrap(), "{}: the copy is the template", t.key);
            let again = send(&app, &ip, "POST", &url, &boss, &[], vec![]).await;
            assert_eq!(again.json["name"], format!("{} (copy) (2).{}", t.name, t.kind.ext()), "{}", t.key);
            assert_eq!(send(&app, &ip, "POST", &url, &vic, &[], vec![]).await.status, 403, "{}: not vic's folder", t.key);
        }
        let after: Vec<Vec<u8>> = starbase_templates::ALL.iter().map(|t| starbase_templates::bytes(t.key).unwrap().to_vec()).collect();
        assert_eq!(before, after, "the templates are unchanged");
        // Card 305: a new file stays even when its tab is closed or refreshed untouched (James,
        // card 293 Q2). The old close beacon (POST /discard with the version it was made with)
        // must no longer remove it, nor put it in the bin.
        let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
        let g = send(&app, &ip, "POST", &format!("/api/templates/monthly-budget?folder={folder}"), &boss, &[], vec![]).await;
        let (id, name, ver) = (g.json["id"].as_str().unwrap(), g.json["name"].as_str().unwrap(), g.json["version"].as_str().unwrap());
        let d = format!("/api/files/{id}/discard?version={}&name={}", enc(ver), enc(name));
        let r = send(&app, &ip, "POST", &d, &boss, &[], vec![]).await;
        assert_ne!(r.json["discarded"], true, "the discard route is gone: {}", r.status);
        assert_eq!(
            send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await.status,
            200,
            "the untouched new file is still there"
        );
        assert_eq!(send(&app, &ip, "GET", "/api/bin", &boss, &[], vec![]).await.json.as_array().map_or(0, Vec::len), 0, "and not in the bin");
        // The Drive opened without `dir` (no folder known yet): the copy goes to the person's
        // own top folder, never to a folder with an empty name.
        for url in ["/api/templates/monthly-budget", "/api/templates/monthly-budget?folder="] {
            let g = send(&app, &ip, "POST", url, &boss, &[], vec![]).await;
            assert_eq!(g.status, 201, "{url}: {:?}", g.json);
            assert_eq!(g.json["folder"], "boss", "{url}: into the top folder");
            assert_eq!(send(&app, &ip, "POST", url, &vic, &[], vec![]).await.json["folder"], "vic", "{url}: vic's own top folder");
        }
        assert_eq!(send(&app, &ip, "POST", "/api/templates/nope", &boss, &[], vec![]).await.status, 404);
        assert_eq!(send(&app, &ip, "GET", "/api/templates/cv", &boss, &[], vec![]).await.status, 404);
    }

    /// Details > Activity: what happened to a file, newest first; a sharee (a viewer, not the
    /// owner) reads it, a person with no access gets a 403.
    #[tokio::test]
    async fn file_activity_for_a_sharee_and_not_a_stranger() {
        let (app, ip, boss) = owned().await;
        for who in ["ann", "vic"] {
            let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
            assert_eq!(g.status, 200);
        }
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
        let id = send(&app, &ip, "POST", "/api/files?name=Letter.docx", &boss, &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
        let url = format!("/api/files/{id}/activity");
        assert_eq!(send(&app, &ip, "GET", &url, &ann, &[], vec![]).await.status, 403, "no access yet");
        assert_eq!(send(&app, &ip, "GET", &url, &vic, &[], vec![]).await.status, 403, "a stranger sees nothing");
        assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {"ann": "view"}, "link": "view"})).await.status, 200);
        assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/rename?name=Memo"), &boss, &[], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &boss, &[("if-match", "*")], b"two".to_vec()).await.status, 200);
        let g = send(&app, &ip, "GET", &url, &ann, &[], vec![]).await;
        assert_eq!(g.status, 200, "a view-only sharee may read it: {:?}", g.json);
        let kinds: Vec<&str> = g.json["activity"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["edited", "renamed", "link", "shared", "created"], "newest first");
        assert_eq!(g.json["activity"][0]["by"], "boss");
        assert_eq!(g.json["activity"][3]["detail"], "ann (can view)");
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// The file list and storage total are kept a few seconds per person (listcache.rs), but a
    /// change (upload, rename, move, share, delete, a save) shows at once, and nobody is ever
    /// given another person's answer.
    #[tokio::test]
    async fn list_cache_never_stale_never_shared() {
        let (app, ip, boss) = owned().await;
        for who in ["ann", "vic"] {
            let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
            assert_eq!(g.status, 200);
        }
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
        let names =
            |g: &Got| -> Vec<String> { g.json["files"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap().to_string()).collect() };
        let list = |who: String| {
            let (app, ip) = (app.clone(), ip.clone());
            async move { send(&app, &ip, "GET", "/api/files", &who, &[], vec![]).await }
        };
        let used = |who: String| {
            let (app, ip) = (app.clone(), ip.clone());
            async move { send(&app, &ip, "GET", "/api/usage", &who, &[], vec![]).await.json["files"].as_u64().unwrap() }
        };
        // Warm the cache for everyone, twice (the second is a hit).
        for who in [&boss, &ann, &vic] {
            list(who.clone()).await;
            assert!(names(&list(who.clone()).await).is_empty());
        }
        // Upload: shows at once for the uploader, and only for them.
        let id = send(&app, &ip, "POST", "/api/files?name=Mine.xlsx", &ann, &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
        assert_eq!(names(&list(ann.clone()).await), ["Mine.xlsx"]);
        assert!(names(&list(vic.clone()).await).is_empty(), "another person's file never shows");
        assert_eq!(used(ann.clone()).await, 1);
        assert_eq!(used(ann.clone()).await, 1);
        assert_eq!(used(vic.clone()).await, 0);
        // Rename.
        assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/rename?name=Yours"), &ann, &[], vec![]).await.status, 200);
        assert_eq!(names(&list(ann.clone()).await), ["Yours.xlsx"]);
        // Share, then unshare: the other person's list changes at once.
        assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"vic": "view"}})).await.status, 200);
        assert_eq!(names(&list(vic.clone()).await), ["Yours.xlsx"]);
        assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"vic": "remove"}})).await.status, 200);
        assert!(names(&list(vic.clone()).await).is_empty(), "unsharing shows at once");
        // Save (size changes).
        let before = list(ann.clone()).await.json["files"][0]["size"].as_u64().unwrap();
        assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ann, &[("if-match", "*")], b"longer bytes".to_vec()).await.status, 200);
        assert_ne!(list(ann.clone()).await.json["files"][0]["size"].as_u64().unwrap(), before);
        // Move into a new folder.
        let made = send(&app, &ip, "POST", "/api/folders?name=Box&path=ann", &ann, &[], vec![]).await;
        assert!(made.status < 300, "{:?}", made.json);
        assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/move?folder=ann/Box"), &ann, &[], vec![]).await.status, 200);
        assert_eq!(list(ann.clone()).await.json["files"][0]["folder"], "ann/Box");
        // Delete.
        assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &ann, &[], vec![]).await.status, 200);
        assert!(names(&list(ann.clone()).await).is_empty());
        assert_eq!(used(ann.clone()).await, 0);
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// Docs' version history: a document's saves become versions with who saved them; editors
    /// see, name and restore them (a restore is a new version); viewers see the list and preview
    /// versions but can't name or restore (card 151); signed-out callers see nothing.
    #[tokio::test]
    async fn document_version_history() {
        let (app, ip, boss) = owned().await;
        for who in ["ann", "vic"] {
            let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
            assert_eq!(g.status, 200);
        }
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
        let id = send(&app, &ip, "POST", "/api/files?name=Letter.docx", &boss, &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
        let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {"ann": "edit", "vic": "view"}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ann, &[("if-match", "*")], b"two".to_vec()).await.status, 200);
        let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &ann, &[], vec![]).await;
        assert_eq!(h.status, 200);
        assert_eq!(h.json["current"]["author"], "ann", "who saved the file as it is now");
        assert!(h.json["current"]["colour"].as_str().is_some_and(|c| c.starts_with('#')), "the author's account colour comes with it");
        assert_eq!((h.json["can_restore"].as_bool(), h.json["more"].as_bool()), (Some(true), Some(false)));
        let vs = h.json["versions"].as_array().unwrap().clone();
        assert_eq!(vs.len(), 1, "a .docx save keeps the earlier version: {vs:?}");
        assert_eq!(vs[0]["author"], "boss");
        let v = vs[0]["v"].as_str().unwrap().to_string();
        assert!(v.ends_with(".docx"), "{v}");
        // Viewers see the history and preview versions, told they can't restore; a request can't
        // claim otherwise. Signed out (public links have their own pages) sees nothing.
        for url in [format!("/api/files/{id}/history"), format!("/api/files/{id}/versions"), format!("/api/files/{id}/versions/{v}")] {
            assert_eq!(send(&app, &ip, "GET", &url, &vic, &[], vec![]).await.status, 200, "{url}");
            assert!(send(&app, &ip, "GET", &url, "", &[], vec![]).await.status >= 400, "signed out: {url}");
        }
        let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history?can_restore=1"), &vic, &[], vec![]).await;
        assert_eq!(h.json["can_restore"], false, "{:?}", h.json);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/versions/{v}"), &vic, &[], vec![]).await.bytes, b"one");
        assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore"), &vic, &[], vec![]).await.status, 403);
        assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/versions/current/name?name=X"), &vic, &[], vec![]).await.status, 403);
        // Name the current version; the next save carries the name to the version it becomes.
        let g = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/current/name?name=Final%20draft"), &ann, &[], vec![]).await;
        assert_eq!(g.status, 200);
        // Restore the first version: a new version, nothing deleted, and the restorer is its author.
        let g = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore"), &boss, &[], vec![]).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await.bytes, b"one");
        let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &boss, &[], vec![]).await;
        assert_eq!(h.json["current"]["author"], "boss");
        assert!(h.json["current"]["restored_from"].is_i64(), "{:?}", h.json);
        let vs = h.json["versions"].as_array().unwrap();
        assert_eq!(vs.len(), 2, "{vs:?}");
        assert_eq!((vs[0]["author"].as_str(), vs[0]["name"].as_str()), (Some("ann"), Some("Final draft")));
        assert_eq!(vs[0]["auto"], "before-restore", "the restore keeps a Before restore version");
        assert_eq!(vs[1]["auto"], "", "{vs:?}");
        assert_eq!(vs[1]["summary"], "", "not a real .docx: no summary, tolerated");
        let named = vs[0]["v"].as_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/versions/{named}"), &ann, &[], vec![]).await.bytes, b"two");
        // Undo = restore the Before restore version.
        let g = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{named}/restore"), &boss, &[], vec![]).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await.bytes, b"two");
        // Paging: one at a time, oldest last; `before` an unknown version is a 404.
        let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history?limit=1"), &boss, &[], vec![]).await;
        let first = h.json["versions"][0]["v"].as_str().unwrap().to_string();
        assert_eq!((h.json["versions"].as_array().unwrap().len(), h.json["more"].as_bool()), (1, Some(true)));
        let mut seen = vec![first.clone()];
        let mut before = first;
        loop {
            let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history?limit=1&before={before}"), &boss, &[], vec![]).await;
            assert_eq!(h.status, 200, "{:?}", h.json);
            before = h.json["versions"][0]["v"].as_str().unwrap().to_string();
            seen.push(before.clone());
            if h.json["more"] == false {
                break;
            }
        }
        let full = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &boss, &[], vec![]).await;
        let all: Vec<String> = full.json["versions"].as_array().unwrap().iter().map(|e| e["v"].as_str().unwrap().to_string()).collect();
        assert_eq!(seen, all, "pages add up to the whole list");
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/history?before=nope"), &boss, &[], vec![]).await.status, 404);
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// Drive "Manage versions" for any file: a new revision put over xlsx, pptx, a photo or a text
    /// file keeps the old one; an editor restores it; a viewer may look but not restore, a stranger gets 403.
    #[tokio::test]
    async fn any_file_keeps_versions() {
        let (app, ip, boss) = owned().await;
        for who in ["ann", "vic", "eve"] {
            let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
            assert_eq!(g.status, 200);
        }
        let mut cookies = Vec::new();
        for who in ["ann", "vic", "eve"] {
            cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": who, "password": format!("{who}password")})).await));
        }
        let (ann, vic, eve) = (cookies[0].clone(), cookies[1].clone(), cookies[2].clone());
        for name in ["a.xlsx", "deck.pptx", "pic.png", "notes.txt"] {
            let id = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &boss, &[], b"one".to_vec()).await.json["id"]
                .as_str()
                .unwrap()
                .to_string();
            let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {"ann": "edit", "vic": "view"}})).await;
            assert_eq!(g.status, 200, "{name}");
            assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ann, &[("if-match", "*")], b"two".to_vec()).await.status, 200);
            let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &ann, &[], vec![]).await;
            let vs = h.json["versions"].as_array().unwrap().clone();
            assert_eq!(vs.len(), 1, "{name}: {vs:?}");
            assert_eq!((vs[0]["author"].as_str(), vs[0]["size"].as_u64()), (Some("boss"), Some(3)), "{name}");
            let v = vs[0]["v"].as_str().unwrap().to_string();
            for (who, cookie) in [("viewer", &vic), ("stranger", &eve)] {
                for url in [format!("/api/files/{id}/history"), format!("/api/files/{id}/versions"), format!("/api/files/{id}/versions/{v}")] {
                    let want = if who == "viewer" { 200 } else { 403 };
                    assert_eq!(send(&app, &ip, "GET", &url, cookie, &[], vec![]).await.status, want, "{name} {who} {url}");
                }
                assert_eq!(
                    send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore"), cookie, &[], vec![]).await.status,
                    403,
                    "{name} {who}"
                );
            }
            assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/versions/{v}"), &ann, &[], vec![]).await.bytes, b"one");
            let g = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore"), &ann, &[], vec![]).await;
            assert_eq!(g.status, 200, "{name}: {:?}", g.json);
            assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await.bytes, b"one");
            let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &ann, &[], vec![]).await;
            assert_eq!(h.json["versions"].as_array().unwrap().len(), 2, "{name}: the restore keeps the version it replaced");
        }
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    #[tokio::test]
    async fn removing_someone_moves_their_folder_to_the_owner() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await.status, 200);
        std::fs::write(app.store.full("ann/Notes.csv"), "a,b").unwrap();
        let g = send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await;
        assert_eq!((g.status, g.json["folder"].as_str()), (200, Some("boss/Removed – ann")));
        assert!(app.store.full("boss/Removed – ann/Notes.csv").is_file());
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann 2", "password": "annpassword"})).await.status, 200);
        let g = post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await;
        let files = send(&app, &ip, "GET", "/api/files", &cookie_of(&g), &[], vec![]).await;
        assert_eq!(files.json["files"], json!([]), "the new ann starts empty");
    }

    /// StarDocs sends a picture of a document; the home screen gets it back until the file changes.
    #[tokio::test]
    async fn documents_picture_round_trip() {
        let app = app(false);
        std::fs::write(app.store.root.join("Letter.docx"), b"doc").unwrap();
        let id = app.store.synced_index().unwrap().keys().next().unwrap().clone();
        let full = app.store.full("Letter.docx");
        let v = app.store.version_of(&full).unwrap();
        let ip = address();
        let url = format!("/api/files/{id}/thumb");
        assert_eq!(send(&app, &ip, "GET", &url, "", &[], vec![]).await.status, 404, "no picture yet");
        let pic = tiny_skia::Pixmap::new(thumbs::WIDTH, thumbs::HEIGHT).unwrap().encode_png().unwrap();
        assert_eq!(send(&app, &ip, "PUT", &format!("{url}?version=0-0"), "", &[], pic.clone()).await.status, 409);
        let g = send(&app, &ip, "PUT", &format!("{url}?version={v}"), "", &[], pic.clone()).await;
        assert_eq!((g.status, g.json), (200, json!({"ok": true})));
        let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
        assert_eq!((g.status, &g.bytes), (200, &pic));
        let etag = g.headers[header::ETAG].to_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "GET", &url, "", &[("if-none-match", &etag)], vec![]).await.status, 304);
        // Saved again (StarDocs hasn't sent the new picture yet): the old one stays until it does
        // (card 266), and is not mistaken for the new one (a different etag).
        std::fs::write(&full, b"a longer document").unwrap();
        let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
        assert_eq!((g.status, &g.bytes), (200, &pic));
        let v2 = app.store.version_of(&full).unwrap();
        let newer = tiny_skia::Pixmap::new(thumbs::WIDTH, thumbs::HEIGHT / 2).unwrap().encode_png().unwrap();
        let g = send(&app, &ip, "PUT", &format!("{url}?version={v2}"), "", &[], newer).await;
        assert_eq!(g.status, 200);
        let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
        assert_ne!(g.bytes, pic, "the new picture replaces the old one");
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// Card 235: the server draws a Kanban board's picture (columns and card titles), new for
    /// each saved version, as it does a spreadsheet's.
    #[tokio::test]
    async fn boards_get_a_drawn_picture() {
        let app = app(false);
        let full = app.store.full("Plan.kanban");
        std::fs::write(
            &full,
            br#"{"columns":[{"name":"To do","limit":null,"colour":[26,115,232],"cards":[{"title":"Write","description":"","label":""}]}]}"#,
        )
        .unwrap();
        let id = app.store.synced_index().unwrap().keys().next().unwrap().clone();
        let ip = address();
        let url = format!("/api/files/{id}/thumb");
        let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
        assert_eq!((g.status, &g.bytes[1..4]), (200, &b"PNG"[..]), "a board's picture");
        assert_eq!(thumbs::png_size(&g.bytes), Ok((thumbs::WIDTH, thumbs::HEIGHT)));
        std::fs::write(&full, br#"{"columns":[{"name":"Done","limit":null,"cards":[]},{"name":"Later","limit":null,"cards":[]}]}"#).unwrap();
        let g2 = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
        assert_eq!(g2.status, 200);
        assert_ne!(g2.bytes, g.bytes, "a new picture for the new version");
        std::fs::write(&full, b"not json").unwrap();
        assert_eq!(send(&app, &ip, "GET", &url, "", &[], vec![]).await.status, 404, "a broken board shows the icon");
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    #[tokio::test]
    async fn a_second_app_in_a_folder_of_the_site() {
        // The Starbase image: StarSheets at the top of SITE, StarDocs in SITE/docs.
        let site = crate::testapp::temp_folder("starsheets-site");
        std::fs::create_dir_all(site.join("docs")).unwrap();
        std::fs::write(site.join("index.html"), b"sheets").unwrap();
        std::fs::write(site.join("docs/index.html"), b"docs").unwrap();
        std::fs::write(site.join("docs/app-0123456789abcdef_bg.wasm"), b"\0asm").unwrap();
        std::fs::write(site.join("docs/app-0123456789abcdef_bg.wasm.gz"), b"zipped").unwrap();
        let none = HeaderMap::new();
        let body = |r: Response<Body>| async move { axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec() };

        let r = serve_site(&site, "/docs", Some("file=1"), &none).await;
        assert_eq!(r.status(), 308);
        assert_eq!(r.headers()[header::LOCATION], "docs/?file=1");
        assert_eq!(body(serve_site(&site, "/docs/", None, &none).await).await, b"docs");
        assert_eq!(body(serve_site(&site, "/", None, &none).await).await, b"sheets");

        let mut gzip = HeaderMap::new();
        gzip.insert(header::ACCEPT_ENCODING, "gzip, br".parse().unwrap());
        let r = serve_site(&site, "/docs/app-0123456789abcdef_bg.wasm", None, &gzip).await;
        assert_eq!(r.headers()[header::CONTENT_TYPE], "application/wasm");
        assert_eq!(r.headers()[header::CONTENT_ENCODING], "gzip");
        assert!(r.headers()[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));
        assert_eq!(body(r).await, b"zipped");

        // Brotli is preferred when offered and present; gzip-only clients still get gzip.
        std::fs::write(site.join("docs/app-0123456789abcdef_bg.wasm.br"), b"brotlied").unwrap();
        let r = serve_site(&site, "/docs/app-0123456789abcdef_bg.wasm", None, &gzip).await;
        assert_eq!(r.headers()[header::CONTENT_ENCODING], "br");
        assert_eq!(r.headers()[header::VARY], "Accept-Encoding");
        assert_eq!(r.headers()[header::CONTENT_LENGTH], "8");
        assert_eq!(body(r).await, b"brotlied");
        let mut only_gzip = HeaderMap::new();
        only_gzip.insert(header::ACCEPT_ENCODING, "gzip, br;q=0".parse().unwrap());
        let r = serve_site(&site, "/docs/app-0123456789abcdef_bg.wasm", None, &only_gzip).await;
        assert_eq!(r.headers()[header::CONTENT_ENCODING], "gzip");
        let r = serve_site(&site, "/docs/app-0123456789abcdef_bg.wasm", None, &none).await;
        assert!(r.headers().get(header::CONTENT_ENCODING).is_none());
        assert_eq!(body(r).await, b"\0asm");

        // Fonts: right type, compressed when offered, revalidated by ETag (no hash in the name).
        std::fs::write(site.join("Font-Regular.ttf"), b"ttfdata").unwrap();
        std::fs::write(site.join("Font-Regular.ttf.br"), b"ttfbr").unwrap();
        let r = serve_site(&site, "/Font-Regular.ttf", None, &gzip).await;
        assert_eq!(r.headers()[header::CONTENT_TYPE], "font/ttf");
        assert_eq!(r.headers()[header::CONTENT_ENCODING], "br");
        let tag = r.headers()[header::ETAG].to_str().unwrap().to_string();
        assert_eq!(r.headers()[header::CACHE_CONTROL], "no-cache");
        let mut again = gzip.clone();
        again.insert(header::IF_NONE_MATCH, tag.parse().unwrap());
        assert_eq!(serve_site(&site, "/Font-Regular.ttf", None, &again).await.status(), 304);
        let _ = std::fs::remove_dir_all(&site);
    }

    // ------------------------------------------------------------ desktop apps (devices.rs)

    pub(crate) const SAME: (&str, &str) = ("origin", "http://192.168.1.5:8080");
    const EVIL: (&str, &str) = ("origin", "https://evil.example");

    /// A desktop app asking to connect: (device_code, user_code).
    pub(crate) async fn start_device(app: &Shared, ip: &str, name: &str) -> (String, String) {
        let g = post(app, ip, "/api/devices/start", "", json!({ "name": name })).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        let uc = g.json["user_code"].as_str().unwrap().to_string();
        assert_eq!(g.json["verify_url"], "http://192.168.1.5:8080/api/connect", "never with the code in it");
        (g.json["device_code"].as_str().unwrap().to_string(), uc)
    }

    pub(crate) async fn approve(app: &Shared, ip: &str, cookie: &str, extra: &[(&str, &str)], code: &str, allow: bool) -> Got {
        send(app, ip, "POST", "/api/devices/approve", cookie, extra, serde_json::to_vec(&json!({ "code": code, "allow": allow })).unwrap()).await
    }

    pub(crate) async fn poll_device(app: &Shared, ip: &str, dc: &str) -> Got {
        post(app, ip, "/api/devices/poll", "", json!({ "device_code": dc })).await
    }

    /// A device token for the account signed in with `cookie`, through the whole flow.
    async fn device_token(app: &Shared, ip: &str, cookie: &str, name: &str) -> String {
        let (dc, uc) = start_device(app, ip, name).await;
        assert_eq!(approve(app, ip, cookie, &[SAME], &uc, true).await.status, 200);
        let g = poll_device(app, ip, &dc).await;
        assert_eq!(g.json["status"], "ok", "{:?}", g.json);
        g.json["token"].as_str().unwrap().to_string()
    }

    fn bearer(t: &str) -> String {
        format!("Bearer {t}")
    }

    pub(crate) fn body_of(v: Value) -> Vec<u8> {
        serde_json::to_vec(&v).unwrap()
    }

    #[tokio::test]
    async fn desktop_sign_in_needs_the_person_in_their_browser() {
        let (app, ip, boss) = owned().await;
        let (dc, uc) = start_device(&app, &ip, "Work laptop").await;
        assert_eq!(uc.len(), 9, "ABCD-EFGH");
        assert_eq!(poll_device(&app, &ip, &dc).await.json["status"], "pending");
        // The connect page's questions need a browser session.
        let ask = format!("/api/devices/code?code={uc}");
        assert_eq!(send(&app, &ip, "GET", &ask, "", &[], vec![]).await.status, 401);
        let g = send(&app, &ip, "GET", &ask, &boss, &[], vec![]).await;
        assert_eq!((g.status, g.json["name"].as_str()), (200, Some("Work laptop")));
        // Where it came from, so a request someone else started stands out.
        assert_eq!((g.json["from"].as_str(), g.json["same_place"].as_bool()), (Some(ip.as_str()), Some(true)));
        let elsewhere = send(&app, &address(), "GET", &ask, &boss, &[], vec![]).await;
        assert_eq!(elsewhere.json["same_place"], false);
        // Approving: signed in, from this site's own page (CSRF: another site, or no Origin, is refused).
        assert_eq!(approve(&app, &ip, "", &[SAME], &uc, true).await.status, 401, "signed in");
        assert_eq!(approve(&app, &ip, &boss, &[EVIL], &uc, true).await.status, 403, "another site");
        assert_eq!(approve(&app, &ip, &boss, &[], &uc, true).await.status, 403, "no Origin");
        assert_eq!(poll_device(&app, &ip, &dc).await.json["status"], "pending", "none of those counted");
        // A device token can't approve another device (only the person, in their browser).
        let other = device_token(&app, &ip, &boss, "Other").await;
        let other = bearer(&other);
        assert_eq!(approve(&app, &ip, "", &[SAME, ("authorization", &other)], &uc, true).await.status, 401);
        assert_eq!(approve(&app, &ip, &boss, &[SAME, ("authorization", &other)], &uc, true).await.status, 401, "with a token, the cookie isn't read");
        assert_eq!(approve(&app, &ip, &boss, &[SAME], &uc.to_lowercase(), true).await.status, 200, "typed in lower case");
        assert_eq!(approve(&app, &ip, &boss, &[SAME], &uc, true).await.status, 404, "a code is used once");
        let g = poll_device(&app, &ip, &dc).await;
        assert_eq!(g.json["status"], "ok");
        assert_eq!(g.json["user"]["username"], "boss");
        let token = g.json["token"].as_str().unwrap().to_string();
        assert_eq!(poll_device(&app, &ip, &dc).await.json["status"], "unknown", "the token is handed out once");
        // The token signs the app in on the API (no Origin: not a browser).
        let auth = bearer(&token);
        assert_eq!(send(&app, &ip, "GET", "/api/files", "", &[("authorization", &auth)], vec![]).await.status, 200);
        let g = send(&app, &ip, "POST", "/api/folders?name=Desk", "", &[("authorization", &auth)], vec![]).await;
        assert_eq!(g.status, 201, "{:?}", g.json);
        // Never in the log, nor in the server's own files.
        let log = std::fs::read_to_string(app.store.meta().join("log.txt")).unwrap_or_default();
        assert!(log.contains("allowed a desktop app") && !log.contains(&token));
        for f in std::fs::read_dir(app.store.meta()).unwrap() {
            let text = std::fs::read_to_string(f.unwrap().path()).unwrap_or_default();
            assert!(!text.contains(&token[devices::PREFIX.len()..]));
        }
        // A new password between "Allow" and the app collecting the token: it never works.
        let (dc, uc) = start_device(&app, &ip, "Slow app").await;
        assert_eq!(approve(&app, &ip, &boss, &[SAME], &uc, true).await.status, 200);
        let g =
            send(&app, &ip, "POST", "/api/me", &boss, &[SAME], body_of(json!({"current_password": "bosspassword", "password": "bossnewpassword"})))
                .await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        let boss = cookie_of(&g);
        let g = poll_device(&app, &ip, &dc).await;
        assert_eq!((g.status, g.json["status"].as_str(), g.json.get("token")), (403, Some("denied"), None));
        // A proxy's own Basic password (browsers resend it by themselves) changes nothing: the
        // cookie still signs in, and another site is still refused.
        let basic = ("authorization", "Basic dXNlcjpwYXNz");
        assert_eq!(send(&app, &ip, "GET", "/api/files", &boss, &[basic], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "POST", "/api/folders?name=Z", "", &[EVIL, basic], vec![]).await.status, 403);
        // Not allowed.
        let (dc, uc) = start_device(&app, &ip, "Stranger").await;
        assert_eq!(approve(&app, &ip, &boss, &[SAME], &uc, false).await.status, 200);
        assert_eq!(poll_device(&app, &ip, &dc).await.json["status"], "denied");
        assert_eq!(send(&app, &ip, "GET", "/api/devices/code?code=XXXX-XXXX", &boss, &[], vec![]).await.status, 404);
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    #[tokio::test]
    async fn device_tokens_get_their_account_rights_and_no_more() {
        let (app, ip, boss) = owned().await;
        let g = send(&app, &ip, "POST", "/api/users", &boss, &[SAME], body_of(json!({"username": "ann", "name": "Ann", "password": "annpassword"})))
            .await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let token = device_token(&app, &ip, &ann, "Ann's laptop").await;
        let auth = bearer(&token);
        let me = send(&app, &ip, "GET", "/api/info", "", &[("authorization", &auth)], vec![]).await;
        assert_eq!(me.json["user"]["username"], "ann");
        // Owner-only: no.
        let eve = body_of(json!({"username": "eve", "name": "Eve", "password": "evepassword"}));
        assert_eq!(send(&app, &ip, "POST", "/api/users", "", &[("authorization", &auth)], eve.clone()).await.status, 403);
        assert_eq!(send(&app, &ip, "GET", "/api/devices?username=boss", "", &[("authorization", &auth)], vec![]).await.status, 403);
        // Cross-site: a token without cookies is the app's own (nothing ambient for another site
        // to borrow); with the browser's cookies too, another site is refused, and the cookie
        // never adds anything: a wrong token with the owner's cookie is simply signed out.
        assert_eq!(send(&app, &ip, "POST", "/api/folders?name=X", "", &[EVIL, ("authorization", &auth)], vec![]).await.status, 201);
        assert_eq!(send(&app, &ip, "POST", "/api/folders?name=Y", &boss, &[EVIL, ("authorization", &auth)], vec![]).await.status, 403);
        assert_eq!(send(&app, &ip, "GET", "/api/files", &boss, &[("authorization", "Bearer sbd_wrong")], vec![]).await.status, 401);
        let g = send(&app, &ip, "POST", "/api/users", &boss, &[SAME, ("authorization", &auth)], eve).await;
        assert_eq!(g.status, 403, "Ann's token with the owner's cookie is still Ann");
        // Your devices, and the owner in People.
        let g = send(&app, &ip, "GET", "/api/devices", "", &[("authorization", &auth)], vec![]).await;
        assert_eq!(g.json.as_array().unwrap().len(), 1);
        assert_eq!(g.json[0]["current"], true);
        assert_eq!(g.json[0]["name"], "Ann's laptop");
        let g = send(&app, &ip, "GET", "/api/devices?username=ann", &boss, &[], vec![]).await;
        let id = g.json[0]["id"].as_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "DELETE", &format!("/api/devices?username=ann&id={id}"), &boss, &[SAME], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "GET", "/api/files", "", &[("authorization", &auth)], vec![]).await.status, 401, "removed: stops at once");
        // The app disconnecting itself; a new password removes every device.
        let t2 = bearer(&device_token(&app, &ip, &ann, "Desk").await);
        assert_eq!(send(&app, &ip, "DELETE", "/api/devices?id=this", "", &[("authorization", &t2)], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "GET", "/api/files", "", &[("authorization", &t2)], vec![]).await.status, 401);
        let t3 = bearer(&device_token(&app, &ip, &ann, "Desk").await);
        let g = send(&app, &ip, "POST", "/api/me", &ann, &[SAME], body_of(json!({"current_password": "annpassword", "password": "a new password"})))
            .await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        assert_eq!(send(&app, &ip, "GET", "/api/files", "", &[("authorization", &t3)], vec![]).await.status, 401);
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// Reads one WebSocket frame from the server: (opcode, payload).
    pub(crate) async fn read_frame(s: &mut tokio::net::TcpStream) -> Option<(u8, Vec<u8>)> {
        use tokio::io::AsyncReadExt;
        let mut h = [0u8; 2];
        s.read_exact(&mut h).await.ok()?;
        let len = match h[1] & 0x7f {
            126 => {
                let mut l = [0u8; 2];
                s.read_exact(&mut l).await.ok()?;
                u16::from_be_bytes(l) as usize
            }
            127 => {
                let mut l = [0u8; 8];
                s.read_exact(&mut l).await.ok()?;
                u64::from_be_bytes(l) as usize
            }
            n => n as usize,
        };
        let mut body = vec![0u8; len];
        s.read_exact(&mut body).await.ok()?;
        Some((h[0] & 0x0f, body))
    }

    /// Opens `/api/folders/live` over a real socket with a device token and sends `watch`.
    async fn folder_socket(app: &Shared, token: &str, watch: Value) -> tokio::net::TcpStream {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let served = router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(listener, served).await });
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "GET /api/folders/live HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nAuthorization: Bearer {token}\r\n\r\n"
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut b = [0u8; 1];
            s.read_exact(&mut b).await.unwrap();
            head.push(b[0]);
        }
        assert!(head.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
        let body = serde_json::to_vec(&watch).unwrap();
        assert!(body.len() < 126);
        let mask = [1u8, 2, 3, 4];
        let mut frame = vec![0x81u8, 0x80 | body.len() as u8];
        frame.extend_from_slice(&mask);
        frame.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        s.write_all(&frame).await.unwrap();
        // The answer to the watch list: which of them are live (none here: no change source).
        let (op, b) = tokio::time::timeout(Duration::from_secs(10), read_frame(&mut s)).await.unwrap().unwrap();
        assert_eq!(op, 1);
        assert_eq!(serde_json::from_slice::<Value>(&b).unwrap(), json!({"live": []}));
        s
    }

    /// The next text message within `wait`, if any.
    pub(crate) async fn next_text(s: &mut tokio::net::TcpStream, wait: Duration) -> Option<Value> {
        loop {
            let (op, b) = tokio::time::timeout(wait, read_frame(s)).await.ok()??;
            if op == 1 {
                return serde_json::from_slice(&b).ok();
            }
        }
    }

    /// Card 296: a change in folder X reaches a tab watching X, with only the tab's own number
    /// (never a path); not a tab watching Y, and never someone who can't see X. Sharing X lets
    /// them hear it; the share ending stops it again.
    #[tokio::test]
    async fn folder_changes_reach_only_tabs_that_watch_and_may_see_the_folder() {
        let (app, ip, boss) = owned().await;
        for name in ["X", "Y"] {
            assert_eq!(send(&app, &ip, "POST", &format!("/api/folders?name={name}"), &boss, &[SAME], vec![]).await.status, 201);
        }
        let g = send(&app, &ip, "POST", "/api/users", &boss, &[SAME], body_of(json!({"username": "ann", "name": "Ann", "password": "annpassword"})))
            .await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let boss_token = device_token(&app, &ip, &boss, "Boss laptop").await;
        let ann_token = device_token(&app, &ip, &ann, "Ann laptop").await;
        let mut on_x = folder_socket(&app, &boss_token, json!({"watch": [[7, "boss/X"]]})).await;
        let mut on_y = folder_socket(&app, &boss_token, json!({"watch": [[8, "boss/Y"]]})).await;
        let mut stranger = folder_socket(&app, &ann_token, json!({"watch": [[9, "boss/X"]]})).await;
        let started = std::time::Instant::now();
        folderlive::folder_changed(&app.store.root, "boss/X");
        let got = next_text(&mut on_x, Duration::from_secs(5)).await;
        assert_eq!(got, Some(json!({"changed": [7]})), "the tab showing X hears it, by its own number only");
        assert!(started.elapsed() < Duration::from_secs(1), "within a second");
        assert_eq!(next_text(&mut on_y, Duration::from_millis(400)).await, None, "the tab showing Y hears nothing");
        assert_eq!(next_text(&mut stranger, Duration::from_millis(400)).await, None, "someone who can't see X hears nothing");
        // A change in Y reaches only the Y tab.
        folderlive::folder_changed(&app.store.root, "boss/Y");
        assert_eq!(next_text(&mut on_y, Duration::from_secs(5)).await, Some(json!({"changed": [8]})));
        assert_eq!(next_text(&mut on_x, Duration::from_millis(400)).await, None);
        // Another server's store with the same folder name: nobody here hears it.
        folderlive::folder_changed(std::path::Path::new("/elsewhere"), "boss/X");
        assert_eq!(next_text(&mut on_x, Duration::from_millis(400)).await, None);
        // Paths that try to leave the store are never watched.
        assert_eq!(folderlive::parse_watch(&json!({"watch": [[1, "../etc"], [2, "boss/X"]]})), Some(vec![(2, "boss/X".to_string())]));
        // The rule itself, through the store's sharing: Ann may not see boss/X until it is shared.
        assert!(!folderlive::can_see(&app.store, true, auth::check(&app.store, "ann", "annpassword").as_ref(), "boss/X"));
        assert!(folderlive::can_see(&app.store, true, auth::check(&app.store, "ann", "annpassword").as_ref(), "ann"));
    }

    /// A removed device's open live connection ends at once (over a real socket).
    #[tokio::test]
    async fn removing_a_device_ends_its_live_connection() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (app, ip, boss) = owned().await;
        let token = device_token(&app, &ip, &boss, "Laptop").await;
        let g = send(&app, &ip, "POST", "/api/files?name=t.csv", &boss, &[SAME], b"a,b\n1,2\n".to_vec()).await;
        let file = g.json["id"].as_str().unwrap().to_string();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let served = router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(listener, served).await });
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "GET /api/live HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nAuthorization: Bearer {token}\r\n\r\n"
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut b = [0u8; 1];
            s.read_exact(&mut b).await.unwrap();
            head.push(b[0]);
        }
        assert!(head.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
        // One masked text frame: the hello.
        let hello = serde_json::to_vec(&starsheets_sync::ToServer::Hello {
            file,
            build: "test".into(),
            client: "t1".into(),
            protocol: starsheets_sync::PROTOCOL,
            have: None,
        })
        .unwrap();
        let mut frame = vec![0x81u8];
        if hello.len() < 126 {
            frame.push(0x80 | hello.len() as u8);
        } else {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(hello.len() as u16).to_be_bytes());
        }
        let mask = [1u8, 2, 3, 4];
        frame.extend_from_slice(&mask);
        frame.extend(hello.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        s.write_all(&frame).await.unwrap();
        // The welcome: the app is in.
        let (op, _) = tokio::time::timeout(Duration::from_secs(10), read_frame(&mut s)).await.unwrap().unwrap();
        assert!(op == 1 || op == 2, "a message");
        // The owner removes the device in the browser.
        let g = send(&app, &ip, "GET", "/api/devices", &boss, &[], vec![]).await;
        let id = g.json[0]["id"].as_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "DELETE", &format!("/api/devices?id={id}"), &boss, &[SAME], vec![]).await.status, 200);
        let mut told = false;
        loop {
            match tokio::time::timeout(Duration::from_secs(10), read_frame(&mut s)).await.expect("the connection ends at once") {
                Some((1, body)) if String::from_utf8_lossy(&body).contains("disconnected from your account") => told = true,
                Some((8, _)) | None => break,
                Some(_) => {}
            }
        }
        assert!(told, "the app is told why");
        // And it can't connect again.
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(req.as_bytes()).await.unwrap();
        let mut head = [0u8; 12];
        s.read_exact(&mut head).await.unwrap();
        assert_eq!(&head, b"HTTP/1.1 401");
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    #[tokio::test]
    async fn the_connect_page_is_served() {
        let (app, ip, _) = owned().await;
        let g = send(&app, &ip, "GET", "/api/connect?code=ABCD-EFGH", "", &[], vec![]).await;
        assert_eq!(g.status, 200);
        let page = String::from_utf8_lossy(&g.bytes);
        assert!(page.contains("Connect an app") && page.contains("devices/approve"));
        assert_eq!(g.headers[header::X_FRAME_OPTIONS], "DENY", "never inside another site's frame");
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// The any-file Drive: every type is uploaded, listed, downloaded, previewed, renamed and
    /// moved; previews never run a file as a page; no way out of the store.
    #[tokio::test]
    async fn any_file_drive() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await.status, 200);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let png = b"\x89PNG\r\n\x1a\nfake picture".to_vec();
        let up = |name: &str| format!("/api/files?name={name}&as_is=1");
        let g = send(&app, &ip, "POST", &up("photo.png"), &boss, &[], png.clone()).await;
        assert_eq!((g.status, g.json["name"].as_str(), g.json["folder"].as_str()), (201, Some("photo.png"), Some("boss")));
        // Phone uploads (?skip_dup=1): the same bytes in the same folder are reported, not saved twice.
        let dup = send(&app, &ip, "POST", &format!("{}&skip_dup=1", up("again.png")), &boss, &[], png.clone()).await;
        assert_eq!((dup.status, dup.json["duplicate"].as_bool(), dup.json["name"].as_str()), (200, Some(true), Some("photo.png")));
        assert!(dup.json["id"].is_null());
        let other = send(&app, &ip, "POST", &format!("{}&skip_dup=1", up("other.png")), &boss, &[], b"different".to_vec()).await;
        assert_eq!(other.status, 201);
        let photo = g.json["id"].as_str().unwrap().to_string();
        // Without as_is a name that isn't a spreadsheet still becomes one (the apps' own saves).
        assert_eq!(send(&app, &ip, "POST", "/api/files?name=notes.txt", &boss, &[], b"x".to_vec()).await.json["name"], "notes.txt.xlsx");
        let id_of = |g: &Got| g.json["id"].as_str().unwrap().to_string();
        let html = id_of(&send(&app, &ip, "POST", &up("page.html"), &boss, &[], b"<script>alert(1)</script>".to_vec()).await);
        let svg = id_of(&send(&app, &ip, "POST", &up("pic.svg"), &boss, &[], b"<svg onload=alert(1)/>".to_vec()).await);
        let txt = id_of(&send(&app, &ip, "POST", &up("read%20me.md"), &boss, &[], b"# Hi <script>x</script>".to_vec()).await);
        let pdf = id_of(&send(&app, &ip, "POST", &up("paper.pdf"), &boss, &[], b"%PDF-1.4 fake".to_vec()).await);
        let exe = id_of(&send(&app, &ip, "POST", &up("tool.exe"), &boss, &[], b"MZ".to_vec()).await);
        let listed = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await.json;
        let names: Vec<&str> = listed["files"].as_array().unwrap().iter().filter_map(|f| f["name"].as_str()).collect();
        for n in ["photo.png", "page.html", "pic.svg", "read me.md", "paper.pdf", "tool.exe", "notes.txt.xlsx"] {
            assert!(names.contains(&n), "{n} listed: {names:?}");
        }
        // Download: the bytes, as an attachment, never sniffed.
        let g = send(&app, &ip, "GET", &format!("/api/files/{photo}"), &boss, &[], vec![]).await;
        assert_eq!((g.status, &g.bytes), (200, &png));
        assert!(g.headers[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment"));
        assert_eq!(g.headers[header::CONTENT_TYPE], "application/octet-stream");
        assert_eq!(g.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        // The preview page: sandboxed, no script, the picture from raw.
        let g = send(&app, &ip, "GET", &format!("/api/files/{photo}/preview"), &boss, &[], vec![]).await;
        let page = String::from_utf8_lossy(&g.bytes).to_string();
        let csp = g.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap().to_string();
        assert_eq!(g.status, 200);
        assert!(csp.starts_with("sandbox") && csp.contains("default-src 'none'") && !csp.contains("allow-scripts"), "{csp}");
        assert!(page.contains("<img src=\"raw?v=") && !page.contains("<script"), "{page}");
        // Raw: the exact type, inline, sandboxed; byte ranges.
        let g = send(&app, &ip, "GET", &format!("/api/files/{photo}/raw"), &boss, &[], vec![]).await;
        assert_eq!((g.status, g.headers[header::CONTENT_TYPE].to_str().unwrap()), (200, "image/png"));
        assert!(g.headers[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("inline"));
        assert!(g.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap().starts_with("sandbox"));
        let g = send(&app, &ip, "GET", &format!("/api/files/{photo}/raw"), &boss, &[("range", "bytes=1-3")], vec![]).await;
        assert_eq!((g.status, g.bytes.as_slice()), (206, &png[1..4]));
        assert_eq!(g.headers[header::CONTENT_RANGE], format!("bytes 1-3/{}", png.len()).as_str());
        let g = send(&app, &ip, "GET", &format!("/api/files/{photo}/raw"), &boss, &[("range", "bytes=999-")], vec![]).await;
        assert_eq!(g.status, 416);
        // A video (Photos plays it from raw): its own type, and byte ranges so it can seek.
        let clip = b"\0\0\0\x18ftypmp42 fake clip bytes".to_vec();
        let clip_id = id_of(&send(&app, &ip, "POST", &up("clip.mp4"), &boss, &[], clip.clone()).await);
        let g = send(&app, &ip, "GET", &format!("/api/files/{clip_id}/raw"), &boss, &[("range", "bytes=4-9")], vec![]).await;
        assert_eq!((g.status, g.bytes.as_slice()), (206, &clip[4..10]));
        assert_eq!(g.headers[header::CONTENT_TYPE], "video/mp4");
        assert_eq!(g.headers[header::CONTENT_RANGE], format!("bytes 4-9/{}", clip.len()).as_str());
        // HTML, SVG, text and unknown types are never served to be shown as they are.
        for id in [&html, &svg, &exe, &txt] {
            assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/raw"), &boss, &[], vec![]).await.status, 415, "raw {id}");
        }
        for id in [&html, &svg] {
            let g = send(&app, &ip, "GET", &format!("/api/files/{id}/preview"), &boss, &[], vec![]).await;
            let page = String::from_utf8_lossy(&g.bytes).to_string();
            assert!(page.contains("data-kind=\"none\"") && !page.contains("alert(1)"), "{page}");
        }
        // Text is shown escaped.
        let page = String::from_utf8_lossy(&send(&app, &ip, "GET", &format!("/api/files/{txt}/preview"), &boss, &[], vec![]).await.bytes).to_string();
        assert!(page.contains("&lt;script&gt;x&lt;/script&gt;") && !page.contains("<script>"), "{page}");
        // A PDF is shown by the browser's viewer (no sandbox: it would block it), never sniffed.
        let g = send(&app, &ip, "GET", &format!("/api/files/{pdf}/preview"), &boss, &[], vec![]).await;
        assert_eq!((g.status, g.headers[header::CONTENT_TYPE].to_str().unwrap()), (200, "application/pdf"));
        assert_eq!(g.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        // Someone without access gets nothing.
        for url in [format!("/api/files/{photo}"), format!("/api/files/{photo}/preview"), format!("/api/files/{photo}/raw")] {
            assert_eq!(send(&app, &ip, "GET", &url, &ann, &[], vec![]).await.status, 403, "{url}");
        }
        assert_eq!(g.headers[header::CACHE_CONTROL], "no-store", "never cached: access can be taken away");
        // Replacing it keeps the old content as a version (restorable); renaming keeps its type; moving too.
        assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{photo}"), &boss, &[("if-match", "*")], b"new".to_vec()).await.status, 200);
        let vs = send(&app, &ip, "GET", &format!("/api/files/{photo}/versions"), &boss, &[], vec![]).await.json;
        assert_eq!(vs.as_array().map(Vec::len), Some(1), "{vs}");
        let v = vs[0]["v"].as_str().unwrap();
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{photo}/versions/{v}"), &boss, &[], vec![]).await.bytes, png);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{photo}"), &boss, &[], vec![]).await.bytes, b"new");
        let g = send(&app, &ip, "POST", &format!("/api/files/{photo}/rename?name=Holiday"), &boss, &[], vec![]).await;
        assert_eq!(g.json["name"], "Holiday.png");
        let g = send(&app, &ip, "POST", &format!("/api/files/{photo}/rename?name=Trip.PNG"), &boss, &[], vec![]).await;
        assert_eq!(g.json["name"], "Trip.png");
        assert_eq!(send(&app, &ip, "POST", "/api/folders?path=boss&name=Pics", &boss, &[], vec![]).await.status, 201);
        let g = send(&app, &ip, "POST", &format!("/api/files/{photo}/move?folder=boss/Pics"), &boss, &[], vec![]).await;
        assert_eq!(g.json["name"], "Trip.png");
        assert!(app.store.full("boss/Pics/Trip.png").is_file());
        // Delete goes to the bin.
        assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{exe}"), &boss, &[], vec![]).await.status, 200);
        // No way out: names and folders can't climb; links out of the store are neither listed nor read.
        let g = send(&app, &ip, "POST", &up("..%2F..%2Fescape.txt"), &boss, &[], b"x".to_vec()).await;
        assert_eq!((g.status, g.json["folder"].as_str()), (201, Some("boss")));
        assert!(!g.json["name"].as_str().unwrap().contains('/'));
        assert_eq!(send(&app, &ip, "POST", &format!("{}&folder=..%2Fx", up("a.txt")), &boss, &[], vec![]).await.status, 400);
        // A file outside the store (the path itself is a file, inside a folder of its own).
        let outside = crate::testapp::temp_folder("starsheets-outside").join("secret.txt");
        std::fs::write(&outside, b"secret").unwrap();
        std::os::unix::fs::symlink(&outside, app.store.full("boss/link.txt")).unwrap();
        // Links are never followed, even inside the store: not to StarSheets' own data, not into
        // someone else's folder.
        std::os::unix::fs::symlink(app.store.full("boss/read me.md"), app.store.full("boss/inside.md")).unwrap();
        std::os::unix::fs::symlink(app.store.meta().join("users.json"), app.store.full("boss/users.json")).unwrap();
        std::os::unix::fs::symlink(app.store.full("boss/Pics/Trip.png"), app.store.full("ann/boss-photo.png")).unwrap();
        std::os::unix::fs::symlink(app.store.full("boss/Pics"), app.store.full("ann/boss-pics")).unwrap();
        let names = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await.json.to_string();
        for n in ["link.txt", "inside.md", "users.json", "boss-photo.png", "boss-pics"] {
            assert!(!names.contains(n), "{n} listed: {names}");
        }
        let anns = send(&app, &ip, "GET", "/api/files", &ann, &[], vec![]).await.json.to_string();
        assert!(!anns.contains("boss-photo") && !anns.contains("Trip.png") && !anns.contains("boss-pics"), "{anns}");
        // Nothing can be put through a linked folder either.
        assert_eq!(send(&app, &ip, "POST", "/api/files?name=x.txt&as_is=1&folder=ann/boss-pics", &ann, &[], b"x".to_vec()).await.status, 404);
        assert!(!app.store.full("boss/Pics/x.txt").exists());
        // A listed file swapped for a link to StarSheets' own data afterwards isn't read.
        let md = std::fs::read(app.store.full("boss/read me.md")).unwrap();
        std::fs::remove_file(app.store.full("boss/read me.md")).unwrap();
        std::os::unix::fs::symlink(app.store.meta().join("users.json"), app.store.full("boss/read me.md")).unwrap();
        for url in [format!("/api/files/{txt}"), format!("/api/files/{txt}/preview"), format!("/api/files/{txt}/raw")] {
            let g = send(&app, &ip, "GET", &url, &boss, &[], vec![]).await;
            assert!(g.status == 404 && !String::from_utf8_lossy(&g.bytes).contains("hash"), "{url}: {}", g.status);
        }
        std::fs::remove_file(app.store.full("boss/read me.md")).unwrap();
        std::fs::write(app.store.full("boss/read me.md"), md).unwrap();
        // A listed file swapped for a link out of the store afterwards isn't read either.
        std::fs::remove_file(app.store.full("boss/read me.md")).unwrap();
        std::os::unix::fs::symlink(&outside, app.store.full("boss/read me.md")).unwrap();
        for url in [format!("/api/files/{txt}"), format!("/api/files/{txt}/preview")] {
            let g = send(&app, &ip, "GET", &url, &boss, &[], vec![]).await;
            assert!(g.status == 404 && !String::from_utf8_lossy(&g.bytes).contains("secret"), "{url}: {}", g.status);
        }
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// Card 193 S1 (review 1): an upload in pieces is checked like an upload: none into a folder
    /// the person can't edit, and no piece added to someone else's upload.
    #[tokio::test]
    async fn uploads_in_pieces_need_edit_rights_on_the_folder() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await.status, 200);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let start = |folder: &str| format!("/api/files/uploads?folder={folder}&name=u.bin&size=4&key=k");
        let r = send(&app, &ip, "POST", &start("boss"), &ann, &[], vec![]).await;
        assert_eq!(r.status, 403, "{}", r.json);
        let r = send(&app, &ip, "POST", &start("boss"), &boss, &[], vec![]).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let up = r.json["upload"].as_str().unwrap().to_string();
        let r = send(&app, &ip, "PUT", &format!("/api/files/uploads/{up}?offset=0"), &ann, &[], b"abcd".to_vec()).await;
        assert_eq!(r.status, 403, "{}", r.json);
        assert!(!std::fs::read_dir(app.store.full("boss")).unwrap().flatten().any(|e| e.file_name() == "u.bin"));
        let r = send(&app, &ip, "POST", &start("ann"), &ann, &[], vec![]).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let mine = r.json["upload"].as_str().unwrap().to_string();
        let r = send(&app, &ip, "PUT", &format!("/api/files/uploads/{mine}?offset=0"), &ann, &[], b"abcd".to_vec()).await;
        assert_eq!(r.status, 201, "{}", r.json);
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// Card 314: through the real router, the list of unfinished uploads leaves out a part another
    /// tab is still sending; Cancel from that tab is refused.
    #[tokio::test]
    async fn the_waiting_list_hides_another_tabs_live_upload() {
        let (app, ip, boss) = owned().await;
        let r = send(&app, &ip, "POST", "/api/files/uploads?folder=boss&name=h.bin&size=4&key=k&tab=A", &boss, &[], vec![]).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let up = r.json["upload"].as_str().unwrap().to_string();
        let r = send(&app, &ip, "PUT", &format!("/api/files/uploads/{up}?offset=0&tab=A"), &boss, &[], b"ab".to_vec()).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let n = |tab: &str| {
            let app = app.clone();
            let (ip, boss, uri) = (ip.clone(), boss.clone(), format!("/api/files/uploads?tab={tab}"));
            async move { send(&app, &ip, "GET", &uri, &boss, &[], vec![]).await.json["uploads"].as_array().unwrap().len() }
        };
        assert_eq!(n("B").await, 0);
        assert_eq!(n("A").await, 1);
        let r = send(&app, &ip, "DELETE", &format!("/api/files/uploads/{up}?tab=B"), &boss, &[], vec![]).await;
        assert_ne!(r.status, 200, "{}", r.json);
        assert_eq!(n("A").await, 1);
        let _ = std::fs::remove_dir_all(&app.store.root);
    }

    /// Card 189: many files to the Bin as one job, through the real router as a non-owner. Ann's
    /// Card 189: a big Bin job runs in chunks with the store lock let go in between, so other
    /// requests (here: the file list) still answer quickly while it runs.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn other_requests_answer_quickly_during_a_big_bin_job() {
        let (app, ip, boss) = owned().await;
        let mut ids = Vec::new();
        for i in 0..1500 {
            let r = send(&app, &ip, "POST", &format!("/api/files?name=b{i:04}.txt&as_is=1"), &boss, &[], b"b".to_vec()).await;
            ids.push(r.json["id"].as_str().unwrap().to_string());
        }
        // The job parks after its first chunk, store lock let go (a test hook in spawn_batch), so
        // the check below does not depend on how fast the machine runs the job.
        store::pause_jobs_after_chunk(&app.store);
        // Every request runs on a plain thread with its own runtime and this thread waits on a
        // channel with a deadline: a request stuck on the store lock (a job holding it) blocks
        // that thread only, never this deadline. The job is released before any assertion so the
        // stuck thread can end and no job stays parked.
        let (tx, rx) = std::sync::mpsc::channel();
        let (a, i, b) = (app.clone(), ip.clone(), boss.clone());
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async {
                let started = post(&a, &i, "/api/files/batch?refused=%7B%7D", &b, json!({"op": "bin", "ids": ids})).await;
                let job = started.json["job"].as_str().unwrap_or("").to_string();
                let _ = tx.send((started.status, job.clone(), None));
                // Wait for the event (parked), not for a time.
                while !store::job_is_parked(&a.store) {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
                // Parked and part-way: a file list must be ANSWERED now.
                let list = send(&a, &i, "GET", "/api/files", &b, &[], vec![]).await;
                let status = send(&a, &i, "GET", &format!("/api/files/batch/{job}"), &b, &[], vec![]).await.json;
                let _ = tx.send((list.status, job, Some(status)));
            });
        });
        let wait = |what: &str| {
            let got = rx.recv_timeout(std::time::Duration::from_secs(60));
            if got.is_err() {
                store::release_jobs(&app.store);
            }
            got.unwrap_or_else(|_| panic!("no answer in 60 s ({what}): the job holds the store lock between chunks"))
        };
        let (st, job, _) = wait("starting the job");
        assert_eq!(st, 202);
        let (st, _, status) = wait("file list while the job is parked");
        store::release_jobs(&app.store);
        let (list_status, status) = (st, status.unwrap());
        assert_eq!(list_status, 200);
        assert_eq!(status["state"], json!("running"), "{status}");
        // Released: the job runs to its end.
        for _ in 0..12000 {
            let status = send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &boss, &[], vec![]).await.json;
            if status["state"] != json!("running") {
                assert_eq!(status["state"], json!("done"), "{status}");
                let _ = std::fs::remove_dir_all(&app.store.root);
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("the job never finished after release");
    }

    /// Card 177: when a big move job ends, everyone's kept file list is dropped. The owner (who
    /// sees every account's files) lists while ann's move job runs and again the moment it is
    /// done: the second list shows the new place, not the old one kept for a few seconds.
    #[tokio::test]
    async fn a_move_job_ending_drops_everyones_kept_file_list() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await.status, 200);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let mut ids = Vec::new();
        for i in 0..1500 {
            let r = send(&app, &ip, "POST", &format!("/api/files?name=m{i:04}.txt&as_is=1"), &ann, &[], b"m".to_vec()).await;
            ids.push(r.json["id"].as_str().unwrap().to_string());
        }
        let made = send(&app, &ip, "POST", "/api/folders?name=Box&path=ann", &ann, &[], vec![]).await;
        assert!(made.status < 300, "{}", made.json);
        let in_box = |g: &Got| g.json["files"].as_array().unwrap().iter().filter(|f| f["folder"] == "ann/Box").count();
        assert_eq!(in_box(&send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await), 0);
        let started = post(&app, &ip, "/api/files/batch?refused=%7B%7D", &ann, json!({"op": "move", "ids": ids, "folder": "ann/Box"})).await;
        assert_eq!(started.status, 202, "{}", started.json);
        let job = started.json["job"].as_str().unwrap().to_string();
        let mut last = Value::Null;
        for _ in 0..3000 {
            // The owner keeps listing: each answer is kept for a few seconds.
            send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
            last = send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &ann, &[], vec![]).await.json;
            if last["state"] != json!("running") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }
        assert_eq!(last["state"], json!("done"), "{last}");
        let after = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
        assert_eq!(in_box(&after), 1500, "the owner's list shows the new place at once");
    }

    /// own files go; the owner's private file in the same list fails alone; only ann sees the job.
    #[tokio::test]
    async fn a_batch_bins_what_it_may_and_refuses_the_rest_alone() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await.status, 200);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let mut mine = Vec::new();
        for i in 0..3 {
            let r = send(&app, &ip, "POST", &format!("/api/files?name=a{i}.txt&as_is=1"), &ann, &[], format!("a{i}").into_bytes()).await;
            mine.push(r.json["id"].as_str().unwrap().to_string());
        }
        let r = send(&app, &ip, "POST", "/api/files?name=secret.txt&as_is=1", &boss, &[], b"s".to_vec()).await;
        let secret = r.json["id"].as_str().unwrap().to_string();
        let mut ids = mine.clone();
        ids.push(secret.clone());
        // `refused` from the caller is never trusted: the gate sets it.
        let started = post(&app, &ip, "/api/files/batch?refused=%7B%7D", &ann, json!({"op": "bin", "ids": ids})).await;
        assert_eq!(started.status, 202, "{}", started.json);
        let job = started.json["job"].as_str().unwrap().to_string();
        let mut status = Value::Null;
        for _ in 0..300 {
            status = send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &ann, &[], vec![]).await.json;
            if status["state"] != json!("running") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!((status["state"].clone(), status["binned"].clone()), (json!("done"), json!(3)), "{status}");
        assert_eq!(status["failed"][0]["id"], json!(secret));
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &boss, &[], vec![]).await.status, 404, "only ann's");
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{secret}"), &boss, &[], vec![]).await.status, 200, "still there");
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{}", mine[0]), &ann, &[], vec![]).await.status / 100, 4, "in the Bin: gone for ann");
        let bin = send(&app, &ip, "GET", "/api/bin", &ann, &[], vec![]).await;
        assert_eq!(bin.json.as_array().map_or(bin.json["items"].as_array().map_or(0, Vec::len), Vec::len), 3, "{}", bin.json);
        // Activity: binning by batch writes what binning one by one (DELETE) writes, per file.
        let mut single = Vec::new();
        for i in 0..3 {
            let r = send(&app, &ip, "POST", &format!("/api/files?name=b{i}.txt&as_is=1"), &ann, &[], format!("b{i}").into_bytes()).await;
            let id = r.json["id"].as_str().unwrap().to_string();
            assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &ann, &[], vec![]).await.status, 200);
            single.push(id);
        }
        let what = |id: &str| -> Vec<(Value, Value, Value)> {
            let all = activity::list(&app.store, id);
            all["activity"].as_array().unwrap().iter().map(|e| (e["kind"].clone(), e["by"].clone(), e["detail"].clone())).collect()
        };
        for (b, o) in mine.iter().zip(&single) {
            assert_eq!(what(b), what(o), "batch {b} vs one by one {o}");
            assert!(what(b).iter().any(|(k, _, _)| k == "trashed"), "{:?}", what(b));
        }
        let _ = std::fs::remove_dir_all(&app.store.root);
    }
}

#[cfg(test)]
mod kanbanbin_route_tests;
#[cfg(test)]
mod notes_bin_items_tests;
#[cfg(test)]
mod notes_purge_tests;
#[cfg(test)]
mod notes_tests;
#[cfg(test)]
#[path = "storage_watch_tests.rs"]
mod storage_watch_tests;

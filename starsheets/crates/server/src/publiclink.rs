//! Public links to one file: anyone with the address may open it without an account. A link can
//! expire on a date, be view-only (no download), and be protected by a password. Kept in
//! `publiclinks.json`, one entry per token; a file has at most one link. Sharing's own "anyone
//! signed in with the link" setting (sharing.rs) is separate.

use crate::store::{Store, now, random_hex};
use crate::{auth, kept_by_name, preview};
use serde_json::{Map, Value, json};

fn path(store: &Store) -> std::path::PathBuf {
    store.meta().join("publiclinks.json")
}

/// Seconds since 1970 at the end of the given UTC day ("YYYY-MM-DD").
pub fn end_of_day(date: &str) -> Option<f64> {
    let mut it = date.trim().split('-');
    let (y, m, d): (i64, i64, i64) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    if it.next().is_some() || !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(((days + 1) * 86400) as f64)
}

fn date_of(secs: f64) -> String {
    let days = ((secs - 1.0) / 86400.0).floor() as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn load(store: &Store) -> Map<String, Value> {
    store.load_json(&path(store))
}

/// The link of file `id`: (token, entry).
fn find(all: &Map<String, Value>, id: &str) -> Option<(String, Value)> {
    all.iter().find(|(_, v)| v["file"] == id).map(|(t, v)| (t.clone(), v.clone()))
}

/// The files that have a public link that still works (not run out), for the "Sharing" view.
#[cfg(test)]
pub fn live_files(store: &Store) -> std::collections::HashSet<String> {
    dates(store).into_keys().collect()
}

/// For the Sharing list: per file with a working public link, (seconds it was made, day it ends).
/// The moment is sent as seconds so the app shows the person's own local day; none when not
/// recorded, and the end day is empty when not set (card 237). One read of the file.
pub fn dates(store: &Store) -> std::collections::HashMap<String, (Option<f64>, String)> {
    let t = now();
    load(store)
        .values()
        .filter(|v| !v["expires"].as_f64().is_some_and(|e| t >= e))
        .filter_map(|v| Some((v["file"].as_str()?.to_string(), (v["created"].as_f64(), v["expires"].as_f64().map(date_of).unwrap_or_default()))))
        .collect()
}

/// The ids of the files at or under any of `roots` (what `forget_within` ends the links of).
fn file_ids_within(store: &Store, roots: &[String]) -> std::collections::HashSet<String> {
    store.index().iter().filter(|(_, p)| roots.iter().any(|r| crate::mounts::within(p, r))).map(|(id, _)| id.clone()).collect()
}

/// The files at or under any of `roots` that have a public link: read-only, for the move
/// warning (card 303 S6), from the same list `forget_within` ends.
pub fn file_ids_with_link(store: &Store, roots: &[String]) -> std::collections::HashSet<String> {
    let ids = file_ids_within(store, roots);
    load(store).values().filter_map(|v| v["file"].as_str()).filter(|f| ids.contains(*f)).map(str::to_string).collect()
}

/// Removes every public link to a file under `root` (card 246: a linked folder taken from its
/// owner). Removed, not just paused: a folder linked at the same place later must never be
/// opened through an old address.
pub fn forget_within(store: &Store, root: &str) -> std::io::Result<()> {
    let ids = file_ids_within(store, std::slice::from_ref(&root.to_string()));
    // Card 514: ids or links that could not be read are an error, never "nothing to end".
    store.records_read()?;
    forget_files(store, &ids)
}

/// The ids of what a person has (card 694). What can't be read or is damaged is an error, never
/// "no files".
#[derive(Default)]
pub(crate) struct Theirs {
    /// The files in their folder.
    pub folder: std::collections::HashSet<String>,
    /// The files in their Bin: a file put back keeps its id, so its links belong to what they have.
    pub bin: std::collections::HashSet<String>,
}

pub(crate) fn ids_of_person(store: &Store, username: &str) -> std::io::Result<Theirs> {
    let mut ids = Theirs::default();
    if !store.spaces || username.is_empty() {
        return Ok(ids);
    }
    let index = kept_by_name::whole(store, "index.json")?;
    ids.folder.extend(index.into_iter().filter(|(_, p)| p.as_str().is_some_and(|p| crate::mounts::within(p, username))).map(|(id, _)| id));
    let bin = kept_by_name::whole(store, "bin.json")?;
    for (_, rec) in bin.iter().filter(|(key, _)| crate::mounts::within(key, username)) {
        ids.bin.extend(rec["files"].as_object().into_iter().flatten().filter_map(|(_, id)| id.as_str()).map(str::to_string));
    }
    Ok(ids)
}

/// How many public links that haven't run out they have: on the files in their folder, and on
/// those in their Bin.
pub(crate) fn count_of(store: &Store, theirs: &Theirs) -> std::io::Result<(usize, usize)> {
    let (t, all) = (now(), kept_by_name::whole(store, "publiclinks.json")?);
    let files = || all.values().filter(|v| !v["expires"].as_f64().is_some_and(|e| t >= e)).filter_map(|v| v["file"].as_str());
    let folder = files().filter(|f| theirs.folder.contains(*f)).count();
    Ok((folder, files().filter(|f| theirs.bin.contains(*f) && !theirs.folder.contains(*f)).count()))
}

/// The whole list of links as it was before [`end`].
pub(crate) struct Before(Map<String, Value>);

/// [`forget_files`] for all they have, with what to give [`put_back`] when the step after it fails. `None`: nothing ended.
pub(crate) fn end(store: &Store, theirs: Theirs) -> std::io::Result<Option<Before>> {
    let mut ids = theirs.folder;
    ids.extend(theirs.bin);
    if ids.is_empty() {
        return Ok(None);
    }
    // Strict: a damaged list is an error.
    let before = kept_by_name::whole(store, "publiclinks.json")?;
    forget_files(store, &ids)?;
    Ok(Some(Before(before)))
}

/// Under the same hold of the store lock as [`end`], so nobody's later link is lost.
pub(crate) fn put_back(store: &Store, before: Before) -> std::io::Result<()> {
    store.save_json(&path(store), &Value::Object(before.0))
}

/// Removes every public link to these files.
pub fn forget_files(store: &Store, ids: &std::collections::HashSet<String>) -> std::io::Result<()> {
    let mut all = store.try_load_json(&path(store))?;
    let before = all.len();
    all.retain(|_, v| v["file"].as_str().is_none_or(|f| !ids.contains(f)));
    if all.len() == before {
        return Ok(());
    }
    store.save_json(&path(store), &Value::Object(all))
}

/// The link settings as the Share dialog shows them.
pub fn describe(store: &Store, id: &str) -> Value {
    match find(&load(store), id) {
        None => json!({ "on": false }),
        Some((token, v)) => json!({
            "on": true,
            "token": token,
            "expires": v["expires"].as_f64().map(date_of).unwrap_or_default(),
            // When the link was made (seconds); null for links made before this was recorded (card 237).
            "since": v["created"].as_f64(),
            "no_download": v["no_download"].as_bool().unwrap_or(false),
            "has_password": v["password"].as_str().is_some(),
        }),
    }
}

/// Whether `body.public` would change this file's public link. Co-editors may not change it
/// (card 159), but the apps' old Share dialog sends it back unchanged with every save.
pub fn would_change(store: &Store, id: &str, body: &Value) -> bool {
    let Some(p) = body.get("public").and_then(Value::as_object) else { return false };
    let now = describe(store, id);
    let was_on = now["on"].as_bool().unwrap_or(false);
    // A missing `on` leaves it as it is (only the owner's own request reads it as off, in `update`).
    let on = p.get("on").and_then(Value::as_bool).unwrap_or(was_on);
    if on != was_on {
        return true;
    }
    if !on {
        return false;
    }
    let had_password = now["has_password"].as_bool().unwrap_or(false);
    p.get("password").and_then(Value::as_str).is_some_and(|pw| !pw.is_empty() || had_password)
        || p.get("expires").and_then(Value::as_str).is_some_and(|e| e.trim() != now["expires"].as_str().unwrap_or(""))
        || p.get("no_download").and_then(Value::as_bool).is_some_and(|n| n != now["no_download"].as_bool().unwrap_or(false))
}

/// Applies `body.public`: `{on, expires: "YYYY-MM-DD" or "", no_download, password}` (a password
/// that is absent keeps the old one, an empty one removes it).
pub fn update(store: &Store, id: &str, body: &Value) -> Result<(), String> {
    let Some(p) = body.get("public").and_then(Value::as_object) else { return Ok(()) };
    let mut all = load(store);
    let old = find(&all, id);
    if !p.get("on").and_then(Value::as_bool).unwrap_or(false) {
        if let Some((t, _)) = old {
            all.remove(&t);
        }
        return store.save_json(&path(store), &Value::Object(all)).map_err(|e| e.to_string());
    }
    let (token, mut entry) = old.unwrap_or_else(|| (random_hex(16), json!({ "file": id, "created": now() })));
    match p.get("expires").and_then(Value::as_str) {
        Some("") => entry["expires"] = Value::Null,
        Some(d) => entry["expires"] = json!(end_of_day(d).ok_or("The date should look like 2027-01-31.")?),
        None => {}
    }
    if let Some(n) = p.get("no_download").and_then(Value::as_bool) {
        entry["no_download"] = json!(n);
    }
    match p.get("password").and_then(Value::as_str) {
        Some("") => entry["password"] = Value::Null,
        Some(pw) => entry["password"] = json!(auth::hash_new(pw)?),
        None => {}
    }
    if p.get("password").is_some() {
        entry["grants"] = Value::Null; // a new or removed password ends everyone's unlock
    }
    all.insert(token, entry);
    store.save_json(&path(store), &Value::Object(all)).map_err(|e| e.to_string())
}

/// An open file to stream to the visitor in small pieces, never read whole into memory.
pub struct Streamed {
    pub file: std::fs::File,
    pub len: u64,
    #[cfg_attr(not(test), allow(dead_code, reason = "names the file for the test hooks"))]
    rel: String,
}

/// Card 355 S3a4: how many anonymous file reads may run at once (a visitor needs no account, so
/// many 50 MB reads must not exhaust memory): this many in all, and this many per address.
const READS_IN_ALL: usize = 8;
const READS_PER_ADDRESS: usize = 2;

struct Queue {
    caps: (usize, usize),
    all: usize,
    by: std::collections::HashMap<String, usize>,
}

/// The reads running now on one server (one per store).
pub struct Reads(std::sync::Mutex<Queue>);

/// A place in the queue: held for the whole reply body, freed when the body ends or is dropped.
pub struct Place {
    reads: std::sync::Arc<Reads>,
    who: String,
}

type QueueList = std::sync::Mutex<Vec<(std::path::PathBuf, std::sync::Arc<Reads>)>>;
static QUEUES: std::sync::LazyLock<QueueList> = std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));

impl Reads {
    /// The queue of this store's server.
    pub fn of(store: &Store) -> std::sync::Arc<Reads> {
        let mut all = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, r)) = all.iter().find(|(p, _)| *p == store.root) {
            return r.clone();
        }
        let r = std::sync::Arc::new(Reads(std::sync::Mutex::new(Queue { caps: (READS_IN_ALL, READS_PER_ADDRESS), all: 0, by: Default::default() })));
        all.push((store.root.clone(), r.clone()));
        r
    }

    /// A place for `who` (the visitor's address), or None when the server or that address is full.
    pub fn enter(self: &std::sync::Arc<Self>, who: &str) -> Option<Place> {
        let mut q = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let mine = q.by.get(who).copied().unwrap_or(0);
        if q.all >= q.caps.0 || mine >= q.caps.1 {
            return None;
        }
        q.all += 1;
        q.by.insert(who.to_string(), mine + 1);
        Some(Place { reads: self.clone(), who: who.to_string() })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut q = self.reads.0.lock().unwrap_or_else(|e| e.into_inner());
        q.all = q.all.saturating_sub(1);
        if let Some(n) = q.by.get_mut(&self.who) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                q.by.remove(&self.who);
            }
        }
    }
}

/// The answer when the queue is full (main adds Retry-After).
pub fn busy(what: &str) -> Reply {
    refuse(what, 503, "Busy", "Busy, please try again in a moment.")
}

/// Tests: change the caps of this store's queue.
#[cfg(test)]
pub fn set_caps(store: &Store, global: usize, per_ip: usize) {
    Reads::of(store).0.lock().unwrap_or_else(|e| e.into_inner()).caps = (global, per_ip);
}

/// A reply body that keeps its place in the queue until the body is finished or dropped.
pub fn holding(body: axum::body::Body, place: Place) -> axum::body::Body {
    use futures_util::StreamExt;
    axum::body::Body::from_stream(body.into_data_stream().map(move |piece| {
        let _keep = &place;
        piece
    }))
}

/// The size of one piece of a streamed file.
const CHUNK: usize = 64 * 1024;

impl Streamed {
    /// The file's bytes as a body, one `CHUNK` at a time (reads on the blocking pool).
    pub fn into_body(self) -> axum::body::Body {
        let Streamed { file, len, rel } = self;
        let file = std::sync::Arc::new(file);
        let state = (file, 0u64, rel);
        let s = futures_util::stream::unfold(state, move |(file, at, rel)| async move {
            if at >= len {
                return None;
            }
            let want = CHUNK.min((len - at) as usize);
            let (f2, r2) = (file.clone(), rel.clone());
            let got = tokio::task::spawn_blocking(move || {
                use std::os::unix::fs::FileExt;
                let mut buf = vec![0u8; want];
                let n = f2.read_at(&mut buf, at)?;
                buf.truncate(n);
                #[cfg(test)]
                publicdl_tests::chunk(&r2, n);
                let _ = &r2;
                Ok::<_, std::io::Error>(buf)
            })
            .await;
            match got {
                Ok(Ok(buf)) if !buf.is_empty() => {
                    let n = buf.len() as u64;
                    Some((Ok(axum::body::Bytes::from(buf)), (file, at + n, rel)))
                }
                Ok(Ok(_)) => Some((Err(short_file(&rel, at, len)), (file, len, rel))),
                Ok(Err(e)) => Some((Err(e), (file, len, rel))),
                Err(e) => Some((Err(std::io::Error::other(e)), (file, len, rel))),
            }
        });
        axum::body::Body::from_stream(s)
    }
}

/// The file ended before the length it had when it was opened: the download must fail, not stop short.
fn short_file(rel: &str, at: u64, len: u64) -> std::io::Error {
    eprintln!("public link: file {rel} shrank while it was sent ({at} of {len} bytes): the download is cut with an error");
    std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the file got shorter while it was being sent")
}

pub struct Reply {
    /// The password page needs its form to work: the page's CSP then allows forms.
    pub form: bool,
    /// The slide viewer runs its own fixed script (publicdeck.rs): the page CSP allows it.
    pub script: bool,
    pub set_cookie: Option<String>,
    pub location: Option<String>,
    pub code: u16,
    pub content_type: &'static str,
    pub disposition: Option<String>,
    pub body: Vec<u8>,
    /// A file to stream as the body instead of `body` (opened under the store lock).
    pub stream: Option<Streamed>,
}

fn page(code: u16, title: &str, inner: &str) -> Reply {
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>{t}</title>\
         <style>body{{font:16px system-ui,sans-serif;max-width:48rem;margin:3rem auto;padding:0 1rem;color:#202124}}\
         a.b,button{{display:inline-block;padding:.5rem 1rem;border:0;border-radius:.4rem;background:#1a73e8;color:#fff;text-decoration:none;font:inherit;cursor:pointer}}\
         iframe,img{{max-width:100%}}iframe{{width:100%;height:70vh;border:1px solid #ddd}}</style><h1>{t}</h1>{inner}",
        t = preview::esc(title)
    );
    Reply {
        form: false,
        script: false,
        set_cookie: None,
        location: None,
        code,
        content_type: "text/html; charset=utf-8",
        disposition: None,
        body: html.into_bytes(),
        stream: None,
    }
}

/// How long a typed password keeps a link open in that browser.
const UNLOCK_SECS: f64 = 3600.0;

fn cookie_name(token: &str) -> String {
    format!("pl_{token}")
}

fn password_page(token: &str, wrong: bool) -> Reply {
    let note = if wrong { "<p>That password isn't right.</p>" } else { "" };
    let mut r = page(
        if wrong { 401 } else { 200 },
        "Password needed",
        &format!("{note}<form method=post action=\"/api/public/{token}\"><input type=password name=pw autofocus> <button>Open</button></form>"),
    );
    r.form = true;
    r
}

/// The first half of a password typed on the link's page (POST): the link's checks, under the
/// store lock. `Check(hash)`: the password is to be checked against `hash` (main.rs does it in
/// `slow`, NOT under the store lock, card 355 S3a), then `unlock_finish`.
pub enum Unlock {
    Done(Reply),
    Check(String),
}

pub fn unlock_start(store: &Store, token: &str) -> Unlock {
    let all = load(store);
    let Some(entry) = all.get(token) else { return Unlock::Done(page(404, "Link not found", "<p>This link doesn't exist or was turned off.</p>")) };
    if live_path(store, entry).is_none() {
        return Unlock::Done(page(404, "File not found", "<p>That file is gone.</p>"));
    }
    if entry["expires"].as_f64().is_some_and(|e| now() >= e) {
        return Unlock::Done(page(410, "This link has expired", "<p>Ask the person who shared it for a new one.</p>"));
    }
    match entry["password"].as_str() {
        None => Unlock::Done(redirect(token, None)),
        Some(hash) => Unlock::Check(hash.to_string()),
    }
}

/// The second half: `right` = the typed password matched `hash`. Every check runs again (the link
/// may have been turned off or given a new password while the password was being checked): a
/// different password now = refused, never unlocked on the old one.
pub fn unlock_finish(store: &Store, token: &str, hash: &str, right: bool) -> Reply {
    if !right {
        return password_page(token, true);
    }
    match unlock_start(store, token) {
        Unlock::Done(r) => return r,
        Unlock::Check(now_hash) if now_hash != hash => return password_page(token, true),
        Unlock::Check(_) => {}
    }
    let mut all = load(store);
    let Some(entry) = all.get_mut(token) else { return page(404, "Link not found", "<p>This link doesn't exist or was turned off.</p>") };
    let grant = random_hex(16);
    let t = now();
    let mut grants: Map<String, Value> = entry["grants"].as_object().cloned().unwrap_or_default();
    grants.retain(|_, v| v.as_f64().is_some_and(|e| e > t));
    grants.insert(grant.clone(), json!(t + UNLOCK_SECS));
    entry["grants"] = Value::Object(grants);
    let _ = store.save_json(&path(store), &Value::Object(all));
    redirect(token, Some(format!("{}={grant}; Path=/api/public/{token}; Max-Age={}; HttpOnly; SameSite=Lax", cookie_name(token), UNLOCK_SECS as u64)))
}

/// Both halves at once (tests that don't go through the route).
#[cfg(test)]
pub fn unlock(store: &Store, token: &str, password: &str) -> Reply {
    match unlock_start(store, token) {
        Unlock::Done(r) => r,
        Unlock::Check(hash) => unlock_finish(store, token, &hash, auth::verify(password, Some(&hash))),
    }
}

/// The file a link points at, if a link may still open it (not private, locked or in a shared drive).
fn live_path(store: &Store, entry: &Value) -> Option<String> {
    let id = entry["file"].as_str().unwrap_or_default();
    store.path_of(id).ok().flatten().filter(|rel| {
        (!crate::mounts::private_path(rel) || (store.spaces && crate::mounts::live_for_owner(store, rel)))
            && !crate::sharing::may_be_locked(store, id, rel)
            // Card 303 1b: no link opens anything inside a shared drive (an old one included).
            && !crate::sharing::drive_only(store, rel)
    })
}

/// How a request reached `serve_for` (main.rs fills it in).
#[derive(Default, Clone, Copy)]
pub struct Visit<'a> {
    /// The web apps' folder (`App::site`): an office file then opens in its app's read-only viewer.
    pub site: Option<&'a std::path::Path>,
    /// The request carried `X-Starbase-Viewer: 1`. Only the viewer's own fetch sends it: an address
    /// typed or pasted into the browser can't, so `content` is never a download in disguise.
    pub viewer: bool,
}

/// The app that shows an office file in the public viewer (card 355 S3): its name for the viewer
/// and its folder in the site.
fn office_app(name: &str) -> Option<(&'static str, &'static str)> {
    match name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref() {
        Some("xlsx") => Some(("sheets", "")),
        Some("docx") => Some(("docs", "docs/")),
        Some("pptx") => Some(("slides", "slides/")),
        _ => None,
    }
}

/// The viewer's own routes answer in JSON, never with a page (the app would try to read it).
fn for_viewer(what: &str) -> bool {
    matches!(what, "meta" | "content")
}

fn json_reply(code: u16, v: Value) -> Reply {
    Reply {
        form: false,
        script: false,
        set_cookie: None,
        location: None,
        code,
        content_type: "application/json",
        disposition: None,
        body: v.to_string().into_bytes(),
        stream: None,
    }
}

/// A refusal: JSON `{"error"}` for the viewer's routes, the page for everything else.
fn refuse(what: &str, code: u16, title: &str, text: &str) -> Reply {
    if for_viewer(what) { json_reply(code, json!({ "error": text })) } else { page(code, title, &format!("<p>{text}</p>")) }
}

/// What the viewer shows is capped (spec S3 1c): a bigger file answers 413 and the app says so.
pub const MAX_SHOWN: u64 = 50 * 1024 * 1024;
const TOO_BIG: &str = "This file is too big to show here.";

/// The file's bytes, read from the file `serve_plan` opened UNDER the store lock (card 355 S3a3:
/// nothing is looked up by path again). Runs OUTSIDE the lock (S3a2): a visitor with no account
/// must never hold up everyone's files. `cap`: refuse a file over `MAX_SHOWN`.
fn read_file(f: std::fs::File, cap: bool) -> Result<Vec<u8>, (u16, &'static str)> {
    if cap && f.metadata().map_or(0, |m| m.len()) > MAX_SHOWN {
        return Err((413, TOO_BIG));
    }
    let mut data = Vec::new();
    let limit = if cap { MAX_SHOWN + 1 } else { u64::MAX };
    std::io::Read::read_to_end(&mut std::io::Read::take(f, limit), &mut data).map_err(|_| (500, "Couldn't read the file."))?;
    if cap && data.len() as u64 > MAX_SHOWN {
        return Err((413, TOO_BIG));
    }
    Ok(data)
}

type Opened = Result<std::fs::File, (u16, &'static str)>;
type Finish = Box<dyn FnOnce(Result<Vec<u8>, (u16, &'static str)>) -> Reply + Send>;
type FinishOpen = Box<dyn FnOnce(Result<Streamed, (u16, &'static str)>) -> Reply + Send>;

enum Kind {
    /// The whole file read into memory (capped at `MAX_SHOWN` when `cap`).
    Bytes { cap: bool, bare: bool, finish: Finish },
    /// The open file streamed to the visitor in small pieces.
    Stream(FinishOpen),
}

/// A reply that needs the file's bytes. `serve_plan` (under the store lock) decides everything
/// that depends on the store, OPENS the file and hands it back here; `run` then reads it with no
/// lock held and never looks the file up by path again.
pub struct Pending {
    #[cfg_attr(not(test), allow(dead_code, reason = "names the file for the test hooks"))]
    rel: String,
    file: Opened,
    kind: Kind,
    /// What a HEAD answers without reading the file (a slide deck: the viewer page's headers).
    on_head: Option<Reply>,
}

impl Pending {
    /// `head`: a HEAD request: for a plain pass-through of the file, the headers come from its
    /// metadata and no bytes are read.
    pub fn run(self, _store: &Store, head: bool) -> Reply {
        #[cfg(test)]
        publicdl_tests::hold(&self.rel);
        let (file, rel) = (self.file, self.rel);
        if let (true, Some(answer)) = (head, self.on_head) {
            // A HEAD for a slide deck: the answer comes from the file's size alone, nothing is read.
            return match file {
                Err((404, _)) => page(404, "File not found", "<p>That file is gone.</p>"),
                Err(_) => page(500, "Couldn't read the file", ""),
                Ok(f) if f.metadata().map_or(0, |m| m.len()) > MAX_SHOWN => page(413, "Too big to show", &format!("<p>{TOO_BIG}</p>")),
                Ok(_) => answer,
            };
        }
        // Card 595: a board that was given another kind's name is still a board, with its Bin and its names.
        let most = crate::kanbanbin::MAX_BYTES as u64;
        let named = crate::store::is_board(&rel);
        if let (true, Ok(f)) = (head, &file)
            && (named || crate::kanbanfields::may_be_board(f, most).unwrap_or(true))
        {
            // Its public copy would have to be made to know how long it is: a HEAD does without the length, and reads nothing.
            let len = f.metadata().map_or(0, |m| m.len());
            return match self.kind {
                Kind::Bytes { cap: true, finish, .. } if len > MAX_SHOWN => finish(Err((413, TOO_BIG))),
                Kind::Bytes { finish, .. } => finish(Ok(Vec::new())),
                Kind::Stream(finish) => {
                    let mut r = finish(file.map(|file| Streamed { file, len, rel }));
                    r.stream = None;
                    r
                }
            };
        }
        let board = match &file {
            Ok(f) if !named => crate::kanbanfields::board_inside(f, most),
            _ => Ok(None),
        };
        let board = match board {
            Ok(board) => board,
            Err(why) => {
                return match self.kind {
                    Kind::Bytes { finish, .. } => finish(Err(why)),
                    Kind::Stream(finish) => finish(Err(why)),
                };
            }
        };
        if let (Some(clean), Ok(file)) = (board, &file) {
            return match self.kind {
                Kind::Bytes { finish, .. } => finish(Ok(clean)),
                Kind::Stream(finish) => {
                    let Ok(file) = file.try_clone() else { return finish(Err((500, "Couldn't read the file."))) };
                    let mut r = finish(Ok(Streamed { file, len: clean.len() as u64, rel }));
                    if r.stream.take().is_some() {
                        r.body = clean;
                    }
                    r
                }
            };
        }
        match self.kind {
            Kind::Bytes { cap, bare: true, finish } if head => {
                let f = match file {
                    Ok(f) => f,
                    Err(e) => return finish(Err(e)),
                };
                let Ok(len) = f.metadata().map(|m| m.len()) else { return finish(Err((500, "Couldn't read the file."))) };
                if cap && len > MAX_SHOWN {
                    return finish(Err((413, TOO_BIG)));
                }
                let mut r = finish(Ok(Vec::new()));
                if r.code == 200 {
                    r.stream = Some(Streamed { file: f, len, rel });
                }
                r
            }
            Kind::Bytes { cap, finish, .. } => finish(file.and_then(|f| read_file(f, cap)).inspect(|_d| {
                #[cfg(test)]
                publicdl_tests::chunk(&rel, _d.len());
            })),
            Kind::Stream(finish) => finish(file.and_then(|f| {
                let len = f.metadata().map_err(|_| (500u16, "Couldn't read the file."))?.len();
                Ok(Streamed { file: f, len, rel })
            })),
        }
    }
}

/// What `serve_plan` decided: an answer already, or one that needs the file read (no lock).
pub enum Served {
    Done(Reply),
    Read(Pending),
}

fn read_then(store: &Store, rel: &str, cap: bool, finish: impl FnOnce(Result<Vec<u8>, (u16, &'static str)>) -> Reply + Send + 'static) -> Served {
    let file = store.open_safe(rel).ok_or((404, "That file is gone."));
    Served::Read(Pending { rel: rel.to_string(), file, kind: Kind::Bytes { cap, bare: false, finish: Box::new(finish) }, on_head: None })
}

/// Like `read_then`, for a reply that is the file's bytes as they are (a HEAD then reads nothing).
fn read_bare(store: &Store, rel: &str, cap: bool, finish: impl FnOnce(Result<Vec<u8>, (u16, &'static str)>) -> Reply + Send + 'static) -> Served {
    match read_then(store, rel, cap, finish) {
        Served::Read(Pending { rel, file, kind: Kind::Bytes { cap, finish, .. }, on_head }) => {
            Served::Read(Pending { rel, file, kind: Kind::Bytes { cap, bare: true, finish }, on_head })
        }
        other => other,
    }
}

/// Like `read_then`, but the reply streams the open file (see `Reply::stream`).
fn stream_then(store: &Store, rel: &str, finish: impl FnOnce(Result<Streamed, (u16, &'static str)>) -> Reply + Send + 'static) -> Served {
    let file = store.open_safe(rel).ok_or((404, "That file is gone."));
    Served::Read(Pending { rel: rel.to_string(), file, kind: Kind::Stream(Box::new(finish)), on_head: None })
}

/// Card 595: a board nobody can read whole, so nobody can say what it would give away.
fn damaged() -> Reply {
    let (code, why) = crate::kanbanfields::DAMAGED;
    page(code, "Damaged file", &format!("<p>{why}</p>"))
}

fn attachment_stream(name: &str, st: Streamed) -> Reply {
    let mut r = attachment(name, Vec::new());
    r.stream = Some(st);
    r
}

fn attachment(name: &str, data: Vec<u8>) -> Reply {
    let safe: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\' | '/')).collect();
    Reply {
        form: false,
        script: false,
        set_cookie: None,
        location: None,
        code: 200,
        content_type: "application/octet-stream",
        disposition: Some(format!("attachment; filename=\"{safe}\"")),
        body: data,
        stream: None,
    }
}

/// An office file's own routes (card 355 S3a): the link itself opens the app's read-only viewer
/// (the token after `#`, which no browser sends to a server or puts in a Referer), `meta` and
/// `content` feed that viewer, `download` is the file when the link allows it. None: the rest of
/// `serve_for` answers (today's pages, the no-site slide viewer).
fn office(store: &Store, token: &str, what: &str, visit: Visit, rel: &str, name: &str, no_download: bool) -> Option<Served> {
    let (app, dir) = office_app(name)?;
    // Card 355 S3 (spec Q2): a presentation is handed out too when View only is off.
    let may_download = !no_download;
    match what {
        "" => {
            // Without the app (a server with no site, or a site without this app): today's page.
            visit.site.filter(|s| s.join(dir).join("index.html").is_file())?;
            let mut r = page(303, "Opening", "");
            r.location = Some(format!("/{dir}?view=public#pl={token}"));
            Some(Served::Done(r))
        }
        // Exactly these keys: no file id, path, owner, size or dates.
        "meta" => Some(Served::Done(json_reply(200, json!({ "name": name, "app": app, "download": may_download })))),
        "content" if !visit.viewer => Some(Served::Done(json_reply(403, json!({ "error": "Open the link to see this file." })))),
        "content" => Some(read_bare(store, rel, true, |got| match got {
            Ok(data) => Reply {
                form: false,
                script: false,
                set_cookie: None,
                location: None,
                code: 200,
                content_type: "application/octet-stream",
                disposition: None,
                body: data,
                stream: None,
            },
            Err((code, why)) => json_reply(code, json!({ "error": why })),
        })),
        "download" if !may_download => Some(Served::Done(page(403, "Download is turned off", "<p>This link is view only.</p>"))),
        "download" => {
            let name = name.to_string();
            Some(stream_then(store, rel, move |got| match got {
                Ok(st) => attachment_stream(&name, st),
                Err((code, why)) => page(code, "Couldn't open the file", &format!("<p>{why}</p>")),
            }))
        }
        _ => None,
    }
}

fn redirect(token: &str, cookie: Option<String>) -> Reply {
    let mut r = page(303, "Opening", "");
    r.location = Some(format!("/api/public/{token}"));
    r.set_cookie = cookie;
    r
}

/// The unlock cookie's value in a request's `Cookie` header, if any.
pub fn grant_in(cookies: &str, token: &str) -> String {
    let name = format!("{}=", cookie_name(token));
    cookies.split(';').find_map(|p| p.trim().strip_prefix(name.as_str()).map(str::to_string)).unwrap_or_default()
}

/// What may be shown inline without running anything of the file's own.
fn viewable(name: &str) -> Option<&'static str> {
    match name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref() {
        Some("png") => Some("image/png"),
        Some("jpg" | "jpeg") => Some("image/jpeg"),
        Some("gif") => Some("image/gif"),
        Some("webp") => Some("image/webp"),
        Some("pdf") => Some("application/pdf"),
        Some("txt" | "csv" | "md") => Some("text/plain; charset=utf-8"),
        _ => None,
    }
}

/// `serve_for` as a request without the web app and without the viewer's header.
#[cfg(test)]
pub fn serve(store: &Store, token: &str, what: &str, grant: &str) -> Reply {
    serve_for(store, token, what, grant, Visit::default())
}

/// `serve_plan` followed by the file read, for callers with no lock to drop (tests).
#[cfg(test)]
pub fn serve_for(store: &Store, token: &str, what: &str, grant: &str, visit: Visit) -> Reply {
    match serve_plan(store, token, what, grant, visit) {
        Served::Done(r) => r,
        Served::Read(p) => p.run(store, false),
    }
}

/// Serves `/api/public/TOKEN[/view|/download|/meta|/content]`; `grant` is the unlock cookie's
/// value (see `unlock_finish`). Every check runs on every request: a link turned off, expired or
/// given a new password stops at the very next one. Call it under the store lock: it reads the
/// link and the file's place only; a `Served::Read` is run AFTER the lock is dropped (card 355 S3a2).
pub fn serve_plan(store: &Store, token: &str, what: &str, grant: &str, visit: Visit) -> Served {
    let done = |r: Reply| Served::Done(r);
    let all = load(store);
    let Some(entry) = all.get(token) else { return done(refuse(what, 404, "Link not found", "This link doesn't exist or was turned off.")) };
    let Some(rel) = live_path(store, entry) else {
        return done(refuse(what, 404, "File not found", "That file is gone."));
    };
    if entry["expires"].as_f64().is_some_and(|e| now() >= e) {
        return done(refuse(what, 410, "This link has expired", "Ask the person who shared it for a new one."));
    }
    if entry["password"].as_str().is_some() {
        let ok = !grant.is_empty() && entry["grants"][grant].as_f64().is_some_and(|e| e > now());
        if !ok {
            if for_viewer(what) {
                return done(json_reply(401, json!({ "error": "Open the link again to type the password." })));
            }
            return done(password_page(token, false));
        }
    }
    let name = rel.rsplit('/').next().unwrap_or("file").to_string();
    let no_download = entry["no_download"].as_bool().unwrap_or(false);
    if let Some(r) = office(store, token, what, visit, &rel, &name, no_download) {
        return r;
    }
    if for_viewer(what) {
        // Only office files have a viewer.
        return done(json_reply(404, json!({ "error": "Not found." })));
    }
    let base = format!("/api/public/{token}");
    if name.to_lowercase().ends_with(".pptx") {
        return deck(store, &rel, &name, &base, what);
    }
    match what {
        "" => {
            let shown = match viewable(&name) {
                Some(t) if t.starts_with("image/") => format!("<p><img alt=\"\" src=\"{base}/view\"></p>"),
                Some(_) => format!("<p><iframe sandbox src=\"{base}/view\"></iframe></p>"),
                None if no_download => "<p>This file can't be shown here, and downloading is turned off for this link.</p>".to_string(),
                None => String::new(),
            };
            let button = if no_download { String::new() } else { format!("<p><a class=b href=\"{base}/download\">Download</a></p>") };
            done(page(200, &name, &format!("{shown}{button}")))
        }
        "view" | "download" => {
            if what == "download" && no_download {
                return done(page(403, "Download is turned off", "<p>This link is view only.</p>"));
            }
            let mime = viewable(&name);
            if what == "view" && mime.is_none() {
                return done(page(415, "No preview", "<p>This kind of file can't be shown here.</p>"));
            }
            if what == "download" && crate::store::is_board(&name) {
                // Card 595: without the names of who made and changed each card.
                return read_then(store, &rel, true, move |got| match got.and_then(crate::kanbanfields::for_public) {
                    Ok(data) => attachment(&name, data),
                    Err(crate::kanbanfields::DAMAGED) => damaged(),
                    Err((404, _)) => page(404, "File not found", "<p>That file is gone.</p>"),
                    Err((413, why)) => page(413, "Too big to show", &format!("<p>{why}</p>")),
                    Err(_) => page(500, "Couldn't read the file", ""),
                });
            }
            if what == "download" {
                return stream_then(store, &rel, move |got| match got {
                    Ok(st) => attachment_stream(&name, st),
                    Err(crate::kanbanfields::DAMAGED) => damaged(),
                    Err((404, _)) => page(404, "File not found", "<p>That file is gone.</p>"),
                    Err(_) => page(500, "Couldn't read the file", ""),
                });
            }
            read_bare(store, &rel, true, move |got| {
                let data = match got {
                    Ok(d) => d,
                    Err(crate::kanbanfields::DAMAGED) => return damaged(),
                    Err((404, _)) => return page(404, "File not found", "<p>That file is gone.</p>"),
                    Err((413, why)) => return page(413, "Too big to show", &format!("<p>{why}</p>")),
                    Err(_) => return page(500, "Couldn't read the file", ""),
                };
                Reply {
                    form: false,
                    script: false,
                    set_cookie: None,
                    location: None,
                    code: 200,
                    content_type: mime.unwrap_or("application/octet-stream"),
                    disposition: Some("inline".into()),
                    body: data,
                    stream: None,
                }
            })
        }
        _ => done(page(404, "Not found", "")),
    }
}

/// A presentation on a server without the Slides app: the signed-in-less slide viewer (publicdeck.rs).
fn deck(store: &Store, rel: &str, name: &str, base: &str, what: &str) -> Served {
    let mut r = page(200, name, "");
    if what == "viewer.js" {
        r.content_type = "text/javascript; charset=utf-8";
        r.body = crate::publicdeck::SCRIPT.as_bytes().to_vec();
        return Served::Done(r);
    }
    let media = what.strip_prefix("media/").and_then(|n| n.parse::<usize>().ok());
    if media.is_none() && !what.is_empty() {
        // `download`, `meta` and `content` were answered before (`office`); nothing else exists.
        return Served::Done(page(404, "Not found", ""));
    }
    let mut head = page(200, name, "");
    head.script = true;
    let (name, base) = (name.to_string(), base.to_string());
    let planned = read_then(store, rel, true, move |got| {
        if let Err((413, why)) = got {
            return page(413, "Too big to show", &format!("<p>{why}</p>"));
        }
        let bytes = match got {
            Ok(b) => Some(b),
            Err((404, _)) => return page(404, "File not found", "<p>That file is gone.</p>"),
            Err(_) => return page(500, "Couldn't read the file", ""),
        };
        if let Some(n) = media {
            return match bytes.and_then(crate::publicdeck::open).and_then(|mut z| crate::publicdeck::media(&mut z, n)) {
                Some((data, t)) => {
                    r.content_type = t;
                    r.disposition = Some("inline".into());
                    r.body = data;
                    r
                }
                None => page(404, "Not found", ""),
            };
        }
        match bytes.and_then(|d| crate::publicdeck::viewer(d, &name, &base)) {
            Some(html) => {
                r.script = true;
                r.body = html.into_bytes();
                r
            }
            None => page(415, "No preview", "<p>This presentation can't be shown here.</p>"),
        }
    });
    match planned {
        Served::Read(mut p) => {
            p.on_head = Some(head);
            Served::Read(p)
        }
        other => other,
    }
}

#[cfg(test)]
#[path = "publicdeck_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "publicview_tests.rs"]
mod publicview_tests;

#[cfg(test)]
#[path = "publicdl_tests.rs"]
pub(crate) mod publicdl_tests;

//! Card 336 S3: the small module routes, found through their route-table row.
//!
//! `handle_inner` looks the request up once ([`routes::lookup`]) and, past the sign-in check and
//! the shared-drive id sweep, hands it here. Each module row's owner names the one handler that
//! answers it, so the old hand-written `if p[0] == ...` blocks in main.rs are gone. Everything
//! `handle` does around a request (lock timing, path hiding, list-cache reset, body limit,
//! sign-in) still runs: this is called from inside it.
//!
//! Card 336 S4b-3b: the account family (sign-in, people, library, single sign-on, devices) is
//! handed over here too, earlier: [`Stage::Accounts`], before the second sign-in check, where
//! `accounts()` in main.rs used to be.
//!
//! A request whose row is not a row of the stage (store, photos, ...) gets `None` and goes on
//! exactly as before.

use std::collections::HashMap;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Response, header};
use serde_json::{Value, json};

use crate::routes::{Owner, Route};
use crate::{
    Ask, Shared, accounts, audiotags, auth, blocking, changesource, drives, error, notes, playable, please_sign_in, preview, send_json, sharenotices,
    sharing, store, updatecheck, zipdl,
};

/// What one request carries into a handler.
pub struct Req<'a> {
    pub m: &'a str,
    pub p: &'a [String],
    pub q: &'a HashMap<String, String>,
    /// The person judged AGAIN once a write's body has arrived (never the one from before it).
    pub me: Option<auth::User>,
    pub headers: &'a HeaderMap,
    /// The raw body, as read with the row's limit.
    pub body: &'a Bytes,
    pub ask: Ask,
}

impl Req<'_> {
    fn if_match(&self) -> Option<String> {
        self.headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()).map(str::to_string)
    }

    /// The file id in `files/<id>/...` (empty for `zip`, whose rows have none).
    fn id(&self) -> String {
        self.p.get(1).cloned().unwrap_or_default()
    }
}

/// Where in `handle_inner` the request is handed over (card 336 S4b-3b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// After the body is read, the person judged again on writes and templates made into
    /// uploads; BEFORE the second sign-in check. Only the account family answers here: its arms
    /// answer signed-out people themselves (sign-in, setup, single sign-on, ...).
    Accounts,
    /// Past the second sign-in check and the shared-drive id sweep: the module rows.
    SignedIn,
}

/// The handler for `row` at `stage`, or `None` when the row belongs to another stage (or has no
/// handler): the request then goes on exactly as before.
pub async fn route(app: &Shared, row: Option<&'static Route>, stage: Stage, r: Req<'_>) -> Option<Response<Body>> {
    let owner = row?.owner;
    match (stage, owner) {
        // Card 336 S4b-3b (was `accounts()` in main.rs): the account family. The body's JSON is
        // read once, as Null when it is not JSON; library and people also get the raw body (an
        // avatar picture, a settings save judged by its size).
        (Stage::Accounts, Owner::Session) => accounts::session::route(app, r.me, r.m, r.p, r.headers, json_of(r.body), r.ask).await,
        (Stage::Accounts, Owner::Library) => accounts::library::route(app, r.me, r.m, r.p, r.q, r.headers, r.body, json_of(r.body), r.ask).await,
        (Stage::Accounts, Owner::People) => accounts::people::route(app, r.me, r.m, r.p, r.q, r.headers, r.body, json_of(r.body)).await,
        (Stage::Accounts, Owner::Sso) => accounts::sso::route(app, r.me, r.m, r.p, r.q, r.headers, json_of(r.body), r.ask).await,
        (Stage::Accounts, Owner::Devices) => accounts::device_api::route(app, r.me, r.m, r.p, r.q, r.headers, json_of(r.body), r.ask).await,
        // The family's catch-all rows (info, setup, signup, login, logout, me, users + longer
        // paths) have no handler: they go on, so the sign-in check after this stage says 401 to
        // a signed-out person and a signed-in one reaches "no such route", as before.
        (Stage::Accounts, Owner::Accounts) => None,
        // Every other owner is answered at the other stage, or by the store and photos code that
        // follows (card 336 S4b-4: listed one by one, so a new `Owner` variant stops the build
        // here until someone says at which stage it is answered).
        (
            Stage::Accounts,
            Owner::Connect
            | Owner::Public
            | Owner::NewFile
            | Owner::Templates
            | Owner::Storage
            | Owner::StorageWatch
            | Owner::Notes
            | Owner::ShareNotices
            | Owner::Drives
            | Owner::Grammar
            | Owner::ContentSearch
            | Owner::FindPath
            | Owner::PhotosLocked
            | Owner::Photos
            | Owner::Backup
            | Owner::Updates
            | Owner::AddSheets
            | Owner::Media
            | Owner::Store,
        ) => None,
        (Stage::SignedIn, Owner::Notes) => Some(notes_http(app, r).await),
        (Stage::SignedIn, Owner::ShareNotices) => Some(share_notices(app, r).await),
        (Stage::SignedIn, Owner::Drives) => Some(drives_http(app, r).await),
        (Stage::SignedIn, Owner::StorageWatch) => Some(storage_watch(app, r)),
        (Stage::SignedIn, Owner::Backup) => Some(crate::backup_api(app, r.m, r.p, r.me.clone(), r.body, r.if_match()).await),
        (Stage::SignedIn, Owner::Updates) => Some(updates(app, r).await),
        (Stage::SignedIn, Owner::AddSheets) => Some(crate::media::add_sheets(app, r.me.clone(), r.id(), r.q, r.body.clone()).await),
        (Stage::SignedIn, Owner::Media) => media(app, r).await,
        // The account family was answered (or let go on) at the first stage; the rest is
        // answered after this one.
        (
            Stage::SignedIn,
            Owner::Connect
            | Owner::Public
            | Owner::NewFile
            | Owner::Templates
            | Owner::Accounts
            | Owner::Session
            | Owner::Library
            | Owner::People
            | Owner::Sso
            | Owner::Devices
            | Owner::Storage
            | Owner::Grammar
            | Owner::ContentSearch
            | Owner::FindPath
            | Owner::PhotosLocked
            | Owner::Photos
            | Owner::Store,
        ) => None,
    }
}

/// The body as JSON, Null when it is not JSON (as `accounts()` read it).
fn json_of(body: &[u8]) -> Value {
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

/// Notes' own store (card 311): never through Drive's routes.
async fn notes_http(app: &Shared, r: Req<'_>) -> Response<Body> {
    let space = match (&r.me, app.auth) {
        (Some(u), true) => u.username.clone(),
        (None, true) => return please_sign_in(app, r.headers),
        _ => String::new(),
    };
    let if_match = r.if_match();
    let (m, p, q, body) = (r.m.to_string(), r.p.to_vec(), r.q.clone(), r.body.clone());
    let a = blocking(app, move |a| notes::route(&a.store, &space, &m, &p, &q, if_match.as_deref(), &body)).await;
    notes_reply(a)
}

pub(crate) fn notes_reply(a: Option<notes::Answer>) -> Response<Body> {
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

/// Card 355 S2: "Ada shared Budget.xlsx with you" notices, the signed-in person's own only.
async fn share_notices(app: &Shared, r: Req<'_>) -> Response<Body> {
    let who = match (&r.me, app.auth) {
        (Some(u), true) => u.clone(),
        (None, true) => return please_sign_in(app, r.headers),
        _ => return error(404, "There are no share notices without accounts."),
    };
    let (m, body) = (r.m.to_string(), r.body.clone());
    blocking(app, move |a| sharenotices::route(&a.store, &who, &m, &body))
        .await
        .unwrap_or_else(|| error(500, "Something went wrong. Please try again."))
}

/// Shared drives (card 303): their own records; one "not available" answer for missing and not mine.
async fn drives_http(app: &Shared, r: Req<'_>) -> Response<Body> {
    let who = match (&r.me, app.auth) {
        (Some(u), true) => u.username.clone(),
        _ => String::new(),
    };
    let changes = r.m != "GET";
    let (m, p, q, body) = (r.m.to_string(), r.p.to_vec(), r.q.clone(), r.body.clone());
    let resp = blocking(app, move |a| drives::route(&a.store, &who, &m, &p, &q, &body))
        .await
        .unwrap_or_else(|| error(500, "Something went wrong. Please try again."));
    // Card 303 8a (G1): members changed, someone left or the drive went: open live files check
    // at once who may still edit (a demoted Editor gets the view-only file, a removed one goes).
    if changes && resp.status().is_success() {
        app.rooms.recheck_access();
    }
    resp
}

/// How each storage folder hears about outside changes (Settings > Storage, card 26-A).
fn storage_watch(app: &Shared, r: Req<'_>) -> Response<Body> {
    if app.auth && !r.me.as_ref().is_some_and(|u| u.owner) {
        return error(403, "Only the owner of this server can see this.");
    }
    // Card 303: a drive's `+<id>` is for its members only, never in this list.
    let roots: Vec<_> = changesource::status().into_iter().filter(|r| !sharing::drive_top(&r.label)).collect();
    send_json(&json!({ "roots": roots }), 200)
}

/// Whether a new version is out (card 713), for the owner only. Not through `blocking()`: that
/// holds the store lock, and Look now waits for GitHub.
async fn updates(app: &Shared, r: Req<'_>) -> Response<Body> {
    if !app.auth {
        return error(404, "Not available without accounts.");
    }
    if !r.me.as_ref().is_some_and(|u| u.owner) {
        return error(403, "Only the owner of this server can see or change this.");
    }
    let what = r.p.get(1).cloned().unwrap_or_default();
    let (app, m, body) = (app.clone(), r.m.to_string(), json_of(r.body));
    match crate::lockstat::spawn_blocking(move || updatecheck::route(&app, &m, &what, &body, store::now() as i64)).await {
        Ok(Ok(v)) => send_json(&v, 200),
        Ok(Err((code, why))) => error(code, &why),
        Err(_) => error(500, "Something went wrong. Please try again."),
    }
}

/// Per-file media: thumbnails, pictures, previews (preview.rs says how they are kept safe),
/// playable copies of videos (playable.rs), sound tags and covers (audiotags.rs), zips. The row
/// already fixed the method and the path's shape; `None` only if a media row has no handler.
async fn media(app: &Shared, r: Req<'_>) -> Option<Response<Body>> {
    let (me, id) = (r.me.clone(), r.id());
    let word = |i: usize| r.p.get(i).map(String::as_str);
    Some(match (word(0), word(2), word(3), r.m) {
        (Some("zip"), None, None, "GET") => zipdl::zip(app, me, r.q).await,
        (Some("zip"), None, None, "POST") => zipdl::zip_post(app, me, r.body).await,
        (Some("files"), Some("thumb"), None, "GET") => crate::media::thumb(app, me, id, r.headers, r.q).await,
        (Some("files"), Some("thumb"), None, "PUT") => crate::media::put_thumb(app, me, id, r.q, r.body.clone()).await,
        (Some("files"), Some("picture"), None, "GET") => {
            let size = if r.q.get("size").is_some_and(|v| v == "256") { 256 } else { 1024 };
            crate::media::picture(app, me, id, size).await
        }
        (Some("files"), Some("preview"), None, "GET") => preview::preview(app, me, id, r.headers).await,
        (Some("files"), Some("playable"), None, "GET" | "POST") => playable::route(app, me, id, r.m == "POST").await,
        (Some("files"), Some("playable"), Some("raw"), "GET") => playable::raw(app, me, id, r.headers).await,
        (Some("files"), Some("tags"), None, "GET") => audiotags::tags(app, me, id).await,
        (Some("files"), Some("cover"), None, "GET") => audiotags::cover(app, me, id).await,
        (Some("files"), Some("raw"), None, "GET") => preview::raw(app, me, id, r.headers).await,
        _ => return None,
    })
}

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
mod accounts;
#[cfg(test)]
mod accounts_handover_tests;
#[cfg(test)]
mod accounts_member_tests;
mod activity;
#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod address_tests;
#[cfg(test)]
mod api_listing_tests;
#[cfg(test)]
mod as_it_came_tests;
mod audiotags;
mod auth;
mod avatar;
mod backup;
mod backup_api;
mod backup_notice;
#[cfg(test)]
mod backup_notice_tests;
#[cfg(test)]
mod bin_roles_tests;
#[cfg(test)]
mod binpurge_route_tests;
mod bodies;
#[cfg(test)]
mod bodies_tests;
#[cfg(test)]
mod caller_who_tests;
mod changesource;
mod chown;
mod clock;
mod commenting;
mod compress;
mod contentsearch;
#[cfg(test)]
mod contentsearch_tests;
mod cookies;
#[cfg(test)]
mod device_others_tests;
mod devices;
mod dispatch;
#[cfg(test)]
mod dispatch_tests;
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
mod drives_names_tests;
#[cfg(test)]
mod drives_preview_tests;
#[cfg(test)]
mod drives_recent_tests;
#[cfg(test)]
mod drives_sweep_tests;
#[cfg(test)]
mod drives_tests;
mod driveview;
mod ended;
#[cfg(test)]
mod failed_read_drive_tests;
#[cfg(test)]
mod failed_read_moves_tests;
#[cfg(test)]
mod failed_read_names_tests;
#[cfg(test)]
mod failed_read_tests;
mod findpath;
#[cfg(test)]
mod folder_fresh_tests;
#[cfg(test)]
mod folder_ident_tests;
#[cfg(test)]
mod folder_leak_tests;
#[cfg(test)]
mod folder_no_walk_tests;
mod folderlive;
mod gate;
#[cfg(test)]
mod gate_tests;
mod grammar;
mod guard;
mod here;
#[cfg(test)]
mod here_tests;
mod hidepath;
#[cfg(test)]
mod home_start_tests;
mod imports;
mod kanbanbin;
mod kanbanfields;
mod kept_by_name;
#[cfg(test)]
mod known_link_tests;
mod lasting;
mod lastsave;
#[cfg(test)]
mod lastsave_tests;
#[cfg(test)]
mod legacy_save_tests;
#[cfg(test)]
mod library_route_tests;
mod lines;
mod linkpreview;
mod listcache;
mod live;
#[cfg(test)]
mod live_drives_tests;
#[cfg(test)]
mod live_failed_read_tests;
#[cfg(test)]
mod live_signin_tests;
mod lockstat;
#[cfg(test)]
mod lockstat_route_tests;
mod log;
#[cfg(test)]
mod long_jobs_tests;
mod media;
mod members;
mod mounts;
mod newfile;
mod no_picture;
#[cfg(test)]
mod noapp_literal_tests;
mod notes;
mod oidc;
mod old_previews;
#[cfg(test)]
mod once_route_tests;
#[cfg(test)]
mod own_format_tests;
mod page_person;
#[cfg(test)]
mod page_person_route_tests;
#[cfg(test)]
mod people_route_tests;
#[cfg(test)]
mod photocopy_tests;
mod photolink;
mod photos;
mod place;
mod playable;
mod preview;
mod publicdeck;
mod publiclink;
#[cfg(test)]
mod put_away_tests;
mod removal;
#[cfg(test)]
mod removal_answers_tests;
#[cfg(test)]
mod removal_tests;
mod respond;
mod restored_to;
#[cfg(test)]
mod role_first_tests;
mod routes;
#[cfg(test)]
mod routes_tests;
#[cfg(test)]
mod session_route_tests;
mod sharenotices;
mod sharing;
mod site;
mod spaces;
#[cfg(test)]
mod sso_devices_route_tests;
mod start;
mod start_check;
mod starter;
mod storage_api;
mod store;
mod storemove;
#[cfg(test)]
mod storemove_tests;
mod summary;
mod template_copy;
#[cfg(test)]
mod testapp;
#[cfg(test)]
mod testapp_tests;
mod text_region;
#[cfg(test)]
mod text_region_tests;
mod thumbs;
#[cfg(test)]
mod try_limit_names_tests;
mod twostep;
mod updatecheck;
#[cfg(test)]
mod user_once_socket_tests;
#[cfg(test)]
mod user_once_tests;
#[cfg(test)]
mod watcher_leak_tests;
mod way_in;
mod words;
mod xmldoc;
mod zipdl;

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, Response, header};
use futures_util::StreamExt as _;
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};

use backup_api::backup_api;
use cookies::{cookie_reply, json_with_cookies, named_cookie, oidc_cookie, see_other, session_cookies};
use gate::gate;
use respond::{
    NO_RECORDS, NO_SIGN_INS, error, field, json_ascii, opt_field, refused, reply, send_json, send_json_bytes, send_json_parts, too_many, unread,
    wrong,
};
use site::serve_site;
use storage_api::{chosen_root, storage};
use store::{Bad, Reply, Store};

/// The biggest file that can be sent (uploads, saves); live.rs uses it for its messages too.
const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// The biggest body of any other request (sign-in, sharing, settings: all small JSON).
const SMALL_BYTES: u64 = 1024 * 1024;
/// How long reading a request's body may take (a slow upload of a big file gets longer).
const SMALL_WAIT: Duration = Duration::from_secs(30);
const BIG_WAIT: Duration = Duration::from_secs(600);
/// A body that sends nothing for this long is given up: its sender is gone (a phone that left the
/// network says no goodbye), and it would keep its place (bodies.rs) from others.
const QUIET: Duration = Duration::from_secs(30);
/// Password hashes worked out at once (Argon2 is slow and uses memory on purpose).
static ARGON_AT_ONCE: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| tokio::sync::Semaphore::new(4));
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
    /// Where the server asks for the latest release, once its owner said yes (card 713).
    github: updatecheck::GitHub,
    /// The big bodies let in at once.
    bodies: bodies::Places,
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

/// For a live line about to open: listed under the browser session it asks with (lines.rs). `None`:
/// a desktop app's device token, no session, or sign-in is off.
fn session_line(app: &App, headers: &HeaderMap) -> Option<std::sync::Arc<lines::Line>> {
    cookie_token(headers).filter(|_| app.auth).map(|t| lines::Line::open(&app.store, &t))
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

/// `code_used`: a two-step code was used up for this sign-in, so the same one won't work again.
fn session_reply(app: &App, user: &auth::User, secure: bool, code_used: bool) -> Response<Body> {
    match auth::new_session(&app.store, &user.username) {
        Ok(t) => cookie_reply(&t, auth::SESSION_DAYS * 86400, json!({ "ok": true, "user": user.json() }), secure),
        Err(_) if code_used => {
            unread("Your code was right, but Starbase couldn't save the sign-in. Try again in a moment, with the next code or another backup code.")
        }
        Err(e) if store::failed_reads::is_not_saved(&e) => unread(store::failed_reads::NOT_SAVED),
        Err(_) => error(500, "storage error"),
    }
}

// ---------------------------------------------------------------- desktop apps

/// The page a person opens to let a desktop app in (devices.rs).
const CONNECT_PAGE: &str = include_str!("connect.html");

// ---------------------------------------------------------------- sharing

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
            role: wire_role(a.file_role(id)),
            starred: starred.contains(&format!("f:{id}")),
            shared: a.file_shared(id),
            sharing,
            changed_by: changed.get(id).and_then(Value::as_str).map(str::to_string),
            opened: opened.get(id).and_then(Value::as_i64),
            mentioned_by: mentioned.get(id).and_then(|m| m.get("by")).and_then(Value::as_str).map(str::to_string),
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
            // Card 535: the id the list was made with. The access rules are read a moment later,
            // when another folder may already have this name: Delete would then hit that one.
            let of_list = v["folder_ids"].get(f).and_then(Value::as_str).map_or_else(|| id.clone(), str::to_string);
            let facts = starbase_api::FolderInfo {
                colour: Some(colours.get(&id).and_then(Value::as_str).unwrap_or("").to_string()),
                owner: Some(store::space_of(f).to_string()),
                role: Some(wire_role(a.folder_role(f))),
                shared: Some(a.folder_shared(f)),
                sharing: a.my_folder_share(f),
                starred: Some(starred.contains(&format!("d:{id}"))),
                id: Some(of_list),
                modified: v["folder_dates"].get(f).and_then(Value::as_i64),
            };
            (f.clone(), serde_json::to_value(facts).unwrap_or(Value::Null))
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
    // any change to them (409) until the move ends. Someone who isn't in the shared drive it is
    // going to (the server's owner too, D7) reads that it moves, not where to (card 407).
    let moving: serde_json::Map<String, Value> = app
        .store
        .moves_running()
        .into_iter()
        .filter(|(src, _)| a.folder_listed(src) || a.folder_listed(&store::parent_of(src)))
        .map(|(src, to)| {
            let to = if a.unseen_drive(&to).is_some() { String::new() } else { to };
            (src, json!(to))
        })
        .collect();
    result["moving"] = Value::Object(moving);
    result["extra_folders"] = json!(extra);
    for key in ["lazy", "q", "capped", store::DISK_FULL] {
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
    role: starbase_api::Role,
    starred: bool,
    shared: bool,
    sharing: Option<Value>,
    changed_by: Option<String>,
    opened: Option<i64>,
    mentioned_by: Option<String>,
}

/// The reply's role for what the server's access check says. No access never reaches a reply
/// (the item is not listed); should it, it is the least a person can be: a viewer.
fn wire_role(role: sharing::Role) -> starbase_api::Role {
    role.shared().unwrap_or(starbase_api::Role::Viewer)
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
        f["role"] = json!(starbase_api::role_name(self.role));
        f["starred"] = json!(self.starred);
        f["shared"] = json!(self.shared);
        let optional = [
            ("sharing", self.sharing),
            ("changed_by", self.changed_by.map(Value::from)),
            ("opened", self.opened.map(Value::from)),
            ("mentioned_by", self.mentioned_by.map(Value::from)),
        ];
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

// ---------------------------------------------------------------- requests

/// Requests whose body can be a whole file (up to MAX_BYTES); every other body is small JSON.
/// A Notes answer as a response: JSON, or a notebook's bytes with its version (ETag).
/// The request after "New from a template": `POST api/templates/<key>?folder=…` becomes
/// `POST api/files?name=<name> (copy).<ext>&folder=…` with the template's file as the body.
type Upload = (Vec<String>, HashMap<String, String>, Bytes);

/// See [`Upload`]; any other request passes through unchanged.
fn template_upload(
    m: &str,
    p: Vec<String>,
    mut q: HashMap<String, String>,
    body: Bytes,
    english: starbase_templates::English,
) -> Result<Upload, Response<Body>> {
    if p.first().map(String::as_str) != Some("templates") {
        return Ok((p, q, body));
    }
    let t = match (m, p.as_slice()) {
        ("POST", [_, key]) => starbase_templates::find(key).ok_or_else(|| error(404, "no such template"))?,
        _ => return Err(error(404, "not found")),
    };
    let bytes = starbase_templates::bytes_in(t.key, english).ok_or_else(|| error(404, "no such template"))?;
    q.insert("name".into(), starbase_templates::upload_name(t));
    q.remove("as_is");
    Ok((vec!["files".into()], q, Bytes::from_static(bytes)))
}

/// Reads a request's body: at most `limit` bytes, within `wait`, never silent for [`QUIET`].
async fn read_body(body: Body, headers: &HeaderMap, limit: u64, wait: Duration) -> Result<Bytes, Response<Body>> {
    read_body_within(body, headers, limit, wait, QUIET).await
}

/// [`read_body`] with the longest silence given.
async fn read_body_within(body: Body, headers: &HeaderMap, limit: u64, wait: Duration, quiet: Duration) -> Result<Bytes, Response<Body>> {
    let length: u64 = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let too_big = || error(413, if limit == MAX_BYTES { "file too large" } else { "request too large" });
    if length > limit {
        return Err(too_big());
    }
    let ends = tokio::time::Instant::now() + wait;
    let mut parts = body.into_data_stream();
    // One part (nearly every small request) is handed on as it came.
    let mut whole = Bytes::new();
    let mut joined: Vec<u8> = Vec::new();
    loop {
        let until = ends.min(tokio::time::Instant::now() + quiet);
        match tokio::time::timeout_at(until, parts.next()).await {
            Err(_) => return Err(error(408, "The request took too long to arrive.")),
            Ok(Some(Err(_))) => return Err(error(408, "The request was cut off on the way.")),
            Ok(None) => return Ok(if joined.is_empty() { whole } else { joined.into() }),
            Ok(Some(Ok(part))) => {
                if (whole.len().max(joined.len()) + part.len()) as u64 > limit {
                    return Err(too_big());
                }
                if whole.is_empty() && joined.is_empty() {
                    whole = part;
                    continue;
                }
                if joined.is_empty() {
                    joined.reserve(length as usize);
                    joined.extend_from_slice(&whole);
                }
                joined.extend_from_slice(&part);
            }
        }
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
    let (whole, looks, path) =
        (app.clone(), matches!(*req.method(), axum::http::Method::GET | axum::http::Method::HEAD), req.uri().path().to_string());
    let asked = path.clone();
    let (out, acc) = lockstat::scope(async move {
        let (req, aliases) = match hide_paths_in(&app, req).await {
            Ok(x) => x,
            Err(resp) => return resp,
        };
        // While nobody can tell which pictures are locked, Photos says so (photos/locked.rs).
        if let Some(resp) = photos::locked::closed(&app, &asked).await {
            return resp;
        }
        let out = handle_paths(State(app), req).await;
        match aliases {
            Some(a) => hide_paths_out(a, out).await,
            None => out,
        }
    })
    .await;
    lockstat::finish(&label, &acc, t0.elapsed().as_millis());
    photos::locked::checked(&whole.store, looks, &path, &acc, out)
}

/// Card 252: who is asking, and what is hidden in their answers: the stand-ins for the real paths
/// of what is shared with them, or for the server's owner only the shared drives they are not in
/// (card 407); the request with every stand-in it carries swapped back to the real path
/// (hidepath.rs).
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
        #[cfg(test)]
        if let Some(u) = me.as_ref().filter(|u| u.owner && hidepath::shown_whole::last_step_off(&a2.store.root)) {
            let before = hidepath::Aliases::for_user(&a2.store, u);
            return (me, before);
        }
        let aliases = me.as_ref().map(|u| hidepath::Aliases::for_person(&a2.store, u));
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

/// Card 252: an answer to a signed-in person: the real paths of what was shared with them swapped
/// for their stand-ins, and the ones they may not see taken out, in JSON answers and in the
/// download name. An answer with nothing to hide in it is sent as it came, byte for byte.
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
    let parts: Vec<String> = req.uri().path().split('/').filter(|x| !x.is_empty()).map(str::to_string).collect();
    // Card 424: a page loaded for somebody else writes nothing as the person signed in now. Before
    // every route, "New" included; `Me` is there for every `/api/` request but the public links.
    if parts.first().is_some_and(|a| a == "api")
        && let Some(Me(me)) = req.extensions().get::<Me>()
        && let Some(no) = page_person::refusal(&app, req.headers(), me.as_ref(), req.method().as_str(), &parts[1..])
    {
        return no;
    }
    // A new file from the "New" popup (card 293): made through the upload path below.
    if req.method() == Method::POST && req.uri().path() == "/api/new" {
        return newfile::handle(app, req).await;
    }
    let touches = parts.first().is_some_and(|a| a == "api") && listcache::may_change(req.method().as_str(), &parts[1..]);
    // Card 312 P2: any finished API write (stars, albums, Keep, marks, moves...) dates the kept
    // Look-alikes answers of this server folder; a GET never does, nor a POST that only reads
    // (card 390 S4c: the route table's `Lists::ReadsOnly` rows).
    let writes = parts.first().is_some_and(|a| a == "api") && routes::is_change(req.method().as_str(), &parts[1..]);
    let root = writes.then(|| app.store.root.clone());
    // Card 346 S3: who the request is for (with accounts), so a change drops only the kept lists
    // it can change (listcache::scope_of; no person = every list).
    let me = req.extensions().get::<Me>().and_then(|m| m.0.as_ref()).map(|u| u.username.clone());
    let method = req.method().as_str().to_string();
    let id = me.as_deref().map(|u| auth::account_id(&app.store, u)).unwrap_or_default();
    #[cfg(test)]
    let asked = req.uri().path().to_string();
    let mut out = handle_inner(State(app), req).await;
    #[cfg(test)]
    {
        out = change_answers_tests::checked(&method, &asked, out).await;
    }
    page_person::name(&mut out, me.as_deref().map(|u| (u, id.as_str())));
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
    let from_new = parts.extensions.get::<newfile::FromNew>().is_some();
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
                    Some(_) if method == Method::HEAD => Body::empty(),
                    // No length: axum would say 0 for an empty body, which is not what a GET sends.
                    None if method == Method::HEAD => Body::from_stream(futures_util::stream::empty::<Result<Bytes, std::io::Error>>()),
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
    let early = routes::before_sign_in(&m, &p);
    // Card 334 slice 2: the person `handle` worked out for this request (`Me`), not read again
    // by every check below.
    let mut me = match known_me {
        Some(Me(u)) => u,
        None => current_user(&app, &headers),
    };
    if !early && app.auth && me.is_none() {
        return please_sign_in(&app, &headers);
    }
    let kind = routes::body(&m, &p);
    let upload = kind == routes::Body::File && !from_new && bodies::is_upload(&m, &p, &q);
    // Kept until the request is done: its body is in memory that long.
    let mut place = None;
    let body: Bytes = if kind == routes::Body::File {
        let length = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
        place = app.bodies.take(upload, length).await;
        if place.is_none() {
            return error(503, "The server is busy. Try again in a moment.");
        }
        // An upload goes on as long as bytes come in; a save, or an upload too small to judge that by, has
        // BIG_WAIT for all of it.
        let (body, wait) = if upload && length.is_none_or(|n| n > bodies::LEAST) { (bodies::paced(body), bodies::NO_ROOF) } else { (body, BIG_WAIT) };
        let b = match read_body(body, &headers, MAX_BYTES, wait).await {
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
    let english = if p.first().map(String::as_str) == Some("templates") {
        newfile::usual_english(&app, me.clone()).await
    } else {
        starbase_templates::English::default()
    };
    let (p, q, body) = match template_upload(&m, p, q, body, english) {
        Ok(x) => x,
        Err(resp) => return resp,
    };
    // Card 336 S4b-3b: the account family (sign-in, people, library, single sign-on, devices) is
    // answered here by the handler its route-table row names (dispatch.rs, Stage::Accounts):
    // after the body and the person judged again, before the sign-in check below (those arms
    // answer signed-out people themselves). Password hashes are made and checked outside the
    // store lock (slow()); sign-in, sign-up and setup tries are limited per address and per
    // username (guard.rs).
    let acc = dispatch::Req { m: &m, p: &p, q: &q, me: me.clone(), headers: &headers, body: &body, ask };
    if let Some(resp) = dispatch::route(&app, routes::lookup(&m, &p), dispatch::Stage::Accounts, acc).await {
        return resp;
    }
    if p.first().map(String::as_str) == Some("storage") && p.len() == 1 && (m == "GET" || m == "POST") {
        return storage(&app, &m, me, &body, &q, ask).await;
    }
    if app.auth && me.is_none() {
        return please_sign_in(&app, &headers);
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
    // Card 336 S3: notes, share notices, drives, storage watch, backup, add-sheets and per-file
    // media are answered by the handler their route-table row names (dispatch.rs).
    let r = dispatch::Req { m: &m, p: &p, q: &q, me: me.clone(), headers: &headers, body: &body, ask };
    if let Some(resp) = dispatch::route(&app, routes::lookup(&m, &p), dispatch::Stage::SignedIn, r).await {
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
    if let Some(resp) = contentsearch::route(&app, &headers, &m, &p, &q, me.clone()).await {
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
    if m == "PUT"
        && p.len() == 2
        && p[0] == "files"
        && let Some(resp) = commenting::put(
            &app,
            me.clone(),
            p[1].clone(),
            headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()).map(str::to_string),
            headers.get("x-comment-ids").and_then(|v| v.to_str().ok()).map(str::to_string),
            headers.get("x-docs-mode").map(|v| v.to_str().unwrap_or("?").to_string()),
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
            if sharing::Access::path_for(&a.store, a.auth, Some(&u), &id)
                .is_some_and(|path| store::is_doc(&path) || starbase_templates::kinds::opens_in_docs(&path))
            {
                let _ = spaces::note_opened(&a.store, &u, &id);
            }
        })
        .await;
    }
    let (mut q, mut by) = match gate(&app, &m, &p, q, me.clone(), &body).await {
        Ok(passed) => passed,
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
    // Card 693: an upload's bytes go to the disk here, before the store lock (store/ahead.rs), while no
    // other request about this person's unfinished uploads touches them. The turn and the place go
    // along into each blocking step: neither ends while a request that was given up still writes.
    let mut turn = match p.as_slice() {
        [files, uploads, ..] if files == "files" && uploads == "uploads" => Some(app.bodies.turn(&by.who).await),
        _ => None,
    };
    let mut ahead = None;
    if upload {
        let (app2, m2, p2, q2, who, body2) = (app.clone(), m.clone(), p.clone(), q.clone(), by.who.clone(), body.clone());
        let written = crate::lockstat::spawn_blocking(move || {
            let ahead = app2.store.ahead(&m2, &p2, &q2, &who, &body2);
            (ahead, turn, place)
        });
        (ahead, turn, place) = match written.await {
            Ok(x) => x,
            Err(_) => return error(500, "server error"),
        };
        // That took its time: who asks and what they may is judged again before the file is made.
        me = current_user(&app, &headers);
        if app.auth && me.is_none() {
            return please_sign_in(&app, &headers);
        }
        (q, by) = match gate(&app, &m, &p, q, me.clone(), b"").await {
            Ok(passed) => passed,
            Err(resp) => return resp,
        };
    }
    by.knows_fields = headers.get(starsheets_sync::boardfields::HEADER).is_some_and(|v| v.as_bytes() == b"1");
    let if_match = headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()).map(str::to_string);
    // A file replaced through the API (a version restored) is read again by its live room.
    let restored = m == "POST" && p.len() == 5 && p[0] == "files" && p[2] == "versions" && p[4] == "restore";
    let replaced = ((m == "PUT" && p.len() == 2 && p[0] == "files") || restored).then(|| p[1].clone());
    // A file uploaded from this computer, or a copy, came from outside: its external content
    // stays blocked for the person who brought it in until they allow it.
    let from_outside = !made_here
        && ((m == "POST"
            && ((p.len() == 1 && p[0] == "files" && (q.get("as_is").is_some_and(|v| v == "1") || q.get("imported").is_some_and(|v| v == "1")))
                // A `.docx` made from a `.doc`/`.rtf` (card 340 S2d) carries that file's content.
                || (p.len() == 3 && p[0] == "files" && (p[2] == "copy" || p[2] == "docx"))))
            // The last piece of an upload in pieces (card 193): a file from outside, as an upload.
            || (m == "PUT" && p.len() == 3 && p[0] == "files" && p[1] == "uploads")
            // Card 701: or the start that finds that upload finished (its last answer was lost).
            || (m == "POST" && p.len() == 2 && p[0] == "files" && p[1] == "uploads"));
    let (m2, p2, over) = (m.clone(), p.clone(), replaced.clone());
    let act_q = q.clone();
    let app2 = app.clone();
    let me2 = me.clone();
    #[cfg(test)]
    let inject_fault = cache_key.as_deref().is_some_and(listcache::test_should_fail);
    let out = crate::lockstat::spawn_blocking(move || {
        let _until_done = (place, turn);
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
        // Card 693: the storage total looks at every file and only shows a number: no store lock.
        if m == "GET" && p.len() == 1 && p[0] == "usage" {
            let _one = listcache::storage_turn(&app2.store.root);
            return app2.store.storage(&by);
        }
        // The Bin page: its bins (server folders may be slow shares) are listed before the store
        // lock, with a time limit per share, so a hung share never holds up everyone's files.
        if m == "GET"
            && p.len() == 1
            && p[0] == "bin"
            && let Some(listing) = app2.store.bin_page_listing(&by)
        {
            let _g = app2.lock.lock().unwrap_or_else(|e| e.into_inner());
            return app2.store.bin_page(&q, &by, listing);
        }
        // The Delete forever / Empty Bin confirm's count and size (card 148 step 1): picked under
        // the store lock, measured after it.
        if p.len() == 2 && p[0] == "bin" && p[1] == "summary" && (m == "GET" || m == "POST") {
            let listing = app2.store.bin_page_listing(&by).ok_or_else(|| store::Bad::new(400, "which bin?"))?;
            let pick = {
                let _g = app2.lock.lock().unwrap_or_else(|e| e.into_inner());
                app2.store.bin_summary_pick(&q, &by, &body, listing)?
            };
            return Ok(Reply::Json(app2.store.bin_summary_size(pick), 200));
        }
        let _g = app2.lock.lock().unwrap_or_else(|e| e.into_inner());
        let r = app2.store.route_ahead((&m, &p, &q), &by, if_match.as_deref(), &body, ahead.as_ref());
        // Card 682: before anybody else can look at the file, so its open room says what really happened to it.
        if let (Some(id), Ok(Reply::Json(v, 200))) = (&over, &r) {
            use live::replaced::How;
            let uploaded = if_match.as_deref().is_some_and(|m| m.trim() == "*");
            let how = if restored {
                How::Restored
            } else if uploaded {
                How::Uploaded
            } else {
                How::Saved
            };
            app2.rooms.replacements.note(id, v["version"].as_str().unwrap_or_default(), how);
        }
        drop(_g);
        // Card 318: a "being moved" refusal names what moves only to someone who may see it.
        r.map_err(|b| place::worded_for_user(&app2.store, app2.auth, me2.as_ref(), b))
    })
    .await;
    match out {
        Ok(mut r) => {
            if let (Ok(Reply::Json(v, 200)), "GET", [files, uploads]) = (&mut r, m2.as_str(), p2.as_slice())
                && files == "files"
                && uploads == "uploads"
            {
                v["busy"] = json!(app.bodies.full());
            }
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
                    (Ok(Reply::Json(v, 201)), "PUT", [_, u, _]) | (Ok(Reply::Json(v, 201)), "POST", [_, u]) if u == "uploads" => {
                        v.get("id").and_then(Value::as_str).map(str::to_string)
                    }
                    _ => None,
                };
                // Activity (Details): what was done, by whom.
                if let (Ok(Reply::Json(v, 200 | 201)), true) = (&r, p2.first().is_some_and(|f| f == "files")) {
                    let ev: Option<(String, &str, String)> = match (m2.as_str(), p2.as_slice()) {
                        ("PUT", [_, id]) => Some((id.clone(), "edited", String::new())),
                        ("POST", [_]) => v.get("id").and_then(Value::as_str).map(|i| (i.to_string(), "created", String::new())),
                        ("PUT", [_, u, _]) | ("POST", [_, u]) if u == "uploads" => {
                            v.get("id").and_then(Value::as_str).map(|i| (i.to_string(), "created", String::new()))
                        }
                        ("POST", [_, _, c]) if c == "copy" => {
                            v.get("id").and_then(Value::as_str).map(|i| (i.to_string(), "created", "a copy".to_string()))
                        }
                        ("POST", [_, _, c]) if c == "docx" => {
                            v.get("id").and_then(Value::as_str).map(|i| (i.to_string(), "created", "a .docx copy".to_string()))
                        }
                        ("POST", [_, id, c]) if c == "rename" => Some((id.clone(), "renamed", act_q.get("name").cloned().unwrap_or_default())),
                        ("POST", [_, id, c]) if c == "move" => Some((id.clone(), "moved", act_q.get("folder").cloned().unwrap_or_default())),
                        ("POST", [_, id, _, v, c]) if c == "restore" => Some((id.clone(), "restored", v.clone())),
                        ("DELETE", [_, id]) => Some((id.clone(), "trashed", String::new())),
                        _ => None,
                    };
                    if let Some((fid, kind, detail)) = ev {
                        let who = me.username.clone();
                        // Card 701: an answer given a second time (`once`) made nothing new; the first
                        // may have been cut off before it was noted, or not.
                        let again = kind == "created" && act_q.contains_key("once");
                        blocking(&app, move |a| {
                            if !(again && activity::has(&a.store, &fid, kind)) {
                                activity::note(&a.store, &fid, &who, kind, &detail);
                            }
                        })
                        .await;
                    }
                }
                if let Some(id) = made {
                    let who = me.username.clone();
                    // Card 701: an answer that may be given a second time (`once`): what was noted since
                    // the first (a colleague's save, "Allow") stays.
                    let again = m2 == "POST" && p2.len() <= 2 && act_q.contains_key("once");
                    if from_outside {
                        let (u, id) = (me.clone(), id.clone());
                        blocking(&app, move |a| match again && spaces::external_chosen(&a.store, &u, &id).is_some() {
                            true => Ok(()),
                            false => spaces::set_external(&a.store, &u, &id, false),
                        })
                        .await;
                    }
                    blocking(&app, move |a| match again && spaces::last_change(&a.store, &id).is_some() {
                        true => Ok(()),
                        false => spaces::note_changed(&a.store, &id, &who),
                    })
                    .await;
                }
            }
            // When it was last saved and by whom (card 640), after the change was noted above.
            let asked_file = match (&r, m2.as_str(), p2.as_slice()) {
                (Ok(Reply::File { .. }), "GET", [f, id]) if f == "files" => Some(id.clone()),
                _ => None,
            };
            let last_save = match (&r, asked_file) {
                (Ok(Reply::File { modified, .. }), Some(id)) => {
                    let (a2, u, at) = (app.clone(), me.clone(), *modified);
                    crate::lockstat::spawn_blocking(move || lastsave::facts(&a2, u.as_ref(), &id, at)).await.ok()
                }
                _ => None,
            };
            let saved_file = match (&r, m2.as_str(), p2.as_slice()) {
                (Ok(Reply::Json(_, 200)), "PUT", [f, id]) if f == "files" => Some(id.clone()),
                (Ok(Reply::Json(v, 200 | 201)), "POST", [f] | [f, _, _]) if f == "files" && p2.get(2).is_none_or(|w| w == "docx") => {
                    v.get("id").and_then(Value::as_str).map(str::to_string)
                }
                _ => None,
            };
            if let (Some(id), Ok(Reply::Json(v, _))) = (saved_file, &mut r) {
                // The save is done: its answer goes out whatever becomes of the facts.
                let (a2, u) = (app.clone(), me.clone());
                if let Ok(Some(facts)) = crate::lockstat::spawn_blocking(move || lastsave::after_save(&a2, u.as_ref(), &id)).await {
                    v["last_save"] = facts;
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
            let mut answer = reply(r);
            if let Some(facts) = last_save
                && answer.status() == 200
                && let Ok(text) = header::HeaderValue::from_str(&respond::ascii(&facts.to_string()))
            {
                answer.headers_mut().insert("X-Last-Save", text);
            }
            answer
        }
        Err(_) => error(500, "server error"),
    }
}

/// Every route, behind the checks in guard.rs (cross-site requests, host names, how many at
/// once, safety headers). Bodies are read and limited by handle() itself.
fn router(app: Shared) -> Router {
    Router::new()
        .route("/api/live", axum::routing::get(live::ws))
        .route("/api/folders/live", axum::routing::get(folderlive::ws))
        .route("/api/here", axum::routing::get(here::ws))
        .fallback(handle)
        .with_state(app)
        .layer(axum::extract::DefaultBodyLimit::disable())
        .layer(axum::middleware::from_fn(guard::middleware))
        .layer(compress::layer())
}

fn main() {
    // A child that reads one picture for the photo index (photos/decode.rs), before anything
    // else starts: no async runtime, no threads, its own limits.
    let word = std::env::args().nth(1);
    match word.as_deref() {
        Some("photo-worker") => photos::decode::child_main(),
        Some("photos-decisions") => start::photos_decisions(),
        Some("way-in") => start::way_in(),
        // `serve` answers `healthcheck` itself.
        None | Some("healthcheck") => start::serve(),
        // Card 695: anything else used to start a second server on the live one's files.
        Some(word) => start::help(word),
    }
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;

#[cfg(test)]
mod change_answers_tests;
#[cfg(test)]
mod kanbanbin_route_tests;
#[cfg(test)]
mod kanbanfields_route_tests;
#[cfg(test)]
mod notes_bin_items_tests;
#[cfg(test)]
mod notes_copy_tests;
#[cfg(test)]
mod notes_gap_tests;
#[cfg(test)]
mod notes_purge_tests;
#[cfg(test)]
mod notes_tests;
#[cfg(test)]
mod nothing_lost_tests;
#[cfg(test)]
mod page_account_tests;
#[cfg(test)]
mod signin_unread_tests;
#[cfg(test)]
#[path = "storage_watch_tests.rs"]
mod storage_watch_tests;
#[cfg(test)]
mod words_kept_tests;

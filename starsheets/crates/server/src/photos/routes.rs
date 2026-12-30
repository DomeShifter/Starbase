//! Photos over HTTP (docs/photos-api.md):
//!
//! - `GET /api/photos?all=1` (instead of folder): every picture I may see, anywhere (everything.rs).
//! - `GET /api/photos?folder=PATH` (or `folder_id=ID`; `sub=1` with every folder inside;
//!   `sort=taken|name|modified`, `desc=1`): the pictures in a folder, with their EXIF date.
//! - `GET /api/photos/thumb/ID/SIZE` (SIZE 256 or 1024, `?v=` the picture's `v`): a thumbnail.
//! - `POST /api/photos/enable?folder=PATH` (or `folder_id`): turns Photos on for a folder and
//!   everything in it (anyone who may edit the folder). Until then nothing in it is indexed.
//! - `POST /api/photos/disable?folder=PATH`: turns it off and forgets the folder's pictures and
//!   thumbnails (the folder's owner, or the server's).
//! - `GET /api/photos/duplicates?folder=PATH` (or `folder_id`): groups of pictures anywhere in the
//!   folder with exactly the same content (the index's content hash), each with its pictures as in
//!   the listing; only groups of two or more, biggest waste first. No near-duplicate matching yet:
//!   the index keeps no perceptual hash.
//! - `GET /api/photos/status`: the index's state (the server's owner only).
//! - `POST /api/photos/scan` / `GET /api/photos/scan`: "Scan now" and how it is getting on (scan_now.rs).
//!
//! Who may: a folder's pictures, anyone who may view the folder; a thumbnail, anyone who may
//! view the file (the same checks as a download, sharing.rs). Where a picture was taken (GPS)
//! only for people who may edit the folder through their own account or a share naming them,
//! never through a link. Paths come from the store's own index and are never reached through a
//! symbolic link.
//!
//! Thumbnails are kept by the browser (`private, max-age=31536000, immutable`) only when asked
//! for with `?v=` equal to the picture's content tag: the address then names exactly these bytes,
//! so a changed picture gets a new address and never shows an old thumbnail. `private` keeps them
//! out of shared caches. Without `v`, `private, no-cache` with an ETag. A grid scrolling back and
//! forth then costs nothing, where `no-store` would fetch (and check access for) every thumbnail
//! again each time; someone whose access is taken away keeps only what their browser already
//! showed them, and gets nothing new.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Response, header};
use serde_json::{Value, json};

use super::index::State;
use super::{decode, media_of, service};
use crate::{Shared, auth, blocking, error, send_json, sharing, store};

/// How long a thumbnail request waits for its picture to be read before answering 202.
const WAIT: Duration = Duration::from_secs(3);

/// `Some(answer)` for `/api/photos…`, `None` for anything else. The ONE place that tells the
/// owner why Photos isn't set up (card 508): every "isn't set up" 503 of every Photos route goes
/// through here, and only the owner's gets the cache-folder words (see `not_set_up_told`).
pub async fn route(
    app: &Shared,
    m: &str,
    p: &[String],
    q: &HashMap<String, String>,
    me: Option<auth::User>,
    headers: &HeaderMap,
    body: &[u8],
) -> Option<Response<Body>> {
    let owner = super::is_owner(app.auth, me.as_ref());
    let resp = route_inner(app, m, p, q, me, headers, body).await?;
    let ready = super::getting_ready(&app.store);
    if resp.status().as_u16() != 503 || !owner && ready.is_none() {
        return Some(resp);
    }
    let (parts, b) = resp.into_parts();
    let Ok(bytes) = axum::body::to_bytes(b, 1 << 16).await else { return Some(error(503, super::not_set_up())) };
    let short = super::not_set_up();
    let told = ready.map_or_else(|| super::not_set_up_told(&app.store, true), String::from);
    if told != short && String::from_utf8_lossy(&bytes).contains(short) {
        return Some(error(503, &told));
    }
    Some(Response::from_parts(parts, Body::from(bytes)))
}

async fn route_inner(
    app: &Shared,
    m: &str,
    p: &[String],
    q: &HashMap<String, String>,
    me: Option<auth::User>,
    headers: &HeaderMap,
    body: &[u8],
) -> Option<Response<Body>> {
    if p.first().map(String::as_str) != Some("photos") {
        return None;
    }
    if p.len() >= 2 && (p[1] == "albums" || p[1] == "places" || p[1] == "events" || p[1] == "tiles") {
        return Some(super::albums::route(app, m, p, q, me, body).await);
    }
    if p.len() >= 2 && p[1] == "map" {
        // The detailed world map (card 45, maproute.rs).
        return Some(super::maproute::route(app, m, p, q, me, body).await);
    }
    if m == "GET" && p.len() == 5 && p[1] == "people" && p[2] == "face" {
        return Some(super::people::face_image(app, me, &p[3], p[4].clone(), q.get("v").map(String::as_str)).await);
    }
    // A picture shared with me in an album (`?album=OWNER/ID`): the album pass, only for people
    // with no Drive access of their own (shared_albums.rs).
    if m == "GET"
        && p.len() == 3
        && (p[1] == "faces" || p[1] == "info")
        && let Some(album) = q.get("album")
        && let Some(r) = super::shared_albums::details(app, me.clone(), album.clone(), p[2].clone(), p[1] == "faces").await
    {
        return Some(r);
    }
    if p.len() == 2 && p[1] == "shared" {
        // Everything shared with me, for Photos' Shared with me page (card 316, shared_page.rs).
        if m != "GET" {
            return Some(error(405, "use GET"));
        }
        return Some(super::shared_page::route(app, q, me).await);
    }
    if p.len() >= 2 && (p[1] == "people" || p[1] == "faces") {
        return Some(super::people::route(app, m, p, q, me, body).await);
    }
    if m == "GET" && p.len() == 2 && p[1] == "background" {
        return Some(super::progress::route(app, me).await);
    }
    if p.len() >= 2 && p[1] == "tags" {
        return Some(super::tags_api::route(app, m, p, me, body).await);
    }
    if p.len() == 2 && p[1] == "have" {
        // Card 193 slice 2: which of these hashes are already my pictures (have.rs).
        if m != "POST" {
            return Some(error(405, "use POST"));
        }
        return Some(super::have::route(app, me, body).await);
    }
    if p.len() == 3 && p[1] == "edits" {
        return Some(super::edits::route(app, m, p[2].clone(), me, headers, body).await);
    }
    if p.len() == 3 && p[1] == "info" {
        return Some(super::info::route(app, m, p[2].clone(), q.get("album").cloned(), me, headers, body).await);
    }
    if p.len() == 3 && p[1] == "rotate" {
        return Some(super::edits::rotate(app, m, p[2].clone(), me, body).await);
    }
    if p.len() == 3 && p[1] == "export" {
        return Some(super::export::route(app, m, p[2].clone(), me, body).await);
    }
    if p.len() == 2 && p[1] == "scan" {
        return Some(super::scan_now::route(app, m, me).await);
    }
    if p.len() == 3 && p[1] == "duplicates" && matches!(p[2].as_str(), "keepall" | "unkeepall" | "keepmany" | "undomany") {
        // Exact copies: Keep all and Clear many (card 302 part B).
        return Some(super::dups_keep::route(app, m, &p[2], me, body).await);
    }
    if p.len() == 3 && p[1] == "duplicates" && (p[2] == "keep" || p[2] == "undo" || p[2] == "preview") {
        // Duplicates > Keep adds the best details to the kept copy (card 260 slice 2).
        return Some(super::keep_merge::route(app, m, &p[2], me, body).await);
    }
    if p.len() >= 2 && p[1] == "lookalikes" {
        // Photos > Duplicates > Look-alikes (lookalike_route.rs, card #199).
        return Some(super::lookalike_route::route(app, m, p, q, me, body).await);
    }
    let post = p.len() == 2 && (p[1] == "enable" || p[1] == "disable");
    if (m != "GET" && !post) || (m != "POST" && post) {
        return Some(error(405, if post { "use POST" } else { "use GET" }));
    }
    Some(match p.len() {
        1 => list(app, q, me).await,
        2 if post => switch(app, q, me, p[1] == "enable").await,
        2 if p[1] == "status" => status(app, me).await,
        2 if p[1] == "duplicates" => duplicates(app, q, me).await,
        4 if p[1] == "thumb" => thumb(app, me, p[2].clone(), &p[3], q, headers).await,
        _ => error(404, "not found"),
    })
}

/// A folder asked for by `folder` (path) or `folder_id`, checked: (path, my role there, whether
/// that role comes from my own space or a share naming me rather than a link).
pub(super) fn folder_of(a: &crate::App, acc: &sharing::Access, q: &HashMap<String, String>) -> Result<(String, sharing::Role, bool), Response<Body>> {
    let folder = match (q.get("folder_id"), q.get("folder")) {
        // Card 356 S1b: an id I can't see answers exactly like a made-up one (the one folder check).
        (Some(id), _) => acc.folder_for(sharing::FolderBy::Id(id), sharing::Role::View).map_err(|sharing::NotFound(why)| error(404, why))?.path,
        (None, None) => acc
            .photo_root(&a.store)
            .and_then(|roots| roots.iter().find_map(|r| if let crate::mounts::Root::Available(root) = r { Some(root.clone()) } else { None }))
            .unwrap_or_default(),
        (None, Some(f)) => store::rel(Some(f)).map_err(|b| error(b.code, &b.msg))?,
    };
    let role = acc.folder_role(&folder);
    if role < sharing::Role::View || !acc.photo_allowed(&a.store, &folder) {
        return Err(error(403, "You don't have access to that."));
    }
    if !a.store.no_links(&folder) || !std::fs::symlink_metadata(a.store.full(&folder)).is_ok_and(|m| m.is_dir()) {
        return Err(error(404, "no such folder"));
    }
    Ok((folder.clone(), role, acc.folder_listed(&folder)))
}

/// POST /api/photos/enable or /disable.
async fn switch(app: &Shared, q: &HashMap<String, String>, me: Option<auth::User>, on: bool) -> Response<Body> {
    let q = q.clone();
    let who = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let checked = blocking(app, move |a| -> Result<String, Response<Body>> {
        let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
        let (folder, role, _) = folder_of(a, &acc, &q)?;
        // Card 585: a shared drive has no switch of its own, it is on for its members.
        if acc.in_drive(&folder) {
            return Err(error(403, "Photos is always on in a shared drive."));
        }
        if on && role < sharing::Role::Edit {
            return Err(error(403, "Only people who can edit this folder can turn on Photos for it."));
        }
        if !on && role < sharing::Role::Owner {
            return Err(error(403, "Only the folder's owner can turn off Photos for it."));
        }
        Ok(folder)
    })
    .await
    .unwrap_or_else(|| Err(error(500, "server error")));
    let folder = match checked {
        Ok(f) => f,
        Err(r) => return r,
    };
    let a = app.clone();
    let f2 = folder.clone();
    let r = off(move || {
        let svc = service(&a.store).ok_or_else(|| super::not_set_up().to_string())?;
        if on { svc.enable(&f2, &who).map(|()| true) } else { svc.disable(&f2) }
    })
    .await
    .unwrap_or_else(|| Err("server error".into()));
    match r {
        Ok(still) => send_json(&json!({ "folder": folder, "enabled": still }), 200),
        Err(e) => error(500, &e),
    }
}

/// Runs blocking work (the index, the disk) off the async threads, without the store lock.
pub(super) async fn off<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    crate::lockstat::spawn_blocking(f).await.ok()
}

/// The first 16 hex digits of a content hash: the `v` of a picture.
pub fn tag(hash: &str) -> &str {
    &hash[..hash.len().min(16)]
}

async fn status(app: &Shared, me: Option<auth::User>) -> Response<Body> {
    if app.auth && !me.as_ref().is_some_and(|u| u.owner) {
        return error(403, "Only the server's owner can see this.");
    }
    let a = app.clone();
    let shown = move || {
        let mut v = service(&a.store)?.status();
        // Card 407 (D7): the owner reads no folder of a shared drive they are not in.
        let view = crate::driveview::DriveView::of(&a.store, me.as_ref().map_or("", |u| u.username.as_str()));
        if let Some(folders) = v["folders"].as_array_mut() {
            folders.retain(|f| !f.as_str().is_some_and(|f| view.hides(f)));
        }
        // "inotify, with rescans for some folders (<error with the folder's path>)"
        let short = v["watching"].as_str().filter(|w| view.named_in(w)).and_then(|w| w.split(" (").next()).map(str::to_string);
        if let Some(short) = short {
            v["watching"] = json!(short);
        }
        Some(v)
    };
    match off(shown).await.flatten() {
        Some(v) => send_json(&v, 200),
        None => error(503, &super::admin_unavailable_for(&app.store)),
    }
}

/// A folder checked for a listing: its path, the store's ids of the files in it (path → id), my
/// role there, whether that role is mine by name (not through a link), whether I was given it to
/// view, whether that came from a share (not a server folder), who chose all of My files, and the
/// top folder of the shared drive it lies in (card 585).
type Checked = (String, HashMap<String, String>, sharing::Role, bool, bool, bool, Option<String>, Option<String>);

async fn list(app: &Shared, q: &HashMap<String, String>, me: Option<auth::User>) -> Response<Body> {
    let deep = q.get("sub").is_some_and(|v| v == "1" || v == "true");
    let sort = q.get("sort").cloned().unwrap_or_else(|| "taken".into());
    let desc = q.get("desc").is_some_and(|v| v == "1" || v == "true");
    if !["taken", "name", "modified"].contains(&sort.as_str()) {
        return error(400, "sort is taken, name or modified");
    }
    if q.contains_key("shared") {
        return super::shared_all::route(app, q, &sort, desc, me).await;
    }
    if q.get("all").is_some_and(|v| v == "1" || v == "true") {
        // Card 312 P3: the timeline asks its months first, then each month as it scrolls into view.
        let tz = q.get("tz").and_then(|t| t.parse::<i64>().ok()).unwrap_or(0).clamp(-14 * 3600, 14 * 3600);
        // Card 312 P3.4: Favourites and a typed search narrow the same kept list on the server.
        let filt = super::library::Filter { fav: q.get("fav").is_some_and(|v| v == "1" || v == "true"), q: q.get("q").cloned().unwrap_or_default() };
        if q.get("months").is_some_and(|v| v == "1" || v == "true") {
            return super::everything::months_all(app, tz, filt, me).await;
        }
        if q.get("ids").is_some_and(|v| v == "1" || v == "true") {
            return super::everything::ids_all(app, filt, me).await;
        }
        if let Some(m) = q.get("month") {
            return super::everything::month_all(app, (&sort, desc, m.clone(), tz), filt, me).await;
        }
        let since = q.get("since").cloned();
        return super::everything::list_all(app, (&sort, desc, since), filt, me).await;
    }
    if q.get("counts").is_some_and(|v| v == "1" || v == "true") {
        return super::library::counts(app, me).await;
    }
    let stars = stars_of(app, me.as_ref()).await;
    let q2 = q.clone();
    // Who may see the folder, and the store's ids of the files in it (under the store lock).
    let checked = blocking(app, move |a| -> Result<Checked, Response<Body>> {
        super::give_mount_ids(&a.store);
        let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
        let (folder, role, named) = folder_of(a, &acc, &q2)?;
        let inside = |p: &str| {
            let parent = store::parent_of(p);
            parent == folder || (deep && (folder.is_empty() || parent.starts_with(&format!("{folder}/"))))
        };
        let ids = acc.file_paths.iter().filter(|(_, p)| inside(p)).map(|(id, p)| (p.clone(), id.clone())).collect();
        // A server folder given to me as "Can view" shows its pictures without asking (card 116).
        // Same for a folder another account shared with me by name (card 292): the owner never
        // turned Photos on for it, and I can't, so it read as an empty folder.
        let given_view = acc.view_only(&folder) || (named && role == sharing::Role::View);
        // A share's switch, not a server one (card 292): the owner's library leaves it out.
        let by_share = given_view && !acc.view_only(&folder);
        // My files under "all of My files" (Settings > Folders) is chosen already: no asking (card 170).
        let chosen = me.as_ref().filter(|u| crate::mounts::photos_whole_space(&a.store, u, &folder)).map(|u| u.username.clone());
        let drive = acc.in_drive(&folder).then(|| store::space_of(&folder).to_string());
        Ok((folder, ids, role, named, given_view, by_share, chosen, drive))
    })
    .await
    .unwrap_or_else(|| Err(error(500, "server error")));
    let (folder, ids, role, named, given_view, by_share, chosen, drive) = match checked {
        Ok(c) => c,
        Err(r) => return r,
    };
    let a = app.clone();
    let f2 = folder.clone();
    let in_drive = drive.is_some();
    let got = off(move || {
        let svc = service(&a.store)?;
        // Card 585: a shared drive is switched on when the first member opens it, always as a
        // whole. Its Manager's role is Owner, but the drive is nobody's own: no "Turn on" there.
        let opened = drive.as_deref().filter(|top| !svc.covers(top));
        if let Some(top) = opened {
            svc.open_drive(top).ok()?;
        }
        // The owner's own view of a folder she shared is as without the share (card 292): a
        // switch made only for the share is not hers, and her own choice takes it over.
        let owner = role >= sharing::Role::Owner && drive.is_none();
        let covered = |svc: &super::Photos| if owner { svc.covers_own(&f2) } else { svc.covers(&f2) };
        if !covered(&svc) && given_view {
            // Previews only: the pictures themselves don't change, so a viewer needn't ask.
            svc.enable(&f2, if by_share { super::index::SHARE_ON } else { "server" }).ok()?;
        }
        if !covered(&svc)
            && let Some(by) = chosen.as_deref()
        {
            svc.enable(&f2, by).ok()?;
        }
        if !svc.covers(&f2) || (owner && !svc.covers_own(&f2)) {
            return Some((false, Vec::new(), 0, false));
        }
        // Rescanned by the scanner thread; one folder is waited for (briefly), a whole tree not.
        if let Some(ticket) = svc.look_at(&f2, deep)
            && !deep
        {
            svc.wait_scan(ticket, Duration::from_millis(1500));
        }
        // Asked before the rows are read, so a scan that ends in between only means one more look.
        let (first, scanning) = drive.as_deref().map_or((false, false), |top| (svc.first_look(top), svc.scan_waits()));
        let (queued, working) = svc.queued();
        let mut rows = svc.rows(&f2, deep);
        // Card 585: a drive being looked through for the first time (or, after a restart, one with
        // no pictures yet while a scan runs) says so: "no pictures" is not known yet, and the page
        // asks again only while something waits. The request that switched it on read the file list
        // before the scan gave new files their ids, so it always asks for one more look.
        let reading = opened.is_some() || first || (scanning && rows.is_empty());
        // Videos' length and shoot date: kept in the index once read from the file's header.
        rows.iter_mut().for_each(|r| svc.video_fields(r));
        Some((true, rows, (queued + working).max(usize::from(reading)), reading))
    })
    .await
    .flatten();
    let Some((enabled, rows, waiting, reading)) = got else { return error(503, super::not_set_up()) };
    // Where pictures were taken: for people who may edit, through their account (not a link).
    let places = role >= sharing::Role::Edit && named;
    let mut items: Vec<(String, Value)> = rows
        .into_iter()
        .filter_map(|r| {
            let id = ids.get(&r.path)?;
            let v = photo_json(&r, id, places);
            Some((sort_key(&sort, &r), v))
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    if desc {
        items.reverse();
    }
    let mut photos: Vec<Value> = items.into_iter().map(|(_, v)| v).collect();
    mark_stars(&mut photos, &stars);
    let photos = super::tags_api::attach(app, photos).await;
    let photos = stack_raw_pairs(photos);
    send_json(
        &json!({
            "folder": folder, "sub": deep, "role": role.name(), "enabled": enabled,
            "can_enable": role >= sharing::Role::Edit && !in_drive, "can_disable": role >= sharing::Role::Owner && !in_drive,
            "photos": photos, "waiting": waiting, "reading": reading, "repaired": super::repair_note(&app.store),
        }),
        200,
    )
}

/// What a listing sorts a picture by (`taken`, `name` or `modified`), then its path.
pub(super) fn sort_key(sort: &str, r: &super::index::Row) -> String {
    let modified = r.mtime_ns.div_euclid(1_000_000_000);
    let key = match sort {
        "name" => r.name.to_lowercase(),
        "modified" => format!("{modified:020}"),
        _ => r.meta.taken.clone().map(|t| t.chars().take(19).collect()).unwrap_or_else(|| iso(modified)),
    };
    format!("{key}\u{0}{}", r.path)
}

/// Stacks a camera RAW file with the JPEG of the same base name in the same folder
/// (IMG_0001.CR2 + IMG_0001.JPG): the RAW leaves the list and rides on the JPEG as `stack`
/// (id, name, size, media, v, state). A RAW with no JPEG beside it stays a picture of its own, and
/// so does one reached through a shared album: its folder isn't told, so "beside it" isn't known.
pub(super) fn stack_raw_pairs(photos: Vec<Value>) -> Vec<Value> {
    let key = |p: &Value| {
        let name = p["name"].as_str().unwrap_or("");
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s).to_lowercase();
        (p["folder"].as_str().unwrap_or("").to_string(), stem)
    };
    let mut jpegs: HashMap<(String, String), usize> = HashMap::new();
    for (i, p) in photos.iter().enumerate() {
        if p["media"] == "image/jpeg" && p["album"].is_null() {
            jpegs.entry(key(p)).or_insert(i);
        }
    }
    let mut stacks: HashMap<usize, Vec<Value>> = HashMap::new();
    let mut hidden = HashSet::new();
    for (i, p) in photos.iter().enumerate() {
        if p["media"] != "image/x-raw" || !p["album"].is_null() {
            continue;
        }
        if let Some(&j) = jpegs.get(&key(p)) {
            let file = json!({ "id": p["id"], "name": p["name"], "size": p["size"], "media": p["media"], "v": p["v"], "state": p["state"] });
            stacks.entry(j).or_default().push(file);
            hidden.insert(i);
        }
    }
    photos
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !hidden.contains(i))
        .map(|(i, mut p)| {
            if let Some(s) = stacks.remove(&i) {
                p["stack"] = Value::Array(s);
            }
            p
        })
        .collect()
}

/// GET /api/photos/duplicates: pictures with the same content hash, in groups.
/// Groups per page in Duplicates (card 218): the screen asks for the next page with `offset`.
pub(super) const PAGE: usize = 100;

/// The page `offset..offset+PAGE` asked for (`offset` = groups the server already sent).
pub(super) fn page_of(q: &HashMap<String, String>) -> usize {
    q.get("offset").and_then(|o| o.parse().ok()).unwrap_or(0)
}

/// The whole library as I may see it in Photos (card 218): every picture in a folder I may view,
/// that Photos allows me and that is mine, shared with me by name, or (the owner) anyone's. A
/// folder only reachable through a link is never in it. Each folder is checked once, not once per
/// picture, so a library of ~18,000 pictures costs one pass.
#[derive(Default)]
// pub(crate) for card 303 S2's drives_moves_tests (drive pictures never join it).
pub(crate) struct Library {
    /// Path -> file id, for every picture I may see.
    pub ids: HashMap<String, String>,
    /// Ids I may bin (Edit in their folder); the same ones may show their place (GPS).
    pub bin: HashSet<String>,
    /// Folder -> as the Drive shows it to me.
    pub shown: HashMap<String, String>,
    /// Whether I have any Photos folder at all.
    pub has_root: bool,
}

pub(crate) fn library(a: &crate::App, acc: &sharing::Access) -> Library {
    let mut lib = Library::default();
    let mut seen: HashMap<String, Option<bool>> = HashMap::new();
    for (id, p) in &acc.file_paths {
        // Card 303 S2 (I10, Q3): drive pictures are in no one's library (duplicates included).
        if acc.in_drive(p) {
            continue;
        }
        let parent = store::parent_of(p);
        let ok = *seen.entry(parent.clone()).or_insert_with(|| {
            let role = acc.folder_role(&parent);
            (role >= sharing::Role::View && acc.folder_listed(&parent) && acc.photo_allowed(&a.store, &parent)).then_some(role >= sharing::Role::Edit)
        });
        let Some(edit) = ok else { continue };
        lib.ids.insert(p.clone(), id.clone());
        if edit {
            lib.bin.insert(id.clone());
        }
    }
    lib.shown = seen.into_iter().filter(|(_, ok)| ok.is_some()).map(|(f, _)| (acc.shown_folder(&f), f)).map(|(s, f)| (f, s)).collect();
    lib.has_root = acc.admin() || acc.photo_root(&a.store).is_some_and(|r| r.iter().any(|r| matches!(r, crate::mounts::Root::Available(_))));
    lib
}

/// The index rows Photos is on for (each folder checked once), with the services' switch list.
pub(super) fn library_rows(svc: &super::Photos) -> Vec<super::index::Row> {
    let mut on: HashMap<String, bool> = HashMap::new();
    // Pictures switched on only for a share stay out of everyone's library (card 292), as in All photos.
    let share_only = svc.share_only();
    svc.rows("", true).into_iter().filter(|r| *on.entry(r.folder.clone()).or_insert_with(|| svc.covers(&r.folder) && !share_only(&r.path))).collect()
}

/// GET /api/photos/duplicates: groups of pictures with exactly the same content across my whole
/// library (card 218; a `folder` sent by an older app is ignored), biggest waste first, PAGE groups
/// from `offset`. Each copy says its folder (as the Drive shows it to me) and whether I may bin it.
async fn duplicates(app: &Shared, q: &HashMap<String, String>, me: Option<auth::User>) -> Response<Body> {
    let offset = page_of(q);
    let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let Some((lib, protect)) = blocking(app, move |a| {
        super::give_mount_ids(&a.store);
        let counts = super::visible::Visible::counts(a);
        let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
        // Starred and album copies stay on every Keep (lead decision until card 267): the list says so.
        // Card 345 S4: only the pictures All photos counts (visible.rs).
        (super::visible::Visible::library_listing(a, &acc, &me, counts), super::dups_keep::Protect::load(a, me.as_ref()))
    })
    .await
    else {
        return error(500, "server error");
    };
    let a = app.clone();
    let me_name = user.clone();
    let h_off = q.get("hidden_offset").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let (ids, who) = (lib.ids.clone(), me_name.clone());
    // Card 341 (P2-4): a page costs the page. Light columns pick and order the groups; only the
    // groups shown build full rows. Reading never writes: keep-all marks of groups no picture
    // has now are kept (card 332 S4) and hide nothing.
    let Some(read) = off(move || {
        service(&a.store).map(|svc| {
            let share_only = svc.share_only();
            svc.with_db(|ix| {
                let kept = super::dups_keep::kept_all(ix, &user)?;
                let l = super::dups_page::list(ix, |folder, path| svc.covers(folder) && !share_only(path), &ids, &kept, &who, (offset, h_off))?;
                let any = ix.any_row(|path| ids.contains_key(path), |folder, path| svc.covers(folder) && !share_only(path))?;
                Ok::<_, rusqlite::Error>((l, any, super::decisions_ix::restoring(ix)))
            })
        })
    })
    .await
    .flatten() else {
        return error(503, super::not_set_up());
    };
    // Card 331 B11: a database error is a 503, never an empty "kept" list that shows every group.
    let (listing, any, restoring) = match read {
        Ok(x) => x,
        Err(e) => {
            eprintln!("duplicates: database read failed: {e}");
            return error(503, "Couldn't read the duplicates. Try again.");
        }
    };
    let enabled = lib.has_root || any;
    let (wasted, total) = (listing.wasted, listing.total);
    // Card 368 S4a-5: whether each copy's date is only its saved date, read off the async threads.
    let rows = listing.groups.iter().chain(&listing.hidden).flat_map(|g| g.rows.iter().cloned()).collect();
    let own = super::real_taken::saved_only_all(app, rows).await;
    // Card 319 S9 (rule 15): each group's v3 answer and stamp, remembered per list page.
    let snaps = std::cell::RefCell::new(HashMap::new());
    let snap_owner = super::dups_keep::exact_owner(&super::lookalike_keep::owner(&app.store.root, &me_name), offset, h_off);
    let json_of = |g: &super::dups_page::Group| {
        let (w, h, v, why) = (g.wasted, g.hash.clone(), g.rows.iter().collect::<Vec<&super::index::Row>>(), g.why.clone());
        let cols: Vec<super::dups_keep::ExactCol> = v
            .iter()
            .map(|r| {
                let theirs = super::dups_keep::theirs(&me_name, &r.path).is_some();
                let id = lib.ids[&r.path].clone();
                let (may_edit, marked) = (lib.bin.contains(&id), protect.why(&id).is_some());
                super::dups_keep::ExactCol { row: r, can_bin: may_edit && !theirs, id, theirs, may_edit, marked }
            })
            .collect();
        let (v3, snap) = super::dups_keep::exact_v3(&app.store, tag(&h), &cols, &own);
        let stamp = super::lookalike_keep::stamp(&snap_owner, &snap);
        snaps.borrow_mut().insert(stamp.clone(), snap);
        let photos: Vec<Value> = v
            .into_iter()
            .zip(why)
            .zip(v3)
            .enumerate()
            .map(|(i, ((r, why), v3))| {
                let id = &lib.ids[&r.path];
                let can_bin = lib.bin.contains(id);
                let mut j = photo_json(r, id, can_bin);
                // Keep and Clear many bin only my own copies (my own space), never another
                // person's, even with Edit rights (data review 7 Dec + 4).
                let mine = super::dups_keep::theirs(&me_name, &r.path).is_none();
                j["can_bin"] = json!(can_bin && mine);
                // The folder only as the Drive shows it to me: never another person's own path.
                let shown = lib.shown.get(&r.folder).cloned().unwrap_or_default();
                j["folder"] = json!(shown);
                j["where"] = json!(shown);
                j["best"] = json!(i == 0);
                j["reason"] = json!(why);
                // Why a copy stays unticked (the same words as Look-alikes; Keep and Clear many leave
                // it too): starred, in an album, edited, rated, or a sidecar that can't be read.
                let held = (i > 0 && can_bin && mine).then(|| super::dups_keep::sidecar_hold(&app.store, &r.path)).flatten();
                let why_not = (i > 0).then(|| {
                    let theirs = super::dups_keep::theirs(&me_name, &r.path);
                    let (album, star) = (protect.why(id) == Some(super::dups_keep::IN_ALBUM), protect.why(id) == Some(super::dups_keep::STARRED));
                    super::lookalike_route::why_not(can_bin && mine, album, star, held, r.edits.is_some(), theirs.as_deref())
                });
                j["why_not"] = json!(why_not.flatten());
                j["ticked"] = json!(i > 0 && can_bin && mine && j["why_not"].is_null());
                // Width and height for the tile's size line (card 302: the same tile as Look-alikes).
                j["pixels"] = json!([r.meta.width, r.meta.height]);
                j["v3"] = v3;
                j
            })
            .collect();
        json!({ "key": tag(&h), "wasted": w, "photos": photos, "stamp": stamp })
    };
    let page: Vec<Value> = listing.groups.iter().map(&json_of).collect();
    // The groups kept on purpose page like the list (`hidden_offset`), with their own total.
    let hidden_total = listing.hidden_total;
    let hidden: Vec<Value> = listing.hidden.iter().map(&json_of).collect();
    super::lookalike_keep::remember(&snap_owner, snaps.take());
    send_json(
        &json!({ "enabled": enabled, "wasted": wasted, "total": total, "offset": offset, "groups": page, "hidden": hidden,
            "hidden_total": hidden_total, "hidden_offset": h_off, "restoring": restoring }),
        200,
    )
}

/// `me`'s starred files (`f:<file id>`), to mark pictures in a listing with [`mark_stars`].
pub(super) async fn stars_of(app: &Shared, me: Option<&auth::User>) -> HashSet<String> {
    let Some(me) = me.cloned() else { return HashSet::new() };
    // Card 312 S2b: one read of my settings file, WITHOUT the store lock (every Photos list, event
    // and place page asks for it first; it used to wait behind any long holder).
    let a = app.clone();
    off(move || crate::spaces::starred(&a.store, &me).into_iter().collect()).await.unwrap_or_default()
}

/// Sets each listed picture's `starred`. Photos reads the star from here: a picture in a subfolder,
/// an album, an event or a place isn't in the Drive's listing of the open folder.
pub(super) fn mark_stars(photos: &mut [Value], stars: &HashSet<String>) {
    for p in photos {
        let on = p["id"].as_str().is_some_and(|id| stars.contains(&format!("f:{id}")));
        p["starred"] = json!(on);
    }
}

/// One picture as the listings show it (`gps` only when `places`: people who may edit).
pub(super) fn photo_json(r: &super::index::Row, id: &str, places: bool) -> Value {
    let modified = r.mtime_ns.div_euclid(1_000_000_000);
    let ready = r.state == State::Ready;
    let camera = [r.meta.make.as_deref(), r.meta.model.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    let mut j = json!({
        "id": id,
        "pid": r.id,
        "name": r.name,
        "folder": r.folder,
        "media": r.media,
        "size": r.size,
        "modified": modified,
        "state": r.state.name(),
        "error": r.error,
        "v": if ready { r.thumb_key().map(tag) } else { None },
        "edited": r.edits.is_some(),
        "taken": r.meta.taken,
        "width": if ready { Some(r.meta.width) } else { None },
        "height": if ready { Some(r.meta.height) } else { None },
        "orientation": if ready { Some(r.meta.orientation) } else { None },
        "camera": (!camera.is_empty()).then_some(camera),
        "duration": r.video.as_ref().and_then(|v| v.duration),
        "labels": r.labels.as_deref().map(|l| l.lines().collect::<Vec<_>>()).unwrap_or_default(),
        "gps": r.meta.lat.zip(r.meta.lon).filter(|_| places).map(|(lat, lon)| json!({"lat": lat, "lon": lon, "alt": r.meta.alt, "place": super::albums::place_name_cached(lat, lon)})),
    });
    // Card 312 P3.2: its ThumbHash (base64), only when it has one: the grid draws it as a colour
    // tile until the preview arrives. Left out (not null) otherwise, so rows without cost nothing.
    if ready && let Some(th) = &r.th {
        use base64::Engine;
        j["th"] = json!(base64::engine::general_purpose::STANDARD_NO_PAD.encode(th));
    }
    j
}

pub(crate) use crate::clock::iso;

/// Card 312 S3: the path of picture `id` that `acc` lets this person view, judged without the
/// store lock: only the kept view's own paths (never `path_of`, whose walk writes the id list),
/// then a stat that the file is there and no link.
fn viewable(store: &store::Store, acc: &sharing::Access, id: &str) -> Result<String, Response<Body>> {
    let path = acc.file_paths.get(id).cloned().ok_or_else(|| error(404, "no such file"))?;
    if !acc.photo_allowed(store, &path) {
        return Err(error(404, "no such picture"));
    }
    store.safe_file(&path).ok_or_else(|| error(404, "no such file"))?;
    Ok(path)
}

/// A thumbnail found: its bytes, "jpg"/"png", the picture's `v` and its file name.
type Found = (Vec<u8>, &'static str, String, String);

/// `GET thumb/ID/SIZE[?v=TAG][&fmt=best|jpeg]`: a thumbnail (256, 1024) or the viewer's screen
/// copy (2560). The screen copy comes in the best format the browser said it can show
/// (`fmt=best`; JPEG otherwise); while it is being made the answer is 202 (the viewer shows the
/// 1024 one meanwhile). The original is never needed just to look at a picture.
async fn thumb(app: &Shared, me: Option<auth::User>, id: String, size: &str, q: &HashMap<String, String>, headers: &HeaderMap) -> Response<Body> {
    let (v, fmt) = (q.get("v").map(String::as_str), q.get("fmt").map(String::as_str));
    // `album=OWNER/ID`: a picture shared with me in that album (shared_albums.rs, the album pass).
    let album = q.get("album").cloned();
    let Some(size) = size.parse::<u32>().ok().filter(|s| decode::SIZES.contains(s) || *s == decode::SCREEN) else {
        return error(400, "size is 256, 1024 or 2560");
    };
    let screen = (size == decode::SCREEN).then(|| super::jxl::best(fmt == Some("best")));
    let file_id = id.clone();
    // Card 312 S3: the permission check reads the kept view (`Access::cached`, built again the
    // moment a share, account, mount or settings file changes) WITHOUT the store lock, so a
    // screenful of thumbnails never waits behind a Drive walk or a save. `None`: only an album
    // pass can let this person in, and that one still reads the albums under the lock.
    let (a, me2, id2, has_album) = (app.clone(), me.clone(), id.clone(), album.is_some());
    let quick = off(move || -> Option<Result<String, Response<Body>>> {
        let acc = sharing::Access::cached(&a.store, a.auth, me2.as_ref(), true);
        if acc.file_role(&id2) < sharing::Role::View {
            return if has_album { None } else { Some(Err(error(403, "You don't have access to that."))) };
        }
        let got = viewable(&a.store, &acc, &id2);
        // Theirs to open, but not one of the folders they chose for Photos: the album shows it all the same.
        if has_album && got.is_err() { None } else { Some(got) }
    })
    .await;
    let path = match quick {
        Some(Some(got)) => got,
        Some(None) => {
            let al = album.unwrap_or_default();
            blocking(app, move |a| super::shared_albums::pass(a, &me, &al, &id).map(|(path, _)| path).ok_or_else(|| error(404, "no such album")))
                .await
                .unwrap_or_else(|| Err(error(500, "server error")))
        }
        None => Err(error(500, "server error")),
    };
    let path = match path {
        Ok(p) => p,
        Err(r) => return r,
    };
    let Some((media, _)) = media_of(&path) else {
        return error(404, "not a picture");
    };
    let a = app.clone();
    let got = off(move || -> Result<Found, (u16, Value)> {
        let svc = service(&a.store).ok_or((503, json!({"error": super::not_set_up()})))?;
        if !svc.covers(&path) {
            return Err((404, json!({"error": "Photos isn't turned on for this folder.", "state": "off"})));
        }
        if super::video::is_video(media) && size == 256 {
            let version = a.store.safe_file(&path).and_then(|p| a.store.version_of(&p).ok()).ok_or((404, json!({"error": "no such video"})))?;
            let png = crate::thumbs::video_poster(&a.store, &file_id, &path, &version).map_err(|_| (404, json!({"error": "no poster"})))?;
            return Ok((png, "png", version, store::base_of(&path)));
        }
        for tries in 0..2 {
            if let Some(r) = svc.row(&path).filter(|r| svc.fresh(r)) {
                match r.state {
                    State::Unsupported => {
                        return Err((404, json!({"error": "No thumbnails of this kind of picture yet.", "state": "unsupported"})));
                    }
                    State::Failed => return Err((404, json!({"error": r.error, "state": "failed"}))),
                    State::Ready if screen.is_some() => {
                        let f = screen.unwrap_or(super::jxl::Format::Jpeg);
                        let Some(hash) = r.thumb_key() else { break };
                        if let Some((file, ext)) = svc.screen_file(hash, f)
                            && let Ok(bytes) = std::fs::read(&file)
                        {
                            svc.used(&file);
                            return Ok((bytes, ext, tag(hash).to_string(), r.name));
                        }
                        svc.want_screen(&path, f);
                        break;
                    }
                    State::Ready => {
                        if let Some(hash) = r.thumb_key()
                            && let Some((file, ext)) = svc.thumb_file(hash, size)
                            && let Ok(bytes) = std::fs::read(&file)
                        {
                            svc.used(&file);
                            return Ok((bytes, ext, tag(hash).to_string(), r.name));
                        }
                    }
                    State::Pending => {}
                }
            }
            // Not read yet, changed since, or its thumbnail was cleared: read it next.
            if tries == 1 {
                break;
            }
            if !svc.hurry(&path) {
                return Err((404, json!({"error": "No thumbnails of this kind of picture yet.", "state": "unsupported"})));
            }
            if !svc.wait_for(&path, WAIT) {
                break;
            }
        }
        Err((202, json!({"state": "pending", "retry": 2})))
    })
    .await
    .unwrap_or(Err((500, json!({"error": "server error"}))));
    let (bytes, ext, vtag, name) = match got {
        Ok(g) => g,
        Err((202, body)) => {
            let mut r = send_json(&body, 202);
            r.headers_mut().insert(header::RETRY_AFTER, header::HeaderValue::from_static("2"));
            return r;
        }
        Err((code, body)) => return send_json(&body, code),
    };
    let etag = if size == decode::SCREEN { format!("\"{vtag}-{size}-{ext}\"") } else { format!("\"{vtag}-{size}\"") };
    let cache = if v == Some(vtag.as_str()) { "private, max-age=31536000, immutable" } else { "private, no-cache" };
    let b = Response::builder()
        .header(header::ETAG, &etag)
        .header(header::CACHE_CONTROL, cache)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, crate::preview::SANDBOX);
    if headers.get(header::IF_NONE_MATCH).and_then(|h| h.to_str().ok()) == Some(etag.as_str()) {
        return b.status(304).body(Body::empty()).unwrap();
    }
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
    b.status(200)
        .header(
            header::CONTENT_TYPE,
            match ext {
                "png" => "image/png",
                "jxl" => "image/jxl",
                _ => "image/jpeg",
            },
        )
        .header(header::CONTENT_DISPOSITION, crate::preview::disposition("inline", &format!("{stem}-{size}.{ext}")))
        .body(Body::from(bytes))
        .unwrap()
}

#[cfg(test)]
mod stack_tests {
    use super::*;

    fn pic(id: &str, name: &str, folder: &str, media: &str) -> Value {
        json!({ "id": id, "name": name, "folder": folder, "media": media, "size": 1, "v": null, "state": "ready" })
    }

    #[test]
    fn a_raw_and_its_jpeg_make_one_stack() {
        let out = stack_raw_pairs(vec![
            pic("a", "IMG_0001.CR2", "trip", "image/x-raw"),
            pic("b", "img_0001.JPG", "trip", "image/jpeg"),
            pic("c", "IMG_0002.CR2", "trip", "image/x-raw"),
            pic("d", "IMG_0001.CR2", "other", "image/x-raw"),
            pic("e", "IMG_0003.JPG", "trip", "image/jpeg"),
            pic("f", "IMG_0001.mp4", "trip", "video/mp4"),
        ]);
        let ids: Vec<&str> = out.iter().map(|p| p["id"].as_str().unwrap()).collect();
        // The RAW beside its JPEG is gone; a lone RAW (other folder, other name) stays.
        assert_eq!(ids, ["b", "c", "d", "e", "f"]);
        assert_eq!(out[0]["stack"][0]["id"], "a");
        assert_eq!(out[0]["stack"].as_array().unwrap().len(), 1);
        assert!(out[1].get("stack").is_none() && out[2].get("stack").is_none() && out[4].get("stack").is_none());
    }
}

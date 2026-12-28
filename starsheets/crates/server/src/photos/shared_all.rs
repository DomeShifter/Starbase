//! Card 586: `GET /api/photos?shared=with_me|drives[&sort=&desc=1][&single=1]`, every picture shared with me
//! by name, or every picture in the shared drives I'm in, in one list, each once.
//!
//! - The same pictures as the "Shared with me" page and the drives' own folders show, no others:
//!   what I reach only as the server's owner or through a link is not in it.
//! - "May I open it" is not "is it mine": nothing here enters a library (All photos, People,
//!   Places, Moments, Duplicates). A folder Photos doesn't read yet is switched on as a share's
//!   ([`super::index::SHARE_ON`]), which changes nobody's settings and nobody's library.
//! - A picture I reach only through a shared album comes with `album` (`OWNER/ID`, its pass) and
//!   role `view`, without its folder, and with its place only when the album shows places.
//! - Never a list that is short without saying so. One drive's record or one person's albums that can't be
//!   read are left out and the answer says `incomplete`, the same to everyone: it can't be known whether
//!   something of mine is in there. Whatever else can't be read (who may see what, what is locked, the
//!   index) is 503, for without it the list could hold too much.
//! - `single=1` (with_me): only the files shared on their own, for the page's overview.

use std::collections::{HashMap, HashSet};

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use super::albums::{Seen, index_for, index_in_album, seen_in};
use super::index::{Row, State};
use super::library::{Unreadable, unreadable};
use super::routes::{mark_stars, photo_json, sort_key, stack_raw_pairs, stars_of};
use super::{media_of, mtime_ns, service};
use crate::{Shared, auth, blocking, error, send_json, sharing, store};

#[derive(Clone, Copy, PartialEq)]
enum Which {
    WithMe,
    Drives,
}

/// One picture I may see, before its index row is read.
struct Item {
    seen: Seen,
    role: sharing::Role,
    /// Its place in [`Gathered::from`].
    from: usize,
    /// Shared on its own: listed also when Photos doesn't read the folder it lies in.
    single: bool,
}

#[derive(Default)]
struct Gathered {
    /// The shared folders, or the drives' tops, each with its place in `from`.
    roots: Vec<(String, usize)>,
    /// What every picture of one source says about where it comes from.
    from: Vec<Value>,
    items: Vec<Item>,
    /// One of the roots was still being looked through for the first time when the list of files was read.
    busy: bool,
    /// A drive or someone's albums couldn't be read and are left out.
    incomplete: bool,
}

pub(super) async fn route(app: &Shared, q: &HashMap<String, String>, sort: &str, desc: bool, me: Option<auth::User>) -> Response<Body> {
    let which = match q.get("shared").map(String::as_str) {
        Some("with_me") => Which::WithMe,
        Some("drives") => Which::Drives,
        _ => return error(400, "shared is with_me or drives"),
    };
    let single = q.get("single").is_some_and(|v| v == "1");
    let stars = stars_of(app, me.as_ref()).await;
    let g = match blocking(app, move |a| gather(a, me, which, single)).await {
        Some(Ok(g)) => g,
        Some(Err(Unreadable)) => return error(503, "Starbase couldn't read what is shared just now. Try again shortly."),
        None => return error(500, "server error"),
    };
    let (a, sort, incomplete) = (app.clone(), sort.to_string(), g.incomplete);
    let (mut photos, waiting, reading) = match crate::lockstat::spawn_blocking(move || build(&a, g, &sort, desc)).await {
        Ok(Some(Ok(got))) => got,
        Ok(Some(Err(Unreadable))) => return unreadable(),
        Ok(None) => return error(503, super::not_set_up()),
        Err(_) => return error(500, "server error"),
    };
    mark_stars(&mut photos, &stars);
    let mut photos = super::tags_api::attach(app, photos).await;
    // An album shows its guests no AI words (shared_albums.rs `open`).
    for p in photos.iter_mut().filter(|p| p["album"].is_string()) {
        p.as_object_mut().map(|p| p.remove("ai"));
    }
    let photos = stack_raw_pairs(photos);
    let shared = if which == Which::Drives { "drives" } else { "with_me" };
    send_json(
        &json!({
            "shared": shared, "enabled": true, "can_enable": false, "can_disable": false,
            "photos": photos, "waiting": waiting, "reading": reading, "incomplete": incomplete, "repaired": super::repair_note(&app.store),
        }),
        200,
    )
}

/// What I may see, from the access view alone (under the store lock); `single`: only what is shared on its own.
fn gather(a: &crate::App, me: Option<auth::User>, which: Which, single: bool) -> Result<Gathered, Unreadable> {
    let Some(me) = me.filter(|_| a.auth) else { return Ok(Gathered::default()) };
    let failed = store::failed_reads::count_here();
    super::give_mount_ids(&a.store);
    let mut g = Gathered::default();
    let svc = service(&a.store);
    let acc = sharing::Access::new(&a.store, a.auth, Some(&me));
    let names: HashMap<String, String> = auth::users(&a.store).into_iter().map(|u| (u.username, u.name)).collect();
    let person = |u: &str| json!({"owner": u, "owner_name": names.get(u).map_or(u, String::as_str)});
    let mut files = Vec::new();
    if which == Which::Drives {
        let (mine, lost) = crate::drives::try_mine(&a.store, &me.username).map_err(|_| Unreadable)?;
        g.incomplete = lost;
        for (id, rec, _) in mine {
            let top = format!("+{id}");
            // The view was made without this drive: its record couldn't be read then.
            if acc.folder_role(&top) < sharing::Role::View {
                g.incomplete = true;
                continue;
            }
            g.roots.push((top, g.from.len()));
            g.from.push(json!({"drive": id, "drive_name": rec["name"]}));
        }
    } else {
        let (folders, on_their_own) = acc.shared_roots();
        files = on_their_own;
        for f in folders.into_iter().filter(|f| !single && acc.given_folder_role(f) >= sharing::Role::View) {
            let from = person(store::space_of(&f));
            g.roots.push((f, g.from.len()));
            g.from.push(from);
        }
    }
    g.busy = svc.as_ref().is_some_and(|svc| g.roots.iter().any(|(r, _)| svc.first_look(r)));
    let tops: HashMap<&str, usize> = g.roots.iter().map(|(r, i)| (r.as_str(), *i)).collect();
    let mut taken: HashSet<String> = HashSet::new();
    let mut dirs = HashMap::new();
    // The root each folder lies in, worked out once per folder.
    let mut under: HashMap<String, Option<usize>> = HashMap::new();
    for (id, path) in &acc.file_paths {
        let parent = store::parent_of(path);
        let root = *under.entry(parent).or_insert_with_key(|p| {
            let mut p = p.clone();
            while !p.is_empty() {
                if let Some(i) = tops.get(p.as_str()) {
                    return Some(*i);
                }
                p = store::parent_of(&p);
            }
            None
        });
        if let Some(from) = root
            && let Some(seen) = seen_in(a, &acc, id, &mut dirs)
        {
            taken.insert(id.clone());
            g.items.push(Item { seen, role: acc.file_role(id), from, single: false });
        }
    }
    for id in files {
        let Some(path) = acc.file_paths.get(&id).cloned() else { continue };
        let role = acc.file_role(&id);
        if role < sharing::Role::View || media_of(&path).is_none() || a.store.safe_file(&path).is_none() || !taken.insert(id.clone()) {
            continue;
        }
        g.items.push(Item { seen: (id, path.clone(), false), role, from: g.from.len(), single: true });
        g.from.push(person(store::space_of(&path)));
    }
    // Before the albums: those may be left out for a failed read, what is above may not.
    if store::failed_reads::count_here() != failed {
        return Err(Unreadable);
    }
    if which == Which::WithMe && !single {
        let (albums, lost) = super::shared_albums::try_shared_with_me(a, &me)?;
        g.incomplete = lost;
        for (card, seen) in albums {
            let text = |k: &str| card[k].as_str().unwrap_or_default().to_string();
            let from = g.from.len();
            // Folder left out: the owner's folders mean nothing to a guest (shared_albums.rs).
            g.from.push(
                json!({"owner": text("owner"), "owner_name": text("owner_name"), "album": format!("{}/{}", text("owner"), text("id")), "folder": ""}),
            );
            for s in seen {
                // My own pictures that I put in someone's album are not shared with me.
                if store::space_of(&s.1) != me.username && !acc.in_drive(&s.1) && taken.insert(s.0.clone()) {
                    g.items.push(Item { seen: s, role: sharing::Role::View, from, single: false });
                }
            }
        }
    }
    Ok(g)
}

/// A picture shared on its own in a folder Photos doesn't read: what the file itself says.
fn unread(app: &crate::App, path: &str) -> Option<Row> {
    let m = std::fs::symlink_metadata(app.store.safe_file(path)?).ok()?;
    Some(Row {
        id: 0,
        path: path.to_string(),
        folder: store::parent_of(path),
        name: path.rsplit('/').next().unwrap_or_default().to_string(),
        size: m.len(),
        mtime_ns: mtime_ns(&m),
        media: media_of(path)?.0.to_string(),
        hash: None,
        state: State::Unsupported,
        error: None,
        meta: Default::default(),
        edits: None,
        side: None,
        thumb: None,
        labels: None,
        video: None,
        th: None,
    })
}

type Built = (Vec<Value>, usize, bool);

/// The pictures in order, how many wait to be read, and whether a root is still being looked
/// through. Outside the store lock. None: Photos isn't set up here.
fn build(app: &crate::App, g: Gathered, sort: &str, desc: bool) -> Option<Result<Built, Unreadable>> {
    let svc = service(&app.store)?;
    let mut opened = false;
    for (root, _) in &g.roots {
        if !svc.covers(root) {
            if let Err(e) = svc.open_drive(root) {
                eprintln!("Photos: couldn't switch on something shared: {e}");
                return Some(Err(Unreadable));
            }
            opened = true;
        }
        svc.look_at(root, true);
    }
    // Asked before the rows are read, so a scan that ends in between only means one more look.
    let first = g.busy || g.roots.iter().any(|(r, _)| svc.first_look(r));
    let scanning = svc.scan_waits();
    let (queued, working) = svc.queued();
    let of_album = |i: &&Item| g.from[i.from]["album"].is_string();
    let others = g.items.iter().filter(|i| !of_album(i)).map(|i| i.seen.1.as_str());
    let in_albums = g.items.iter().filter(of_album).map(|i| i.seen.1.as_str());
    let read = index_for(&svc, others).and_then(|r| Ok((r, index_in_album(&svc, in_albums)?)));
    let mut rows = match read {
        Ok((mut r, albums)) => {
            r.extend(albums);
            r
        }
        Err(e) => return Some(Err(e)),
    };
    let mut found: HashSet<usize> = HashSet::new();
    let mut items: Vec<(String, Value)> = Vec::with_capacity(g.items.len());
    for Item { seen: (id, path, gps), role, from, single } in g.items {
        let read = rows.remove(&path);
        let known = read.is_some();
        let Some(mut r) = read.or_else(|| single.then(|| unread(app, &path)).flatten()) else { continue };
        found.insert(from);
        svc.video_fields(&mut r);
        let mut p = photo_json(&r, &id, gps);
        if !known {
            p["pid"] = Value::Null;
        }
        p["role"] = json!(role.name());
        for (k, v) in g.from[from].as_object().into_iter().flatten() {
            p[k] = v.clone();
        }
        items.push((sort_key(sort, &r), p));
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    if desc {
        items.reverse();
    }
    let reading = opened || first || (scanning && g.roots.iter().any(|(_, i)| !found.contains(i)));
    Some(Ok((items.into_iter().map(|(_, p)| p).collect(), (queued + working).max(usize::from(reading)), reading)))
}

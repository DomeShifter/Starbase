//! Card 316 slice 3: `GET /api/photos/shared[?limit=N&after=CURSOR]`, everything shared with me
//! in Photos terms, for the Photos "Shared with me" page:
//!
//! ```text
//! {"folders": [{"folder", "name", "owner", "owner_name", "role", "count", "cover"}],
//!  "albums":  [the cards GET /api/photos/albums lists under "shared"],
//!  "photos":  [{"id", "name", "owner", "owner_name", "role", "type", "w", "h", "v"}],
//!  "next": CURSOR | null, "incomplete": bool}
//! ```
//!
//! - `incomplete` (card 586): something couldn't be read just now and is left out: someone's albums (whether
//!   or not one of them was for me; they go with the first page), or who shared what.
//! - Built only from [`sharing::Access::shared_roots`]: what someone shared with me BY NAME, never
//!   what I reach as the server's owner or through a link (critic L3, card 265). `role` is the
//!   share's own role for everyone, owner included.
//! - Path privacy (card 252): the only path field is `folder`, which hidepath swaps for the
//!   stand-in; `name` is the shared folder's own name (the recipient sees it anyway).
//! - No GPS, place or camera fields at all (critic L2).
//! - Single files only when they are pictures or videos (`media_of`, critic E6).
//! - Reads only: nothing is indexed, switched on or written, so the sharer's library never
//!   changes. A folder Photos has not read yet has `count` and `cover` null ("…", never 0).
//! - Paging covers the single photos (the long list); folders and albums come on the first page.

use std::collections::HashMap;

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use super::albums::{Seen, cover, index_for, index_in_album, rows_from, seen_in};
use super::library::Unreadable;
use super::{media_of, service};
use crate::store::failed_reads;
use crate::{Shared, auth, blocking, error, send_json, sharing, store};

const LIMIT: usize = 200;
const MAX_LIMIT: usize = 1000;

/// One shared folder before its pictures are counted.
struct Folder {
    path: String,
    owner: String,
    owner_name: String,
    role: sharing::Role,
    since: Option<f64>,
    seen: Vec<Seen>,
}

/// One shared single picture or video before its index row is read.
struct Single {
    id: String,
    path: String,
    owner: String,
    owner_name: String,
    role: sharing::Role,
    since: Option<f64>,
    media: &'static str,
}

/// Newest share first; shares with no recorded date after, by path/id.
fn by_since<T>(v: &mut [T], key: impl Fn(&T) -> (Option<f64>, String)) {
    v.sort_by(|a, b| {
        let (sa, ka) = key(a);
        let (sb, kb) = key(b);
        sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal).then(ka.cmp(&kb))
    });
}

pub async fn route(app: &Shared, q: &HashMap<String, String>, me: Option<auth::User>) -> Response<Body> {
    let limit = q.get("limit").and_then(|l| l.parse::<usize>().ok()).unwrap_or(LIMIT).clamp(1, MAX_LIMIT);
    let after = match q.get("after") {
        None => 0,
        Some(a) => match a.parse::<usize>() {
            Ok(n) => n,
            Err(_) => return error(400, "bad cursor"),
        },
    };
    let got = blocking(app, move |a| gather(a, me, after)).await;
    let Some(g) = got else { return error(500, "server error") };
    let app = app.clone();
    let out = crate::lockstat::spawn_blocking(move || build(&app, g, after, limit, |svc, paths| index_for(svc, paths))).await;
    match out {
        Ok(Ok(v)) => send_json(&v, 200),
        Ok(Err(Unreadable)) => super::library::unreadable(),
        Err(_) => error(500, "server error"),
    }
}

/// What the access snapshot says is shared with me, before the Photos index is read.
#[derive(Default)]
pub(super) struct Gathered {
    folders: Vec<Folder>,
    albums: Vec<(Value, Vec<Seen>)>,
    singles: Vec<Single>,
    me: Option<auth::User>,
    /// Someone's albums, or who shared what, couldn't be read: something may be left out.
    incomplete: bool,
}

pub(super) fn gather(a: &crate::App, me: Option<auth::User>, after: usize) -> Gathered {
    let Some(me) = me.as_ref().filter(|_| a.auth) else { return Gathered::default() };
    let failed = failed_reads::count_here();
    super::give_mount_ids(&a.store);
    let acc = sharing::Access::new(&a.store, a.auth, Some(me));
    let names: HashMap<String, String> = auth::users(&a.store).into_iter().map(|u| (u.username, u.name)).collect();
    let name_of = |u: &str| names.get(u).cloned().unwrap_or_else(|| u.to_string());
    let (roots, files) = acc.shared_roots();
    let mut dirs = HashMap::new();
    // Folder cards come on the first page only: later pages skip reading every folder's pictures.
    let roots = if after == 0 { roots } else { Vec::new() };
    let mut folders: Vec<Folder> = roots
        .into_iter()
        .map(|path| {
            let owner = store::space_of(&path).to_string();
            let inside = format!("{path}/");
            let seen = acc.file_paths.iter().filter(|(_, p)| p.starts_with(&inside)).filter_map(|(id, _)| seen_in(a, &acc, id, &mut dirs)).collect();
            Folder { owner_name: name_of(&owner), role: acc.given_folder_role(&path), since: acc.given_since(true, &path), owner, seen, path }
        })
        .filter(|f| f.role >= sharing::Role::View)
        .collect();
    by_since(&mut folders, |f| (f.since, f.path.clone()));
    let mut singles: Vec<Single> = files
        .into_iter()
        .filter_map(|id| {
            let path = acc.file_paths.get(&id)?.clone();
            let (media, _) = media_of(&path)?;
            let role = acc.given_file_role(&id);
            if role < sharing::Role::View || a.store.safe_file(&path).is_none() {
                return None;
            }
            let owner = store::space_of(&path).to_string();
            Some(Single { owner_name: name_of(&owner), since: acc.given_since(false, &id), owner, role, media, path, id })
        })
        .collect();
    by_since(&mut singles, |s| (s.since, s.id.clone()));
    let (albums, lost) = if after == 0 { super::shared_albums::try_shared_with_me(a, me).unwrap_or((Vec::new(), true)) } else { (Vec::new(), false) };
    // Who may see what couldn't be read (the shares, say): something of mine may be left out.
    let incomplete = lost || failed_reads::count_here() != failed;
    Gathered { folders, albums, singles, me: Some(me.clone()), incomplete }
}

/// Reads the index rows `pick` gives for the paths a page needs and builds the answer. `pick` is
/// [`index_for`] (card 341, P2-24: a page reads only its own paths); the tests pass the old
/// whole-library read as the reference.
pub(super) fn build(
    app: &crate::App,
    g: Gathered,
    after: usize,
    limit: usize,
    pick: impl Fn(&super::Photos, Vec<&str>) -> Result<HashMap<String, super::index::Row>, Unreadable>,
) -> Result<Value, Unreadable> {
    let Gathered { folders, albums, singles, me, incomplete } = g;
    let svc = service(&app.store);
    let first = after == 0;
    // How many pictures each shared folder holds, as the side menu counts them (card 292);
    // it takes the store lock itself, so it runs here, outside `blocking`.
    let counts = match (&svc, first && !folders.is_empty()) {
        // Card 364 slice 4c-1: a failed read is 503 (`?`), never counts of 0 on the folder cards.
        (Some(svc), true) => super::library::shared_counts(app, svc, me.as_ref())?,
        _ => HashMap::new(),
    };
    let total = singles.len();
    let page: Vec<Single> = singles.into_iter().skip(after).take(limit).collect();
    let next = (after + page.len() < total).then(|| (after + page.len()).to_string());
    // The index rows this answer shows, and no others: the page's pictures, and (first page only)
    // the pictures inside each folder and album card, for its cover and count.
    // Card 364 slice 4c-1: a failed read is 503 (`?`), never a page of pictures with no details.
    let by_path = match svc.as_deref() {
        Some(svc) => {
            let mut need: Vec<&str> = page.iter().map(|s| s.path.as_str()).collect();
            if first {
                need.extend(folders.iter().flat_map(|f| f.seen.iter()).map(|(_, p, _)| p.as_str()));
            }
            let mut rows = pick(svc, need)?;
            rows.extend(index_in_album(svc, albums.iter().flat_map(|(_, v)| v.iter()).map(|(_, p, _)| p.as_str()))?);
            rows
        }
        None => HashMap::new(),
    };
    let shows = svc.as_ref().map(|s| s.shows());
    let read = |p: &str| shows.as_ref().is_some_and(|f| f(p));
    let folders: Vec<Value> = if first {
        folders
            .into_iter()
            .map(|f| {
                let (count, cover) = if read(&f.path) {
                    let inside = format!("{}/", f.path);
                    let n: u64 = counts.iter().filter(|(k, _)| **k == f.path || k.starts_with(&inside)).map(|(_, n)| n).sum();
                    let rows = rows_from(&by_path, f.seen);
                    (json!(n), cover(&rows))
                } else {
                    (Value::Null, Value::Null)
                };
                let name = f.path.rsplit('/').next().unwrap_or_default().to_string();
                json!({"folder": f.path, "name": name, "owner": f.owner, "owner_name": f.owner_name, "role": f.role.name(), "count": count, "cover": cover})
            })
            .collect()
    } else {
        Vec::new()
    };
    let albums: Vec<Value> = albums
        .into_iter()
        .map(|(mut card, vis)| {
            let rows = rows_from(&by_path, vis);
            card["count"] = json!(rows.len());
            card["cover"] = cover(&rows);
            card
        })
        .collect();
    // Index rows only for what is already read; nothing is indexed for this page.
    let seen: Vec<Seen> = page.iter().map(|s| (s.id.clone(), s.path.clone(), false)).collect();
    let rows: HashMap<String, Value> = rows_from(&by_path, seen)
        .into_iter()
        .map(|(id, r, _)| {
            let v = super::routes::photo_json(&r, &id, false);
            (id, v)
        })
        .collect();
    let photos: Vec<Value> = page
        .into_iter()
        .map(|s| {
            let r = rows.get(&s.id);
            let field = |k: &str| r.map_or(Value::Null, |v| v[k].clone());
            let name = s.path.rsplit('/').next().unwrap_or_default().to_string();
            json!({"id": s.id, "name": name, "owner": s.owner, "owner_name": s.owner_name, "role": s.role.name(), "type": s.media,
                "w": field("width"), "h": field("height"), "v": field("v")})
        })
        .collect();
    Ok(json!({"folders": folders, "albums": albums, "photos": photos, "next": next, "incomplete": incomplete}))
}

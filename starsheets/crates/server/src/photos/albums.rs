//! Albums and Places over HTTP (docs/photos-api.md, "Albums and Places").
//!
//! Albums are virtual: a small JSON file per person in the server's own folder
//! (`.starsheets/albums-<hex of the name>.json`) that holds file ids. Files never move, and an
//! album shows a picture only to someone who may see that picture right now (so a picture in a
//! folder that stopped being shared simply doesn't show up for them).
//!
//! - `GET /api/photos/albums`: `{"albums": [{"id", "name", "count", "cover", "files", "shared", "people"}]}` (people = how many others it is shared with) (count = what I
//!   can see; shared = I gave it members). Signed in also `"at": "ME/ID"`, the address that shows me all of
//!   it, and `"cover_album"`: the same, when the cover's preview is asked by the album.
//! - `POST /api/photos/albums` `{"name", "files"?: [ids]}`: a new album, `{"id", "name", "count"}`.
//! - `GET /api/photos/albums/ID`: `{"id", "name", "photos", "waiting"}`, newest first.
//! - `POST /api/photos/albums/ID/rename` `{"name"}`, `/add` `{"files": [ids]}`, `/remove`
//!   `{"files": [ids]}`, `/delete` (the pictures stay where they are).
//! - Shared albums (members, roles, the album pass): shared_albums.rs. `GET albums` also has
//!   `"shared"`: the albums other people shared with me.
//! - `GET /api/photos/places`: `{"places": [{"name", "count", "cover"}]}`: the pictures I can see
//!   with a GPS position (only for people who may edit the picture's folder through their own
//!   account, as in the listing), grouped by the nearest town of a small list bundled in the
//!   program (GeoNames cities of 25,000 people or more, CC BY 4.0). Nothing is sent anywhere. A
//!   picture with no town within 80 km is grouped by its position rounded to 0.1 degree.
//! - `GET /api/photos/places?place=NAME`: `{"place", "photos", "waiting"}`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use axum::body::Body;
use axum::http::Response;
use serde_json::{Map, Value, json};
use starbase_design::album_adding;

use super::index::Row;
use super::library::{Unreadable, unreadable};
use super::routes::{mark_stars, photo_json, stars_of};
use super::shared_albums::Sight;
use super::visible::Visible;
use super::{media_of, service};
use crate::{App, Shared, auth, blocking, error, send_json, sharing};

const MAX_ALBUMS: usize = 200;
const MAX_FILES: usize = album_adding::MOST;
const MAX_NAME: usize = 80;

/// GeoNames cities of 25,000 people or more: name, latitude, longitude, country (tab separated).
const CITIES: &str = include_str!("cities.tsv");
/// How far a town may be from a picture to name it, in kilometres.
const NEAR_KM: f64 = 80.0;

static TOWNS: LazyLock<Vec<(&'static str, f64, f64, &'static str)>> = LazyLock::new(|| {
    CITIES
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?))
        })
        .collect()
});

/// The name of the place at `lat`, `lon`: "Town, CC", or "52.1°N, 0.2°E" far from any town.
pub fn place_name(lat: f64, lon: f64) -> String {
    let mut best: Option<(f64, &str, &str)> = None;
    let k = lat.to_radians().cos().max(0.01);
    for (name, la, lo, cc) in TOWNS.iter() {
        let dlon = ((lon - lo + 180.0).rem_euclid(360.0)) - 180.0;
        let d = ((lat - la).powi(2) + (dlon * k).powi(2)).sqrt() * 111.0;
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, name, cc));
        }
    }
    match best {
        Some((d, name, cc)) if d <= NEAR_KM => format!("{name}, {cc}"),
        _ => format!("{:.1}°{}, {:.1}°{}", lat.abs(), if lat < 0.0 { 'S' } else { 'N' }, lon.abs(), if lon < 0.0 { 'W' } else { 'E' }),
    }
}

/// [`place_name`], remembered per spot (about 100 m): listings name the same few places
/// thousands of times, and each name is a search of every town (card 188).
pub fn place_name_cached(lat: f64, lon: f64) -> String {
    static SEEN: std::sync::LazyLock<std::sync::Mutex<HashMap<(i64, i64), String>>> = std::sync::LazyLock::new(Default::default);
    let key = ((lat * 1000.0).round() as i64, (lon * 1000.0).round() as i64);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() > 200_000 {
        seen.clear();
    }
    seen.entry(key).or_insert_with(|| place_name(key.0 as f64 / 1000.0, key.1 as f64 / 1000.0)).clone()
}

/// The file holding `who`'s albums.
pub(super) fn path_for(store: &crate::store::Store, who: &str) -> std::path::PathBuf {
    let hex: String = who.bytes().map(|b| format!("{b:02x}")).collect();
    store.meta().join(format!("albums-{hex}.json"))
}

fn who(me: &Option<auth::User>) -> &str {
    me.as_ref().map_or("local", |u| u.username.as_str())
}

/// `who`'s albums (their own, with any member lists inside).
// pub(crate) for drives_sweep_tests (an album row saved before review 7).
pub(crate) fn load_for(a: &App, who: &str) -> Vec<Value> {
    a.store
        .load_json(&path_for(&a.store, who))
        .remove("albums")
        .and_then(|v| if let Value::Array(v) = v { Some(v) } else { None })
        .unwrap_or_default()
}

/// [`load_for`] for a check that must not guess (card 319 v3 S4, review r885 M1, card 177
/// tri-state): Ok(albums), Ok(empty) only when the file is missing, Err for a read error or damage.
pub(crate) fn try_load_for(a: &App, who: &str) -> std::io::Result<Vec<Value>> {
    match crate::spaces::try_json_strict(&a.store, &path_for(&a.store, who))?.remove("albums") {
        None => Ok(Vec::new()),
        Some(Value::Array(v)) => Ok(v),
        Some(_) => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "the albums file is damaged")),
    }
}

pub(crate) fn save_for(a: &App, who: &str, albums: Vec<Value>) -> Result<(), Response<Body>> {
    let mut m = Map::new();
    m.insert("albums".into(), Value::Array(albums));
    a.store.save_json(&path_for(&a.store, who), &Value::Object(m)).map_err(|_| error(500, "couldn't save the album"))
}

fn load(a: &App, me: &Option<auth::User>) -> Vec<Value> {
    load_for(a, who(me))
}

fn save(a: &App, me: &Option<auth::User>, albums: Vec<Value>) -> Result<(), Response<Body>> {
    save_for(a, who(me), albums)
}

pub(super) fn files_of(album: &Value) -> Vec<String> {
    album["files"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

/// The pictures a request names, each of them once. More than an album holds are refused, not cut short.
pub(super) fn ids_of(b: &Value) -> Result<Vec<String>, Response<Body>> {
    let mut have = HashSet::new();
    let ids = b["files"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let ids: Vec<String> = ids.filter(|f| have.insert(*f)).take(MAX_FILES + 1).map(str::to_string).collect();
    if ids.len() > MAX_FILES { Err(error(400, album_adding::TOO_MANY)) } else { Ok(ids) }
}

fn body_json(body: &[u8]) -> Value {
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

fn clean_name(v: &Value) -> Result<String, Response<Body>> {
    let n = v["name"].as_str().unwrap_or("").trim().to_string();
    if n.is_empty() || n.chars().count() > MAX_NAME || n.chars().any(char::is_control) {
        return Err(error(400, "An album's name is 1 to 80 characters."));
    }
    Ok(n)
}

/// A picture I may see (id, path, whether its position may be given to me).
pub(super) type Seen = (String, String, bool);

/// A picture as listed: id, index row, whether its position may be given.
pub(super) type Pic = (String, Row, bool);

pub(super) fn seen(a: &App, acc: &sharing::Access, id: &str) -> Option<Seen> {
    seen_if(acc, id, |p| a.store.safe_file(p).is_some(), a)
}

/// [`seen`] with the file's own check (`safe`) given by the caller: [`seen`] looks at the file,
/// [`seen_in`] at its folder only, the one Photos rule (card 345) at its folder's listing.
pub(super) fn seen_if(acc: &sharing::Access, id: &str, safe: impl FnOnce(&str) -> bool, a: &App) -> Option<Seen> {
    let path = acc.file_paths.get(id).filter(|p| acc.photo_allowed(&a.store, p) && opens(acc, id, p, safe))?;
    Some((id.to_string(), path.clone(), may_know_place(acc, id)))
}

/// What I see in my own albums: what their page at `albums/ME/ID` shows. With sign-in off there is no such
/// page, and it is what I may see.
struct Own<'a> {
    a: &'a App,
    acc: &'a sharing::Access,
    sight: Option<Sight<'a>>,
}

impl<'a> Own<'a> {
    fn new(a: &'a App, acc: &'a sharing::Access, me: Option<&auth::User>) -> Own<'a> {
        Own { a, acc, sight: me.filter(|_| a.auth).map(|u| Sight::new(a, &u.username, Some(u))) }
    }

    fn of(&mut self, al: &Value, file: &str) -> Option<Seen> {
        match &mut self.sight {
            Some(s) => s.of(al, file),
            None => seen(self.a, self.acc, file),
        }
    }

    /// The path of `file` when I see it in `al`: [`Own::of`] for a count and a cover, without its place.
    fn shown(&mut self, al: &Value, file: &str) -> Option<String> {
        match &mut self.sight {
            Some(s) => s.shown(al, file).map(|(path, _)| path),
            None => seen(self.a, self.acc, file).map(|s| s.1),
        }
    }

    /// Whether the preview of `id` at `path` is asked by the album: I have it by the album only, or outside the folders my
    /// Photos show.
    fn asked_by_album(&mut self, id: &str, path: &str) -> bool {
        self.sight.as_mut().is_some_and(|x| x.by_album_only(id) || x.outside_my_photos(id, path))
    }
}

fn opens(acc: &sharing::Access, id: &str, path: &str, safe: impl FnOnce(&str) -> bool) -> bool {
    media_of(path).is_some() && acc.file_role(id) >= sharing::Role::View && safe(path)
}

/// The path of picture `id` while `acc`'s person may open it, also outside the folders they chose for their
/// own Photos ([`seen`] is what those show): that choice is about their own view, not about their rights.
pub(super) fn openable(store: &crate::store::Store, acc: &sharing::Access, id: &str) -> Option<String> {
    acc.file_paths.get(id).filter(|p| opens(acc, id, p, |p| store.safe_file(p).is_some())).cloned()
}

/// [`openable`] for many pictures of one request ([`crate::store::Store::safe_file_in`]).
pub(super) fn openable_in(store: &crate::store::Store, acc: &sharing::Access, id: &str, dirs: &mut crate::store::FolderLooks) -> Option<String> {
    acc.file_paths.get(id).filter(|p| opens(acc, id, p, |p| store.safe_file_in(p, dirs))).cloned()
}

/// Whether `acc`'s person may know where picture `id` was taken.
pub(super) fn may_know_place(acc: &sharing::Access, id: &str) -> bool {
    acc.file_role(id) >= sharing::Role::Edit && acc.file_paths.get(id).is_some_and(|p| acc.folder_listed(&crate::store::parent_of(p)))
}

/// Why a picture can't be put in an album. The first that fits, in this order.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Left {
    /// In Locked or the Bin, gone, or never there: one answer for all, so an unknown id tells nothing.
    Away,
    Drive,
    /// Only to view, for somebody else's album.
    ViewOnly,
    NotInPhotos,
    Full,
}

impl Left {
    /// Its name in the answer (`left_by`) and in [`album_adding::left_words`].
    fn name(self) -> &'static str {
        match self {
            Left::Away => "away",
            Left::Drive => "drive",
            Left::ViewOnly => "view_only",
            Left::NotInPhotos => "not_in_photos",
            Left::Full => "full",
        }
    }
}

/// What became of the pictures that were asked for and not added.
#[derive(Default)]
pub(super) struct Rest {
    /// How many of them I see in the album already.
    pub there: usize,
    /// How many of the others for each cause, by its name.
    pub left: std::collections::BTreeMap<&'static str, u64>,
}

impl Rest {
    /// The words for the ones left out, or None.
    pub fn words(&self) -> Option<String> {
        album_adding::left_words(|cause| self.left.get(cause).copied().unwrap_or(0))
    }
}

/// Why picture `id` may not be put in an album, or None when it may: one I may see, never one in a shared
/// drive (review 7, M1: drive files are never shared one by one, T5). `others`: in somebody else's album,
/// so only one I may change.
pub(super) fn why_not(a: &App, acc: &sharing::Access, id: &str, others: bool) -> Option<Left> {
    let Some(path) = openable(&a.store, acc, id) else { return Some(Left::Away) };
    if acc.in_drive(&path) {
        Some(Left::Drive)
    } else if others && acc.file_role(id) < sharing::Role::Edit {
        Some(Left::ViewOnly)
    } else if !acc.photo_allowed(&a.store, &path) {
        Some(Left::NotInPhotos)
    } else {
        None
    }
}

/// What became of the pictures `ids` that weren't `added` to an album that holds `files` now: the ones I
/// see there (`shows`), and why the others stayed out. Each picture counts once.
pub(super) fn rest_of(
    ids: &[String],
    added: &[String],
    files: &[String],
    mut shows: impl FnMut(&str) -> bool,
    why: impl Fn(&str) -> Option<Left>,
) -> Rest {
    let mut done: HashSet<&String> = added.iter().collect();
    let have: HashSet<&String> = files.iter().collect();
    let mut rest = Rest::default();
    for f in ids.iter().filter(|f| done.insert(f)) {
        let cause = if !have.contains(f) {
            why(f).unwrap_or(Left::Full)
        } else if shows(f) {
            rest.there += 1;
            continue;
        } else {
            why(f).unwrap_or(Left::Away)
        };
        *rest.left.entry(cause.name()).or_default() += 1;
    }
    rest
}

/// [`seen`] over a whole library: `dirs` keeps each folder's link check, so 19k pictures do not
/// cost 19k walks down their folders, and no per-file call is made: the type is the snapshot's
/// (`acc.file_paths`). Only for ids taken from the snapshot (card 187).
pub(super) fn seen_in(a: &App, acc: &sharing::Access, id: &str, dirs: &mut std::collections::HashMap<String, bool>) -> Option<Seen> {
    seen_if(acc, id, |p| a.store.safe_listed_in(p, dirs), a)
}

/// The listed pictures (id, row, may-know-place) and how many are still being read.
pub(super) type Listed = (Vec<(String, Row, bool)>, u64);

/// Pictures as the listing shows them, newest first, and how many are still being read.
/// Card 364 slice 4c-1: a failed index read is [`Unreadable`] (the page answers 503), never an
/// empty list. Photos switched off is a real, empty answer.
pub(super) fn rows_of(a: &Shared, seen: Vec<Seen>) -> Result<Listed, Unreadable> {
    let Some(svc) = service(&a.store) else { return Ok((Vec::new(), 0)) };
    // Card 364 slice 4a: only the rows of the pictures shown (Places, Moments, Locked, an
    // album), never a map of the whole library per request.
    let by_path = index_for(&svc, seen.iter().map(|s| s.1.as_str()))?;
    let (q, w) = svc.queued();
    Ok((rows_from(&by_path, seen), (q + w) as u64))
}

/// [`rows_of`] for a shared album ([`index_in_album`]).
pub(super) fn rows_of_album(a: &Shared, seen: Vec<Seen>) -> Result<Listed, Unreadable> {
    let Some(svc) = service(&a.store) else { return Ok((Vec::new(), 0)) };
    let by_path = index_in_album(&svc, seen.iter().map(|s| s.1.as_str()))?;
    let (q, w) = svc.queued();
    Ok((rows_from(&by_path, seen), (q + w) as u64))
}

/// Tests (card 364 slice 4c-1 review): the next first-stage task of this store's Albums, Places,
/// Moments or Locked pages dies (panics), as a task that crashed would.
#[cfg(test)]
static DIE: LazyLock<std::sync::Mutex<HashSet<String>>> = LazyLock::new(Default::default);

#[cfg(test)]
pub(super) fn die_next_first_stage(store: &crate::store::Store) {
    DIE.lock().unwrap_or_else(|e| e.into_inner()).insert(store.root.display().to_string());
}

#[cfg(test)]
pub(super) fn die_if_asked(store: &crate::store::Store) {
    if DIE.lock().unwrap_or_else(|e| e.into_inner()).remove(&store.root.display().to_string()) {
        panic!("test: the first-stage task dies");
    }
}

/// The page's reply for a rows read that came back `Err`: 503 for a failed read, 500 for a task that died.
pub(super) fn rows_reply<T>(got: Result<Result<T, Unreadable>, tokio::task::JoinError>) -> Result<T, Response<Body>> {
    match got {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(Unreadable)) => Err(unreadable()),
        Err(_) => Err(error(500, "server error")),
    }
}

/// The Photos index by path, read once (card 188), so a page that lists many groups
/// (card 316: shared folders, albums and single photos) reads it once per request.
/// Rows the Drive moved outside every folder Photos shows stay hidden (card 275).
/// Card 364 slice 4a: the pages use [`index_for`]; this stays as the tests' reference.
#[cfg(test)]
pub(super) fn index_of(svc: &super::Photos) -> HashMap<String, Row> {
    let shows = svc.shows();
    svc.all_rows().into_iter().filter(|r| shows(&r.path)).map(|r| (r.path.clone(), r)).collect()
}

/// [`index_of`] for only these paths (card 341, P2-24): the same rows with the same "shown in
/// Photos" filter, but the cost follows the paths asked for, not the library.
pub(super) fn index_for<'a>(svc: &super::Photos, paths: impl IntoIterator<Item = &'a str>) -> Result<HashMap<String, Row>, Unreadable> {
    let shows = svc.shows();
    let want: Vec<&str> = paths.into_iter().collect::<HashSet<_>>().into_iter().collect();
    Ok(svc.rows_of_paths(&want)?.into_iter().filter(|r| shows(&r.path)).map(|r| (r.path.clone(), r)).collect())
}

/// [`index_for`] for the pictures of a shared album, which its own rule let through: also those outside the
/// folders anybody's own Photos shows now (that choice is about their own view). Never where Photos is off.
pub(super) fn index_in_album<'a>(svc: &super::Photos, paths: impl IntoIterator<Item = &'a str>) -> Result<HashMap<String, Row>, Unreadable> {
    let want: Vec<&str> = paths.into_iter().collect::<HashSet<_>>().into_iter().collect();
    Ok(svc.rows_of_paths(&want)?.into_iter().filter(|r| svc.covers(&r.path)).map(|r| (r.path.clone(), r)).collect())
}

/// `seen` pictures found in `by_path`, newest first, each path at most once.
pub(super) fn rows_from(by_path: &HashMap<String, Row>, seen: Vec<Seen>) -> Vec<(String, Row, bool)> {
    let mut taken = HashSet::new();
    let mut out: Vec<(String, Row, bool)> = seen
        .into_iter()
        .filter_map(|(id, path, gps)| {
            let r = by_path.get(&path)?;
            taken.insert(path).then(|| (id, r.clone(), gps))
        })
        .collect();
    // Newest first; each key made once (a sort compares each picture ~15 times at 18k).
    out.sort_by_cached_key(|(_, r, _)| {
        std::cmp::Reverse((r.meta.taken.as_deref().map(|t| t.chars().take(19).collect::<String>()).unwrap_or_default(), r.path.clone()))
    });
    out
}

/// When each picture on the Albums page was taken, by its path: only of those the index has and may show.
type Taken = HashMap<String, Option<String>>;

/// The count and cover of a card with the pictures `vis`: what [`rows_from`] and [`cover`] say, with the whole row read
/// of the newest few only.
fn count_and_cover(svc: Option<&super::Photos>, taken: &Taken, vis: &[Seen]) -> Result<(usize, Value), Unreadable> {
    let by_path: HashMap<&str, &str> = vis.iter().rev().filter(|s| taken.contains_key(&s.1)).map(|s| (s.1.as_str(), s.0.as_str())).collect();
    let day = |p: &str| taken[p].as_deref().map_or("", |t| t.char_indices().nth(19).map_or(t, |(end, _)| &t[..end]));
    let mut newest: std::collections::BinaryHeap<(&str, &str)> = by_path.keys().map(|p| (day(p), *p)).collect();
    let mut ask = 8;
    while let Some(svc) = svc.filter(|_| !newest.is_empty()) {
        let next: Vec<&str> = std::iter::from_fn(|| newest.pop()).take(ask).map(|(_, p)| p).collect();
        let rows: HashMap<String, Row> = svc.rows_of_paths(&next)?.into_iter().map(|r| (r.path.clone(), r)).collect();
        let next: Vec<(String, Row, bool)> = next.iter().filter_map(|p| Some((by_path[p].to_string(), rows.get(*p)?.clone(), false))).collect();
        let cover = cover(&next);
        if !cover.is_null() {
            return Ok((by_path.len(), cover));
        }
        ask = (ask * 4).min(2000);
    }
    Ok((by_path.len(), Value::Null))
}

/// Appends the `ids` not yet in `files` (each once, in order) while `files` holds fewer than
/// `cap`, those `ok` accepts; returns the ones appended. Card 341: one set instead of a scan of
/// the album per id (20k ids were ~2e8 compares under the lock).
pub(super) fn add_new<'a>(
    files: &mut Vec<String>,
    ids: impl IntoIterator<Item = &'a str>,
    cap: usize,
    mut ok: impl FnMut(&str) -> bool,
) -> Vec<String> {
    let mut have: HashSet<String> = files.iter().cloned().collect();
    let mut added = Vec::new();
    for f in ids {
        if files.len() >= cap {
            break;
        }
        if have.contains(f) || !ok(f) {
            continue;
        }
        have.insert(f.to_string());
        files.push(f.to_string());
        added.push(f.to_string());
    }
    added
}

pub(super) fn cover(rows: &[(String, Row, bool)]) -> Value {
    rows.iter()
        .find_map(|(id, r, g)| photo_json(r, id, *g).get("v").filter(|v| v.is_string()).map(|v| json!({"id": id, "v": v})))
        .unwrap_or(Value::Null)
}

pub async fn route(
    app: &Shared,
    m: &str,
    p: &[String],
    q: &std::collections::HashMap<String, String>,
    me: Option<auth::User>,
    body: &[u8],
) -> Response<Body> {
    if app.auth && me.is_none() {
        return error(401, "Sign in first.");
    }
    let b = body_json(body);
    let what = p.get(1).map(String::as_str);
    let id = p.get(2).cloned();
    let act = p.get(3).map(String::as_str);
    match (what, m, id, act, p.len()) {
        (Some("albums"), "GET", None, _, 2) => list_albums(app, me).await,
        (Some("albums"), "POST", None, _, 2) => create(app, me, b).await,
        (Some("albums"), "GET", Some(id), None, 3) => open_album(app, me, id).await,
        (Some("albums"), "POST", Some(id), Some(act @ ("rename" | "add" | "remove" | "delete")), 4) => change(app, me, id, act.to_string(), b).await,
        // A shared album, addressed by its owner and id (shared_albums.rs).
        (Some("albums"), "GET", Some(owner), Some(id), 4) => super::shared_albums::open(app, me, owner, id.to_string()).await,
        (Some("albums"), "POST", Some(owner), Some(id), 5) => super::shared_albums::change(app, me, owner, id.to_string(), p[4].clone(), b).await,
        (Some("places"), "GET", None, _, 2) if q.contains_key("all") => places(app, me, None, true).await,
        (Some("places"), "GET", None, _, 2) => places(app, me, q.get("place").cloned(), false).await,
        (Some("tiles"), "GET", Some(z), Some(x), 5) => super::tiles::tile(&z, x, &p[4]).await,
        (Some("events"), "GET", None, _, 2) => super::events::events(app, me, q.get("event").cloned()).await,
        _ => error(404, "not found"),
    }
}

async fn list_albums(app: &Shared, me: Option<auth::User>) -> Response<Body> {
    // Card 312 S2b: a read only (my albums file, the albums shared with me, the kept view), so it
    // runs WITHOUT the store lock; each picture's check no longer holds everyone's files up.
    let a = app.clone();
    let Ok(got) = crate::lockstat::spawn_blocking(move || {
        let a = &*a;
        #[cfg(test)]
        die_if_asked(&a.store);
        let acc = sharing::Access::cached(&a.store, a.auth, me.as_ref(), false);
        let shared = super::shared_albums::shared_with_me(a, &me);
        // A hidden album (made to share a few pictures, card 127 step 10) stays off "My albums":
        // it is listed apart, under "Shared by me".
        let mut own = Own::new(a, &acc, me.as_ref());
        let at_mine = own.sight.is_some().then(|| who(&me).to_string());
        let mine = load(a, &me)
            .into_iter()
            .map(|al| {
                let vis: Vec<Seen> = files_of(&al).iter().filter_map(|f| own.shown(&al, f).map(|p| (f.clone(), p, false))).collect();
                // The ids of the pictures I may see in it: the viewer's Info panel lists a picture's albums from these.
                let files: Vec<String> = vis.iter().map(|s| s.0.clone()).collect();
                // Shared with anyone: the Albums page says "· shared" under the card.
                // How many other people it is shared with (card 111): the card's badge shows it.
                let people = al["members"].as_array().map_or(0, Vec::len);
                let hidden = al["hidden"].as_bool() == Some(true);
                (al["id"].clone(), al["name"].clone(), vis, files, people, hidden)
            })
            .collect::<Vec<_>>();
        drop(own);
        (mine, shared, at_mine, acc, me)
    })
    .await
    else {
        return error(500, "server error");
    };
    let app = app.clone();
    let got = crate::lockstat::spawn_blocking(move || -> Result<_, Unreadable> {
        let (mine, shared, at_mine, acc, me) = got;
        let mut own = Own::new(&app, &acc, me.as_ref());
        // Card 341: the index is read ONCE for every album on the page (it was read per album:
        // 30 albums at 100k photos meant 30 whole-index reads per page open). Card 364 slice 4a:
        // and only the rows of the pictures in these albums, never the whole library.
        // Card 364 slice 4c-1: a failed read is 503, never albums of 0 pictures. Photos off: no rows.
        // Of each picture only when it was taken; its whole row only for a cover.
        let svc = service(&app.store);
        let taken: Taken = match &svc {
            Some(svc) => {
                let read =
                    |vis: Vec<&Seen>| svc.taken_of_paths(&vis.iter().map(|s| s.1.as_str()).collect::<HashSet<_>>().into_iter().collect::<Vec<_>>());
                let (shows, in_album) = (svc.shows(), at_mine.is_some());
                let mut rows: Taken = read(mine.iter().flat_map(|m| &m.2).collect())?
                    .into_iter()
                    .filter(|(p, _)| if in_album { svc.covers(p) } else { shows(p) })
                    .collect();
                rows.extend(read(shared.iter().flat_map(|s| &s.1).collect())?.into_iter().filter(|(p, _)| svc.covers(p)));
                rows
            }
            None => HashMap::new(),
        };
        let (mut out, mut by_me) = (Vec::new(), Vec::new());
        for (id, name, vis, files, people, hidden) in mine {
            let (count, cover) = count_and_cover(svc.as_deref(), &taken, &vis)?;
            let mut card = json!({"id": id, "name": name, "count": count, "cover": cover, "files": files, "shared": people > 0, "people": people});
            if let Some(me) = &at_mine {
                let at = format!("{me}/{}", card["id"].as_str().unwrap_or_default());
                // Asked of the cover alone: a card shows no other picture.
                let c = card["cover"]["id"].as_str().and_then(|c| vis.iter().find(|s| s.0 == c));
                if c.is_some_and(|(id, path, _)| own.asked_by_album(id, path)) {
                    card["cover_album"] = json!(at);
                }
                card["at"] = json!(at);
            }
            if hidden { by_me.push(card) } else { out.push(card) }
        }
        // Albums other people shared with me: no file ids (the Info panel lists only my own albums).
        let shared = shared
            .into_iter()
            .map(|(mut card, vis)| {
                let (count, cover) = count_and_cover(svc.as_deref(), &taken, &vis)?;
                card["count"] = json!(count);
                card["cover"] = cover;
                Ok(card)
            })
            .collect::<Result<Vec<_>, Unreadable>>()?;
        Ok((out, by_me, shared))
    })
    .await;
    let (out, by_me, shared) = match rows_reply(got) {
        Ok(got) => got,
        Err(e) => return e,
    };
    send_json(&json!({"albums": out, "shared_by_me": by_me, "shared": shared}), 200)
}

async fn create(app: &Shared, me: Option<auth::User>, b: Value) -> Response<Body> {
    let r = blocking(app, move |a| -> Result<Value, Response<Body>> {
        let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
        let name = clean_name(&b)?;
        // Optionally with pictures to start with (the ones I may see).
        let mut files: Vec<String> = Vec::new();
        let ids = ids_of(&b)?;
        add_new(&mut files, ids.iter().map(String::as_str), MAX_FILES, |f| why_not(a, &acc, f, false).is_none());
        let rest = rest_of(&ids, &files, &files, |_| true, |f| why_not(a, &acc, f, false));
        let mut all = load(a, &me);
        if all.len() >= MAX_ALBUMS {
            return Err(error(400, "That's the most albums one person can have."));
        }
        let id = crate::store::random_hex(6);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let files_n = files.len();
        let mut al = json!({"id": id, "name": name, "created": now, "files": files});
        if b["hidden"].as_bool() == Some(true) {
            al["hidden"] = json!(true);
        }
        all.push(al);
        save(a, &me, all)?;
        Ok(json!({"id": id, "name": name, "count": files_n, "there": rest.there, "left": rest.words(), "left_by": rest.left}))
    })
    .await;
    match r {
        Some(Ok(v)) => send_json(&v, 200),
        Some(Err(e)) => e,
        None => error(500, "server error"),
    }
}

async fn open_album(app: &Shared, me: Option<auth::User>, id: String) -> Response<Body> {
    let stars = stars_of(app, me.as_ref()).await;
    let got = blocking(app, move |a| -> Result<(Value, Vec<Seen>, HashSet<String>), Response<Body>> {
        let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
        let al = load(a, &me).into_iter().find(|al| al["id"] == id.as_str()).ok_or_else(|| error(404, "no such album"))?;
        let vis: Vec<Seen> = files_of(&al).iter().filter_map(|f| seen(a, &acc, f)).collect();
        // The pictures I put in that not everyone in it sees (shared_albums.rs).
        let mine = |f: &&Seen| al["added"][&f.0].as_str().is_none() && !acc.may_pass_on(&f.0);
        let view_only = if super::shared_albums::is_shared(&al) { vis.iter().filter(mine).map(|s| s.0.clone()).collect() } else { HashSet::new() };
        // The owner's own view also lists who the album is shared with (the Share dialog and the album header).
        let mut al = al;
        if let Some(u) = &me {
            al["members"] = super::shared_albums::people(a, &u.username, &al);
        }
        Ok((al, vis, view_only))
    })
    .await;
    let (al, vis, view_only) = match got {
        Some(Ok(g)) => g,
        Some(Err(e)) => return e,
        None => return error(500, "server error"),
    };
    let app = app.clone();
    let (rows, waiting) = match rows_reply(crate::lockstat::spawn_blocking(move || rows_of(&app, vis)).await) {
        Ok(got) => got,
        Err(e) => return e,
    };
    let mut photos: Vec<Value> = rows.iter().map(|(id, r, g)| photo_json(r, id, *g)).collect();
    mark_stars(&mut photos, &stars);
    let note = super::shared_albums::view_only_words(rows.iter().filter(|r| view_only.contains(&r.0)).count(), false);
    send_json(&json!({"id": al["id"], "name": al["name"], "members": al["members"], "photos": photos, "waiting": waiting, "note": note}), 200)
}

async fn change(app: &Shared, me: Option<auth::User>, id: String, act: String, b: Value) -> Response<Body> {
    let r = blocking(app, move |a| -> Result<Value, Response<Body>> {
        let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
        let mut all = load(a, &me);
        let at = all.iter().position(|al| al["id"] == id.as_str()).ok_or_else(|| error(404, "no such album"))?;
        let ids = ids_of(&b)?;
        let mut own = Own::new(a, &acc, me.as_ref());
        let mut added = 0;
        let mut rest = Rest::default();
        let mut note = None;
        // The ids this call really changed (an undo must undo only those).
        let mut changed: Vec<String> = Vec::new();
        match act.as_str() {
            "delete" => {
                all.remove(at);
            }
            "rename" => all[at]["name"] = Value::String(clean_name(&b)?),
            "add" if b["undo"].as_bool() == Some(true) => {
                changed = super::shared_albums::put_back(&mut all[at], &ids, who(&me))?;
                added = changed.len();
            }
            "add" => {
                let mut files = files_of(&all[at]);
                // Only pictures I may see (no hint about files I may not).
                changed = add_new(&mut files, ids.iter().map(String::as_str), MAX_FILES, |f| why_not(a, &acc, f, false).is_none());
                added = changed.len();
                all[at]["files"] = json!(files);
                super::shared_albums::forget_removed(&mut all[at], &changed);
                if super::shared_albums::is_shared(&all[at]) {
                    note = super::shared_albums::view_only_words(changed.iter().filter(|f| !acc.may_pass_on(f)).count(), true);
                }
                // There already: as the album's page at its own address shows it to me.
                let shows = |f: &str| own.of(&all[at], f).is_some();
                rest = rest_of(&ids, &changed, &files_of(&all[at]), shows, |f| why_not(a, &acc, f, false));
            }
            _ => changed = super::shared_albums::take_out(&mut all[at], &ids, who(&me)),
        }
        let out = if act == "delete" {
            json!({"deleted": true})
        } else {
            // `added`: how many were new (pictures already in the album aren't added twice).
            // `note`: what the people it is shared with won't all see, or null.
            // `there`: how many of the ones asked for were in it already; `left`: what to tell about the rest, or null;
            // `left_by`: how many for each cause, for an app that adds up several answers.
            // `count`: the pictures I see in it, as on its page and its card.
            let count = files_of(&all[at]).iter().filter(|f| own.shown(&all[at], f).is_some()).count();
            json!({"id": all[at]["id"], "name": all[at]["name"], "count": count, "added": added,
                "there": rest.there, "left": rest.words(), "left_by": rest.left, "ids": changed, "note": note})
        };
        save(a, &me, all)?;
        Ok(out)
    })
    .await;
    match r {
        Some(Ok(v)) => send_json(&v, 200),
        Some(Err(e)) => e,
        None => error(500, "server error"),
    }
}

/// The place cards, one place's pictures (`place`), or (`all`, for the map) every picture with a
/// position plus the optional detailed tile source.
async fn places(app: &Shared, me: Option<auth::User>, place: Option<String>, all: bool) -> Response<Body> {
    let stars = stars_of(app, me.as_ref()).await;
    // Pictures whose position I may know: ids by path, from the kept view and WITHOUT the store
    // lock (card 312 S2b: a read only; each picture's check used to hold everyone's files up).
    let a = app.clone();
    let Ok(mine) = crate::lockstat::spawn_blocking(move || {
        let a = &*a;
        #[cfg(test)]
        die_if_asked(&a.store);
        let acc = sharing::Access::cached(&a.store, a.auth, me.as_ref(), false);
        // The one Photos rule (card 345 S2): my library only, and only where I may know the place.
        let lib = service(&a.store).map(|svc| Visible::library(a, &acc, &svc)).unwrap_or_default();
        lib.into_iter().filter(|s| s.2).collect::<Vec<Seen>>()
    })
    .await
    else {
        return error(500, "server error");
    };
    let app = app.clone();
    let got = crate::lockstat::spawn_blocking(move || -> Result<_, Unreadable> {
        let (rows, waiting) = rows_of(&app, mine)?;
        let mut cache: HashMap<(i64, i64), String> = HashMap::new();
        let mut groups: Vec<(String, Vec<Pic>)> = Vec::new();
        for x in rows {
            let Some((lat, lon)) = x.1.meta.lat.zip(x.1.meta.lon) else { continue };
            let name = cache.entry(((lat * 20.0).round() as i64, (lon * 20.0).round() as i64)).or_insert_with(|| place_name(lat, lon)).clone();
            match groups.iter_mut().find(|g| g.0 == name) {
                Some(g) => g.1.push(x),
                None => groups.push((name, vec![x])),
            }
        }
        groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
        Ok((groups, waiting))
    })
    .await;
    let (groups, waiting) = match rows_reply(got) {
        Ok(got) => got,
        Err(e) => return e,
    };
    if all {
        let mut photos: Vec<Value> = groups.iter().flat_map(|g| g.1.iter()).map(|(id, r, gps)| photo_json(r, id, *gps)).collect();
        mark_stars(&mut photos, &stars);
        return send_json(&json!({"photos": photos, "tiles": super::tiles::info(), "waiting": waiting}), 200);
    }
    if let Some(name) = place {
        let Some(g) = groups.iter().find(|g| g.0 == name) else { return error(404, "no such place") };
        let mut photos: Vec<Value> = g.1.iter().map(|(id, r, gps)| photo_json(r, id, *gps)).collect();
        mark_stars(&mut photos, &stars);
        return send_json(&json!({"place": name, "photos": photos, "waiting": waiting}), 200);
    }
    let out: Vec<Value> = groups.iter().map(|(n, rows)| json!({"name": n, "count": rows.len(), "cover": cover(rows)})).collect();
    send_json(&json!({"places": out, "waiting": waiting}), 200)
}

#[cfg(test)]
mod tests {
    use super::place_name;

    #[test]
    fn towns_name_places_offline() {
        assert!(place_name(51.51, -0.12).starts_with("London"), "{}", place_name(51.51, -0.12));
        assert_eq!(place_name(-60.0, -100.0), "60.0°S, 100.0°W");
    }
}

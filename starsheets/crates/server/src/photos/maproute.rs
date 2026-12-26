//! The detailed world map over HTTP (card 45), for signed-in people:
//! - `GET /api/photos/map`: `{"map": {"version", "level", "name", "credit", "link", "sizes"}}`, or
//!   `{"map": null}` when this server has no map file (the app then shows its built-in map).
//! - `GET /api/photos/map/{version}/{z}/{x}/{y}.png?px=640`: a picture, 512 points wide.
//! - `GET /api/photos/map/{version}/{z}/{x}/{y}.names`: the places on one piece (up to `level`).
//! - `POST /api/photos/map/download|stop|discard|remove` `{"id": "<first eight of the checksum>"}`:
//!   the server's owner adds or takes away a larger map (mapget.rs). Answered with the new state.
//!
//! The state holds `detail` too. For the owner: every map with its size, the download, the free
//! space. For everybody else only `{"owner": false}`: how full the server is is not theirs to see.
//!
//! The version names the file and the way it is drawn, so browsers may keep what they got for good.
//! Another version than the one in use is answered with 409: ask for the state again. When too many
//! wait already the answer is 202: ask again a little later.
//!
//! WHICH PIECES SOMEBODY ASKS FOR SHOWS WHERE THEIR PICTURES ARE. Nothing here may write an address,
//! a level or a number to a log or a file, errors included.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use axum::body::{Body, Bytes};
use axum::http::{Response, header};
use serde_json::{Value, json};

use super::mapdraw::{self, SIZES, STYLE};
use super::mapfile::{Bad, MapFile};
use super::mapget::Maps;
use super::mappiece::Piece;
use crate::store::Store;
use crate::{Shared, auth, error, send_json};

/// The closest level a picture is drawn for: the app's closest zoom (18) in 512-point pictures.
const MAX_Z: u8 = 17;
/// Requests that may wait for a free drawing place; the next one is told to come back.
pub(super) const MOST_WAITING: usize = 48;
/// Of those, one person's: the app itself asks for four at a time in each tab.
pub(super) const MOST_WAITING_EACH: usize = MOST_WAITING / 2;
/// Memory for unpacked pieces and for finished pictures (bytes).
const PIECES_KEPT: usize = 24 << 20;
const REPLIES_KEPT: usize = 16 << 20;

pub const CREDIT: &str = "© OpenStreetMap";
pub const CREDIT_LINK: &str = "https://www.openstreetmap.org/copyright";

/// Things made lately, within a budget of bytes: the one used longest ago goes first.
pub(super) struct Kept<K, V> {
    map: HashMap<K, (V, usize, u64)>,
    total: usize,
    most: usize,
    tick: u64,
}

impl<K: Eq + Hash + Clone, V: Clone> Kept<K, V> {
    pub(super) fn new(most: usize) -> Self {
        Kept { map: HashMap::new(), total: 0, most, tick: 0 }
    }
    pub(super) fn get(&mut self, k: &K) -> Option<V> {
        self.tick += 1;
        let e = self.map.get_mut(k)?;
        e.2 = self.tick;
        Some(e.0.clone())
    }
    /// Keeps `v`, which takes `size` bytes; one that would push out most of the others isn't kept.
    pub(super) fn put(&mut self, k: K, v: V, size: usize) {
        if size > self.most / 2 {
            return;
        }
        self.tick += 1;
        if let Some(old) = self.map.insert(k, (v, size, self.tick)) {
            self.total -= old.1;
        }
        self.total += size;
        while self.total > self.most {
            let Some(k) = self.map.iter().min_by_key(|e| e.1.2).map(|e| e.0.clone()) else { return };
            if let Some(e) = self.map.remove(&k) {
                self.total -= e.1;
            }
        }
    }
    #[cfg(test)]
    pub(super) fn total(&self) -> usize {
        self.total
    }
}

/// What is asked for on one place of the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum What {
    Picture(u32),
    Names,
}
type Spot = (What, u8, u32, u32);
/// Unpacked pieces by level, column and row; None: nothing there (open sea).
type Pieces = Kept<(u8, u32, u32), Arc<Option<Piece>>>;

/// A map in use, with what was made of it lately.
pub(super) struct Map {
    file: MapFile,
    version: String,
    pieces: Mutex<Pieces>,
    replies: Mutex<Kept<Spot, Bytes>>,
    /// A damaged piece was reported (once is enough, and the report doesn't say which).
    told: AtomicBool,
    /// Requests waiting for their turn, or being drawn.
    pub(super) waiting: AtomicUsize,
    /// The same for each person, so that one can't fill every place.
    waiting_by: Mutex<HashMap<String, usize>>,
}

impl Map {
    pub(super) fn new(file: MapFile) -> Map {
        let version = format!("{}-{STYLE}", file.version);
        Map {
            file,
            version,
            pieces: Mutex::new(Kept::new(PIECES_KEPT)),
            replies: Mutex::new(Kept::new(REPLIES_KEPT)),
            told: AtomicBool::new(false),
            waiting: AtomicUsize::new(0),
            waiting_by: Mutex::default(),
        }
    }

    fn piece(&self, z: u8, x: u32, y: u32) -> Result<Arc<Option<Piece>>, Bad> {
        let k = (z, x, y);
        if let Some(p) = self.pieces.lock().unwrap_or_else(|e| e.into_inner()).get(&k) {
            return Ok(p);
        }
        let p = Arc::new(match self.file.piece(z, x, y)? {
            Some(b) => Some(Piece::read(&b)?),
            None => None,
        });
        let size = p.as_ref().as_ref().map_or(64, Piece::weight);
        self.pieces.lock().unwrap_or_else(|e| e.into_inner()).put(k, p.clone(), size);
        Ok(p)
    }

    fn kept(&self, s: &Spot) -> Option<Bytes> {
        self.replies.lock().unwrap_or_else(|e| e.into_inner()).get(s)
    }

    /// Draws a picture or lists the names, and remembers the answer.
    fn make(&self, s: Spot) -> Result<Bytes, Bad> {
        if let Some(b) = self.kept(&s) {
            return Ok(b);
        }
        let (what, z, x, y) = s;
        let level = z.min(self.file.level);
        let up = z - level;
        let p = self.piece(level, x >> up, y >> up)?;
        let b = Bytes::from(match what {
            What::Picture(px) => mapdraw::draw(p.as_ref().as_ref(), level, z, x, y, px)?,
            What::Names => {
                let names = p.as_ref().as_ref().map_or(&[][..], |p| &p.names[..]);
                serde_json::to_vec(&json!({"names": names})).map_err(|_| "the names couldn't be written")?
            }
        });
        self.replies.lock().unwrap_or_else(|e| e.into_inner()).put(s, b.clone(), b.len());
        Ok(b)
    }
}

/// The maps of this server: looked for (and the checksum of the one that came with it checked) at
/// the first question.
fn maps(store: &Store) -> Arc<Maps> {
    #[cfg(test)]
    if let Some(m) = super::tests::maproute_tests::maps_of(&store.root) {
        return m;
    }
    // A program is one server; the tests run many side by side.
    type Found = Arc<OnceLock<Arc<Maps>>>;
    static ALL: LazyLock<Mutex<HashMap<PathBuf, Found>>> = LazyLock::new(Mutex::default);
    let one = ALL.lock().unwrap_or_else(|e| e.into_inner()).entry(store.root.clone()).or_default().clone();
    one.get_or_init(|| Maps::open(&super::cache_root(store))).clone()
}

/// Pictures drawn at the same time: at most half the processor, so other pages keep their share.
static DRAWING: LazyLock<Arc<tokio::sync::Semaphore>> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    Arc::new(tokio::sync::Semaphore::new((cores / 2).max(1)))
});

/// A place in the queue, given back when dropped (also when the person went away).
pub(super) struct Waiting<'a>(&'a Map, String);
impl Waiting<'_> {
    pub(super) fn new<'a>(map: &'a Map, who: &str) -> Option<Waiting<'a>> {
        let all = map.waiting.fetch_add(1, Ordering::SeqCst);
        let own = {
            let mut by = map.waiting_by.lock().unwrap_or_else(|e| e.into_inner());
            let n = by.entry(who.to_string()).or_insert(0);
            *n += 1;
            *n
        };
        let w = Waiting(map, who.to_string());
        // Without accounts everybody is the same person.
        let each = if who.is_empty() { MOST_WAITING } else { MOST_WAITING_EACH };
        (all < MOST_WAITING && own <= each).then_some(w)
    }
}
impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.waiting.fetch_sub(1, Ordering::SeqCst);
        let mut by = self.0.waiting_by.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = by.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                by.remove(&self.1);
            }
        }
    }
}

/// `{z}/{x}/{y}.png` or `.names`, checked: a real place on the map, not a path.
fn spot(z: &str, x: &str, y: &str, px: Option<&str>, level: u8) -> Option<Spot> {
    let (y, what) = match (y.strip_suffix(".png"), y.strip_suffix(".names")) {
        (Some(y), _) => (y, What::Picture(px.map_or(Some(SIZES[0]), |p| p.parse().ok()).filter(|p| SIZES.contains(p))?)),
        (_, Some(y)) => (y, What::Names),
        _ => return None,
    };
    let number = |s: &str| if s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()) { s.parse::<u32>().ok() } else { None };
    let (z, x, y) = (u8::try_from(number(z)?).ok()?, number(x)?, number(y)?);
    let deepest = if what == What::Names { level } else { MAX_Z };
    (z <= deepest && x >> z == 0 && y >> z == 0).then_some((what, z, x, y))
}

fn state(map: Option<&Map>, detail: Value) -> Value {
    json!({"detail": detail, "map": map.map(|m| json!({
        "version": m.version, "level": m.file.level, "name": m.file.name, "credit": CREDIT, "link": CREDIT_LINK, "sizes": SIZES,
    }))})
}

pub async fn route(app: &Shared, m: &str, p: &[String], q: &HashMap<String, String>, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    if app.auth && me.is_none() {
        return error(401, "Sign in first.");
    }
    let change = m == "POST" && p.len() == 3 && ["download", "stop", "discard", "remove"].contains(&p[2].as_str());
    if m != "GET" && !change {
        return error(405, "use GET");
    }
    let owner = super::is_owner(app.auth, me.as_ref());
    // STARBASE_MAP_TILES wins: whoever set it keeps the map they chose.
    let outside = super::tiles::source().is_some();
    if change {
        if !owner {
            return error(403, "Only the owner of this server can change its map.");
        }
        let Some(id) = serde_json::from_slice::<Value>(body).ok().and_then(|v| v["id"].as_str().map(str::to_string)) else {
            return error(400, "Say which map.");
        };
        let (store, what) = (app.store.clone(), p[2].clone());
        return blocking(move || {
            let maps = maps(&store);
            let r = match what.as_str() {
                "download" if outside => Err((409, "This server shows a map from another place (STARBASE_MAP_TILES).".to_string())),
                "download" => maps.start(&id),
                "stop" => maps.stop(&id),
                "discard" => maps.discard(&id),
                _ => maps.remove(&id),
            };
            match r {
                Ok(()) => send_json(&whole(&maps, owner, outside), 200),
                Err((code, why)) => error(code, &why),
            }
        })
        .await;
    }
    let store = app.store.clone();
    if p.len() == 2 {
        // The first question reads the file that came with Starbase once, for its checksum.
        return blocking(move || send_json(&whole(&maps(&store), owner, outside), 200)).await;
    }
    let map = match crate::lockstat::spawn_blocking(move || maps(&store).in_use()).await {
        Ok(m) => m,
        Err(_) => return error(500, "server error"),
    };
    let Some(map) = map else { return error(404, "no detailed map on this server") };
    let [_, _, version, z, x, y] = p else { return error(404, "not found") };
    if *version != map.version {
        return error(409, "another map is in use now");
    }
    let Some(s) = spot(z, x, y, q.get("px").map(String::as_str), map.file.level) else { return error(400, "not a place on the map") };
    if let Some(b) = map.kept(&s) {
        return found(s, b);
    }
    let made = {
        let Some(_place) = Waiting::new(&map, me.as_ref().map_or("", |u| u.username.as_str())) else { return busy() };
        let Ok(turn) = DRAWING.clone().acquire_owned().await else { return error(500, "server error") };
        let map = map.clone();
        crate::lockstat::spawn_blocking(move || {
            // Held until the drawing is done, also when nobody waits for it any more.
            let _turn = turn;
            map.make(s)
        })
        .await
    };
    match made {
        Ok(Ok(b)) => found(s, b),
        failed => {
            let why = if let Ok(Err(why)) = failed { why } else { "drawing stopped" };
            if !map.told.swap(true, Ordering::Relaxed) {
                eprintln!("part of the world map can't be shown: {why}");
            }
            error(500, "this part of the map is damaged")
        }
    }
}

/// The state of the map as this person may see it.
fn whole(maps: &Maps, owner: bool, outside: bool) -> Value {
    let map = if outside { None } else { maps.in_use() };
    let mut detail = if owner { maps.state(outside) } else { json!({"outside": outside}) };
    detail["owner"] = json!(owner);
    state(map.as_deref(), detail)
}

/// Work that reads or changes the disk, away from the threads that answer everybody.
async fn blocking(f: impl FnOnce() -> Response<Body> + Send + 'static) -> Response<Body> {
    crate::lockstat::spawn_blocking(f).await.unwrap_or_else(|_| error(500, "server error"))
}

fn found(s: Spot, b: Bytes) -> Response<Body> {
    let kind = if s.0 == What::Names { "application/json; charset=utf-8" } else { "image/png" };
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, kind)
        .header(header::CACHE_CONTROL, "private, max-age=31536000, immutable")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(b))
        .unwrap()
}

/// 202, as for a preview still being made: the app asks again.
fn busy() -> Response<Body> {
    send_json(&json!({"busy": true}), 202)
}

//! The detailed world map over HTTP (card 45), for signed-in people:
//! - `GET /api/photos/map`: `{"map": {"version", "level", "name", "credit", "link", "sizes"}}`, or
//!   `{"map": null}` when this server has no map file (the app then shows its built-in map).
//! - `GET /api/photos/map/{version}/{z}/{x}/{y}.png?px=640`: a picture, 512 points wide.
//! - `GET /api/photos/map/{version}/{z}/{x}/{y}.names`: the places on one piece (up to `level`).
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
use std::sync::{Arc, LazyLock, Mutex};

use axum::body::{Body, Bytes};
use axum::http::{Response, header};
use serde_json::{Value, json};

use super::mapdraw::{self, SIZES, STYLE};
use super::mapfile::{self, Bad, MapFile};
use super::mappiece::Piece;
use crate::{Shared, auth, error, send_json};

/// The closest level a picture is drawn for: the app's closest zoom (18) in 512-point pictures.
const MAX_Z: u8 = 17;
/// Requests that may wait for a free drawing place; the next one is told to come back.
pub(super) const MOST_WAITING: usize = 48;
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

/// The map this server uses: found (and its checksum checked) at the first question.
fn in_use(root: &std::path::Path) -> Option<Arc<Map>> {
    static MAP: LazyLock<Option<Arc<Map>>> = LazyLock::new(|| mapfile::best(&mapfile::folder(), &mapfile::known()).map(|f| Arc::new(Map::new(f))));
    #[cfg(test)]
    if let Some(m) = super::tests::maproute_tests::map_of(root) {
        return Some(m);
    }
    let _ = root;
    MAP.clone()
}

/// Pictures drawn at the same time: at most half the processor, so other pages keep their share.
static DRAWING: LazyLock<Arc<tokio::sync::Semaphore>> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    Arc::new(tokio::sync::Semaphore::new((cores / 2).max(1)))
});

/// A place in the queue, given back when dropped (also when the person went away).
struct Waiting<'a>(&'a AtomicUsize);
impl Waiting<'_> {
    fn new(n: &AtomicUsize) -> Option<Waiting<'_>> {
        let w = Waiting(n);
        (n.fetch_add(1, Ordering::SeqCst) < MOST_WAITING).then_some(w)
    }
}
impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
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

fn state(map: Option<&Map>) -> Value {
    json!({"map": map.map(|m| json!({
        "version": m.version, "level": m.file.level, "name": m.file.name, "credit": CREDIT, "link": CREDIT_LINK, "sizes": SIZES,
    }))})
}

pub async fn route(app: &Shared, m: &str, p: &[String], q: &HashMap<String, String>, me: Option<auth::User>) -> Response<Body> {
    if app.auth && me.is_none() {
        return error(401, "Sign in first.");
    }
    if m != "GET" {
        return error(405, "use GET");
    }
    let root = app.store.root.clone();
    // The first question reads the whole file once, for its checksum.
    let map = match crate::lockstat::spawn_blocking(move || in_use(&root)).await {
        Ok(m) => m,
        Err(_) => return error(500, "server error"),
    };
    if p.len() == 2 {
        // STARBASE_MAP_TILES wins: whoever set it keeps the map they chose.
        let map = if super::tiles::source().is_some() { None } else { map };
        return send_json(&state(map.as_deref()), 200);
    }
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
        let Some(_place) = Waiting::new(&map.waiting) else { return busy() };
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

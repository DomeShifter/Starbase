//! Photos → Places as a world map: a built-in offline base map (Natural Earth, public domain,
//! built by scripts/worldmap.py into assets/worldmap.bin), over it the detailed map of this server
//! (finemap.rs) or the tiles an installer chose (`STARBASE_MAP_TILES`), and the pictures stacked where they were taken. Clicking a
//! stack opens it in a panel along the bottom of the map: three rows of small pictures, newest
//! first, scrolling up and down, with the library's date slider on the right when the stack has more
//! than three rows; a picture there opens the viewer.

// The stack and strip rects are kept for the web test hook only.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::collections::HashMap;
use std::sync::OnceLock;

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use serde_json::Value as Json;
#[cfg(any(test, target_arch = "wasm32"))]
use serde_json::json;

use super::{Got, PhotoMode, Pic, SMALL, Viewer, scrub};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// The map's own palette: dark, so Photo Mode's dark theme carries on into it.
const SEA: Color32 = crate::theme::rgb(starbase_design::current::photos::MAP_SEA);
const LAND: Color32 = crate::theme::rgb(starbase_design::current::photos::MAP_LAND);
const COAST: Color32 = crate::theme::rgb(starbase_design::current::photos::MAP_COAST);
const BORDER: Color32 = crate::theme::rgb(starbase_design::current::photos::MAP_BORDER);
const LABEL: Color32 = crate::theme::rgb(starbase_design::current::photos::MAP_LABEL);
/// Stacks closer than this on screen (points) become one.
const CLUSTER: f32 = 72.0;
/// A stack's cover side.
const THUMB: f32 = 56.0;
/// A marker's square while its picture loads (never white).
const MARKER_GREY: Color32 = crate::theme::rgb(starbase_design::current::photos::MAP_MARKER);
/// Width of each half of the List/Map switch, and its height.
/// Each half of the List | Map switch is at least this wide (the shared switch grows for longer words).
const SWITCH_W: f32 = 64.0;
/// Gap between the map edge and the controls on it.
const EDGE: f32 = 12.0;
/// How wide "Map detail" is over the map, when there is room.
const DETAIL_W: f32 = 400.0;
const MIN_ZOOM: f32 = 0.0;
const MAX_ZOOM: f32 = 18.0;
/// The offline preview needs a wide enough view for the bundled map's regional detail.
const MINI_OVERVIEW_ZOOM: f32 = 6.0;
const MINI_TILE_ZOOM: f32 = 11.0;
/// The Places map's zoom when opened from the small map.
const PLACES_ZOOM: f32 = 13.0;
/// The closest the map goes by itself to show all pictures.
const FIT_ZOOM: f32 = 14.0;
/// Past this zoom the built-in map shows its close-up band (1:50m).
const CLOSE_UP: f32 = 2.6;
/// Detailed tiles (when the server has them) take over from this zoom.
const TILES_FROM: f32 = 3.0;

/// Rows of pictures the open panel shows at once.
const STRIP_ROWS: f32 = 3.0;
/// The gap between the panel's pictures, both ways.
const STRIP_GAP: f32 = 6.0;
/// A full row is widened up to this much to end flush right (its pictures are cropped a little).
const STRIP_STRETCH: f32 = 1.25;

const WORLD: &[u8] = include_bytes!("../../../assets/worldmap.bin");

/// One decoded layer: lines in Web Mercator (0..1 both ways).
struct Layer {
    kind: u8,
    band: u8,
    items: Vec<Vec<[f32; 2]>>,
}

/// A label: a place name at a position.
struct Label {
    at: [f32; 2],
    rank: u8,
    name: String,
}

/// A filled layer, triangulated once: vertices, triangles, and each polygon's box and range.
#[derive(Default)]
struct Fill {
    pts: Vec<[f32; 2]>,
    tris: Vec<u32>,
    /// (box min, box max, first triangle index, end)
    parts: Vec<([f32; 2], [f32; 2], usize, usize)>,
}

struct World {
    layers: Vec<Layer>,
    labels: Vec<Label>,
    /// Land and lakes for bands 0 and 1: [band][0 land, 1 lake].
    fills: [[OnceLock<Fill>; 2]; 2],
}

fn varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let c = *b.get(*at)?;
        *at += 1;
        v |= u64::from(c & 0x7F) << shift;
        if c & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn unzig(n: u64) -> i64 {
    ((n >> 1) as i64) ^ -((n & 1) as i64)
}

const Q: f32 = (1u32 << 20) as f32;

/// Reads the "SBMAP1" map (format: scripts/worldmap.py).
fn decode(b: &[u8]) -> Option<(Vec<Layer>, Vec<Label>)> {
    let rest = b.strip_prefix(b"SBMAP1")?;
    let mut at = 1;
    let (mut layers, mut labels) = (Vec::new(), Vec::new());
    for _ in 0..*rest.first()? {
        let (kind, band) = (*rest.get(at)?, *rest.get(at + 1)?);
        at += 2;
        let n = varint(rest, &mut at)?;
        let mut items = Vec::new();
        for _ in 0..n {
            if kind == 3 {
                let x = varint(rest, &mut at)? as f32 / Q;
                let y = varint(rest, &mut at)? as f32 / Q;
                let rank = *rest.get(at)?;
                at += 1;
                let len = varint(rest, &mut at)? as usize;
                let name = String::from_utf8_lossy(rest.get(at..at + len)?).into_owned();
                at += len;
                labels.push(Label { at: [x, y], rank, name });
                continue;
            }
            let m = varint(rest, &mut at)?.min(1 << 20) as usize;
            let (mut x, mut y) = (0i64, 0i64);
            let mut pts = Vec::with_capacity(m);
            for _ in 0..m {
                x += unzig(varint(rest, &mut at)?);
                y += unzig(varint(rest, &mut at)?);
                pts.push([x as f32 / Q, y as f32 / Q]);
            }
            items.push(pts);
        }
        if kind != 3 {
            layers.push(Layer { kind, band, items });
        }
    }
    Some((layers, labels))
}

fn world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let (layers, labels) = decode(WORLD).unwrap_or_default();
        World { layers, labels, fills: Default::default() }
    })
}

impl World {
    fn fill(&self, band: u8, kind: u8) -> &Fill {
        self.fills[band as usize][kind as usize].get_or_init(|| {
            let mut f = Fill::default();
            for l in self.layers.iter().filter(|l| l.band == band && l.kind == kind) {
                for ring in &l.items {
                    let base = f.pts.len() as u32;
                    let first = f.tris.len();
                    f.tris.extend(triangulate(ring).into_iter().map(|i| base + i));
                    f.pts.extend_from_slice(ring);
                    let (lo, hi) = bounds(ring);
                    f.parts.push((lo, hi, first, f.tris.len()));
                }
            }
            f
        })
    }
}

fn bounds(pts: &[[f32; 2]]) -> ([f32; 2], [f32; 2]) {
    pts.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
}

fn cross(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Ear clipping of one ring (closed or not): triangle corner indexes into `ring`. Rings that
/// simplification made slightly self-touching still finish (a stuck corner is cut anyway).
pub(super) fn triangulate(ring: &[[f32; 2]]) -> Vec<u32> {
    let mut n = ring.len();
    if n > 1 && ring[0] == ring[n - 1] {
        n -= 1;
    }
    if n < 3 {
        return Vec::new();
    }
    let area: f32 = (0..n).map(|i| cross([0.0, 0.0], ring[i], ring[(i + 1) % n])).sum();
    let mut idx: Vec<u32> = (0..n as u32).collect();
    if area < 0.0 {
        idx.reverse();
    }
    let p = |i: u32| ring[i as usize];
    let mut out = Vec::with_capacity(3 * n);
    let (mut i, mut tries) = (0usize, 0usize);
    while idx.len() > 3 {
        let m = idx.len();
        let (a, b, c) = (idx[(i + m - 1) % m], idx[i % m], idx[(i + 1) % m]);
        let (pa, pb, pc) = (p(a), p(b), p(c));
        let convex = cross(pa, pb, pc) > 0.0;
        let ear = convex && {
            let lo = [pa[0].min(pb[0]).min(pc[0]), pa[1].min(pb[1]).min(pc[1])];
            let hi = [pa[0].max(pb[0]).max(pc[0]), pa[1].max(pb[1]).max(pc[1])];
            !idx.iter().any(|&k| {
                let q = p(k);
                k != a
                    && k != b
                    && k != c
                    && q[0] >= lo[0]
                    && q[0] <= hi[0]
                    && q[1] >= lo[1]
                    && q[1] <= hi[1]
                    && cross(pa, pb, q) >= 0.0
                    && cross(pb, pc, q) >= 0.0
                    && cross(pc, pa, q) >= 0.0
            })
        };
        if ear || tries > m {
            out.extend([a, b, c]);
            idx.remove(i % m);
            tries = 0;
            i = i.saturating_sub(1);
        } else {
            i = (i + 1) % m;
            tries += 1;
        }
    }
    out.extend(idx);
    out
}

/// Pictures stacked by screen distance at a zoom: (stack centre in world points, picture indexes).
/// A grid of `cell` points: pictures in one cell share a stack; the stack sits at their middle.
pub(super) fn cluster(points: &[[f32; 2]], world_px: f32, cell: f32) -> Vec<([f32; 2], Vec<usize>)> {
    let mut cells: HashMap<(i64, i64), usize> = HashMap::new();
    let mut out: Vec<([f32; 2], Vec<usize>)> = Vec::new();
    for (i, p) in points.iter().enumerate() {
        let (x, y) = (p[0] * world_px, p[1] * world_px);
        let key = ((x / cell).floor() as i64, (y / cell).floor() as i64);
        let at = *cells.entry(key).or_insert_with(|| {
            out.push(([0.0, 0.0], Vec::new()));
            out.len() - 1
        });
        out[at].0[0] += x;
        out[at].0[1] += y;
        out[at].1.push(i);
    }
    for s in &mut out {
        let n = s.1.len() as f32;
        s.0 = [s.0[0] / n, s.0[1] / n];
    }
    out
}

/// Latitude/longitude to Web Mercator (0..1 both ways, y down).
pub(super) fn mercator(lat: f64, lon: f64) -> [f32; 2] {
    let lat = lat.clamp(-85.051_128, 85.051_128).to_radians();
    let x = (lon + 180.0) / 360.0;
    let y = 0.5 - (lat.tan() + 1.0 / lat.cos()).ln() / (2.0 * std::f64::consts::PI);
    [x.clamp(0.0, 1.0) as f32, y.clamp(0.0, 1.0) as f32]
}

#[derive(Default)]
pub(in crate::home) struct PlacesMap {
    /// The cards instead of the map.
    pub list: bool,
    asked: bool,
    pub loaded: bool,
    /// Every picture with a position; `pics` is this through the grid's Type filter and search.
    all: Vec<Pic>,
    sig: String,
    pics: Vec<Pic>,
    pts: Vec<[f32; 2]>,
    /// The server's detailed tiles: (deepest zoom, credit line).
    tiles: Option<(u32, String)>,
    /// The middle of the view (Mercator) and the zoom (world = 256 × 2^zoom points wide).
    centre: [f32; 2],
    pub(super) zoom: f32,
    fitted: bool,
    /// The stack open in the bottom strip (picture indexes).
    open: Option<Vec<usize>>,
    /// Stacks drawn last frame, for the test hook: (screen rect, picture indexes).
    drawn: Vec<(Rect, Vec<usize>, bool)>,
    /// The List/Map switch and the +, −, fit-all buttons as drawn last frame (test hook).
    ctl: Vec<(&'static str, Rect)>,
    /// The Places title and the List | Map switch on its row, as drawn last frame in either view
    /// (test hook: both share one row).
    title: Option<Rect>,
    switch: Option<Rect>,
    /// Thumbnails on screen in the open strip last frame (screen rects, clipped to the panel).
    strip: Vec<Rect>,
    /// What the open strip drew last frame, for the test hook.
    seen: StripSeen,
    /// Scroll the open strip to this offset on the next frame.
    strip_to: Option<f32>,
    /// The strip's date slider is pressed: where its bubble shows, and the month it names.
    bubble: Option<(f32, String)>,
    /// The strip's date rail (card 209: the same rules as the library's).
    rail: scrub::Rail,
    view: Option<Rect>,
    /// This server's detailed map (card 45), when it has one.
    pub(super) fine: super::finemap::FineMap,
    /// The person moved the map: it isn't fitted again by itself.
    moved: bool,
    /// "Map detail" (card 45): open over the map, and what it shows.
    detail_open: bool,
    detail: crate::mapdetail::MapDetail,
}

/// The open strip as drawn last frame: its picture area, the rows, and how far it is scrolled.
#[derive(Default)]
struct StripSeen {
    body: Option<Rect>,
    /// The first picture on screen (its place in the stack's order).
    first: Option<usize>,
    rows: usize,
    row_h: f32,
    offset: f32,
    total: f32,
    /// The date slider, when the stack is big enough to have one, and its months (label, pictures).
    slider: Option<Rect>,
    months: Vec<(String, usize)>,
}

/// Puts a stack's pictures newest first (taken date, else modified), the same order as the library.
pub(super) fn newest_first(pics: &[Pic], ix: &mut [usize]) {
    ix.sort_by_key(|&i| std::cmp::Reverse(super::timeline::when(&pics[i])));
}

/// A picture's width over its height as the strip draws it (very long or tall ones are held in).
fn strip_ratio(p: &Pic) -> f32 {
    if p.width > 0 && p.height > 0 { (p.width as f32 / p.height as f32).clamp(0.3, 3.0) } else { 1.0 }
}

/// Lays pictures out in rows that are all `h` tall and at most `width` wide: (first, end, widen)
/// per row. `widen` scales the row's pictures sideways so a full row ends flush right; the last
/// row, and a row too short to reach within `STRIP_STRETCH`, keep their own widths.
pub(super) fn strip_rows(ratios: &[f32], width: f32, h: f32, gap: f32) -> Vec<(usize, usize, f32)> {
    let mut rows = Vec::new();
    let (mut a, mut sum) = (0usize, 0.0f32);
    let widen = |a: usize, b: usize, sum: f32| {
        let room = width - gap * (b - a - 1) as f32;
        let f = room / sum.max(1.0);
        if f > STRIP_STRETCH { 1.0 } else { f }
    };
    for (i, &r) in ratios.iter().enumerate() {
        let w = h * r;
        if i > a && sum + w + gap * (i - a) as f32 > width {
            rows.push((a, i, widen(a, i, sum)));
            a = i;
            sum = 0.0;
        }
        sum += w;
    }
    if a < ratios.len() {
        // The last row keeps its widths, unless one picture alone is wider than the panel.
        let f = widen(a, ratios.len(), sum);
        rows.push((a, ratios.len(), f.min(1.0)));
    }
    rows
}

/// The part of a `tw` × `th` texture that fills `r` without squashing (crops the overflow evenly).
fn fill_uv(tw: f32, th: f32, r: Rect) -> Rect {
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if tw <= 0.0 || th <= 0.0 || r.width() <= 0.0 || r.height() <= 0.0 {
        return full;
    }
    let (ta, ra) = (tw / th, r.width() / r.height());
    if ta > ra {
        let cut = (1.0 - ra / ta) / 2.0;
        Rect::from_min_max(pos2(cut, 0.0), pos2(1.0 - cut, 1.0))
    } else {
        let cut = (1.0 - ta / ra) / 2.0;
        Rect::from_min_max(pos2(0.0, cut), pos2(1.0, 1.0 - cut))
    }
}

/// The shared List | Map switch ([`house::segmented`]), at the right end of the Places title row in
/// both views: `list` says which half is lit. Returns the half just clicked (true = List) and the
/// switch's rect. Targets `places:switch-list` / `places:switch-map`.
pub(super) fn places_switch(ui: &mut Ui, list: bool) -> (Option<bool>, Rect) {
    let (picked, parts) = house::segmented(ui, &["List", "Map"], if list { 0 } else { 1 }, &[SWITCH_W, SWITCH_W]);
    for (r, name) in parts.iter().zip(["list", "map"]) {
        house::target(ui.ctx(), &format!("places:switch-{name}"), r.rect);
    }
    let rect = parts.iter().map(|r| r.rect).reduce(|a, b| a.union(b)).unwrap_or(Rect::NOTHING);
    (picked.map(|i| i == 0), rect)
}

impl PlacesMap {
    /// Opens a stack in the bottom strip: newest first, scrolled to the top.
    fn open_stack(&mut self, mut ix: Vec<usize>) {
        newest_first(&self.pics, &mut ix);
        self.open = Some(ix);
        self.detail_open = false;
        self.strip_to = Some(0.0);
    }

    pub fn take(&mut self, v: &Json) {
        self.all = PhotoMode::parse_pics(v);
        self.all.retain(|p| p.gps.is_some());
        self.sig = String::from("\u{0}");
        self.tiles = v["tiles"]["max_z"].as_u64().map(|z| (z as u32, v["tiles"]["attribution"].as_str().unwrap_or("").to_string()));
        self.loaded = true;
        self.fitted = false;
        self.open = None;
    }

    /// Fit every picture into `view` (the whole world when there are none).
    fn fit(&mut self, view: Rect) {
        if self.pts.is_empty() {
            self.centre = [0.5, 0.5];
            self.zoom = (view.width().min(view.height() * 1.4) / 256.0).log2().clamp(MIN_ZOOM, MAX_ZOOM);
            return;
        }
        let (lo, hi) = bounds(&self.pts);
        self.centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let span = (hi[0] - lo[0]).max(1e-5).max((hi[1] - lo[1]) * view.width() / view.height().max(1.0));
        self.zoom = ((view.width() * 0.7 / span) / 256.0).log2().clamp(MIN_ZOOM, self.near(FIT_ZOOM, 3));
    }

    /// `zoom`, or less when the detailed map has nothing to show that close: its last level and
    /// `more`. A village on the map of level 6 would stand on an empty plain.
    fn near(&self, zoom: f32, more: u32) -> f32 {
        self.fine.info.as_ref().map_or(zoom, |i| zoom.min((i.level + more) as f32))
    }

    pub(super) fn take_fine(&mut self, v: Option<Json>, now: f64) {
        let had = self.fine.info.is_some();
        self.fine.take_state(v, now);
        // It came after the pictures: fitted again, unless somebody moved the map already.
        if !had && self.fine.info.is_some() && !self.moved {
            self.fitted = false;
        }
    }

    fn world_px(&self) -> f32 {
        256.0 * self.zoom.exp2()
    }

    fn to_screen(&self, view: Rect, m: [f32; 2], shift: f32) -> Pos2 {
        let w = self.world_px();
        pos2(view.center().x + (m[0] + shift - self.centre[0]) * w, view.center().y + (m[1] - self.centre[1]) * w)
    }

    /// Zoom by `steps` keeping the world point under `at` still.
    fn zoom_at(&mut self, view: Rect, at: Pos2, steps: f32) {
        self.moved = true;
        let w0 = self.world_px();
        let before = [self.centre[0] + (at.x - view.center().x) / w0, self.centre[1] + (at.y - view.center().y) / w0];
        self.zoom = (self.zoom + steps).clamp(MIN_ZOOM, MAX_ZOOM);
        let w1 = self.world_px();
        self.centre = [before[0] - (at.x - view.center().x) / w1, before[1] - (at.y - view.center().y) / w1];
        self.clamp(view);
    }

    fn clamp(&mut self, view: Rect) {
        let w = self.world_px();
        self.centre[0] = self.centre[0].rem_euclid(1.0);
        let half = (view.height() / 2.0 / w).min(0.5);
        self.centre[1] = self.centre[1].clamp(half, 1.0 - half);
    }

    #[cfg(test)]
    pub fn drawn_rects(&self) -> Vec<Rect> {
        self.drawn.iter().map(|d| d.0).collect()
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let r = |r: &Rect| json!([r.min.x, r.min.y, r.width(), r.height()]);
        json!({
            "list": self.list, "loaded": self.loaded, "zoom": self.zoom, "centre": self.centre, "pictures": self.pics.len(),
            "tiles": self.tiles.as_ref().map(|t| &t.1), "fine": self.fine.test_state(), "detail": self.detail_open.then(|| self.detail.test_state()), "view": self.view.as_ref().map(r),
            "stacks": self.drawn.iter().map(|(rc, ix, ok)| json!({"rect": r(rc), "count": ix.len(), "loaded": *ok, "badge": ix.len() > 1})).collect::<Vec<_>>(),
            "title": self.title.as_ref().map(r), "switch": self.switch.as_ref().map(r),
            "controls": self.ctl.iter().map(|(n, rc)| json!({"name": n, "rect": r(rc)})).collect::<Vec<_>>(),
            "open": self.open.as_ref().map(Vec::len), "strip": self.strip.iter().map(r).collect::<Vec<_>>(),
            "strip_body": self.seen.body.as_ref().map(r), "strip_first": self.seen.first, "strip_rows": self.seen.rows,
            "strip_row_h": self.seen.row_h, "strip_scroll": self.seen.offset, "strip_total": self.seen.total,
            "strip_slider": self.seen.slider.as_ref().map(r), "strip_bubble": self.bubble.as_ref().map(|b| &b.1),
            "strip_rail": self.rail.state(),
            "strip_months": self.seen.months.iter().map(|m| json!([m.0, m.1])).collect::<Vec<_>>(),
            "strip_order": self.open.iter().flatten().map(|&i| json!({"name": self.pics[i].name, "taken": self.pics[i].taken})).collect::<Vec<_>>(),
        })
    }
}

/// The part of the Info panel's map `view` that is on screen: inside the panel's scroll body
/// `body` (its visible part, below the "Info" heading) and inside the panel `panel`. Card 181: the
/// map was clipped to the whole panel only, so when scrolled up its pin painted over the heading.
pub(in crate::home) fn mini_map_shown(view: Rect, body: Rect, panel: Rect) -> Rect {
    view.intersect(body).intersect(panel)
}

impl PhotoMode {
    /// Asks the server for every picture with a position (once per visit).
    pub(super) fn map_boot(&mut self, ctx: &egui::Context, store: &Backend) {
        if !self.map.asked {
            self.map.asked = true;
            super::albums::get(ctx, store, &self.library_inbox, "api/photos/places?all=1", Got::Map);
        }
        self.map.fine.boot(ctx, store, &self.library_inbox);
    }

    /// The Info panel's small map around (`lat`, `lon`) with a pin: the built-in map, and the
    /// server's tiles once the Places map knows them. `view` is the whole map, `shown` the part of
    /// it on screen (see [`mini_map_shown`]): everything, the pin too, is clipped to `shown`, so a
    /// scrolled panel scrolls the pin away with the map. Returns whether it was clicked.
    pub(in crate::home) fn mini_map(&mut self, ui: &mut Ui, store: &Backend, view: Rect, shown: Rect, lat: f64, lon: f64) -> bool {
        let ctx = ui.ctx().clone();
        self.map_boot(&ctx, store);
        let saved = (self.map.centre, self.map.zoom);
        self.map.centre = mercator(lat, lon);
        self.map.zoom = if self.map.tiles.is_some() || self.map.fine.info.is_some() { self.map.near(MINI_TILE_ZOOM, 1) } else { MINI_OVERVIEW_ZOOM };
        let painter = ui.painter_at(shown);
        painter.rect_filled(view, 4, SEA);
        // The pin's place is kept free of names.
        self.draw_map(store, &painter, view, &[mercator(lat, lon)], 8.0, true);
        (self.map.centre, self.map.zoom) = saved;
        let pin = view.center();
        painter.circle_filled(pin, 7.0, crate::theme::rgb(starbase_design::current::photos::MAP_PIN));
        painter.circle_stroke(pin, 7.0, Stroke::new(2.0, Color32::WHITE));
        house::target(&ctx, "viewer:info:map", shown);
        house::target(&ctx, "viewer:info:map:pin", Rect::from_center_size(pin, vec2(14.0, 14.0)).intersect(shown));
        let clicked = ui.interact(shown, egui::Id::unique("info_mini_map"), Sense::click()).clicked();
        self.map.fine.credit_ui(ui, view.left_bottom(), shown);
        clicked
    }

    /// The Places map (not its list), centred close in on (`lat`, `lon`).
    pub(in crate::home) fn places_at(&mut self, lat: f64, lon: f64) {
        self.map.list = false;
        self.map.centre = mercator(lat, lon);
        self.map.zoom = self.map.near(PLACES_ZOOM, 2);
        self.map.moved = true;
        self.map.fitted = true;
        self.map.open = None;
    }

    /// The Places map, filling `ui`.
    pub(super) fn map_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        self.map_boot(&ctx, store);
        let sig = format!("{:?}|{}", self.shell.types, self.shell.query.trim().to_lowercase());
        if self.map.sig != sig && self.map.loaded {
            let pics: Vec<Pic> = self.map.all.iter().filter(|p| self.shell.matches(p)).cloned().collect();
            self.map.pts = pics.iter().filter_map(|p| p.gps).map(|(lat, lon)| mercator(lat, lon)).collect();
            self.map.pics = pics;
            self.map.sig = sig;
            self.map.fitted = false;
            self.map.open = None;
        }
        let filtered = !self.shell.query.trim().is_empty() || self.shell.types.iter().any(|t| *t);
        let empty = (self.map.loaded && self.map.pics.is_empty()).then(|| places_empty_text(filtered));
        self.places_title(ui, false, |ui| {
            if let Some(text) = empty {
                ui.label(RichText::new(text).size(house::NOTE).color(theme::text_dim()));
            }
        });
        if self.map.list {
            self.map.detail_open = false;
            return;
        }
        ui.add_space(house::S);
        let size = ui.available_size().max(vec2(120.0, 160.0));
        let (view, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.map.view = Some(view);
        if !self.map.fitted && view.width() > 1.0 {
            self.map.fit(view);
            self.map.fitted = true;
        }
        let strip_h = if self.map.open.is_some() { view.height() / 2.0 } else { 0.0 };
        let strip = Rect::from_min_max(pos2(view.min.x, view.max.y - strip_h), view.max);
        // Escape closes what lies on top, and nothing else with the same press.
        if self.map.detail_open && !self.map.detail.asks() && self.viewer.is_none() && starbase_design::typing::consume_escape(&ctx) {
            self.map.detail_open = false;
        }
        self.map_input(ui, view, strip, &resp);
        let painter = ui.painter_at(view);
        painter.rect_filled(view, house::PANEL_RADIUS, SEA);
        let w = self.map.world_px();
        let stacks = cluster(&self.map.pts, w, CLUSTER);
        let middles: Vec<[f32; 2]> = stacks.iter().map(|(at, _)| [at[0] / w, at[1] / w]).collect();
        self.draw_map(store, &painter, view, &middles, THUMB / 2.0, false);
        self.draw_stacks(ui, store, view, strip_h, &resp, &stacks);
        self.map.fine.credit_ui(ui, pos2(view.min.x + 6.0, view.max.y - strip_h - 6.0), view);
        if let Some((_, credit)) = &self.map.tiles
            && self.map.zoom >= TILES_FROM
        {
            painter.text(
                pos2(view.min.x + 6.0, view.max.y - strip_h - 4.0),
                egui::Align2::LEFT_BOTTOM,
                credit,
                egui::FontId::proportional(house::CAPS),
                LABEL,
            );
        }
        self.map_controls(ui, view, strip_h);
        self.map_detail_ui(ui, store, view);
        self.map.strip.clear();
        if self.map.open.is_none() {
            self.map.seen = StripSeen::default();
            self.map.bubble = None;
        }
        if self.map.open.is_some() {
            self.strip_ui(ui, &ctx, store, strip);
        }
    }

    /// The Places title row in List (`list`) or Map view: the title at the left, the shared List | Map
    /// switch at the right end, then `extra` to its left. Flips the view when the switch is clicked.
    pub(super) fn places_title(&mut self, ui: &mut Ui, list: bool, extra: impl FnOnce(&mut Ui)) {
        let mut hit = None;
        let title = house::page_title_row(ui, "places", "Places", |ui| {
            let (h, r) = places_switch(ui, list);
            hit = h;
            self.map.switch = Some(r);
            extra(ui);
        });
        self.map.title = Some(title.rect);
        if let Some(l) = hit {
            self.map.list = l;
        }
    }

    /// "Map detail" beside the round buttons, over the map: what Settings → Photos shows too.
    fn map_detail_ui(&mut self, ui: &Ui, store: &Backend, view: Rect) {
        if !self.map.detail_open {
            return;
        }
        let right = view.max.x - 2.0 * EDGE - house::BUTTON_HEIGHT;
        let pad = house::L;
        let width = (right - view.min.x - house::S).min(DETAIL_W);
        let detail = &mut self.map.detail;
        let shown = egui::Area::new(egui::Id::unique("places_map_detail"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(pos2(right, view.max.y - EDGE))
            .show(ui.ctx(), |ui| {
                let frame = egui::Frame::NONE
                    .fill(theme::card())
                    .stroke(Stroke::new(1.0, theme::divider()))
                    .corner_radius(house::PANEL_RADIUS)
                    .inner_margin(egui::Margin::same(pad as i8));
                frame.show(ui, |ui| {
                    let inner = width - 2.0 * pad - 2.0;
                    ui.set_width(inner);
                    house::form_style(ui);
                    let most = view.height() - 2.0 * EDGE - 2.0 * pad - 2.0;
                    // An Area offers only the size it had last frame: without this it never grows with its rows.
                    ui.set_max_height(most);
                    egui::ScrollArea::vertical().id_salt("places-map-detail").max_height(most).show(ui, |ui| {
                        ui.set_width(inner);
                        detail.ui(ui, store, "places:map-detail");
                    });
                });
            });
        self.map.ctl.push(("map-detail-panel", shown.response.rect));
    }

    /// The round Map detail, +, −, fit-all buttons (bottom right). The List | Map switch sits on the title row
    /// ([`Self::places_title`]); it is listed here too for the test hook.
    fn map_controls(&mut self, ui: &mut Ui, view: Rect, strip_h: f32) {
        self.map.ctl.clear();
        if let Some(sw) = self.map.switch {
            self.map.ctl.push(("switch", sw));
        }
        let side = house::BUTTON_HEIGHT;
        let gap = 6.0;
        let x = view.max.x - EDGE - side;
        let mut all = vec![
            ("map-detail-button", "layers", "Map detail"),
            ("zoom-in", "add", "Zoom in"),
            ("zoom-out", "remove", "Zoom out"),
            ("fit-all", "fit_screen", "Show all pictures"),
        ];
        if !self.map.fine.choice {
            all.remove(0);
        }
        let n = all.len() as f32;
        let mut y = view.max.y - strip_h - EDGE - n * side - (n - 1.0) * gap;
        for (name, icon, tip) in all {
            let on = name == "map-detail-button" && self.map.detail_open;
            let r = Rect::from_min_size(pos2(x, y), Vec2::splat(side));
            y += side + gap;
            ui.painter().circle_filled(r.center(), side / 2.0, theme::rgba(starbase_design::current::photos::MAP_SCRIM));
            let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| house::icon_button(ui, icon, tip, on)).inner;
            house::target(ui.ctx(), &format!("places:{name}"), r);
            self.map.ctl.push((name, r));
            if resp.clicked() {
                match name {
                    "zoom-in" => self.map.zoom_at(view, view.center(), 1.0),
                    "zoom-out" => self.map.zoom_at(view, view.center(), -1.0),
                    "map-detail-button" => {
                        self.map.detail_open = !self.map.detail_open;
                        self.map.open = None;
                    }
                    _ => self.map.fitted = false,
                }
            }
        }
    }

    fn map_input(&mut self, ui: &Ui, view: Rect, strip: Rect, resp: &egui::Response) {
        let m = &mut self.map;
        let over_map = resp.hover_pos().is_some_and(|p| !strip.contains(p) || strip.height() == 0.0);
        if resp.dragged() && resp.interact_pointer_pos().is_some_and(|p| !strip.contains(p) || strip.height() == 0.0) {
            let w = m.world_px();
            let d = resp.drag_delta();
            m.moved = true;
            m.centre = [m.centre[0] - d.x / w, m.centre[1] - d.y / w];
            m.clamp(view);
        }
        if over_map {
            let at = resp.hover_pos().unwrap_or(view.center());
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if scroll != 0.0 {
                m.zoom_at(view, at, (scroll / 200.0).clamp(-1.0, 1.0));
            }
            if pinch != 1.0 {
                m.zoom_at(view, at, pinch.log2());
            }
            if resp.double_clicked() {
                m.zoom_at(view, at, 1.0);
            }
        }
        if resp.hovered() || resp.has_focus() {
            let step = 60.0 / m.world_px();
            ui.input(|i| {
                use egui::Key::*;
                let dx = f32::from(i.key_down(ArrowRight)) - f32::from(i.key_down(ArrowLeft));
                let dy = f32::from(i.key_down(ArrowDown)) - f32::from(i.key_down(ArrowUp));
                m.centre = [m.centre[0] + dx * step * 0.2, m.centre[1] + dy * step * 0.2];
            });
            m.clamp(view);
        }
        if m.open.is_some() && starbase_design::typing::escape_pressed(ui.ctx()) && self.viewer.is_none() {
            m.open = None;
        }
    }

    /// The copies of the world across the view (the map wraps east–west).
    fn shifts(&self, view: Rect) -> Vec<f32> {
        let m = &self.map;
        let w = m.world_px();
        let left = m.centre[0] - view.width() / 2.0 / w;
        let right = m.centre[0] + view.width() / 2.0 / w;
        (left.floor() as i32..=right.floor() as i32).map(|k| k as f32).collect()
    }

    /// The map itself, the best there is: the detailed one of this server; under it, while its
    /// pictures are on their way, the built-in one; or an installer's own tiles over that.
    /// `stacks` and `half`: what will lie on top, where no name is written. `small`: the Info panel's.
    fn draw_map(&mut self, store: &Backend, painter: &egui::Painter, view: Rect, stacks: &[[f32; 2]], half: f32, small: bool) {
        let ctx = painter.ctx();
        if self.map.fine.info.is_none() || self.map.tiles.is_some() {
            self.draw_base(painter, view, true);
            self.draw_tiles(ctx, store, painter, view);
            return;
        }
        let look = super::finemap::Look { view, centre: self.map.centre, zoom: self.map.zoom, ppp: ctx.pixels_per_point(), whole_names: small };
        if !self.map.fine.prepare(ctx, store, &self.library_inbox, &look) {
            self.draw_base(painter, view, false);
        }
        self.map.fine.draw(painter, &look);
        self.map.fine.write(painter, &look, stacks, half);
    }

    fn draw_base(&self, painter: &egui::Painter, view: Rect, names: bool) {
        let m = &self.map;
        let wd = world();
        let band = u8::from(m.zoom >= CLOSE_UP);
        let w = m.world_px();
        for shift in self.shifts(view) {
            for (kind, colour) in [(0u8, LAND), (1, SEA)] {
                let f = wd.fill(band, kind);
                let mut mesh = Mesh::default();
                let mut map: HashMap<u32, u32> = HashMap::new();
                for (lo, hi, a, b) in &f.parts {
                    let r = Rect::from_min_max(m.to_screen(view, *lo, shift), m.to_screen(view, *hi, shift));
                    if !r.intersects(view) || (r.width() < 0.6 && r.height() < 0.6) {
                        continue;
                    }
                    for &i in &f.tris[*a..*b] {
                        let v = *map.entry(i).or_insert_with(|| {
                            mesh.vertices.push(Vertex { pos: m.to_screen(view, f.pts[i as usize], shift), uv: WHITE_UV, color: colour });
                            mesh.vertices.len() as u32 - 1
                        });
                        mesh.indices.push(v);
                    }
                }
                painter.add(mesh);
            }
            let stroke = |c: Color32| Stroke::new(if w > 3000.0 { 1.0 } else { 0.7 }, c);
            for l in wd.layers.iter().filter(|l| l.band == band) {
                let s = match l.kind {
                    0 => stroke(COAST),
                    2 => stroke(BORDER),
                    _ => continue,
                };
                for line in &l.items {
                    let (lo, hi) = bounds(line);
                    let r = Rect::from_min_max(m.to_screen(view, lo, shift), m.to_screen(view, hi, shift));
                    if !r.intersects(view) || (r.width() < 1.5 && r.height() < 1.5) {
                        continue;
                    }
                    painter.add(egui::Shape::line(line.iter().map(|p| m.to_screen(view, *p, shift)).collect(), s));
                }
            }
            // Town names, more of them as you zoom in.
            // Far out only the biggest cities; the rest as you zoom in.
            let most = if m.zoom < 2.0 { 0 } else { ((m.zoom - 2.0) * 2.0 + 1.0) as u8 };
            for l in wd.labels.iter().filter(|l| names && l.rank <= most) {
                let at = m.to_screen(view, l.at, shift);
                if view.contains(at) {
                    painter.circle_filled(at, 2.0, LABEL);
                    painter.text(at + vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, &l.name, egui::FontId::proportional(house::CAPS), LABEL);
                }
            }
        }
    }

    /// The server's detailed tiles over the built-in map, when there are any.
    fn draw_tiles(&mut self, ctx: &egui::Context, store: &Backend, painter: &egui::Painter, view: Rect) {
        let Some((max_z, _)) = self.map.tiles.clone() else { return };
        if self.map.zoom < TILES_FROM {
            return;
        }
        let z = (self.map.zoom.round() as u32).min(max_z);
        let n = 1u32 << z;
        let tile = self.map.world_px() / n as f32;
        let (c, half) = (self.map.centre, vec2(view.width(), view.height()) / 2.0 / self.map.world_px());
        let (x0, x1) = (((c[0] - half.x) * n as f32).floor() as i64, ((c[0] + half.x) * n as f32).floor() as i64);
        let (y0, y1) = ((((c[1] - half.y) * n as f32).floor() as i64).max(0), (((c[1] + half.y) * n as f32).floor() as i64).min(n as i64 - 1));
        for ty in y0..=y1 {
            for tx in x0..=x1 {
                let id = format!("tile/{z}/{}/{ty}", tx.rem_euclid(n as i64));
                self.want_id(ctx, store, &id, None, SMALL);
                if let Some(t) = self.tex.get(&(id, SMALL), self.frame) {
                    let min = self.map.to_screen(view, [tx as f32 / n as f32, ty as f32 / n as f32], 0.0);
                    let r = Rect::from_min_size(min, Vec2::splat(tile));
                    painter.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
            }
        }
    }

    fn draw_stacks(&mut self, ui: &Ui, store: &Backend, view: Rect, strip_h: f32, resp: &egui::Response, stacks: &[([f32; 2], Vec<usize>)]) {
        let (ctx, w) = (&ui.ctx().clone(), self.map.world_px());
        let painter = ui.painter_at(Rect::from_min_max(view.min, pos2(view.max.x, view.max.y - strip_h)));
        self.map.drawn.clear();
        let mut clicked = None;
        let click = resp.clicked().then(|| resp.interact_pointer_pos()).flatten();
        for shift in self.shifts(view) {
            for (at, ix) in stacks {
                let p = self.map.to_screen(view, [at[0] / w, at[1] / w], shift);
                let r = Rect::from_center_size(p, Vec2::splat(THUMB));
                if !r.intersects(view) {
                    continue;
                }
                let cover = &self.map.pics[ix[0]];
                let (id, v) = (cover.id.clone(), cover.v.clone());
                painter.rect_filled(r.expand(2.0), 6, Color32::WHITE);
                painter.rect_filled(r, 4, MARKER_GREY);
                self.want_id(ctx, store, &id, v.as_deref(), SMALL);
                let mut loaded = false;
                if let Some(t) = self.tex.get(&(id, SMALL), self.frame) {
                    let [tw, th] = t.size();
                    starbase_design::ui::small_round(egui::Image::new((t.id(), r.size())).uv(super::cover_uv(tw as f32, th as f32))).paint_at(ui, r);
                    loaded = true;
                }
                if ix.len() > 1 {
                    let b = r.right_top() + vec2(-2.0, 2.0);
                    let text = ix.len().to_string();
                    let rad = 9.0 + 3.0 * (text.len() as f32 - 1.0);
                    painter.circle_filled(b, rad, house::BLUE);
                    painter.text(b, egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(house::CAPS), Color32::WHITE);
                }
                if click.is_some_and(|c| r.contains(c) && c.y < view.max.y - strip_h) {
                    clicked = Some(ix.clone());
                }
                self.map.drawn.push((r, ix.clone(), loaded));
            }
        }
        if let Some(ix) = clicked {
            self.map.open_stack(ix);
        }
    }

    /// The open stack: a panel along the bottom, the map's width and half its height, holding
    /// three rows of pictures (newest first) that scroll up and down.
    fn strip_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, strip: Rect) {
        let Some(ix) = self.map.open.clone() else { return };
        let painter = ui.painter_at(strip);
        painter.rect_filled(strip, 0, theme::rgba(starbase_design::current::photos::MAP_SCRIM));
        let head = Rect::from_min_size(strip.min, vec2(strip.width(), 36.0));
        let n = ix.len();
        let place = self.map.pics[ix[0]].place.clone().unwrap_or_default();
        painter.text(
            head.left_center() + vec2(house::M, 0.0),
            egui::Align2::LEFT_CENTER,
            format!("{place}{}{n} {}", if place.is_empty() { "" } else { " · " }, if n == 1 { "picture" } else { "pictures" }),
            egui::FontId::proportional(house::BODY),
            Color32::WHITE,
        );
        let close = Rect::from_center_size(head.right_center() - vec2(22.0, 0.0), Vec2::splat(28.0));
        let cr = ui.interact(close, ui.scope_id().with("map-strip-close"), Sense::click());
        house::target(ctx, "places-strip-close", close);
        painter.text(close.center(), egui::Align2::CENTER_CENTER, "×", egui::FontId::proportional(22.0), Color32::WHITE);
        if cr.clicked() {
            self.map.open = None;
            return;
        }
        let body = Rect::from_min_max(pos2(strip.min.x + house::S, head.max.y), strip.max - vec2(house::S, house::S));
        // The panel keeps its size; the pictures are small enough for three rows with a gap between.
        let h = ((body.height() - STRIP_GAP * (STRIP_ROWS - 1.0)) / STRIP_ROWS).max(24.0);
        let mut width = (body.width() - house::SCROLL_ROOM).max(60.0);
        let ratios: Vec<f32> = ix.iter().map(|&i| strip_ratio(&self.map.pics[i])).collect();
        let mut rows = strip_rows(&ratios, width, h, STRIP_GAP);
        // The date slider is only for a stack with more than the three rows on screen.
        let slider = (rows.len() as f32 > STRIP_ROWS).then(|| Rect::from_min_max(pos2(body.max.x - scrub::WIDTH, body.min.y), body.max));
        if slider.is_some() {
            width = (width - scrub::WIDTH).max(60.0);
            rows = strip_rows(&ratios, width, h, STRIP_GAP);
        }
        let total = (rows.len() as f32 * (h + STRIP_GAP) - STRIP_GAP).max(1.0);
        house::target(ctx, "places-strip", body);
        let mut open = None;
        let mut first = None;
        let pictures = Rect::from_min_max(body.min, pos2(body.min.x + width + house::SCROLL_ROOM, body.max.y));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(pictures));
        let mut sa = egui::ScrollArea::vertical().id_salt("map-strip").auto_shrink([false, false]);
        if let Some(o) = self.map.strip_to.take() {
            sa = sa.vertical_scroll_offset(o.clamp(0.0, (total - body.height()).max(0.0)));
        }
        let out = sa.show_viewport(&mut child, |ui, vp| {
            let (area, _) = ui.allocate_exact_size(vec2(width, total), Sense::hover());
            let clip = ui.clip_rect();
            for (row, &(a, b, widen)) in rows.iter().enumerate() {
                let top = row as f32 * (h + STRIP_GAP);
                if top + h < vp.min.y || top > vp.max.y {
                    continue;
                }
                let mut x = area.min.x;
                for k in a..b {
                    let p = &self.map.pics[ix[k]];
                    let (id, v) = (p.id.clone(), p.v.clone());
                    let r = Rect::from_min_size(pos2(x, area.min.y + top), vec2(h * ratios[k] * widen, h));
                    x = r.max.x + STRIP_GAP;
                    let resp = ui.interact(r, ui.scope_id().with(("map-strip", k)), Sense::click());
                    self.want_id(ctx, store, &id, v.as_deref(), SMALL);
                    ui.painter().rect_filled(r, 4, LAND);
                    if let Some(t) = self.tex.get(&(id, SMALL), self.frame) {
                        let [tw, th] = t.size();
                        ui.painter().image(t.id(), r, fill_uv(tw as f32, th as f32, r), Color32::WHITE);
                    }
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 4, theme::rgba(starbase_design::current::photos::MAP_TILE_SHADE));
                    }
                    let shown = r.intersect(clip);
                    if shown.height() >= 4.0 && shown.width() >= 4.0 {
                        first.get_or_insert(k);
                        self.map.strip.push(shown);
                        house::target(ctx, &format!("places-strip-pic-{k}"), shown);
                    }
                    if resp.clicked() {
                        open = Some(k);
                    }
                }
            }
            vp.min.y
        });
        let mut months = Vec::new();
        if let Some(rect) = slider {
            let spans = scrub::months(ix.iter().map(|&i| &self.map.pics[i]));
            let segs = scrub::by_pictures(&spans);
            months = segs.iter().zip(&spans).map(|(s, m)| (s.name(), m.2)).collect();
            // One scale, in pictures (the strip's rows follow them): the marker is the first picture
            // on screen, and a press lands on the picture the bubble's month starts at or holds.
            let cur = first.unwrap_or(0) as f32;
            house::target(ctx, "places-strip-slider", rect);
            let stamp = ((ix.len() as u64) << 32) ^ ix.first().copied().unwrap_or(0) as u64;
            if let Some(hit) = self.map.rail.show(ui, rect, "map-strip-scrub", &segs, cur, stamp).hit.as_ref().filter(|hit| hit.pressed) {
                let index = hit.l.max(0.0) as usize;
                let row = rows.iter().position(|r| index < r.1).unwrap_or(0);
                self.map.strip_to = Some(row as f32 * (h + STRIP_GAP));
                ctx.request_repaint();
            }
            self.map.bubble = self.map.rail.bubble(ui, &segs, cur);
            if let Some((y, label)) = &self.map.bubble {
                scrub::date_bubble(ui, rect, *y, label);
            }
        } else {
            self.map.bubble = None;
        }
        self.map.seen = StripSeen { body: Some(body), first, rows: rows.len(), row_h: h, offset: out.inner, total, slider, months };
        if let Some(k) = open {
            self.open_from_map(k);
        }
    }

    /// Opens picture `k` of the open stack in the viewer (the stack is what it pages through).
    fn open_from_map(&mut self, k: usize) {
        let Some(ix) = self.map.open.clone() else { return };
        self.pics = ix.iter().map(|&i| self.map.pics[i].clone()).collect();
        self.viewer = Some(Viewer::new(k, self.pics.len()));
    }

    /// Test hook: `home:photos:map` {list?, zoom?, lat?, lon?, stack?, picture?, strip_scroll?, close?}.
    #[cfg(target_arch = "wasm32")]
    pub(in crate::home) fn map_test(&mut self, p: &Json) -> Result<(), String> {
        if let Some(l) = p.get("list").and_then(Json::as_bool) {
            self.map.list = l;
        }
        if let (Some(lat), Some(lon)) = (p.get("lat").and_then(Json::as_f64), p.get("lon").and_then(Json::as_f64)) {
            self.map.centre = mercator(lat, lon);
            self.map.fitted = true;
            self.map.moved = true;
        }
        if let Some(z) = p.get("zoom").and_then(Json::as_f64) {
            self.map.zoom = (z as f32).clamp(MIN_ZOOM, MAX_ZOOM);
            self.map.fitted = true;
            self.map.moved = true;
        }
        if let Some(s) = p.get("stack").and_then(Json::as_u64) {
            let ix = self.map.drawn.get(s as usize).ok_or("no such stack on screen")?.1.clone();
            self.map.open_stack(ix);
        }
        if let Some(o) = p.get("strip_scroll").and_then(Json::as_f64) {
            self.map.strip_to = Some(o as f32);
        }
        if let Some(k) = p.get("picture").and_then(Json::as_u64) {
            let n = self.map.open.as_ref().map_or(0, Vec::len);
            if k as usize >= n {
                return Err("no such picture in the open stack".into());
            }
            self.open_from_map(k as usize);
        }
        if p.get("close").and_then(Json::as_bool) == Some(true) {
            self.map.open = None;
        }
        Ok(())
    }
}

/// The Places empty line: says so when a search or type filter hides the pictures (review #12).
fn places_empty_text(filtered: bool) -> &'static str {
    if filtered { "No pictures with a position match the search or filter." } else { "No pictures with a position (GPS) yet." }
}

#[cfg(test)]
mod tests {
    /// Card 181: the Info panel scrolled so the map is half under the "Info" heading. What shows
    /// (and what the pin may paint in) stops at the scroll body's top, not the panel's; the pin
    /// stays at the map's own centre, so once that scrolls away it is clipped away too.
    #[test]
    fn a_scrolled_info_map_keeps_its_pin_inside_the_body() {
        let panel = Rect::from_min_max(pos2(900.0, 60.0), pos2(1280.0, 800.0));
        let body = Rect::from_min_max(pos2(900.0, 110.0), pos2(1280.0, 800.0)); // below the heading
        let map = Rect::from_min_size(pos2(910.0, 40.0), vec2(360.0, 120.0)); // scrolled up
        let shown = super::mini_map_shown(map, body, panel);
        assert_eq!(shown.top(), 110.0, "nothing paints over the heading");
        assert_eq!(shown.bottom(), 160.0);
        assert!(!shown.contains(map.center()), "the pin scrolled away with the map: {:?}", map.center());
        // Not scrolled: the whole map and its pin show.
        let map = Rect::from_min_size(pos2(910.0, 300.0), vec2(360.0, 120.0));
        assert_eq!(super::mini_map_shown(map, body, panel), map);
        // Scrolled right out of view: nothing to click or paint.
        let map = Rect::from_min_size(pos2(910.0, -200.0), vec2(360.0, 120.0));
        assert!(super::mini_map_shown(map, body, panel).height() <= 0.0);
    }

    /// The List | Map switch is the shared one, level with the "Places" title at the right end of
    /// its row, in both views, and a click on the other half flips the view (card 181 row 6).
    #[test]
    fn places_switch_sits_on_the_title_row_and_flips() {
        use egui_kittest::kittest::Queryable;
        for (list, other) in [(true, "Map"), (false, "List")] {
            let seen = std::rc::Rc::new(std::cell::Cell::new((Rect::NOTHING, Rect::NOTHING, None)));
            let s = seen.clone();
            let mut h = egui_kittest::Harness::builder().with_size(vec2(960.0, 200.0)).build_ui(move |ui| {
                let mut hit = None;
                let title = house::page_title_row(ui, "places", "Places", |ui| {
                    let (h, r) = super::places_switch(ui, list);
                    hit = h;
                    s.set((Rect::NOTHING, r, s.get().2));
                });
                let prev = s.get();
                s.set((title.rect, prev.1, prev.2.or(hit)));
            });
            h.run();
            let (title, switch, _) = seen.get();
            assert!((title.center().y - switch.center().y).abs() <= 1.0, "list={list}: level with the title {title:?} {switch:?}");
            assert!(switch.right() > 900.0 && switch.left() > title.right(), "list={list}: right end of the row {switch:?}");
            h.get_by_label(other).click();
            h.run();
            assert_eq!(seen.get().2, Some(!list), "list={list}: clicking {other} flips");
        }
    }

    #[test]
    fn places_empty_says_when_filtered() {
        assert!(super::places_empty_text(true).contains("match"));
        assert!(super::places_empty_text(false).contains("yet"));
    }

    use super::*;

    #[test]
    fn built_in_map_reads_and_fills() {
        let w = world();
        assert!(w.layers.len() >= 6 && w.labels.len() > 100, "{} layers, {} labels", w.layers.len(), w.labels.len());
        for band in 0..2 {
            let f = w.fill(band, 0);
            assert!(f.tris.len() % 3 == 0 && f.tris.len() > 3 * 1000, "band {band}: {} corners", f.tris.len());
            // London is on land, the middle of the Atlantic isn't: count triangles covering each.
            let inside = |t: &[u32], m: [f32; 2]| {
                let [a, b, c] = [f.pts[t[0] as usize], f.pts[t[1] as usize], f.pts[t[2] as usize]];
                let s = [cross(a, b, m), cross(b, c, m), cross(c, a, m)];
                s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
            };
            let covers = |m: [f32; 2]| f.tris.chunks(3).filter(|t| inside(t, m)).count();
            assert!(covers(mercator(51.5, -0.12)) >= 1, "band {band}: London should be land");
            assert_eq!(covers(mercator(30.0, -40.0)), 0, "band {band}: the Atlantic should be sea");
        }
    }

    #[test]
    fn ear_clipping_covers_a_concave_ring() {
        // An L shape: area 3, four triangles.
        let ring = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0], [0.0, 0.0]];
        let t = triangulate(&ring);
        assert_eq!(t.len(), 12);
        let area: f32 = t.chunks(3).map(|t| cross(ring[t[0] as usize], ring[t[1] as usize], ring[t[2] as usize]).abs() / 2.0).sum();
        assert!((area - 3.0).abs() < 1e-5, "{area}");
    }

    #[test]
    fn stacks_split_as_you_zoom_in() {
        let london = mercator(51.50, -0.12);
        let near = mercator(51.52, -0.10);
        let paris = mercator(48.86, 2.35);
        let pts = [london, near, paris];
        // The world 512 points wide: all three in one stack.
        let mut z = cluster(&pts, 512.0, CLUSTER);
        assert_eq!(z.len(), 1);
        // Country scale: London's two together, Paris apart.
        z = cluster(&pts, 256.0 * 2f32.powi(6), CLUSTER);
        z.sort_by_key(|s| s.1.len());
        assert_eq!(z.iter().map(|s| s.1.len()).collect::<Vec<_>>(), [1, 2]);
        // Street scale: all apart, every picture in exactly one stack.
        z = cluster(&pts, 256.0 * 2f32.powi(16), CLUSTER);
        assert_eq!(z.len(), 3);
        assert_eq!(z.iter().map(|s| s.1.len()).sum::<usize>(), 3);
    }

    fn pic(taken: Option<&str>, modified: i64) -> Pic {
        Pic { taken: taken.map(str::to_string), modified, width: 300, height: 200, ..Default::default() }
    }

    #[test]
    fn an_opened_stack_is_newest_first() {
        // Taken dates win over modified times; no taken date falls back to modified (1 Jan 2021 here).
        let pics = [
            pic(Some("2020-05-01T10:00:00"), 9_999_999_999),
            pic(Some("2024-08-02T09:00:00"), 0),
            pic(None, 1_609_459_200),
            pic(Some("2024-08-02T18:30:00"), 0),
        ];
        let mut ix = vec![0, 1, 2, 3];
        newest_first(&pics, &mut ix);
        assert_eq!(ix, [3, 1, 2, 0]);
        // Equal dates keep the order they came in.
        let same = [pic(Some("2024-01-01"), 0), pic(Some("2024-01-01"), 5)];
        let mut ix = vec![1, 0];
        newest_first(&same, &mut ix);
        assert_eq!(ix, [1, 0]);
    }

    #[test]
    fn strip_rows_keep_every_picture_and_fit_the_width() {
        let (h, gap) = (60.0, STRIP_GAP);
        // Each shape of picture, and each count from none to many, at several panel widths.
        for ratios in [vec![], vec![1.5], vec![1.5; 7], vec![0.3, 3.0, 1.0, 0.75, 1.33, 1.78, 0.56, 3.0, 3.0, 0.3], vec![1.0; 40], vec![3.0; 5]] {
            for width in [100.0f32, 420.0, 1180.0] {
                let rows = strip_rows(&ratios, width, h, gap);
                // Every picture once, in order.
                let mut next = 0;
                for &(a, b, widen) in &rows {
                    assert_eq!(a, next);
                    assert!(b > a);
                    next = b;
                    let used: f32 = ratios[a..b].iter().map(|r| h * r * widen).sum::<f32>() + gap * (b - a - 1) as f32;
                    assert!(used <= width + 0.01, "{used} > {width} for {ratios:?}");
                    assert!(widen <= STRIP_STRETCH + 1e-4, "{widen}");
                }
                assert_eq!(next, ratios.len());
                // Full rows end flush right or keep their widths; the last row is never widened.
                if let Some(&(_, _, widen)) = rows.last() {
                    assert!(widen <= 1.0);
                }
            }
        }
        // 40 squares, 60 tall with a 6 gap, in 420 points: 6 a row (6 × 60 + 5 × 6 = 390), so 7 rows.
        let rows = strip_rows(&[1.0; 40], 420.0, 60.0, 6.0);
        assert_eq!(rows.len(), 7);
        assert_eq!((rows[0].0, rows[0].1), (0, 6));
        assert!((rows[0].2 - 65.0 / 60.0).abs() < 1e-4, "{}", rows[0].2);
    }

    #[test]
    fn fill_uv_crops_without_squashing() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 50.0));
        // A square picture in a 2:1 tile: the middle half of its height.
        assert_eq!(fill_uv(80.0, 80.0, r), Rect::from_min_max(pos2(0.0, 0.25), pos2(1.0, 0.75)));
        // A 4:1 picture in a 2:1 tile: the middle half of its width.
        assert_eq!(fill_uv(400.0, 100.0, r), Rect::from_min_max(pos2(0.25, 0.0), pos2(0.75, 1.0)));
        // The same shape: all of it.
        assert_eq!(fill_uv(200.0, 100.0, r), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
    }

    #[test]
    fn mercator_corners() {
        assert_eq!(mercator(0.0, 0.0), [0.5, 0.5]);
        let [x, y] = mercator(85.0511, 180.0);
        assert!(x == 1.0 && y < 1e-4, "{x} {y}");
    }
}

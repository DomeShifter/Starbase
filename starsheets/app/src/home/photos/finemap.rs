//! The detailed world map under Photos → Places and in the Info panel (card 45): pictures drawn by
//! our own server from the map file every installation has (`api/photos/map`), and the names of
//! places, which are written here so that they stay sharp and never lie over each other.
//!
//! Until a picture is there, the one of a level before stands in, stretched; with none, the built-in
//! map shows. A server without a map file changes nothing: the built-in map stays.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use egui::{Color32, FontId, Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};
use serde_json::Value as Json;
#[cfg(any(test, target_arch = "wasm32"))]
use serde_json::json;

use super::dispatch::{Dispatch, Req};
use super::{Got, Key, PhotoMode, RETRY};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;

/// The size in a [`Key`] that stands for a list of names instead of a picture.
pub(super) const NAMES: u32 = 1;
/// The side of a picture on screen at its own zoom (points): one covers four of the old 256 tiles.
const SIDE: f64 = 512.0;
/// Requests at once: few, so that the pictures on the map get their turn.
const AT_ONCE: usize = 4;
/// Pictures handed to the graphics card in one frame.
const PER_FRAME: usize = 2;
/// Pictures kept that are not on screen (bytes): about what one screen needs.
const SPARE: usize = 32 << 20;
const NAMES_KEPT: usize = 256;
/// What failed is asked for again after this long, while it is still on screen.
const AGAIN: f64 = 30.0;
/// The map not drawn for this long: its pictures go.
const IDLE: f64 = 20.0;
/// While the map is drawn, which map the server has is asked again this often: it may have changed.
const LOOK_AGAIN: f64 = 60.0;
/// Names are placed this far around the view, and again once it moved by half of it.
const AROUND: f64 = 200.0;
const MOST_NAMES: usize = 160;
/// The room kept free around a name.
const ROOM: f32 = 6.0;
const DOT: f32 = 2.0;

const SEA: Color32 = theme::rgb(starbase_design::current::photos::MAP_SEA);
const AREA_NAME: Color32 = theme::rgb(starbase_design::current::photos::MAP_LABEL);
const TOWN_NAME: Color32 = theme::rgb(starbase_design::current::photos::MAP_TOWN);

/// A place on the map: level, column, row.
type Spot = (u32, u32, u32);

/// The map the server has.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Info {
    version: String,
    pub level: u32,
    credit: String,
    link: String,
}

struct Name {
    text: String,
    /// Mercator, 0 to 1.
    at: [f64; 2],
    /// 0 country, 1 region, 2 town.
    kind: u8,
    rank: u8,
    from: u8,
    /// Whether our fonts can write it (else a town is a dot).
    written: bool,
    size: Cell<Option<Vec2>>,
}

/// A name with its place in this view (Mercator; past 1 in the next copy of the world).
struct Placed {
    list: Rc<Vec<Name>>,
    i: usize,
    at: [f64; 2],
}

/// The view a frame draws: where it is and how large the world is there.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub view: Rect,
    pub centre: [f32; 2],
    pub zoom: f32,
    /// Pixels per point.
    pub ppp: f32,
    /// Only names that fit in it whole: a small map can't be moved to read the rest.
    pub whole_names: bool,
}

impl Look {
    fn world(&self) -> f64 {
        256.0 * f64::from(self.zoom).exp2()
    }
    /// The level pictures are shown at: 512 points wide at a whole zoom.
    fn level(&self) -> u32 {
        (self.zoom.round() as i32 - 1).clamp(0, 17) as u32
    }
    /// The pictures in the view, each with its place on screen.
    #[cfg(test)]
    pub fn for_test(&self) -> (u32, Vec<((i64, i64), Rect)>) {
        let z = self.level();
        (z, self.spots(z, 0.0).into_iter().map(|(x, y)| ((x, y), self.rect(z, x, y))).collect())
    }
    /// A place on screen, on a whole pixel: neighbours share their edge exactly.
    fn at(&self, m: [f64; 2]) -> Pos2 {
        let c = self.view.center();
        let one = |c: f32, m: f64, mid: f32| {
            let p = f64::from(c) + (m - f64::from(mid)) * self.world();
            ((p * f64::from(self.ppp)).round() / f64::from(self.ppp)) as f32
        };
        pos2(one(c.x, m[0], self.centre[0]), one(c.y, m[1], self.centre[1]))
    }
    fn rect(&self, z: u32, x: i64, y: i64) -> Rect {
        let n = f64::from(1u32 << z);
        Rect::from_min_max(self.at([x as f64 / n, y as f64 / n]), self.at([(x + 1) as f64 / n, (y + 1) as f64 / n]))
    }
    /// The pictures of level `z` that touch the view grown by `more` points: (column, row), the
    /// middle ones first. Columns run past the edge of the world: the map wraps east to west.
    fn spots(&self, z: u32, more: f64) -> Vec<(i64, i64)> {
        let n = f64::from(1u32 << z);
        let half = [self.view.width(), self.view.height()].map(|s| (f64::from(s) / 2.0 + more) / self.world());
        let c = self.centre.map(f64::from);
        let span = |i: usize| (((c[i] - half[i]) * n).floor() as i64, ((c[i] + half[i]) * n).ceil() as i64);
        let ((x0, x1), (y0, y1)) = (span(0), span(1));
        let mut out: Vec<(i64, i64)> = (y0.max(0)..y1.min(n as i64)).flat_map(|y| (x0..x1).map(move |x| (x, y))).collect();
        let far = |p: &(i64, i64)| (p.0 as f64 + 0.5 - c[0] * n).abs().max((p.1 as f64 + 0.5 - c[1] * n).abs());
        out.sort_by(|a, b| far(a).total_cmp(&far(b)));
        out
    }
}

fn wrap(z: u32, x: i64, y: i64) -> Spot {
    (z, x.rem_euclid(1 << z) as u32, y as u32)
}

/// Of the names wanted (the most important first), those that find room: `size` gives a name's
/// rectangle on screen; `taken` is where the pictures lie.
fn place(count: usize, mut taken: Vec<Rect>, mut size: impl FnMut(usize) -> Option<Rect>) -> Vec<usize> {
    let mut out = Vec::new();
    for i in 0..count {
        if out.len() >= MOST_NAMES {
            break;
        }
        if let Some(r) = size(i)
            && !taken.iter().any(|t| t.intersects(r))
        {
            taken.push(r.expand(ROOM));
            out.push(i);
        }
    }
    out
}

/// Whether a name belongs at this zoom. Collisions decide the rest.
fn fits(kind: u8, from: u8, zoom: f32) -> bool {
    match kind {
        0 => (1.4..7.5).contains(&zoom),
        1 => (5.0..9.0).contains(&zoom),
        // The map counts in pictures of 512 points: one less than our zoom.
        _ => zoom >= 2.0 && f32::from(from) <= zoom - 0.5,
    }
}

fn font(kind: u8, rank: u8) -> FontId {
    FontId::proportional(if kind != 1 && rank >= 11 || kind == 0 { house::BODY } else { house::NOTE })
}

/// The names one view writes, and what they were placed for.
#[derive(Default)]
struct Written {
    placed: Vec<Placed>,
    placed_for: Option<(f32, [f32; 2], Vec2, u64, usize)>,
}

#[derive(Default)]
pub(super) struct FineMap {
    pub info: Option<Info>,
    /// The state was answered at least once.
    pub settled: bool,
    asking_state: bool,
    ask_state_at: f64,
    disp: Option<Rc<Dispatch>>,
    asking: HashMap<Key, Spot>,
    retry_at: HashMap<Key, f64>,
    ready: VecDeque<(Spot, egui::ColorImage)>,
    tex: HashMap<Spot, (egui::TextureHandle, u64)>,
    names: HashMap<Spot, (Rc<Vec<Name>>, u64)>,
    /// Bytes of the pictures held.
    pub bytes: usize,
    px: u32,
    frame: u64,
    drawn_at: f64,
    /// The frame that drew the map last.
    drawn_frame: u64,
    /// Raised when names arrive: they are placed again.
    news: u64,
    /// The names of each view: Places, and the Info panel's small map over it.
    views: [Written; 2],
    /// The changes of the map this page has heard of (`mapdetail::changes`).
    heard: u64,
    /// The server has a choice of maps ("Map detail").
    pub choice: bool,
    /// For the tests: pictures wanted and shown last frame, the names' and the credit's places.
    pub seen: (usize, usize),
    shown: Vec<(String, Rect)>,
    /// How often names were placed anew (for the tests).
    pub placings: u64,
    pub credit: Option<Rect>,
}

impl FineMap {
    fn disp(&mut self) -> Rc<Dispatch> {
        self.disp
            .get_or_insert_with(|| {
                let d = Dispatch::default();
                d.set_limit(AT_ONCE);
                Rc::new(d)
            })
            .clone()
    }

    /// Asks which map the server has: at first, after a failure, when the map was replaced, and now
    /// and then, so that a view nobody touches follows too.
    pub fn boot(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Arc<Mutex<Vec<Got>>>) {
        let now = ctx.input(|i| i.time);
        let changes = crate::mapdetail::changes(ctx);
        if !self.asking_state && changes != self.heard {
            self.heard = changes;
            self.ask_state_at = self.ask_state_at.min(now);
        }
        if self.settled && self.ask_state_at > now {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(self.ask_state_at - now));
        }
        if self.asking_state || (self.settled && self.ask_state_at == 0.0) || now < self.ask_state_at {
            return;
        }
        self.asking_state = true;
        let (inbox, ctx2) = (inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            "api/photos/map",
            None,
            Box::new(move |a| {
                let v = match a {
                    Ok((200, b)) => serde_json::from_slice(&b).ok(),
                    // A server from before this map, or one that says no: that is an answer too.
                    Ok((c, _)) if (400..500).contains(&c) => Some(Json::Null),
                    _ => None,
                };
                PhotoMode::push(&inbox, &ctx2, Got::MapState(v));
            }),
        );
    }

    pub fn take_state(&mut self, v: Option<Json>, now: f64) {
        self.asking_state = false;
        self.settled = true;
        let Some(v) = v else {
            self.ask_state_at = now + AGAIN;
            return;
        };
        // A server without this map says no to the address itself: it won't change its mind.
        self.ask_state_at = if v["map"].is_object() || v["detail"].is_object() { now + LOOK_AGAIN } else { 0.0 };
        self.choice = v["detail"].is_object();
        let m = &v["map"];
        let text = |k: &str| m[k].as_str().unwrap_or("").to_string();
        let info = m["version"].as_str().map(|version| Info {
            version: version.to_string(),
            level: m["level"].as_u64().unwrap_or(0).min(14) as u32,
            credit: text("credit"),
            link: text("link"),
        });
        if info != self.info {
            self.info = info;
            self.drop_all();
        }
    }

    /// Forgets every picture and name (another map, another screen density, or not looked at).
    fn drop_all(&mut self) {
        if let Some(d) = &self.disp {
            d.clear();
        }
        self.asking.clear();
        self.retry_at.clear();
        self.ready.clear();
        self.tex.clear();
        self.names.clear();
        self.views = Default::default();
        self.bytes = 0;
    }

    /// Once a frame, before drawing: what was asked for and not sent yet is asked for again by the
    /// drawing, if it is still on screen.
    pub fn begin(&mut self, now: f64) {
        self.frame += 1;
        for k in self.disp().clear() {
            self.asking.remove(&k);
        }
        // A tab that was hidden had no frames: the map is still what the last frame showed, so it stays.
        let left = self.drawn_frame + 1 < self.frame;
        if left && now - self.drawn_at > IDLE && !(self.tex.is_empty() && self.names.is_empty()) {
            self.drop_all();
        }
    }

    /// A picture arrived (None: it couldn't be had).
    pub fn image(&mut self, k: &Key, img: Option<egui::ColorImage>, now: f64) {
        // Not asked for any more: it belongs to a map that was replaced.
        let Some(s) = self.asking.remove(k) else { return };
        match img {
            Some(i) => self.ready.push_back((s, i)),
            None => {
                self.retry_at.insert(k.clone(), now + AGAIN);
            }
        }
    }

    pub fn not_yet(&mut self, ctx: &egui::Context, k: Key, now: f64) {
        if self.asking.remove(&k).is_some() {
            self.retry_at.insert(k, now + RETRY);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(RETRY));
        }
    }

    /// The server uses another map now: ask once which, whatever number of pictures say so.
    pub fn replaced(&mut self, ctx: &egui::Context, k: Key, now: f64) {
        if self.asking.remove(&k).is_some() {
            self.retry_at.insert(k, now + RETRY);
            self.ask_state_at = self.ask_state_at.min(now).max(f64::MIN_POSITIVE);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(RETRY));
        }
    }

    pub fn take_names(&mut self, ctx: &egui::Context, k: &Key, b: &[u8], now: f64) {
        let Some(s) = self.asking.remove(k) else { return };
        let Ok(v) = serde_json::from_slice::<Json>(b) else {
            self.retry_at.insert(k.clone(), now + AGAIN);
            return;
        };
        let n = f64::from(1u32 << s.0);
        let list = v["names"].as_array().into_iter().flatten().filter_map(|v| {
            let text = v["name"].as_str()?.to_string();
            let small = |k: &str| v[k].as_u64().unwrap_or(0).min(99) as u8;
            let on = |k: &str, from: u32| Some((f64::from(from) + v[k].as_f64()? / 4096.0) / n);
            let written = ctx.fonts_mut(|f| f.has_glyphs(&FontId::proportional(house::NOTE), &text));
            Some(Name {
                at: [on("x", s.1)?, on("y", s.2)?],
                kind: small("kind"),
                rank: small("rank"),
                from: small("from"),
                written,
                size: Cell::new(None),
                text,
            })
        });
        let list: Vec<Name> = list.collect();
        self.names.insert(s, (Rc::new(list), self.frame));
        self.news += 1;
    }

    fn want(&mut self, ctx: &egui::Context, inbox: &Arc<Mutex<Vec<Got>>>, s: Spot, size: u32, now: f64) {
        let have = if size == NAMES { self.names.contains_key(&s) } else { self.tex.contains_key(&s) || self.ready.iter().any(|r| r.0 == s) };
        let Some(info) = self.info.as_ref().filter(|_| !have) else { return };
        let (z, x, y) = s;
        let k: Key = (format!("map/{}/{z}/{x}/{y}", info.version), size);
        if self.asking.contains_key(&k) || self.retry_at.get(&k).is_some_and(|t| *t > now) {
            return;
        }
        let url = match size {
            NAMES => format!("api/photos/{}.names", k.0),
            512 => format!("api/photos/{}.png", k.0),
            _ => format!("api/photos/{}.png?px={size}", k.0),
        };
        self.asking.insert(k.clone(), s);
        self.disp().push(Req { k, url, max: 4096, inbox: inbox.clone(), ctx: ctx.clone() }, size == NAMES);
    }

    /// Asks for what `look` shows, hands over what arrived, and says whether every place in the view
    /// has a picture of some level (else the built-in map must show underneath).
    pub fn prepare(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Arc<Mutex<Vec<Got>>>, look: &Look) -> bool {
        let Some(info) = self.info.clone() else { return false };
        let now = ctx.input(|i| i.time);
        self.drawn_at = now;
        self.drawn_frame = self.frame;
        self.retry_at.retain(|_, t| *t > now);
        let px = if look.ppp > 1.25 { 640 } else { 512 };
        if px != self.px {
            self.drop_all();
            self.px = px;
        }
        for _ in 0..PER_FRAME {
            let Some((s, img)) = self.ready.pop_front() else { break };
            self.bytes += img.size[0] * img.size[1] * 4;
            let t = ctx.load_texture(format!("map-{}-{}-{}", s.0, s.1, s.2), img, egui::TextureOptions::LINEAR);
            self.tex.insert(s, (t, self.frame));
        }
        if !self.ready.is_empty() {
            ctx.request_repaint();
        }
        let z = look.level();
        for (x, y) in look.spots(z.min(info.level), AROUND) {
            self.want(ctx, inbox, wrap(z.min(info.level), x, y), NAMES, now);
        }
        let seen = look.spots(z, 0.0);
        for (x, y) in &seen {
            self.want(ctx, inbox, wrap(z, *x, *y), px, now);
        }
        // Then a ring around it, so that a slow drag finds its pictures ready.
        for (x, y) in look.spots(z, SIDE / 4.0) {
            self.want(ctx, inbox, wrap(z, x, y), px, now);
        }
        self.disp().pump(&store.0);
        let shown = seen.iter().filter(|p| self.tex.contains_key(&wrap(z, p.0, p.1))).count();
        self.seen = (seen.len(), shown);
        seen.iter().all(|p| self.stand_in(z, p.0, p.1).is_some())
    }

    /// The picture of a place, or the nearest level above that has it: with the part of it to show.
    fn stand_in(&self, z: u32, x: i64, y: i64) -> Option<(Spot, Rect)> {
        let (_, x, y) = wrap(z, x, y);
        (0..=z).find_map(|up| {
            let s = (z - up, x >> up, y >> up);
            let one = 1.0 / (1u32 << up) as f32;
            let at = pos2((x - (s.1 << up)) as f32 * one, (y - (s.2 << up)) as f32 * one);
            self.tex.contains_key(&s).then(|| (s, Rect::from_min_size(at, Vec2::splat(one))))
        })
    }

    pub fn draw(&mut self, painter: &egui::Painter, look: &Look) {
        let z = look.level();
        for (x, y) in look.spots(z, 0.0) {
            let r = look.rect(z, x, y);
            if let Some((s, uv)) = self.stand_in(z, x, y)
                && let Some(t) = self.tex.get_mut(&s)
            {
                t.1 = self.frame;
                painter.image(t.0.id(), r, uv, Color32::WHITE);
            }
            // Zooming out: the closer pictures are sharper than what stands in from above.
            if !self.tex.contains_key(&wrap(z, x, y)) && z < 17 {
                for (cx, cy) in [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| (2 * x + a, 2 * y + b)) {
                    if let Some(t) = self.tex.get_mut(&wrap(z + 1, cx, cy)) {
                        t.1 = self.frame;
                        painter.image(t.0.id(), look.rect(z + 1, cx, cy), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                    }
                }
            }
        }
        self.evict();
    }

    /// Keeps what is on screen and `SPARE` more, the pictures drawn last.
    fn evict(&mut self) {
        let size = |t: &egui::TextureHandle| t.size()[0] * t.size()[1] * 4;
        let mut old: Vec<(u64, Spot, usize)> = self.tex.iter().filter(|e| e.1.1 < self.frame).map(|(s, (t, f))| (*f, *s, size(t))).collect();
        let mut spare: usize = old.iter().map(|o| o.2).sum();
        if spare > SPARE {
            old.sort_unstable();
            for (_, s, b) in old {
                if spare <= SPARE {
                    break;
                }
                self.tex.remove(&s);
                spare -= b;
                self.bytes -= b;
            }
        }
        while self.names.len() > NAMES_KEPT {
            let Some(s) = self.names.iter().filter(|e| e.1.1 < self.frame).min_by_key(|e| e.1.1).map(|e| *e.0) else { break };
            self.names.remove(&s);
        }
    }

    /// Writes the names. `stacks`: the middles of the pictures on the map (Mercator), which lie on
    /// top, and half their side; no name goes under one.
    pub fn write(&mut self, painter: &egui::Painter, look: &Look, stacks: &[[f32; 2]], half: f32) {
        self.shown.clear();
        let Some(level) = self.info.as_ref().map(|i| i.level) else { return };
        let far = if look.whole_names { 0.0 } else { AROUND / 2.0 };
        let moved = |c: [f32; 2]| (0..2).any(|i| (f64::from(c[i]) - f64::from(look.centre[i])).abs() * look.world() > far);
        let again = match self.views[usize::from(look.whole_names)].placed_for {
            Some((zoom, c, size, news, n)) => zoom != look.zoom || size != look.view.size() || news != self.news || n != stacks.len() || moved(c),
            None => true,
        };
        if again {
            let placed = self.place(painter, look, level, stacks, half);
            self.views[usize::from(look.whole_names)] =
                Written { placed, placed_for: Some((look.zoom, look.centre, look.view.size(), self.news, stacks.len())) };
        }
        for p in &self.views[usize::from(look.whole_names)].placed {
            let n = &p.list[p.i];
            let at = look.at(p.at);
            if !look.view.expand(AROUND as f32).contains(at) {
                continue;
            }
            let colour = if n.kind == 2 { TOWN_NAME } else { AREA_NAME };
            if n.kind == 2 {
                painter.circle(at, DOT, colour, Stroke::new(1.0, SEA));
            }
            if n.written {
                let galley = painter.layout_no_wrap(n.text.clone(), font(n.kind, n.rank), colour);
                let r = beside(at, n.kind, galley.size());
                // A dark edge, so that it reads over roads and borders.
                for d in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
                    painter.galley_with_override_text_color(r.min + d, galley.clone(), SEA);
                }
                painter.galley(r.min, galley, colour);
                self.shown.push((n.text.clone(), r));
            }
        }
    }

    fn place(&mut self, painter: &egui::Painter, look: &Look, level: u32, stacks: &[[f32; 2]], half: f32) -> Vec<Placed> {
        let z = look.level().min(level);
        let mut all: Vec<Placed> = Vec::new();
        for (x, y) in look.spots(z, AROUND) {
            let (_, wx, wy) = wrap(z, x, y);
            let far = (x - i64::from(wx)) as f64 / f64::from(1u32 << z);
            let n = f64::from(1u32 << z);
            // Its own names, or those a level above has for this place while they are on their way.
            for up in 0..=z {
                let Some((list, used)) = self.names.get_mut(&(z - up, wx >> up, wy >> up)) else { continue };
                *used = self.frame;
                for (i, name) in list.iter().enumerate() {
                    let here = (name.at[0] * n).floor() as i64 == i64::from(wx) && (name.at[1] * n).floor() as i64 == i64::from(wy);
                    if here && fits(name.kind, name.from, look.zoom) && (name.written || name.kind == 2) {
                        all.push(Placed { list: list.clone(), i, at: [name.at[0] + far, name.at[1]] });
                    }
                }
                break;
            }
        }
        let key = |p: &Placed| {
            let n = &p.list[p.i];
            (n.kind, std::cmp::Reverse(n.rank), n.from)
        };
        all.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.list[a.i].text.cmp(&b.list[b.i].text)).then(a.at[0].total_cmp(&b.at[0])));
        let area = look.view.expand(AROUND as f32);
        let taken = look
            .spots(0, AROUND)
            .iter()
            .flat_map(|w| stacks.iter().map(|s| look.at([f64::from(s[0]) + w.0 as f64, f64::from(s[1])])))
            .filter(|p| area.contains(*p))
            .map(|p| Rect::from_center_size(p, Vec2::splat(2.0 * half + 4.0)))
            .collect();
        let keep = place(all.len(), taken, |i| {
            let n = &all[i].list[all[i].i];
            let at = look.at(all[i].at);
            if !area.contains(at) {
                return None;
            }
            let dot = Rect::from_center_size(at, Vec2::splat(2.0 * DOT));
            if !n.written {
                return Some(dot);
            }
            let size = n.size.get().unwrap_or_else(|| painter.layout_no_wrap(n.text.clone(), font(n.kind, n.rank), SEA).size());
            n.size.set(Some(size));
            let r = beside(at, n.kind, size);
            let r = if n.kind == 2 { r.union(dot) } else { r };
            (!look.whole_names || look.view.contains_rect(r)).then_some(r)
        });
        let mut keep = keep.into_iter().peekable();
        let mut i = 0;
        all.retain(|_| {
            i += 1;
            keep.next_if_eq(&(i - 1)).is_some()
        });
        self.placings += 1;
        all
    }

    /// Who made the map, always to be seen, and a click leads to their page. `at`: its bottom left.
    pub fn credit_ui(&mut self, ui: &mut Ui, at: Pos2, clip: Rect) {
        self.credit = None;
        let Some(info) = &self.info else { return };
        let painter = ui.painter_at(clip);
        let galley = painter.layout_no_wrap(info.credit.clone(), FontId::proportional(house::CAPS), TOWN_NAME);
        let r = Rect::from_min_size(at - vec2(0.0, galley.size().y + 4.0), galley.size() + vec2(8.0, 4.0));
        let shown = r.intersect(clip);
        if !shown.is_positive() {
            return;
        }
        let resp = ui.interact(shown, ui.scope_id().with("map_credit"), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, format!("{} (opens in a new tab)", info.credit)));
        painter.rect_filled(r, 4, theme::rgba(starbase_design::current::photos::MAP_SCRIM));
        let text = Rect::from_min_size(r.min + vec2(4.0, 2.0), galley.size());
        painter.galley(text.min, galley, TOWN_NAME);
        if resp.hovered() || resp.has_focus() {
            painter.hline(text.x_range(), text.bottom(), Stroke::new(1.0, TOWN_NAME));
        }
        if resp.clicked() && info.link.starts_with("https://") {
            ui.ctx().open_url(egui::OpenUrl::new_tab(&info.link));
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        house::target(ui.ctx(), "map:credit", shown);
        self.credit = Some(shown);
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let r = |r: &Rect| json!([r.min.x, r.min.y, r.width(), r.height()]);
        json!({
            "settled": self.settled, "version": self.info.as_ref().map(|i| &i.version), "level": self.info.as_ref().map(|i| i.level),
            "wanted": self.seen.0, "shown": self.seen.1, "asking": self.asking.len(), "bytes": self.bytes, "credit": self.credit.as_ref().map(r),
            "names": self.shown.iter().map(|(n, rc)| json!({"name": n, "rect": r(rc)})).collect::<Vec<_>>(),
        })
    }
}

/// Where a name is written: a town's beside its dot, a country's or region's in the middle.
fn beside(at: Pos2, kind: u8, size: Vec2) -> Rect {
    if kind == 2 { Rect::from_min_size(at + vec2(5.0, -(size.y / 2.0).round()), size) } else { Rect::from_min_size(at - (size / 2.0).round(), size) }
}

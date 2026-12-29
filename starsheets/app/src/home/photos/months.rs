//! Card 312 P3 slice 1: All photos by months. The timeline asks the server how many pictures
//! each month holds (`api/photos?all=1&months=1&tz=`) and lays every month out at once (the date
//! slider covers the whole library at once); a month's pictures are asked for only when the month
//! scrolls into view, plus the month after it (`&month=YYYY-MM`). A month not here yet is a grey
//! block sized from its count. When a month above the view arrives, the view stays on what it
//! showed. Anything that needs every picture (search, the Type filter, Favourites, Select all)
//! asks for the whole list as before.

use std::collections::{BTreeMap, HashMap, HashSet};

use egui::Context;
use serde_json::Value as Json;

use super::{Got, PhotoMode, Pic, SMALL, albums, shell, timeline};
use crate::store::{Backend, Method};

/// A month's key: "YYYY-MM"; "" = No date.
pub(super) fn key_of(day: Option<timeline::Day>) -> String {
    day.map_or(String::new(), |(y, m, _)| format!("{y:04}-{m:02}"))
}

/// Whether month `a` comes before month `b` on screen ("" = No date, always last).
pub(super) fn before(a: &str, b: &str, newest: bool) -> bool {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => false,
        (false, true) => true,
        _ => {
            if newest {
                a > b
            } else {
                a < b
            }
        }
    }
}

/// The months of the library and which of them are here.
#[derive(Default)]
pub(in crate::home) struct Months {
    /// The open listing is the library by months (else the whole list, as before).
    pub on: bool,
    /// The viewer's zone the months were counted in (seconds east of UTC).
    pub tz: i64,
    /// Every month with its rows, as the server counted them.
    pub list: Vec<(String, u64)>,
    /// Each month here: its pictures.
    pub rows: BTreeMap<String, Vec<Pic>>,
    /// Months asked for and not answered yet, with the listing (request) each was asked under: a
    /// newer listing asks again even while an older ask is on its way (its answer is thrown away).
    pub asked: HashMap<String, u64>,
    /// Pictures this client took out (deleted, moved to Locked): a month answer never brings them
    /// back. Forgotten on `fresh` and whenever the months start over (another view, reopening).
    pub gone: HashSet<String>,
    /// The next months answer asks every month here again even if the server's stamp did not move
    /// (an Undo put pictures back).
    pub fresh: bool,
    /// Moves whenever `list` or `rows` change (the timeline's layout is kept until it does).
    pub version: u64,
    /// The typed search the months were counted for (card 312 P3.4): "" = none. A new search starts the months over.
    pub q: String,
    /// The search words last seen and the time (s) they changed: a new search is asked for after `SEARCH_DEBOUNCE`.
    pub q_seen: (String, f64),
    /// Select all was clicked: the ids of every picture in the months are asked for (never the rows).
    pub ids_wanted: bool,
    /// The ids request is on its way (listing number it was asked under).
    pub ids_asked: Option<u64>,
    /// Card 312 P3.3: the scroll offset last seen and the time (s) it last moved: idle = unmoved for `IDLE_FOR`.
    pub still: (f32, f64),
    /// Card 312 P3.3: far months whose textures were dropped (until they come near again).
    pub cleaned: HashSet<String>,
    /// Test hook (the memory measure's "before"): never drop far months' textures.
    pub keep_far: bool,
}

/// Typing waits this long (s) after the last key before the months are asked for the new words.
pub(super) const SEARCH_DEBOUNCE: f64 = 0.25;

/// How long the view must stand still before the next month's previews are fetched (s).
pub(super) const IDLE_FOR: f64 = 0.35;
/// Months kept (textures) either side of the months in view; further ones are dropped.
pub(super) const NEAR_MONTHS: usize = 2;
/// Prefetch: previews of the next month asked for at once (queued + in flight), and per month.
pub(super) const PREFETCH_ROOM: usize = 4;
pub(super) const PREFETCH_PICS: usize = 120;

/// The key of a rail month ("YYYY-MM", "" = No date).
pub(super) fn seg_key(sg: &super::scrub::Seg) -> String {
    sg.month.map_or(String::new(), |m| format!("{:04}-{m:02}", sg.year))
}

impl Months {
    /// The months to lay out, in screen order: (month, rows, here).
    pub fn layout(&self, newest: bool) -> Vec<(String, u64, bool)> {
        let mut out: Vec<(String, u64, bool)> = self.list.iter().map(|(m, n)| (m.clone(), *n, self.rows.contains_key(m))).collect();
        out.sort_by(|a, b| {
            if before(&a.0, &b.0, newest) {
                std::cmp::Ordering::Less
            } else if before(&b.0, &a.0, newest) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        out
    }

    /// Every picture here, months together.
    pub fn pics(&self) -> Vec<Pic> {
        self.rows.values().flatten().cloned().collect()
    }

    /// Pictures taken out of the timeline here (deleted, moved to Locked, ...): they leave the
    /// months they were in (whose counts drop) and no later month answer brings them back.
    pub fn forget(&mut self, ids: &[String]) {
        if !self.on {
            return;
        }
        for (m, rows) in &mut self.rows {
            let before = rows.len();
            rows.retain(|p| !ids.contains(&p.id));
            let left = (before - rows.len()) as u64;
            if left > 0
                && let Some(c) = self.list.iter_mut().find(|(k, _)| k == m)
            {
                c.1 = c.1.saturating_sub(left);
            }
        }
        self.gone.extend(ids.iter().cloned());
        self.version += 1;
    }
}

impl PhotoMode {
    /// Whether All photos goes by months: the library's own timeline, nothing filtered.
    pub(super) fn by_months(&self) -> bool {
        self.shell.scope == shell::Scope::All
            && self.alb.tab == albums::Tab::Photos
            && self.in_library()
            && !self.shell.starred_only
            // Card 312 P3.4: typed words narrow the months on the server; the Type filter, chips and
            // descriptive search still need the whole list.
            && !self.shell.types.iter().any(|t| *t)
            && self.shell.chips.is_empty()
            // A selection made in the whole list stays whole (months would drop what isn't here).
            && (self.months.on || self.alb.selected.is_empty() || self.shell.full.is_empty())
    }

    /// By months with at least one month laid out: the timeline shows even before any month is here.
    pub(super) fn months_laid(&self) -> bool {
        self.months.on && self.months.list.iter().any(|m| m.1 > 0)
    }

    /// The typed search as the months ask for it: `&q=<words>` or nothing (Favourites asks `&fav=1` in its own list).
    pub(super) fn months_q(&self) -> String {
        let q = self.shell.query.trim();
        if q.is_empty() { String::new() } else { format!("&q={}", crate::store::enc(q)) }
    }

    /// Asks for the months (and the side menu's numbers, which the whole list used to give).
    pub(super) fn list_months(&mut self, ctx: &Context, store: &Backend, request: u64) {
        let (tz, _) = timeline::here_now();
        let q = self.months_q();
        if self.months.q != q {
            // Another search: the months and the selection start over (rows of the old one are not this one's).
            // A Select all pressed in the typing pause (not asked yet) is kept: it asks with these words once the months are here.
            let ids_wanted = self.months.ids_wanted;
            self.months = Months { version: self.months.version + 1, q: q.clone(), ids_wanted, ..Default::default() };
            self.alb.selected.clear();
        }
        self.months.tz = tz;
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            &format!("api/photos?all=1&months=1&tz={tz}{q}"),
            None,
            Box::new(move |a| {
                let r = match a {
                    Ok((200, b)) => Ok(serde_json::from_slice(&b).unwrap_or_default()),
                    Ok((s, b)) => Err(super::said(&serde_json::from_slice(&b).unwrap_or_default(), s)),
                    Err(e) => Err(e),
                };
                Self::push(&inbox, &ctx2, Got::Months(request, r));
            }),
        );
        let (inbox, ctx3) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            "api/photos?counts=1",
            None,
            Box::new(move |a| {
                if let Ok((200, b)) = a {
                    Self::push(&inbox, &ctx3, Got::MonthCounts(request, serde_json::from_slice(&b).unwrap_or_default()));
                }
            }),
        );
    }

    /// The months arrived: lay them out; months already here whose count moved are asked again.
    pub(super) fn take_months(&mut self, ctx: &Context, store: &Backend, v: &Json) {
        self.loading = false;
        self.enabled = Some(true);
        self.can_enable = false;
        self.can_disable = false;
        self.can_add.0 = true;
        self.waiting = v["waiting"].as_u64().unwrap_or(0);
        let moved = v["gen"].as_str().map(str::to_string) != self.list_gen;
        self.list_gen = v["gen"].as_str().map(str::to_string);
        let list: Vec<(String, u64)> =
            v["months"].as_array().into_iter().flatten().map(|m| (m["m"].as_str().unwrap_or("").to_string(), m["n"].as_u64().unwrap_or(0))).collect();
        let first = !self.months.on;
        self.months.on = true;
        // Something changed (an add, a delete, a picture read): the months here are asked again,
        // and a month that left goes.
        let keep: HashSet<&String> = list.iter().map(|(m, _)| m).collect();
        self.months.rows.retain(|m, _| keep.contains(m));
        // `gone` stays through a stamp change: the server may not have done the delete yet when
        // an import moves the stamp, and nothing would list again after it does. Only a listing
        // asked once the server is known to be done (Undo, a finished bin job) lets them back.
        if self.months.fresh {
            self.months.gone.clear();
        }
        if (moved || self.months.fresh) && !first {
            let here: Vec<String> = self.months.rows.keys().cloned().collect();
            for m in here {
                self.ask_month(ctx, store, &m);
            }
        }
        self.months.fresh = false;
        self.months.list = list;
        self.months.version += 1;
        self.set_pics(self.months.pics());
    }

    /// Asks for month `m`'s pictures (once at a time per listing).
    pub(super) fn ask_month(&mut self, ctx: &Context, store: &Backend, m: &str) {
        // The words changed and the new months are not asked yet (typing pause): an answer for the old words would be thrown away.
        if self.months.q != self.months_q() {
            return;
        }
        if self.months.asked.insert(m.to_string(), self.list_request) == Some(self.list_request) {
            return;
        }
        let order = if self.newest_first.0 { "&desc=1" } else { "" };
        let (inbox, ctx2, request, month) = (self.inbox.clone(), ctx.clone(), self.list_request, m.to_string());
        store.call(
            ctx,
            Method::Get,
            &format!("api/photos?all=1&month={m}&tz={}&sort=taken{order}{}", self.months.tz, self.months.q),
            None,
            Box::new(move |a| {
                let v = match a {
                    Ok((200, b)) => Some(serde_json::from_slice(&b).unwrap_or_default()),
                    _ => None,
                };
                Self::push(&inbox, &ctx2, Got::Month(request, month, v));
            }),
        );
    }

    /// Month `m`'s pictures arrived: they join the timeline, the view stays where it was.
    pub(super) fn take_month(&mut self, request: u64, m: String, v: Option<Json>) {
        // Only the latest ask of this month is done; an older one's answer is out of date.
        if self.months.asked.get(&m) == Some(&request) {
            self.months.asked.remove(&m);
        }
        if request != self.list_request || !self.months.on {
            return;
        }
        let Some(v) = v else { return };
        let mut pics = Self::parse_pics(&v);
        self.note_pass(&pics, None);
        pics.retain(|p| !self.months.gone.contains(&p.id));
        if !self.months.list.iter().any(|(k, _)| *k == m) {
            return;
        }
        let open = self.viewer.as_ref().and_then(|vw| self.pics.get(vw.index())).map(|p| p.id.clone());
        self.months.rows.insert(m, pics);
        self.months.version += 1;
        self.set_pics(self.months.pics());
        // The viewer stays on its picture (the list grew around it).
        if let Some(id) = open {
            let (offset, _) = timeline::here_now();
            self.keep_in_order(offset);
            if let Some(i) = self.pics.iter().position(|p| p.id == id)
                && let Some(vw) = &mut self.viewer
            {
                vw.pos = i;
                vw.order = (0..self.pics.len()).collect();
                vw.shuffle = false;
            }
        }
    }

    /// The month of the picture the viewer shows, and the months on either side: asked for, so
    /// the arrows cross into the next month.
    pub(super) fn months_near_viewer(&mut self, ctx: &Context, store: &Backend) {
        if !self.months.on {
            return;
        }
        let Some(p) = self.viewer.as_ref().and_then(|vw| self.pics.get(vw.index())) else { return };
        let (offset, _) = timeline::here_now();
        let m = key_of(timeline::day_of(p, offset));
        let order = self.months.layout(self.newest_first.0);
        if let Some(i) = order.iter().position(|x| x.0 == m) {
            for j in [i.wrapping_sub(1), i + 1] {
                if let Some((k, _, false)) = order.get(j) {
                    let k = k.clone();
                    self.ask_month(ctx, store, &k);
                }
            }
        }
    }

    /// Card 312 P3.3, every frame the timeline is drawn: (1) the textures of months far from the view go
    /// (the months stay, their pictures are asked for again when scrolled back); (2) once the view has stood
    /// still for `IDLE_FOR`, the next month's first previews are asked for, a few at a time, never while
    /// the viewer is open or the user scrolls.
    pub(super) fn months_idle(&mut self, ctx: &Context, store: &Backend, d: &timeline::Dated, top: f32, bottom: f32) {
        let now = ctx.input(|i| i.time);
        if (d.offset - self.months.still.0).abs() > 0.5 {
            self.months.still = (d.offset, now);
        }
        let at = |y: f32| d.segs.iter().rposition(|sg| sg.l0 <= y).unwrap_or(0);
        let (a, b) = (at(top), at(bottom));
        let (lo, hi) = (a.saturating_sub(NEAR_MONTHS), b + NEAR_MONTHS);
        for (i, sg) in d.segs.iter().enumerate() {
            let k = seg_key(sg);
            if (lo..=hi).contains(&i) {
                self.months.cleaned.remove(&k);
            } else if !self.months.keep_far
                && !self.months.cleaned.contains(&k)
                && let Some(rows) = self.months.rows.get(&k)
            {
                let ids: HashSet<String> = rows.iter().map(|p| p.id.clone()).collect();
                self.tex.forget_many(&ids);
                self.months.cleaned.insert(k);
            }
        }
        if self.viewer.is_some() {
            return;
        }
        if self.months.still.1 == 0.0 {
            self.months.still.1 = now; // just opened: idle counts from here
        }
        if now - self.months.still.1 < IDLE_FOR {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(IDLE_FOR));
            return;
        }
        let Some(next) = d.segs.get(b + 1) else { return };
        let mut room = PREFETCH_ROOM.saturating_sub(self.disp.queued() + self.disp.inflight());
        let first = d.items.partition_point(|it| it.y < next.l0);
        let mut wanted = Vec::new();
        for it in &d.items[first..] {
            if it.y >= next.l1 || wanted.len() >= PREFETCH_PICS {
                break;
            }
            if let timeline::Kind::Row(r) = &it.kind {
                wanted.extend(r.start..r.end.min(self.pics.len()));
            }
        }
        wanted.truncate(PREFETCH_PICS);
        for i in wanted {
            let id = self.pics[i].id.clone();
            let need = !self.tex.has(&(id.clone(), SMALL)) && !self.asking.contains(&(id, SMALL));
            if need && room == 0 {
                break;
            }
            self.want(ctx, store, i, SMALL);
            if need {
                room -= 1;
            }
        }
    }
}

impl PhotoMode {
    /// Select all in months (card 312 P3.4): asks the server for the ids of every picture the timeline
    /// holds under this search (no rows); the reply selects them, pictures not here yet too.
    pub(super) fn ask_select_ids(&mut self, ctx: &Context, store: &Backend) {
        // r1012: the words in the box, never the months' older ones. While a search waits (typing pause, or
        // its months not here yet) the ask waits too: `ids_wanted` stays until the months are for these words.
        let q = self.months_q();
        if !self.months.ids_wanted || !self.months.on || self.loading || self.months.q != q {
            return;
        }
        self.months.ids_wanted = false;
        let request = self.list_request;
        self.months.ids_asked = Some(request);
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            &format!("api/photos?all=1&ids=1&tz={}{q}", self.months.tz),
            None,
            Box::new(move |a| {
                let v = match a {
                    Ok((200, b)) => Some(serde_json::from_slice(&b).unwrap_or_default()),
                    _ => None,
                };
                Self::push(&inbox, &ctx2, Got::SelectIds(request, q, v));
            }),
        );
    }

    /// The ids arrived: select them (not pictures this client took out meanwhile). A reply for other words
    /// than both the months' and the box's (the user typed meanwhile) is thrown away.
    pub(super) fn take_select_ids(&mut self, request: u64, q: String, v: Option<Json>) {
        // Nobody is waiting (cleared meanwhile, or another search took over): the reply is thrown away.
        if self.months.ids_asked.take() != Some(request) {
            return;
        }
        if request != self.list_request || !self.months.on || q != self.months.q || q != self.months_q() {
            return;
        }
        let Some(v) = v else { return };
        self.alb.selected = v["ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i.as_str())
            .filter(|i| !self.months.gone.contains(*i))
            .map(str::to_string)
            .collect();
    }
}

impl PhotoMode {
    /// Whether the typed words differ from the months' and have stood still for `SEARCH_DEBOUNCE` (one
    /// request per pause in typing, not one per key press).
    pub(super) fn search_settled(&mut self, ctx: &Context, now: f64) -> bool {
        let want = self.months_q();
        if self.months.q == want {
            return false;
        }
        if self.months.q_seen.0 != want {
            self.months.q_seen = (want, now);
        }
        let wait = SEARCH_DEBOUNCE - (now - self.months.q_seen.1);
        if wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return false;
        }
        true
    }
}

//! The date rail (card 209): the thin strip of years on the right of a long, dated run of pictures
//! (the Photos library, the open stack in Places). It is the scroll control for the run, so it
//! always shows the whole run, from a few months to a few hundred years, without scrolling itself.
//!
//! The rules (spec 209, approved by James 2026-12-03):
//! - Every year with pictures gets a guaranteed slice, `min(24 px, half the rail / years)`; the rest
//!   of the rail is shared out by how tall each year is in the view. Months split their year's slice
//!   the same way.
//! - A run of years with no pictures, however long, folds into ONE short break mark.
//! - Year numbers are never closer than 20 px. The newest and oldest are always shown; then round
//!   years win (centuries, then decades, then fives), each spread as evenly as they fit.
//! - A year with no room for its number gets a short dash; month starts get faint dots where there
//!   is room. With only one or two years, month names ("Mar") are written instead.
//! - One mapping (rail height ⇄ view position) drives the "you are here" marker, the bubble, the hit
//!   and the jump, so the bubble always names the month you land on.
//! - Fine drag: while the pointer moves slowly, or Shift is held, the drag moves 1/5 as fast, so a
//!   single month stays reachable on a short rail over a long span.
//!
//! [`layout`] is pure (and cheap: callers cache it per run and rail height); [`date_rail`] draws it
//! and reads the pointer; [`date_bubble`] is the black month bubble beside it.

use egui::{Align2, Color32, FontId, Rect, Sense, Ui, pos2, vec2};

use super::Look;
use crate::days::MONTHS;

/// How wide the rail is: room for "2019" right-aligned 6 px from the edge plus an 11 px gap to the
/// pictures (card 209 verify: at 36 a full picture row ended 3 px from the year numbers).
pub const WIDTH: f32 = 44.0;
/// Room kept above and below the first and last year.
pub const PAD: f32 = 10.0;
/// The least distance between two label centres.
pub const LABEL_GAP: f32 = 20.0;
/// A label's height (12 px text).
pub const LABEL_H: f32 = 14.0;
/// The guaranteed slice per year, at most.
pub const YEAR_FLOOR: f32 = 24.0;
/// The height of one break (a run of empty years), at most.
pub const BREAK_H: f32 = 8.0;
/// Least distance from a month dot to the dot or dash before it.
pub const DOT_GAP: f32 = 8.0;
/// Least distance from a year dash to any other mark.
pub const DASH_GAP: f32 = 4.0;
/// How fast a fine drag moves.
pub const FINE: f32 = 0.2;
/// Below this pointer speed (px/s) a drag is fine.
pub const SLOW: f32 = 40.0;
/// How long the bubble stays after the view was scrolled with the wheel (seconds).
pub const WHEEL_BUBBLE: f64 = 1.0;

/// One month of the run, in the order shown (newest or oldest first), with where it is in the
/// caller's view (`l0..l1`, any unit that grows down the view). `month: None` = "No date".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub year: i32,
    pub month: Option<u32>,
    pub l0: f32,
    pub l1: f32,
}

impl Seg {
    /// "March 2014", or "No date".
    pub fn name(&self) -> String {
        match self.month {
            Some(m) => format!("{} {}", MONTHS[(m.clamp(1, 12) - 1) as usize], self.year),
            None => "No date".into(),
        }
    }
}

/// A label on the rail: a year number (or, with one or two years, a short month name).
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    /// Centre height, from the top of the rail.
    pub y: f32,
    /// The segment it jumps to (its year's, or its month's, first).
    pub seg: usize,
    pub year: bool,
}

/// A fold for years with no pictures, between segment `before - 1` and `before`.
#[derive(Clone, Debug, PartialEq)]
pub struct Break {
    pub y: f32,
    pub h: f32,
    pub from: i32,
    pub to: i32,
    pub before: usize,
}

impl Break {
    /// "No pictures 2010-2012".
    pub fn name(&self) -> String {
        if self.from == self.to { format!("No pictures {}", self.from) } else { format!("No pictures {}-{}", self.from, self.to) }
    }
}

/// Where everything sits on a rail `h` tall (heights from the rail's top).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub h: f32,
    /// Top and bottom of each segment.
    pub seg_y: Vec<(f32, f32)>,
    pub labels: Vec<Label>,
    pub dashes: Vec<f32>,
    pub dots: Vec<f32>,
    pub breaks: Vec<Break>,
}

/// What is at a height on the rail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Seg(usize),
    Break(usize),
}

struct Year {
    first: usize,
    end: usize,
    year: i32,
    dated: bool,
    len: f32,
}

fn len(s: &Seg) -> f32 {
    (s.l1 - s.l0).max(0.0)
}

/// Lays out `segs` on a rail `h` tall.
pub fn layout(segs: &[Seg], h: f32) -> Layout {
    let mut out = Layout { h, ..Default::default() };
    if segs.is_empty() {
        return out;
    }
    let (y0, span) = (PAD, (h - 2.0 * PAD).max(0.0));
    let mut years: Vec<Year> = Vec::new();
    for (k, s) in segs.iter().enumerate() {
        match years.last_mut() {
            Some(y) if y.year == s.year && y.dated == s.month.is_some() => {
                y.end = k + 1;
                y.len += len(s);
            }
            _ => years.push(Year { first: k, end: k + 1, year: s.year, dated: s.month.is_some(), len: len(s) }),
        }
    }
    let gap = |a: &Year, b: &Year| a.dated && b.dated && (a.year - b.year).abs() >= 2;
    let n_breaks = years.windows(2).filter(|w| gap(&w[0], &w[1])).count();
    let floor = YEAR_FLOOR.min(0.5 * span / years.len() as f32);
    let brk = if n_breaks > 0 { BREAK_H.min(0.25 * span / n_breaks as f32) } else { 0.0 };
    let total: f32 = years.iter().map(|y| y.len).sum();
    let rest = (span - years.len() as f32 * floor - n_breaks as f32 * brk).max(0.0);
    let mut y = y0;
    for (i, yr) in years.iter().enumerate() {
        if i > 0 && gap(&years[i - 1], yr) {
            let (a, b) = (years[i - 1].year, yr.year);
            out.breaks.push(Break { y: y + brk / 2.0, h: brk, from: a.min(b) + 1, to: a.max(b) - 1, before: yr.first });
            y += brk;
        }
        let share = floor + if total > 0.0 { rest * yr.len / total } else { rest / years.len() as f32 };
        let months = (yr.end - yr.first) as f32;
        for s in &segs[yr.first..yr.end] {
            let part = if yr.len > 0.0 { share * len(s) / yr.len } else { share / months };
            out.seg_y.push((y, y + part));
            y += part;
        }
    }
    if span < 60.0 {
        return out;
    }
    // Labels: the ends, then round years, then the rest; each tier farthest-first, never closer
    // than LABEL_GAP.
    let anchor = |seg: usize| (out.seg_y[seg].0 + LABEL_H / 2.0).clamp(y0 + LABEL_H / 2.0, y0 + span - LABEL_H / 2.0);
    let mut labels: Vec<Label> = Vec::new();
    let fits = |labels: &[Label], y: f32| labels.iter().map(|l| (l.y - y).abs()).fold(f32::INFINITY, f32::min);
    let dated: Vec<&Year> = years.iter().filter(|y| y.dated).collect();
    let year_label = |yr: &Year| Label { text: yr.year.to_string(), y: anchor(yr.first), seg: yr.first, year: true };
    if let (Some(first), Some(last)) = (dated.first(), dated.last()) {
        labels.push(year_label(first));
        if dated.len() > 1 && fits(&labels, anchor(last.first)) >= LABEL_GAP {
            labels.push(year_label(last));
        }
    }
    if span >= 120.0 {
        for tier in [100, 10, 5, 1] {
            loop {
                let best = dated
                    .iter()
                    .filter(|yr| yr.year.rem_euclid(tier) == 0 && !labels.iter().any(|l| l.year && l.seg == yr.first))
                    .map(|yr| (fits(&labels, anchor(yr.first)), yr.year, *yr))
                    .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                match best {
                    Some((d, _, yr)) if d >= LABEL_GAP => labels.push(year_label(yr)),
                    _ => break,
                }
            }
        }
        // One or two years: month names where they fit.
        if labels.len() <= 2 {
            loop {
                let best = (0..segs.len())
                    .filter(|&k| segs[k].month.is_some() && !years.iter().any(|y| y.first == k) && !labels.iter().any(|l| !l.year && l.seg == k))
                    .map(|k| (fits(&labels, anchor(k)), k))
                    .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
                match best {
                    Some((d, k)) if d >= LABEL_GAP => {
                        let m = segs[k].month.unwrap_or(1).clamp(1, 12) as usize;
                        labels.push(Label { text: MONTHS[m - 1][..3].to_string(), y: anchor(k), seg: k, year: false });
                    }
                    _ => break,
                }
            }
        }
    }
    let clear = |labels: &[Label], y: f32| labels.iter().all(|l| (l.y - y).abs() >= LABEL_H / 2.0 + 3.0);
    // Dashes: years with no number.
    for yr in &years {
        if labels.iter().any(|l| l.year && l.seg == yr.first) {
            continue;
        }
        let y = anchor(yr.first);
        if clear(&labels, y) && out.dashes.iter().all(|d| (d - y).abs() >= DASH_GAP) {
            out.dashes.push(y);
        }
    }
    // Dots: month starts inside a year, where there is room.
    for yr in &years {
        for k in yr.first + 1..yr.end {
            let y = out.seg_y[k].0;
            let near = out.dots.iter().chain(&out.dashes).any(|d| (d - y).abs() < DOT_GAP);
            if segs[k].month.is_some() && clear(&labels, y) && !near && !labels.iter().any(|l| !l.year && l.seg == k) {
                out.dots.push(y);
            }
        }
    }
    labels.sort_by(|a, b| a.y.total_cmp(&b.y));
    out.labels = labels;
    out
}

impl Layout {
    /// The rail height (from its top) for view position `l`.
    pub fn to_rail(&self, segs: &[Seg], l: f32) -> f32 {
        if segs.is_empty() || self.seg_y.len() != segs.len() {
            return PAD;
        }
        let k = segs.partition_point(|s| s.l0 <= l).saturating_sub(1);
        let (s, (a, b)) = (&segs[k], self.seg_y[k]);
        let t = if len(s) > 0.0 { ((l - s.l0) / len(s)).clamp(0.0, 1.0) } else { 0.0 };
        a + t * (b - a)
    }

    /// What is at rail height `y` (from the rail's top).
    pub fn at(&self, y: f32) -> Option<Spot> {
        let n = self.seg_y.len();
        if n == 0 {
            return None;
        }
        let k = self.seg_y.partition_point(|s| s.1 <= y);
        if k >= n {
            return Some(Spot::Seg(n - 1));
        }
        if y < self.seg_y[k].0
            && let Some(b) = self.breaks.iter().position(|b| b.before == k)
        {
            return Some(Spot::Break(b));
        }
        Some(Spot::Seg(k))
    }

    /// The segment and view position a press at rail height `y` lands on. A break lands on the
    /// nearer of its neighbours.
    pub fn to_layout(&self, segs: &[Seg], y: f32) -> Option<(usize, f32)> {
        let k = match self.at(y)? {
            Spot::Seg(k) => k,
            Spot::Break(b) => {
                let b = &self.breaks[b];
                if y < b.y { b.before - 1 } else { b.before }
            }
        };
        let (s, (a, bot)) = (&segs[k], self.seg_y[k]);
        // Never the very end: that is the next month's start.
        let t = if bot > a { ((y - a) / (bot - a)).clamp(0.0, 0.999) } else { 0.0 };
        Some((k, s.l0 + t * len(s)))
    }
}

/// Where the pointer is on the rail.
#[derive(Clone, Debug, PartialEq)]
pub struct RailHit {
    /// Screen height for the bubble (the drag handle while pressed, which a fine drag slows).
    pub y: f32,
    /// The segment named, and the view position it lands on.
    pub seg: usize,
    pub l: f32,
    /// What the bubble says.
    pub text: String,
    /// The button is down (click or drag); false while only hovering.
    pub pressed: bool,
    pub fine: bool,
}

/// What [`date_rail`] drew and read, for the caller and its test hook.
#[derive(Clone, Debug)]
pub struct RailOut {
    pub hit: Option<RailHit>,
    /// Each label's text and screen box.
    pub labels: Vec<(String, Rect)>,
    pub marker: Rect,
    /// Each break's screen box and text.
    pub breaks: Vec<(String, Rect)>,
}

impl Default for RailOut {
    fn default() -> Self {
        RailOut { hit: None, labels: Vec::new(), marker: Rect::NOTHING, breaks: Vec::new() }
    }
}

#[derive(Clone, Copy)]
struct Drag {
    v: f32,
    last: f32,
    moved: bool,
}

/// Draws the rail in `rect` from `lay` (made by [`layout`] for `rect.height()`), with the "you are
/// here" marker at view position `cur`, and reads the pointer.
pub fn date_rail(ui: &Ui, look: &Look, rect: Rect, id_salt: &str, segs: &[Seg], lay: &Layout, cur: f32) -> RailOut {
    let mut out = RailOut::default();
    if segs.is_empty() || lay.seg_y.len() != segs.len() {
        return out;
    }
    let id = ui.scope_id().with(("date_rail", id_salt));
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let top = rect.min.y;
    let right = rect.max.x - 6.0;
    for l in &lay.labels {
        let r = painter.text(pos2(right, top + l.y), Align2::RIGHT_CENTER, &l.text, FontId::proportional(crate::current::text::NOTE), look.dim);
        out.labels.push((l.text.clone(), r));
    }
    for &y in &lay.dashes {
        painter.line_segment([pos2(right - 8.0, top + y), pos2(right, top + y)], (1.5, look.dim));
    }
    let dot = look.dim.gamma_multiply(0.55);
    for &y in &lay.dots {
        painter.circle_filled(pos2(right - 4.0, top + y), 2.0, dot);
    }
    let faint = look.dim.gamma_multiply(0.4);
    for b in &lay.breaks {
        painter.circle_filled(pos2(right - 4.0, top + b.y - 2.0), 1.5, faint);
        painter.circle_filled(pos2(right - 4.0, top + b.y + 2.0), 1.5, faint);
        out.breaks.push((b.name(), Rect::from_center_size(pos2(right - 4.0, top + b.y), vec2(12.0, b.h.max(6.0)))));
    }
    out.marker = Rect::from_center_size(pos2(rect.max.x - 2.0, top + lay.to_rail(segs, cur)), vec2(4.0, 16.0));
    painter.rect_filled(out.marker, 2, look.text.gamma_multiply(0.85));
    // The pointer: a press keeps a drag handle that a slow or Shift drag moves 1/5 as fast.
    let down = resp.is_pointer_button_down_on() || resp.dragged();
    let (y, pressed, moved, fine) = if down && let Some(p) = resp.interact_pointer_pos() {
        let (shift, speed) = ui.input(|i| (i.modifiers.shift, i.pointer.velocity().y.abs()));
        let fine = shift || speed < SLOW;
        let mut d = ui.data(|m| m.get_temp::<Drag>(id)).unwrap_or(Drag { v: p.y, last: p.y, moved: false });
        let dy = p.y - d.last;
        d.v = (d.v + dy * if fine { FINE } else { 1.0 }).clamp(rect.min.y, rect.max.y);
        d.moved |= dy != 0.0;
        d.last = p.y;
        ui.data_mut(|m| m.insert_temp(id, d));
        painter.line_segment([pos2(rect.min.x, d.v), pos2(rect.max.x, d.v)], (1.0, look.dim));
        (d.v, true, d.moved, fine)
    } else {
        ui.data_mut(|m| m.remove::<Drag>(id));
        match resp.hover_pos() {
            Some(p) => (p.y, false, false, false),
            None => return out,
        }
    };
    let ly = y - top;
    // A label does what it says: pressing on it goes to the start of its year (or month).
    let label = (!moved).then(|| lay.labels.iter().find(|l| (l.y - ly).abs() <= LABEL_H / 2.0)).flatten();
    let hit = match (label, lay.at(ly)) {
        (Some(l), _) => Some((l.seg, segs[l.seg].l0, segs[l.seg].name())),
        (None, Some(Spot::Break(b))) if !pressed => lay.to_layout(segs, ly).map(|(k, l)| (k, l, lay.breaks[b].name())),
        _ => lay.to_layout(segs, ly).map(|(k, l)| (k, l, segs[k].name())),
    };
    out.hit = hit.map(|(seg, l, text)| RailHit { y, seg, l, text, pressed, fine });
    out
}

/// The black bubble naming a month, to the left of the rail `rail` at screen height `y`.
pub fn date_bubble(ui: &Ui, rail: Rect, y: f32, text: &str) -> Rect {
    let y = y.clamp(rail.min.y + 14.0, rail.max.y - 14.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(crate::current::text::BODY), Color32::WHITE);
    let r = Rect::from_min_size(pos2(rail.min.x - galley.size().x - 24.0, y - 14.0), galley.size() + vec2(16.0, 10.0));
    ui.painter().rect_filled(r, 8, Color32::from_black_alpha(220));
    ui.painter().galley(r.min + vec2(8.0, 5.0), galley, Color32::WHITE);
    r
}

/// Shows the bubble for a moment after the view scrolls by wheel (or keys): call once a frame with
/// the view position; true while the bubble should show (at the marker).
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelBubble {
    last: Option<f32>,
    until: f64,
}

impl WheelBubble {
    /// `cur` = view position now; `rail_busy` = the rail is pressed or hovered (its own bubble wins).
    pub fn update(&mut self, ui: &Ui, cur: f32, rail_busy: bool) -> bool {
        let now = ui.input(|i| i.time);
        if self.last.is_some_and(|l| (l - cur).abs() > 0.5) && !rail_busy {
            self.until = now + WHEEL_BUBBLE;
        }
        if rail_busy {
            self.until = 0.0;
        }
        self.last = Some(cur);
        let left = self.until - now;
        if left > 0.0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        left > 0.0
    }

    /// Hides it now (for tests).
    pub fn clear(&mut self) {
        self.until = 0.0;
    }
}

/// The segment holding view position `l` (the month at the top of the view).
pub fn seg_at(segs: &[Seg], l: f32) -> Option<usize> {
    (!segs.is_empty()).then(|| segs.partition_point(|s| s.l0 <= l).saturating_sub(1))
}

#[cfg(test)]
#[path = "date_rail_tests.rs"]
mod tests;

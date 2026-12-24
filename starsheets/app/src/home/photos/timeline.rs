//! The dates of the Photos library (card 127 step 2; the old Timeline page folded in): the
//! pictures under month and day headings ("Today", "Yesterday", "Sat 28 Nov", "No date" last),
//! each day in justified rows (justify.rs) with a tick circle that selects the whole day, and the
//! year/month slider (scrub.rs) on the right.
//!
//! - Pure maths here (grouping, headings, layout); photos.rs draws it.
//! - Only the rows in view are drawn: the layout is built once per listing and width, and the
//!   visible part found by binary search, so tens of thousands of pictures scroll smoothly.
//! - Dates: the EXIF taken date as the camera wrote it (its own local day, whatever zone the
//!   viewer is in), else the file's modified time in the viewer's time zone; neither: "No date".

use egui::scroll_area::ScrollBarVisibility;
use egui::{Align2, Color32, FontId, Rect, Sense, Ui, pos2, vec2};

use super::{GAP, Pic, SMALL, justify, scrub};
use crate::house;
use crate::store::Backend;
use crate::theme;

use starbase_design::days::MONTHS;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/// Height of a day heading.
pub(super) const DAY_H: f32 = 36.0;

/// (year, month 1-12, day 1-31, seconds into the day) of a picture: taken date, else modified.
pub(super) fn when(p: &Pic) -> (i32, u32, u32, u32) {
    if let Some(t) = p.taken.as_deref()
        && t.len() >= 10
        && let (Ok(y), Ok(m), Ok(d)) = (t[0..4].parse::<i32>(), t[5..7].parse::<u32>(), t[8..10].parse::<u32>())
        && (1..=12).contains(&m)
        && (1..=31).contains(&d)
    {
        let part = |a: usize| t.get(a..a + 2).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        let secs = if t.len() >= 19 { part(11) * 3600 + part(14) * 60 + part(17) } else { 0 };
        return (y, m, d, secs);
    }
    let (y, m, d) = civil(p.modified.div_euclid(86400));
    (y, m, d, p.modified.rem_euclid(86400) as u32)
}

/// Year, month, day of a day count since 1970-01-01 (proleptic Gregorian).
pub(super) fn civil(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + i64::from(m <= 2)) as i32, m, d)
}

/// Days since 1970-01-01 of a date.
fn days(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from(if m > 2 { m - 3 } else { m + 9 });
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A calendar day: (year, month 1-12, day 1-31).
pub(super) type Day = (i32, u32, u32);

/// The taken date's day and seconds into it, as the camera wrote it.
fn taken_day(p: &Pic) -> Option<(Day, u32)> {
    let t = p.taken.as_deref()?;
    let (y, m, d) = (t.get(0..4)?.parse::<i32>().ok()?, t.get(5..7)?.parse::<u32>().ok()?, t.get(8..10)?.parse::<u32>().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let part = |a: usize| t.get(a..a + 2).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let secs = if t.len() >= 19 { part(11) * 3600 + part(14) * 60 + part(17) } else { 0 };
    Some(((y, m, d), secs))
}

/// The day a picture belongs under, for a viewer `offset` seconds east of UTC: the taken date
/// as written, else the modified time in the viewer's zone; None = "No date".
pub(super) fn day_of(p: &Pic, offset: i64) -> Option<Day> {
    sort_key(p, offset).map(|k| civil(k.div_euclid(86400)))
}

/// Seconds since 1970 on the local wall clock (newer is larger); None without a date.
fn sort_key(p: &Pic, offset: i64) -> Option<i64> {
    if let Some(((y, m, d), s)) = taken_day(p) {
        return Some(days(y, m, d) * 86400 + i64::from(s));
    }
    (p.modified > 0).then(|| p.modified + offset)
}

/// Puts `pics` in date order (newest or oldest first), pictures without a date last. Does
/// nothing (and returns false) when they already are, so a long library is not re-sorted each frame.
pub(super) fn order(pics: &mut [Pic], offset: i64, newest: bool) -> bool {
    if is_ordered(pics, offset, newest) {
        return false;
    }
    pics.sort_by_cached_key(|p| order_key(p, offset, newest));
    true
}

/// A picture's place in date order. Card 191: each picture's date is read once (it was read
/// twice per neighbouring pair, ~36,000 date parses a frame at 18,000 pictures). Undated last.
fn order_key(p: &Pic, offset: i64, newest: bool) -> (bool, i128) {
    match sort_key(p, offset) {
        Some(k) => (false, if newest { -i128::from(k) } else { i128::from(k) }),
        None => (true, 0),
    }
}

/// Whether `pics` already are in date order (read only, so the list keeps its number).
fn is_ordered(pics: &[Pic], offset: i64, newest: bool) -> bool {
    pics.iter().map(|p| order_key(p, offset, newest)).is_sorted()
}

/// A day heading as the house writes dates: "Today", "Yesterday", "Sat 28 Nov" this year,
/// "Sat 28 Nov 2024" before, "No date".
pub(super) fn heading(day: Option<Day>, today: Day) -> String {
    let Some((y, m, d)) = day else { return "No date".into() };
    let n = days(y, m, d);
    let t = days(today.0, today.1, today.2);
    if n == t {
        "Today".into()
    } else if n == t - 1 {
        "Yesterday".into()
    } else if y == today.0 {
        day_label(y, m, d)
    } else {
        format!("{} {y}", day_label(y, m, d))
    }
}

/// "Wed 25 Nov".
fn day_label(y: i32, m: u32, d: u32) -> String {
    let wd = (days(y, m, d) + 3).rem_euclid(7) as usize; // 1970-01-01 was a Thursday
    format!("{} {d} {}", WEEKDAYS[wd], &MONTHS[m as usize - 1][..3])
}

/// One day's pictures: `start..end` in the ordered list.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) struct Group {
    pub day: Option<Day>,
    pub start: usize,
    pub end: usize,
    pub label: String,
}

/// Runs of pictures on the same day (`pics` already in order).
pub(super) fn group(pics: &[Pic], offset: i64, today: Day) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for (i, p) in pics.iter().enumerate() {
        let day = day_of(p, offset);
        match out.last_mut() {
            Some(g) if g.day == day => g.end = i + 1,
            _ => out.push(Group { day, start: i, end: i + 1, label: heading(day, today) }),
        }
    }
    out
}

pub(in crate::home) enum Kind {
    /// The heading of group n.
    Day(usize),
    Row(justify::Row),
    /// Card 312 P3: a month not here yet ("YYYY-MM", "" = No date), sized from its count.
    Pending(String),
}

pub(in crate::home) struct Item {
    pub y: f32,
    pub h: f32,
    pub kind: Kind,
}

/// The library's dated layout, and where its view is.
#[derive(Default)]
pub(in crate::home) struct Dated {
    /// What the layout was built for: width, the list's number, the shapes' number, zone, today,
    /// the months' number (card 312 P3).
    pub key: (u32, u64, u64, i64, Day, u64),
    /// What the date order was last checked for: the list's number, zone, newest first.
    pub order_key: (u64, i64, bool),
    pub groups: Vec<Group>,
    pub items: Vec<Item>,
    /// The date rail's months, newest (or oldest) first, then "No date": each from its first day
    /// heading to the next month's (card 209: one scale for marker, bubble and jump).
    pub segs: Vec<scrub::Seg>,
    /// Pictures in each of `segs` (for the test hook).
    pub seg_pics: Vec<usize>,
    pub rail: scrub::Rail,
    /// Top of each picture's row, by picture index.
    pub pic_y: Vec<f32>,
    pub total: f32,
    /// Each picture's width / height as laid out.
    pub ratios: Vec<f32>,
    pub scroll_to: Option<f32>,
    pub offset: f32,
    pub bubble: Option<(f32, String)>,
    /// For the test hook: day headings on screen (label, group), each tick's rect, the slider.
    pub shown: Vec<(String, usize, Rect)>,
    pub scrub: Option<Rect>,
    /// For the test hook: where the pictures scroll (ends where the year strip starts).
    pub grid: Option<Rect>,
}

/// Lays out `groups` of pictures with these `ratios` over `width`: a heading per day, then the
/// day's justified rows (the months go to the slider only).
#[cfg(test)]
pub(super) fn build(groups: Vec<Group>, ratios: &[f32], width: f32, gap: f32) -> Dated {
    build_months(groups, ratios, width, gap, &[], true)
}

/// Height kept for a month of `n` pictures not here yet: a heading and rows of average tiles.
pub(super) fn pending_height(n: u64, width: f32, gap: f32) -> f32 {
    let target = justify::target_for(width);
    let per_row = (((width + gap) / (target * 1.33 + gap)).floor() as u64).max(1);
    DAY_H + n.div_ceil(per_row) as f32 * (target + gap) + gap * 2.0
}

/// [`build`], with the months not here yet (card 312 P3): `months` lists every month in screen
/// order with its rows and whether it is here; one not here is a [`Kind::Pending`] block on the
/// slider like any month. Empty `months`: the pictures alone, as before.
pub(super) fn build_months(groups: Vec<Group>, ratios: &[f32], width: f32, gap: f32, months: &[(String, u64, bool)], newest: bool) -> Dated {
    let target = justify::target_for(width);
    let mut b = Dated { pic_y: vec![0.0; ratios.len()], ..Default::default() };
    let mut y = 0.0;
    let mut month = None;
    let mut waiting = months.iter().filter(|m| !m.2).peekable();
    // A month not here yet sat between: the next day starts its own month on the slider.
    let mut split = false;
    let pending = |b: &mut Dated, y: &mut f32, m: &(String, u64, bool)| {
        let key = month_of_key(&m.0);
        b.segs.push(scrub::Seg { year: key.map_or(0, |k| k.0), month: key.map(|k| k.1), l0: *y, l1: *y });
        b.seg_pics.push(m.1 as usize);
        let h = pending_height(m.1, width, gap);
        b.items.push(Item { y: *y, h, kind: Kind::Pending(m.0.clone()) });
        *y += h;
    };
    for (n, g) in groups.iter().enumerate() {
        let here = super::months::key_of(g.day);
        while let Some(m) = waiting.next_if(|m| super::months::before(&m.0, &here, newest)) {
            pending(&mut b, &mut y, m);
            split = true;
        }
        // No month heading in the grid (card 170 mockup): the day headings already name the month;
        // the rail still lists the months, and "No date" last.
        let key = g.day.map(|(yr, mo, _)| (yr, mo));
        if b.segs.is_empty() || split || month != key {
            split = false;
            month = key;
            b.segs.push(scrub::Seg { year: key.map_or(0, |k| k.0), month: key.map(|k| k.1), l0: y, l1: y });
            b.seg_pics.push(0);
        }
        if let Some(m) = b.seg_pics.last_mut() {
            *m += g.end - g.start;
        }
        b.items.push(Item { y, h: DAY_H, kind: Kind::Day(n) });
        y += DAY_H;
        for r in justify::rows(&ratios[g.start..g.end], width, target, gap) {
            let row = justify::Row { start: g.start + r.start, end: g.start + r.end, height: r.height };
            b.pic_y[row.start..row.end].fill(y);
            b.items.push(Item { y, h: row.height, kind: Kind::Row(row) });
            y += r.height + gap;
        }
        y += gap * 2.0;
    }
    for m in waiting {
        pending(&mut b, &mut y, m);
    }
    b.total = y;
    let next: Vec<f32> = b.segs.iter().skip(1).map(|s| s.l0).chain([y]).collect();
    for (s, end) in b.segs.iter_mut().zip(next) {
        s.l1 = end;
    }
    b.groups = groups;
    b
}

/// "YYYY-MM" as (year, month); "" (No date): None.
fn month_of_key(k: &str) -> Option<(i32, u32)> {
    Some((k.get(0..4)?.parse().ok()?, k.get(5..7)?.parse().ok()?))
}

impl Dated {
    /// The items that reach into `top..bottom` (layout coordinates).
    pub fn visible(&self, top: f32, bottom: f32) -> std::ops::Range<usize> {
        let from = self.items.partition_point(|it| it.y + it.h < top);
        let to = self.items.partition_point(|it| it.y <= bottom);
        from..to.max(from)
    }
}

/// Where the view goes in the new layout `b` to show what it showed in `d` (card 312 P3): the
/// same place in the month at its top. None when nothing was shown yet or that month is gone.
pub(super) fn anchored(d: &Dated, b: &Dated) -> Option<f32> {
    if d.total <= 0.0 || d.offset <= 0.0 {
        return None;
    }
    let old = d.segs.iter().find(|s| s.l0 <= d.offset && d.offset < s.l1)?;
    let new = b.segs.iter().find(|s| s.year == old.year && s.month == old.month)?;
    let into = (d.offset - old.l0).min((new.l1 - new.l0 - 1.0).max(0.0));
    Some(new.l0 + into)
}

/// The viewer's offset east of UTC in seconds, and today's date there.
pub(super) fn here_now() -> (i64, Day) {
    #[cfg(target_arch = "wasm32")]
    let (now, offset) = {
        let d = js_sys::Date::new_0();
        ((js_sys::Date::now() / 1000.0) as i64, -(d.get_timezone_offset() * 60.0) as i64)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let (now, offset) = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64), 0);
    (offset, civil((now + offset).div_euclid(86400)))
}

/// The folder filter in the library's title row: the library's top folder, the folder shown, and
/// the folders to pick from (path, name, depth below the top).
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct FolderChip {
    pub root: String,
    pub current: String,
    pub options: Vec<(String, String, usize)>,
}

/// What choosing `path` in the library's folder filter does: `None` when it is already shown,
/// else `Some(true)` for "All folders" (every picture in the library, also when they are only in
/// subfolders) and `Some(false)` for one folder. `everything`: every picture is shown now.
pub(in crate::home) fn filter_pick(path: &str, root: &str, current: &str, everything: bool) -> Option<bool> {
    let all = path == root;
    let same = path == current && everything == all;
    (!same).then_some(all)
}

/// Whether the library grid draws egui's plain scroll bar. It does not: the year strip on the
/// right is the scroll indicator (card 181 F7). Drive and the other Photos lists keep theirs.
pub(super) const SCROLL_BAR: bool = false;

/// The width the library pictures get: everything left of the year strip.
pub(super) fn grid_width(avail: f32) -> f32 {
    let room = if SCROLL_BAR { house::SCROLL_ROOM } else { 0.0 };
    (avail - room - scrub::WIDTH).max(80.0)
}

impl super::PhotoMode {
    /// Puts the pictures in date order, but only when the list, zone or direction changed since
    /// the last check (card 191: the whole library was checked every frame).
    pub(super) fn keep_in_order(&mut self, offset: i64) {
        if self.dated.order_key != (self.pics.version(), offset, self.newest_first.0) {
            if !is_ordered(&self.pics, offset, self.newest_first.0) {
                order(&mut self.pics, offset, self.newest_first.0);
            }
            self.dated.order_key = (self.pics.version(), offset, self.newest_first.0);
        }
    }

    /// The library grid under day headings, with the date slider on the right. Returns what a
    /// tile was clicked with, as the plain grid does.
    pub(super) fn dated_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend) -> Option<(usize, super::Hit)> {
        let (offset, today) = here_now();
        self.keep_in_order(offset);
        let avail = ui.available_rect_before_wrap();
        let width = grid_width(avail.width());
        let key = (width.to_bits(), self.pics.version(), self.ratios_gen, offset, today, self.months.version);
        let mut d = std::mem::take(&mut self.dated);
        if d.key != key {
            let ratios: Vec<f32> = self.pics.iter().map(|p| self.ratio_of(p)).collect();
            let months = if self.months.on { self.months.layout(self.newest_first.0) } else { Vec::new() };
            let mut b = build_months(group(&self.pics, offset, today), &ratios, width, GAP, &months, self.newest_first.0);
            b.ratios = ratios;
            b.key = key;
            b.scroll_to = d.scroll_to;
            // Card 312 P3: a month above the view arrived (or left): the view stays on its month.
            if self.months.on && b.scroll_to.is_none() {
                b.scroll_to = anchored(&d, &b);
            }
            d = b;
        }
        // The year strip is the one scroll indicator here (card 181 F7): no plain scroll bar, and no
        // room kept for one. The wheel, touch drag and the strip still scroll.
        let bar = if SCROLL_BAR { ScrollBarVisibility::VisibleWhenNeeded } else { ScrollBarVisibility::AlwaysHidden };
        let mut sa = egui::ScrollArea::vertical().id_salt("photos_dated").auto_shrink([false, false]).max_width(width).scroll_bar_visibility(bar);
        if let Some(o) = d.scroll_to.take() {
            sa = sa.vertical_scroll_offset(o);
        }
        let (mut hit, mut tick, mut shown, mut ahead) = (None, None, Vec::new(), 0..0);
        let (mut want_months, mut view_bottom, mut view_top): (Vec<String>, f32, f32) = (Vec::new(), 0.0, 0.0);
        let any = !self.alb.selected.is_empty();
        let out = sa.show_viewport(ui, |ui, view| {
            let (_, area) = ui.allocate_space(vec2(width, d.total.max(1.0)));
            let seen_rect = view.translate(area.min.to_vec2()).intersect(ui.clip_rect());
            self.bg_menu(ui, seen_rect);
            let range = d.visible(view.min.y - view.height(), view.max.y + view.height());
            ahead = d.visible(view.max.y + view.height(), view.max.y + 2.0 * view.height());
            for it in &d.items[range] {
                let top = area.min.y + it.y;
                match &it.kind {
                    Kind::Day(n) => {
                        let g = &d.groups[*n];
                        let row = Rect::from_min_size(pos2(area.min.x, top), vec2(width, DAY_H));
                        let circle = Rect::from_center_size(pos2(area.min.x + 11.0, row.center().y), vec2(20.0, 20.0));
                        let all = self.pics[g.start..g.end].iter().all(|p| self.alb.selected.contains(&p.id));
                        let resp = ui.interact(circle.expand(4.0), ui.scope_id().with(("day_tick", g.day)), Sense::click());
                        if all || any || ui.rect_contains_pointer(row) {
                            day_tick(ui.painter(), circle, all, resp.hovered());
                        }
                        let label = ui.painter().text(
                            pos2(area.min.x + 30.0, row.center().y),
                            Align2::LEFT_CENTER,
                            &g.label,
                            FontId::proportional(house::BODY),
                            theme::text(),
                        );
                        if resp.clicked() {
                            tick = Some(*n);
                        }
                        let tip = if all { "Deselect this day" } else { "Select this day" };
                        let resp = if self.viewer.is_none() { resp.on_hover_text(tip) } else { resp };
                        if resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        house::target(ctx, &format!("photos:day:{n}"), circle);
                        house::target(ctx, &format!("photos:day-label:{n}"), label);
                        if row.max.y > ui.clip_rect().min.y && row.min.y < ui.clip_rect().max.y {
                            shown.push((g.label.clone(), *n, circle));
                        }
                    }
                    Kind::Pending(m) => {
                        // Grey tiles until the month's pictures arrive; asked for now.
                        let r = Rect::from_min_size(pos2(area.min.x, top + DAY_H), vec2(width, (it.h - DAY_H - GAP * 2.0).max(0.0)));
                        ui.painter().rect_filled(r, 2.0, theme::divider());
                        // Asked for once it is in view (the screen above and below only draw it).
                        if it.y + it.h >= view.min.y && it.y <= view.max.y {
                            want_months.push(m.clone());
                        }
                    }
                    Kind::Row(r) => {
                        let mut x = area.min.x;
                        for i in r.start..r.end {
                            let w = d.ratios.get(i).copied().unwrap_or(1.0) * r.height;
                            let rect = Rect::from_min_size(pos2(x, top), vec2(w, r.height));
                            x += w + GAP;
                            if rect.max.y < area.min.y + view.min.y || rect.min.y > area.min.y + view.max.y {
                                continue;
                            }
                            if let Some(h) = self.tile_ui(ui, ctx, store, i, rect) {
                                hit = Some((i, h));
                            }
                        }
                    }
                }
            }
            view_bottom = view.max.y;
            view_top = view.min.y;
            view.min.y
        });
        d.offset = out.inner;
        // Card 312 P3: the months in view, then the next month not here yet (one month ahead).
        if self.months.on {
            // One month ahead: the month after the one at the bottom of the view (not the next
            // month still missing, which would walk down the whole library a month a frame).
            let at = d.segs.iter().rposition(|sg| sg.l0 <= view_bottom);
            let next = at
                .and_then(|k| d.segs.get(k + 1))
                .map(|sg| sg.month.map_or(String::new(), |m| format!("{:04}-{m:02}", sg.year)))
                .filter(|k| !self.months.rows.contains_key(k));
            for m in want_months.into_iter().chain(next) {
                self.ask_month(ctx, store, &m);
            }
            // Card 312 P3.3: at idle the next month's previews come too; far months' textures go.
            self.months_idle(ctx, store, &d, view_top, view_bottom);
        }
        // A screen ahead, after everything on screen was asked for.
        for it in &d.items[ahead] {
            if let Kind::Row(r) = &it.kind {
                for i in r.start..r.end.min(self.pics.len()) {
                    self.want(ctx, store, i, SMALL);
                }
            }
        }
        if let Some(n) = tick {
            self.cancel_select_all();
            let g = &d.groups[n];
            let ids: Vec<String> = self.pics[g.start..g.end].iter().map(|p| p.id.clone()).collect();
            if ids.iter().all(|id| self.alb.selected.contains(id)) {
                for id in &ids {
                    self.alb.selected.remove(id);
                }
            } else {
                self.alb.selected.extend(ids);
            }
        }
        // The right edge: the year/month slider; press or drag to jump, hover names the month.
        let rect = Rect::from_min_max(pos2(avail.max.x - scrub::WIDTH, avail.min.y), avail.max);
        house::target(ctx, "photos:scrubber", rect);
        // One scale for the marker, the bubble and the jump (card 209): the view's own heights.
        let view_h = avail.height();
        if let Some(h) = &d.rail.show(ui, rect, "photos-scrub", &d.segs, d.offset, 0).hit {
            if h.pressed {
                d.scroll_to = Some(h.l.clamp(0.0, (d.total - view_h).max(0.0)));
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ctx.request_repaint();
        }
        d.bubble = d.rail.bubble(ui, &d.segs, d.offset);
        if let Some((y, label)) = &d.bubble {
            scrub::date_bubble(ui, rect, *y, label);
        }
        d.shown = shown;
        d.scrub = Some(rect);
        d.grid = Some(out.inner_rect);
        house::target(ctx, "photos:grid", out.inner_rect);
        self.dated = d;
        hit
    }

    /// The folder filter beside the count: "All folders", or the folder the library is narrowed to.
    pub(super) fn folder_chip_ui(&mut self, ui: &mut Ui) {
        let Some(chip) = self.folder_chip.clone() else { return };
        let all = chip.current == chip.root;
        let label = if all { "All folders".to_string() } else { chip.current.rsplit('/').next().unwrap_or(&chip.current).to_string() };
        let b = ui.add(house::quiet_with(Some("folder"), &label, !all).min_size(vec2(0.0, house::BUTTON_HEIGHT)));
        house::target(ui.ctx(), "photos:folder-filter", b.rect);
        let mut pick = None;
        egui::Popup::menu(&b).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            house::menu(ui, 260.0);
            let rows = std::iter::once((chip.root.clone(), "All folders".to_string(), 1)).chain(chip.options.iter().cloned());
            for (path, name, depth) in rows {
                let top = ui.cursor().min;
                let text = format!("{}{name}", "    ".repeat(depth.saturating_sub(1)));
                if house::menu_row(ui, Some(if path == chip.current { "check" } else { "" }), &text, "", true) {
                    pick = Some(path.clone());
                    ui.close();
                }
                let r = Rect::from_min_max(top, pos2(ui.min_rect().max.x, ui.cursor().min.y));
                house::target(ui.ctx(), &format!("photos:folder-filter:{path}"), r);
            }
        });
        let everything = self.shell.scope == super::shell::Scope::All;
        if let Some(p) = pick
            && let Some(all) = filter_pick(&p, &chip.root, &chip.current, everything)
        {
            self.out.push(super::Out::Folder(p, all));
        }
    }

    /// For the test hook: the library's dates, folder filter and selection.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn dated_state(&self) -> serde_json::Value {
        let r = |r: &Rect| [r.min.x, r.min.y, r.max.x, r.max.y];
        let d = &self.dated;
        serde_json::json!({
            "dated": self.dated_view(),
            "folder": self.folder,
            "folderFilter": self.folder_chip.as_ref().map(|c| serde_json::json!({
                "root": c.root, "current": c.current, "all": c.current == c.root,
                "options": c.options.iter().map(|o| &o.0).collect::<Vec<_>>(),
            })),
            "headings": d.shown.iter().map(|s| &s.0).collect::<Vec<_>>(),
            "dayTicks": d.shown.iter().map(|s| serde_json::json!({ "label": s.0, "group": s.1, "rect": r(&s.2) })).collect::<Vec<_>>(),
            "groups": d.groups.iter().map(|g| serde_json::json!([g.label, g.end - g.start])).collect::<Vec<_>>(),
            "selected": self.alb.selected.len(),
            "scrub": d.scrub.as_ref().map(r),
            "scrollBar": SCROLL_BAR,
            "grid": d.grid.as_ref().map(r),
            "bubble": d.bubble.as_ref().map(|b| &b.1),
            "offset": d.offset,
            "total": d.total,
            "months": d.segs.iter().zip(&d.seg_pics).map(|(s, n)| serde_json::json!([s.name(), n])).collect::<Vec<_>>(),
            "rail": d.rail.state(),
        })
    }
}

/// The circle left of a day heading: empty (hover: brighter), or blue with a tick when the whole
/// day is selected.
fn day_tick(p: &egui::Painter, r: Rect, on: bool, hot: bool) {
    let c = r.center();
    if on {
        p.circle_filled(c, r.width() / 2.0, theme::BLUE);
        let s = egui::Stroke::new(2.0, Color32::WHITE);
        p.line_segment([c + vec2(-4.5, 0.0), c + vec2(-1.5, 3.5)], s);
        p.line_segment([c + vec2(-1.5, 3.5), c + vec2(5.0, -3.5)], s);
    } else {
        p.circle_stroke(
            c,
            r.width() / 2.0 - 1.0,
            egui::Stroke::new(if hot { 2.0 } else { 1.5 }, if hot { Color32::WHITE } else { theme::text_dim() }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folder filter: "All folders" shows every picture (even when the top folder itself
    /// holds none), a subfolder narrows to it, and "All folders" widens back again.
    #[test]
    fn the_folder_filter_widens_and_narrows() {
        // At the top folder, showing only its own pictures: "All folders" widens to everything.
        assert_eq!(filter_pick("ada", "ada", "ada", false), Some(true));
        // Already showing everything: nothing to do.
        assert_eq!(filter_pick("ada", "ada", "ada", true), None);
        // Narrow to a subfolder, from everything or from the top folder.
        assert_eq!(filter_pick("ada/trip", "ada", "ada", true), Some(false));
        assert_eq!(filter_pick("ada/trip", "ada", "ada", false), Some(false));
        // Already narrowed to it: nothing to do; widen back from it.
        assert_eq!(filter_pick("ada/trip", "ada", "ada/trip", false), None);
        assert_eq!(filter_pick("ada", "ada", "ada/trip", false), Some(true));
    }

    fn pic(taken: Option<&str>, modified: i64) -> Pic {
        Pic { id: format!("{taken:?}{modified}"), taken: taken.map(str::to_string), modified, width: 300, height: 200, ..Default::default() }
    }

    const TODAY: Day = (2026, 11, 30);

    #[test]
    fn dates_come_from_exif_then_modified() {
        assert_eq!(when(&pic(Some("2026-11-25T18:30:05+00:00"), 0)), (2026, 11, 25, 18 * 3600 + 30 * 60 + 5));
        assert_eq!(when(&pic(None, 86400 * 365)), (1971, 1, 1, 0));
        assert_eq!(day_label(2026, 11, 25), "Wed 25 Nov");
    }

    #[test]
    fn headings_follow_the_house_dates() {
        for (day, want) in [
            (Some((2026, 11, 30)), "Today"),
            (Some((2026, 11, 29)), "Yesterday"),
            (Some((2026, 11, 28)), "Sat 28 Nov"),
            (Some((2026, 1, 1)), "Thu 1 Jan"),
            (Some((2025, 10, 5)), "Sun 5 Oct 2025"),
            (None, "No date"),
        ] {
            assert_eq!(heading(day, TODAY), want, "{day:?}");
        }
        // Yesterday across a year end.
        assert_eq!(heading(Some((2025, 12, 31)), (2026, 1, 1)), "Yesterday");
    }

    #[test]
    fn the_taken_day_is_the_cameras_and_modified_follows_the_viewers_zone() {
        // Taken late in the evening with a zone: still that day, wherever the viewer is.
        let p = pic(Some("2026-11-28T23:30:00+05:00"), 0);
        for off in [-8 * 3600, 0, 9 * 3600] {
            assert_eq!(day_of(&p, off), Some((2026, 11, 28)));
        }
        // No taken date: 2026-11-28 23:30 UTC is the 28th in London, the 29th in Tokyo, still
        // the 28th in New York.
        let t = days(2026, 11, 28) * 86400 + 23 * 3600 + 1800;
        let q = pic(None, t);
        assert_eq!(day_of(&q, 0), Some((2026, 11, 28)));
        assert_eq!(day_of(&q, 9 * 3600), Some((2026, 11, 29)));
        assert_eq!(day_of(&q, -5 * 3600), Some((2026, 11, 28)));
        // A broken taken date falls back to modified; neither = no date.
        assert_eq!(day_of(&pic(Some("2026-13-01"), t), 0), Some((2026, 11, 28)));
        assert_eq!(day_of(&pic(None, 0), 0), None);
    }

    #[test]
    fn days_group_in_order_with_no_date_last() {
        let mut pics = vec![
            pic(None, 0),
            pic(Some("2026-10-02T09:00:00"), 0),
            pic(Some("2026-11-30T09:00:00"), 0),
            pic(None, 0),
            pic(Some("2026-11-30T10:00:00"), 0),
            pic(Some("2026-11-29T23:59:59"), 0),
        ];
        for newest in [true, false] {
            assert!(order(&mut pics, 0, newest));
            assert!(!order(&mut pics, 0, newest), "already in order: no re-sort");
            let groups = group(&pics, 0, TODAY);
            let labels: Vec<&str> = groups.iter().map(|g| g.label.as_str()).collect();
            if newest {
                assert_eq!(labels, ["Today", "Yesterday", "Fri 2 Oct", "No date"]);
                assert_eq!(pics[0].taken.as_deref(), Some("2026-11-30T10:00:00"));
            } else {
                assert_eq!(labels, ["Fri 2 Oct", "Yesterday", "Today", "No date"]);
            }
            assert_eq!(groups.iter().map(|g| g.end - g.start).collect::<Vec<_>>(), if newest { [2, 1, 1, 2] } else { [1, 1, 2, 2] });
            assert_eq!(groups.last().map(|g| g.end), Some(pics.len()));
        }
        assert!(group(&[], 0, TODAY).is_empty());
    }

    #[test]
    fn layout_has_month_and_day_headings_and_keeps_shapes() {
        let mut pics =
            vec![pic(Some("2026-11-25T10:00:00"), 0), pic(Some("2026-11-25T09:00:00"), 0), pic(Some("2026-10-02T09:00:00"), 0), pic(None, 0)];
        order(&mut pics, 0, true);
        let ratios: Vec<f32> = pics.iter().map(|p| justify::ratio(p.width, p.height)).collect();
        let b = build(group(&pics, 0, TODAY), &ratios, 800.0, 4.0);
        let names: Vec<String> = b.segs.iter().map(|s| s.name()).collect();
        assert_eq!(names, ["November 2026", "October 2026", "No date"]);
        // "No date" sits after the months; the months run from heading to heading.
        assert_eq!(b.seg_pics, [2, 1, 1]);
        assert_eq!(b.segs[0].l0, 0.0);
        assert!(b.segs.windows(2).all(|w| w[0].l1 == w[1].l0 && w[0].l0 < w[0].l1));
        assert_eq!(b.segs[2].l1, b.total);
        let days: Vec<usize> = b.items.iter().filter_map(|i| if let Kind::Day(n) = i.kind { Some(n) } else { None }).collect();
        assert_eq!(days, [0, 1, 2]);
        assert!(b.items.windows(2).all(|w| w[0].y + w[0].h <= w[1].y + 0.01), "items go down the page");
        assert!(b.pic_y.windows(2).all(|w| w[0] <= w[1]));
        // Each picture keeps its shape: rows are only scaled, never cropped.
        for it in &b.items {
            if let Kind::Row(r) = &it.kind {
                assert!(r.height > 0.0 && r.height <= justify::ROW_DESKTOP + 0.01);
            }
        }
        // Visible finds only what reaches into the window.
        let v = b.visible(0.0, 10.0);
        assert_eq!(v.start, 0);
        assert!(v.end >= 1 && v.end < b.items.len());
        assert_eq!(b.visible(b.total + 100.0, b.total + 200.0).len(), 0);
    }

    #[test]
    fn the_year_strip_is_the_only_scroll_indicator() {
        assert!(!SCROLL_BAR, "no plain scroll bar in the library");
        for avail in [1000.0_f32, 700.0, 400.0] {
            // The pictures run right up to the year strip: no room is kept for a bar.
            assert_eq!(grid_width(avail) + scrub::WIDTH, avail, "at {avail}");
        }
        assert_eq!(grid_width(50.0), 80.0, "never narrower than one picture");
    }

    #[test]
    fn the_rail_names_the_month_it_lands_on() {
        let mut pics = vec![pic(Some("2026-11-25T10:00:00"), 0), pic(Some("2026-11-25T09:00:00"), 0), pic(Some("2026-10-02T09:00:00"), 0)];
        order(&mut pics, 0, true);
        let b = build(group(&pics, 0, TODAY), &[1.5; 3], 800.0, 4.0);
        let lay = scrub::layout(&b.segs, 400.0);
        for y in 0..400 {
            let (k, l) = lay.to_layout(&b.segs, y as f32).unwrap();
            // The view lands inside the month the bubble names, at or after its day heading.
            assert_eq!(scrub::seg_at(&b.segs, l), Some(k), "at {y}");
        }
        assert_eq!(b.segs[lay.to_layout(&b.segs, 0.0).unwrap().0].name(), "November 2026");
        assert_eq!(b.segs[lay.to_layout(&b.segs, 399.0).unwrap().0].name(), "October 2026");
        // The marker for the top of the view sits at the top of the rail.
        assert_eq!(lay.to_rail(&b.segs, 0.0), 10.0);
    }
}

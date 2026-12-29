//! The one Version history panel (card 151) for Sheets, Docs, Slides and Drive: a timeline of
//! saves in the right-hand [`side_panel_on_top`](super::side_panel_on_top), the bar over an older
//! version, the "Read only" strip and the "Restored … Undo" message.
//!
//! No app or network code lives here. The app hands in its versions as [`VersionRow`]s (newest
//! first) and a [`HistoryState`] it keeps between frames, and gets back what was clicked as
//! [`Action`]s plus named rectangles (`history:…`) it registers as test targets. The app owns the
//! preview of an older version and its change tint ([`changed_tint`]).
//!
//! Marks on the rail: current version = big dot, named = diamond, "Before restore" = hollow
//! circle, a group of earlier saves = stacked dots. People who can only view see the list and
//! the preview but no Restore and no naming.

use super::{Look, menu_row, menu_style, primary_button, secondary_button, side_panel_on_top};
use crate::current::{space, text};
use crate::half_written::WindowField;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

/// The side panel id (width and open state are remembered under it).
pub const PANEL_ID: &str = "version-history";
/// Every row, group row included, is this tall (two lines).
pub const ROW_HEIGHT: f32 = 60.0;
/// The fixed ⋮ column on the right of each row, so a row's width never changes on select.
pub const MENU_COLUMN: f32 = 36.0;
/// The panel's width: a quarter of the window, between these (design notes section 10); under
/// [`NARROW`] the same panel, slimmer ([`SLIM_WIDTH`]), names cut with … and shown in full on hover.
pub const PANEL_MIN_WIDTH: f32 = 260.0;
pub const PANEL_MAX_WIDTH: f32 = 320.0;
/// Share of the window the panel takes before the min/max.
pub const PANEL_SHARE: f32 = 0.25;
/// Under this window width the panel is [`SLIM_WIDTH`] wide (no second layout).
pub const NARROW: f32 = 960.0;
pub const SLIM_WIDTH: f32 = 210.0;
/// A run of this many plain saves in one day collapses into "▸ N earlier saves".
pub const GROUP_FROM: usize = 3;
/// The rail's x offset inside a row.
const RAIL: f32 = 14.0;
/// Where a row's text starts.
const TEXT_X: f32 = 32.0;

/// Message shown instead of the Restore button to people who can only view.
pub const VIEWER_NOTE: &str = "Only people who can change this file can restore it.";
/// Message under a lone current version.
pub const ONE_VERSION_NOTE: &str = "Earlier versions appear here after the next save.";
/// The error box text.
pub const ERROR_NOTE: &str = "Couldn't load earlier versions. Check the server connection.";

/// A calendar day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ymd {
    pub y: i32,
    pub m: u8,
    pub d: u8,
}

impl Ymd {
    pub const fn new(y: i32, m: u8, d: u8) -> Ymd {
        Ymd { y, m, d }
    }

    /// Days since 1970-01-01 (proleptic Gregorian).
    pub fn days(self) -> i64 {
        let (m, d) = (i64::from(self.m), i64::from(self.d));
        let y = i64::from(self.y) - i64::from(m <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn short_month(m: u8) -> &'static str {
    MONTHS.get(usize::from(m).saturating_sub(1)).map_or("", |s| &s[..3])
}

/// How a version is marked on the rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Current,
    Saved,
    Named,
    BeforeRestore,
}

/// One version as the app hands it in.
#[derive(Clone, Debug, PartialEq)]
pub struct VersionRow {
    /// The server's version number (the id in every [`Action`]).
    pub v: u64,
    pub date: Ymd,
    /// "06:40".
    pub time: String,
    /// Display name of the person who saved it.
    pub who: String,
    pub name: Option<String>,
    /// "Edited 14 cells"; `None` for old versions saved before summaries existed.
    pub summary: Option<String>,
    pub mark: Mark,
}

impl VersionRow {
    /// Second line of the row.
    pub fn second_line(&self) -> String {
        match (&self.name, self.mark) {
            (Some(n), _) => n.clone(),
            (None, Mark::Current) => "Current version".into(),
            (None, Mark::BeforeRestore) => "Before restore".into(),
            _ => self.summary.clone().unwrap_or_else(|| "Saved".into()),
        }
    }

    /// First line: time and person, always in the same place.
    pub fn first_line(&self) -> String {
        format!("{} · {}", self.time, self.who)
    }

    /// The colour dot beside the person who saved it: their account colour (the one the server
    /// sent, else a steady colour for the name). None when nobody is known ("Someone").
    pub fn who_dot(&self) -> Option<egui::Color32> {
        let who = self.who.trim();
        (!who.is_empty() && !who.eq_ignore_ascii_case("someone")).then(|| super::account_colour(who))
    }

    fn plain(&self) -> bool {
        self.mark == Mark::Saved && self.name.is_none()
    }
}

/// What the person asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Show this version (read only).
    Select(u64),
    Restore(u64),
    Name(u64, String),
    Copy(u64),
    Compare(u64),
    /// Download this version (Drive: the app has no side-by-side view or copy).
    Download(u64),
    /// "Upload new version…" on the panel's action row (Drive only).
    Upload,
    /// Close history and go back to the current version (panel ×, Esc).
    Close,
    LoadMore,
    Retry,
    Undo,
    /// The "Show changes" checkbox.
    ShowChanges(bool),
}

/// Everything the panel remembers between frames; the app also sets the flags it knows
/// (`can_restore` from the server, never guessed; `error`, `restoring`, `has_more`).
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryState {
    pub open: bool,
    pub today: Ymd,
    pub selected: Option<u64>,
    /// Keyboard position (arrows move it, Enter shows that version).
    pub cursor: Option<u64>,
    /// The "Named versions" chip.
    pub named_only: bool,
    pub show_changes: bool,
    /// Groups opened, by their newest version.
    pub expanded: Vec<u64>,
    /// The ⋮ menu: version and where it opens.
    pub menu: Option<(u64, Pos2)>,
    /// Naming a version: which one and the typed name.
    pub naming: Option<(u64, String)>,
    /// Narrow window: an older version is shown and the list is hidden behind "‹ Versions".
    pub preview: bool,
    /// "Restored the 06:40 version …" while shown.
    pub toast: Option<String>,
    pub can_restore: bool,
    pub can_copy: bool,
    /// "Compare with current version" in ⋮ (false where the app can't compare, e.g. Drive).
    pub can_compare: bool,
    /// "Download" in ⋮ for an older version (Drive only).
    pub can_download: bool,
    /// "Upload new version…" on the action row (Drive, editors only; hidden otherwise).
    pub can_upload: bool,
    pub error: bool,
    pub restoring: bool,
    /// The picked version is still on its way and the page shows another: Restore waits.
    pub opening: bool,
    pub has_more: bool,
}

impl HistoryState {
    pub fn new(today: Ymd) -> HistoryState {
        HistoryState {
            open: false,
            today,
            selected: None,
            cursor: None,
            named_only: false,
            show_changes: true,
            expanded: Vec::new(),
            menu: None,
            naming: None,
            preview: false,
            toast: None,
            can_restore: true,
            can_copy: true,
            can_compare: true,
            can_download: false,
            can_upload: false,
            error: false,
            restoring: false,
            opening: false,
            has_more: false,
        }
    }

    /// Restore finished: close the panel and show the Undo message.
    pub fn restored(&mut self, row: &VersionRow) {
        self.restoring = false;
        self.open = false;
        self.selected = None;
        self.preview = false;
        self.toast = Some(row.time.clone());
    }

    /// JSON for the app's test-hook snapshot (`"history": {…}`).
    pub fn snapshot(&self) -> String {
        let opt = |o: Option<u64>| o.map_or("null".to_string(), |v| v.to_string());
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        format!(
            "{{\"open\":{},\"selected\":{},\"cursor\":{},\"named_only\":{},\"show_changes\":{},\"expanded\":{:?},\"menu\":{},\"naming\":{},\"preview\":{},\"toast\":{},\"can_restore\":{},\"can_copy\":{},\"can_compare\":{},\"can_download\":{},\"can_upload\":{},\"error\":{},\"restoring\":{},\"has_more\":{}}}",
            self.open,
            opt(self.selected),
            opt(self.cursor),
            self.named_only,
            self.show_changes,
            self.expanded,
            opt(self.menu.map(|m| m.0)),
            opt(self.naming.as_ref().map(|n| n.0)),
            self.preview,
            self.toast.as_ref().map_or("null".to_string(), |t| format!("\"{}\"", esc(t))),
            self.can_restore,
            self.can_copy,
            self.can_compare,
            self.can_download,
            self.can_upload,
            self.error,
            self.restoring,
            self.has_more,
        )
    }
}

/// What a piece drew: the clicks, and named rectangles for test targets.
#[derive(Debug)]
pub struct HistoryOut {
    pub actions: Vec<Action>,
    pub targets: Vec<(String, Rect)>,
    pub rect: Rect,
}

impl Default for HistoryOut {
    fn default() -> Self {
        HistoryOut { actions: Vec::new(), targets: Vec::new(), rect: Rect::NOTHING }
    }
}

impl HistoryOut {
    fn target(&mut self, name: impl Into<String>, rect: Rect) {
        self.targets.push((name.into(), rect));
    }
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Heading(String),
    /// Index into the rows.
    Row(usize),
    Group {
        key: u64,
        count: usize,
        from: String,
        to: String,
        open: bool,
    },
    Note(&'static str),
    LoadMore,
}

/// The day heading: "Today", "Yesterday", "28 Nov" for the last month, then "October";
/// the year is added when it is not this year.
pub fn heading(date: Ymd, today: Ymd) -> String {
    let ago = today.days() - date.days();
    let year = if date.y == today.y { String::new() } else { format!(" {}", date.y) };
    match ago {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=31 => format!("{} {}{year}", date.d, short_month(date.m)),
        _ => format!("{}{year}", MONTHS.get(usize::from(date.m).saturating_sub(1)).unwrap_or(&"")),
    }
}

/// The bar's date: "30 Nov, 06:40" (with the year when not this year).
pub fn bar_date(row: &VersionRow, today: Ymd) -> String {
    let year = if row.date.y == today.y { String::new() } else { format!(" {}", row.date.y) };
    format!("{} {}{year}, {}", row.date.d, short_month(row.date.m), row.time)
}

/// Lays the rows (newest first) out as headings, rows and groups.
pub fn lines(rows: &[VersionRow], st: &HistoryState) -> Vec<Line> {
    let mut out = Vec::new();
    let mut last_heading = String::new();
    let mut i = 0;
    while i < rows.len() {
        let r = &rows[i];
        if st.named_only && !(r.mark == Mark::Current || r.name.is_some()) {
            i += 1;
            continue;
        }
        let h = if st.error && r.mark == Mark::Current { "Current version".to_string() } else { heading(r.date, st.today) };
        if h != last_heading {
            out.push(Line::Heading(h.clone()));
            last_heading = h;
        }
        // A run of plain saves on one day (not today) collapses.
        let run = if st.named_only || r.date == st.today { 0 } else { rows[i..].iter().take_while(|x| x.plain() && x.date == r.date).count() };
        if run >= GROUP_FROM {
            let open = st.expanded.contains(&r.v);
            out.push(Line::Group { key: r.v, count: run, from: rows[i + run - 1].time.clone(), to: r.time.clone(), open });
            if open {
                out.extend((i..i + run).map(Line::Row));
            }
            i += run;
            continue;
        }
        out.push(Line::Row(i));
        i += 1;
    }
    if rows.len() == 1 && !st.error && !st.has_more {
        out.push(Line::Note(ONE_VERSION_NOTE));
    }
    if st.has_more && !st.error {
        out.push(Line::LoadMore);
    }
    out
}

/// The panel width for a window `width` wide.
pub fn panel_width(width: f32) -> f32 {
    if width < NARROW { SLIM_WIDTH.min(width) } else { (width * PANEL_SHARE).clamp(PANEL_MIN_WIDTH, PANEL_MAX_WIDTH) }
}

/// The page left for the document beside the open panel and below the read-only strip
/// (`strip` tall: pass 0 unless an older version is shown). Pure, for tests.
pub fn content_rect(area: Rect, st: &HistoryState, strip: f32) -> Rect {
    if !st.open {
        return area;
    }
    let mut r = area;
    r.max.x = (area.right() - panel_width(area.width())).max(area.left());
    if strip > 0.0 {
        r.min.y = (area.top() + strip.max(0.0)).min(area.bottom());
    }
    r
}

/// Reserves [`content_rect`]'s leftovers in `ui` as empty egui panels (right = the history
/// panel, top = the read-only strip), so an app's central panel drawn afterwards fits beside
/// them instead of under them. Returns the content rect. Shared by any app whose document
/// view is drawn by an engine after the shell (Slides).
pub fn reserve_room(ui: &mut Ui, st: &HistoryState, strip: f32) -> Rect {
    let area = ui.available_rect_before_wrap();
    let want = content_rect(area, st, strip);
    let right = area.right() - want.right();
    if right > 0.0 {
        egui::Panel::right(egui::Id::unique(PANEL_ID).with("room"))
            .resizable(false)
            .show_separator_line(false)
            .exact_size(right)
            .frame(egui::Frame::NONE)
            .show(ui, |_| ());
    }
    let top = want.top() - area.top();
    if top > 0.0 {
        egui::Panel::top(egui::Id::unique(PANEL_ID).with("strip-room"))
            .resizable(false)
            .show_separator_line(false)
            .exact_size(top)
            .frame(egui::Frame::NONE)
            .show(ui, |_| ());
    }
    want
}

/// The old two-step narrow flow is dropped (one layout, slimmer panel): always false.
pub fn is_narrow(_width: f32) -> bool {
    false
}

fn tints(look: &Look) -> crate::history::Tints {
    // The dark card is the only dark one; a Look never mixes themes.
    if look.card == Look::DARK.card { crate::history::DARK } else { crate::history::LIGHT }
}

fn c(hex: crate::Hex) -> Color32 {
    let [r, g, b] = crate::parts(hex);
    Color32::from_rgb(r, g, b)
}

/// The picked-row tint for `look`.
pub fn selected_tint(look: &Look) -> Color32 {
    c(tints(look).selected)
}

/// The tint an app paints under changed cells, paragraphs or slides.
pub fn changed_tint(look: &Look) -> Color32 {
    c(tints(look).changed)
}

/// Lays `s` out in `width`, at most `rows` lines, cut with "…".
fn clipped(ui: &Ui, s: &str, size: f32, color: Color32, width: f32, rows: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(s.to_string(), FontId::proportional(size), color, width.max(1.0));
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

fn mark(p: &egui::Painter, look: &Look, at: Pos2, m: Option<Mark>) {
    match m {
        Some(Mark::Current) => {
            p.circle_filled(at, 6.0, look.accent);
        }
        Some(Mark::Saved) => {
            p.circle_filled(at, 3.5, look.dim);
        }
        Some(Mark::BeforeRestore) => {
            p.circle_stroke(at, 5.0, Stroke::new(2.0, look.accent));
        }
        Some(Mark::Named) => {
            let s = 6.0;
            let pts = vec![at + vec2(0.0, -s), at + vec2(s, 0.0), at + vec2(0.0, s), at + vec2(-s, 0.0)];
            let _ = p.add(egui::Shape::convex_polygon(pts, look.accent, Stroke::NONE));
        }
        // A group: three stacked dots.
        None => {
            for dy in [-6.0, 0.0, 6.0] {
                p.circle_filled(at + vec2(0.0, dy), 2.5, look.dim);
            }
        }
    }
}

fn dots(p: &egui::Painter, look: &Look, r: Rect) {
    for dy in [-5.0, 0.0, 5.0] {
        p.circle_filled(r.center() + vec2(0.0, dy), 1.8, look.text);
    }
}

/// The version history panel. Draw it after the page so it lies on top. `area` is the page. Under a window
/// (`ui::is_covered`) it stays as it is and reads no key.
pub fn version_history(ctx: &egui::Context, look: &Look, area: Rect, rows: &[VersionRow], st: &mut HistoryState) -> HistoryOut {
    let mut out = HistoryOut::default();
    if !st.open {
        return out;
    }
    let was_open = st.open;
    let narrow = false;
    let mut open = st.open;
    // Fixed width (James 2026-11-30: the document must stay visible while picking).
    super::set_side_fixed(ctx, PANEL_ID, Some(panel_width(area.width())));
    let mut covered = false;
    let side = side_panel_on_top(ctx, look, PANEL_ID, "Version history", area, &mut open, |ui| {
        covered = super::is_covered(ui);
        body(ui, look, rows, st, false, &mut out);
    });
    if let Some(x) = &side.close {
        out.target("history:close", x.rect);
    }
    out.rect = side.rect;
    // Keyboard: arrows move, Enter shows, Esc closes (a menu or naming first).
    if covered {
        // The menu lies as high as the window.
        st.menu = None;
    } else if st.naming.is_none() {
        let (down, up, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        let visible: Vec<u64> = lines(rows, st).iter().filter_map(|l| if let Line::Row(i) = l { Some(rows[*i].v) } else { None }).collect();
        if (down || up) && !visible.is_empty() {
            let at = st.cursor.or(st.selected).and_then(|v| visible.iter().position(|x| *x == v));
            let next = match (at, down) {
                (None, _) => 0,
                (Some(a), true) => (a + 1).min(visible.len() - 1),
                (Some(a), false) => a.saturating_sub(1),
            };
            st.cursor = Some(visible[next]);
        }
        if enter && let Some(v) = st.cursor {
            select(st, v, narrow, &mut out);
        }
        if esc {
            if st.menu.is_some() {
                st.menu = None;
            } else {
                open = false;
            }
        }
    }
    menu(ctx, look, rows, st, &mut out);
    if was_open && !open {
        st.open = false;
        st.selected = None;
        st.preview = false;
        st.menu = None;
        out.actions.push(Action::Close);
    }
    out
}

/// The same list (chip, rows, groups, notes, Load older) inside another surface, without the
/// panel frame or keyboard handling: Drive's Details › Versions. The ⋮ menu still opens on top.
pub fn version_list(ui: &mut Ui, look: &Look, rows: &[VersionRow], st: &mut HistoryState) -> HistoryOut {
    let mut out = HistoryOut::default();
    let top = ui.cursor().min;
    body(ui, look, rows, st, true, &mut out);
    let ctx = ui.ctx().clone();
    menu(&ctx, look, rows, st, &mut out);
    out.rect = Rect::from_min_max(top, ui.min_rect().max);
    out
}

fn select(st: &mut HistoryState, v: u64, narrow: bool, out: &mut HistoryOut) {
    st.selected = Some(v);
    st.cursor = Some(v);
    st.menu = None;
    if narrow {
        st.preview = true;
    }
    out.actions.push(Action::Select(v));
}

/// `list`: drawn inside another surface (Drive), so the viewer note sits under the action row
/// (the full panel shows it in the bottom bar instead).
fn body(ui: &mut Ui, look: &Look, rows: &[VersionRow], st: &mut HistoryState, list: bool, out: &mut HistoryOut) {
    // One action row: the chip, then only the actions this
    // person can use right now (James 2026-11-30: no disabled buttons stacked above the list).
    let older_picked = st.selected.filter(|v| rows.iter().any(|r| r.v == *v && r.mark != Mark::Current));
    ui.horizontal_wrapped(|ui| {
        let label = "Named versions";
        let pill = if st.named_only { primary_button(look, label) } else { secondary_button(look, label) };
        let chip = ui.add(pill.min_size(vec2(0.0, 32.0)));
        out.target("history:named-chip", chip.rect);
        if chip.clicked() {
            st.named_only = !st.named_only;
        }
        if st.can_upload && st.can_restore {
            let up = ui.add(secondary_button(look, "Upload new version…").min_size(vec2(0.0, 32.0)));
            out.target("history:upload", up.rect);
            if up.clicked() {
                out.actions.push(Action::Upload);
            }
        }
        if st.can_download
            && let Some(v) = older_picked
        {
            let d = ui.add(secondary_button(look, "Download").min_size(vec2(0.0, 32.0)));
            out.target("history:download", d.rect);
            if d.clicked() {
                out.actions.push(Action::Download(v));
            }
        }
    });
    if list && !st.can_restore {
        ui.add_space(space::S);
        // Full text colour: the dim grey failed 4.5:1 on the dark card.
        let note = super::sentence(ui, look, VIEWER_NOTE);
        out.target("history:viewer-note", note.rect);
    }
    ui.add_space(space::S);
    if st.error {
        let w = ui.available_width();
        egui::Frame::new().fill(c(tints(look).warn)).corner_radius(CornerRadius::same(8)).inner_margin(space::M).show(ui, |ui| {
            ui.set_width(w - 2.0 * space::M);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("!").size(text::BODY).strong().color(look.danger));
                ui.add(super::copyable(egui::RichText::new(ERROR_NOTE).size(text::BODY).color(look.text)));
            });
            let again = ui.add(secondary_button(look, "Try again").min_size(vec2(0.0, 32.0)));
            out.target("history:retry", again.rect);
            if again.clicked() {
                out.actions.push(Action::Retry);
            }
        });
        ui.add_space(space::S);
    }
    ui.style_mut().spacing.scroll = egui::style::ScrollStyle::thin();
    egui::ScrollArea::vertical().id_salt("history-list").auto_shrink([false, false]).show(ui, |ui| {
        for line in lines(rows, st) {
            match line {
                Line::Heading(h) => {
                    ui.add_space(space::S);
                    ui.label(egui::RichText::new(h).size(text::NOTE).strong().color(look.dim));
                }
                Line::Row(i) => row(ui, look, &rows[i], st, out),
                Line::Group { key, count, from, to, open } => {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
                    let p = ui.painter();
                    if resp.hovered() {
                        p.rect_filled(r, 0, look.hover);
                    }
                    p.vline(r.left() + RAIL, r.y_range(), Stroke::new(1.0, look.edge));
                    mark(p, look, pos2(r.left() + RAIL, r.center().y), None);
                    let arrow = if open { "▾" } else { "▸" };
                    p.text(
                        pos2(r.left() + TEXT_X, r.center().y - 10.0),
                        Align2::LEFT_CENTER,
                        format!("{arrow} {count} earlier saves"),
                        FontId::proportional(text::BODY),
                        look.accent,
                    );
                    p.text(
                        pos2(r.left() + TEXT_X, r.center().y + 10.0),
                        Align2::LEFT_CENTER,
                        format!("{from} – {to}"),
                        FontId::proportional(text::NOTE),
                        look.dim,
                    );
                    out.target(format!("history:group-{key}"), r);
                    if resp.clicked() {
                        if open {
                            st.expanded.retain(|k| *k != key);
                        } else {
                            st.expanded.push(key);
                        }
                    }
                }
                Line::Note(n) => {
                    ui.add_space(space::S);
                    ui.label(egui::RichText::new(n).size(text::NOTE).color(look.dim));
                }
                Line::LoadMore => {
                    ui.add_space(space::S);
                    let more = ui.add(secondary_button(look, "Load older versions").min_size(vec2(0.0, 32.0)));
                    out.target("history:load-more", more.rect);
                    if more.clicked() {
                        out.actions.push(Action::LoadMore);
                    }
                }
            }
        }
    });
}

fn row(ui: &mut Ui, look: &Look, r: &VersionRow, st: &mut HistoryState, out: &mut HistoryOut) {
    // Rows scrolled out of the list are clipped: publish no target for them (a click there hits
    // whatever is drawn on top, e.g. the Named chip), so a test cannot "click" a hidden ⋮.
    let clip = ui.clip_rect();
    let shown = |x: Rect| clip.contains(x.center());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let picked = st.selected == Some(r.v);
    let p = ui.painter().clone();
    if picked {
        p.rect_filled(rect, 0, selected_tint(look));
        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 0, look.accent);
    } else if resp.hovered() || st.cursor == Some(r.v) {
        p.rect_filled(rect, 0, look.hover);
    }
    p.vline(rect.left() + RAIL, rect.y_range(), Stroke::new(1.0, look.edge));
    let mk = if r.name.is_some() && r.mark == Mark::Saved { Mark::Named } else { r.mark };
    mark(&p, look, pos2(rect.left() + RAIL, rect.center().y), Some(mk));
    let width = rect.width() - TEXT_X - MENU_COLUMN;
    let line1 = clipped(ui, &r.first_line(), text::NOTE, if picked { look.text } else { look.dim }, width - 16.0, 1);
    let line1_at = pos2(rect.left() + TEXT_X, rect.center().y - 4.0 - line1.size().y);
    let line1_end = line1_at + vec2(line1.size().x, line1.size().y / 2.0);
    p.galley(line1_at, line1, look.text);
    if let Some(c) = r.who_dot() {
        let at = line1_end + vec2(8.0, 0.0);
        p.circle_filled(at, 4.0, c);
        let d = Rect::from_center_size(at, vec2(8.0, 8.0));
        if shown(d) {
            out.target(format!("history:dot-{}", r.v), d);
        }
    }
    let y2 = rect.center().y + 2.0;
    if let Some((v, name)) = st.naming.as_mut().filter(|n| n.0 == r.v) {
        let field = Rect::from_min_size(pos2(rect.left() + TEXT_X, y2 - 2.0), vec2(width, 28.0));
        let f = super::line_field_at(ui, look, field, &mut WindowField(name), egui::Id::unique("history-name"), text::BODY, "Name this version");
        out.target("history:name-field", f.rect);
        // Its window is the list: a press on the page beside it gives the keyboard to the page.
        super::keep_keys(ui, &f, ui.clip_rect(), false);
        // Taken: the panel's own Enter and Escape come after this.
        let own = !super::is_covered(ui);
        let take = |k| own && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let (enter, esc) = (f.lost_focus() && take(egui::Key::Enter), take(egui::Key::Escape));
        if enter {
            let n = name.trim().to_string();
            if !n.is_empty() {
                out.actions.push(Action::Name(*v, n));
            }
            st.naming = None;
        } else if esc {
            st.naming = None;
        }
    } else {
        let named = r.name.is_some();
        let col = if picked || named { look.text } else { look.dim };
        let line2 = clipped(ui, &r.second_line(), text::BODY, col, width, 1);
        p.galley(pos2(rect.left() + TEXT_X, y2), line2, col);
    }
    // The fixed ⋮ column, centred on the two lines.
    // No ⋮ when it would open an empty menu (a viewer on the current version in Drive).
    if menu_items(st, r.mark == Mark::Current).is_empty() {
        if shown(rect) {
            out.target(format!("history:row-{}", r.v), rect);
        }
        if resp.clicked() {
            select(st, r.v, is_narrow(ui.ctx().content_rect().width()), out);
        }
        if let Some(name) = &r.name {
            resp.on_hover_text(name);
        }
        return;
    }
    let m = Rect::from_center_size(pos2(rect.right() - MENU_COLUMN / 2.0, rect.center().y), vec2(MENU_COLUMN - 4.0, MENU_COLUMN - 4.0));
    let mr = ui.interact(m, egui::Id::unique(("history-dots", r.v)), Sense::click()).on_hover_text("More");
    if mr.hovered() {
        p.circle_filled(m.center(), m.width() / 2.0, look.hover);
    }
    dots(&p, look, m);
    if shown(rect) {
        out.target(format!("history:row-{}", r.v), rect);
        out.target(format!("history:menu-{}", r.v), m);
    }
    if mr.clicked() {
        st.menu = if st.menu.is_some_and(|x| x.0 == r.v) { None } else { Some((r.v, m.left_bottom())) };
    } else if resp.clicked() {
        select(st, r.v, is_narrow(ui.ctx().content_rect().width()), out);
    }
    if let Some(name) = &r.name {
        resp.on_hover_text(name);
    }
}

/// The ⋮ menu items for version `v`, in order.
pub fn menu_items(st: &HistoryState, current: bool) -> Vec<&'static str> {
    let mut items = Vec::new();
    if st.can_restore {
        items.push("Name this version");
    }
    if !current && st.can_compare {
        items.push("Compare with current version");
    }
    if st.can_copy {
        items.push("Make a copy");
    }
    if st.can_download && !current {
        items.push("Download");
    }
    if st.can_restore && !current {
        items.push("Restore");
    }
    items
}

fn menu(ctx: &egui::Context, look: &Look, rows: &[VersionRow], st: &mut HistoryState, out: &mut HistoryOut) {
    let Some((v, at)) = st.menu else { return };
    let Some(r) = rows.iter().find(|r| r.v == v) else {
        st.menu = None;
        return;
    };
    let current = r.mark == Mark::Current;
    let items = menu_items(st, current);
    let shown =
        egui::Area::new(egui::Id::unique(PANEL_ID).with("menu")).order(egui::Order::Foreground).fixed_pos(at + vec2(-200.0, 0.0)).show(ctx, |ui| {
            egui::Frame::menu(ui.style()).fill(look.card).stroke(Stroke::new(1.0, look.edge)).show(ui, |ui| {
                menu_style(ui, look, 230.0);
                for item in &items {
                    let resp = menu_row(ui, look, None, item, "", true);
                    let key = match *item {
                        "Name this version" => "name",
                        "Compare with current version" => "compare",
                        "Make a copy" => "copy",
                        "Download" => "download",
                        _ => "restore",
                    };
                    out.target(format!("history:menu:{key}"), resp.rect);
                    if resp.clicked() {
                        st.menu = None;
                        match key {
                            "name" => st.naming = Some((v, r.name.clone().unwrap_or_default())),
                            "compare" => out.actions.push(Action::Compare(v)),
                            "copy" => out.actions.push(Action::Copy(v)),
                            "download" => out.actions.push(Action::Download(v)),
                            _ => {
                                st.restoring = true;
                                out.actions.push(Action::Restore(v));
                            }
                        }
                    }
                }
            });
        });
    // A click anywhere else closes it (the ⋮ itself toggles in `row`).
    let outside = ctx.input(|i| {
        i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !shown.response.rect.contains(p) && p.distance(at) > MENU_COLUMN)
    });
    if outside {
        st.menu = None;
    }
}

/// The bar over the page while an older version is shown: date, then the name bold on up to two
/// lines, then Make a copy + Restore (or the viewer note). Narrow: "‹ Versions" goes back to the
/// list, and Make a copy / Name / Compare sit in ⋮.
pub fn history_bar(ui: &mut Ui, look: &Look, rows: &[VersionRow], st: &mut HistoryState) -> HistoryOut {
    let mut out = HistoryOut::default();
    let Some(r) = st.selected.and_then(|v| rows.iter().find(|r| r.v == v)) else { return out };
    let narrow = is_narrow(ui.ctx().content_rect().width());
    let current = r.mark == Mark::Current;
    let full = ui.available_width();
    let inner = ui.horizontal(|ui| {
        if narrow && st.preview {
            let back = ui.add(secondary_button(look, "‹ Versions").min_size(vec2(0.0, 32.0)));
            out.target("history:back", back.rect);
            if back.clicked() {
                st.preview = false;
                st.open = true;
            }
        }
        let buttons = if !st.can_restore {
            260.0
        } else if narrow {
            140.0
        } else {
            260.0
        };
        let w = (ui.available_width() - buttons).max(80.0);
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.label(egui::RichText::new(bar_date(r, st.today)).size(text::NOTE).color(look.dim));
            if let Some(n) = &r.name {
                let g = clipped(ui, n, text::BODY, look.text, w, 2);
                let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(rect.min, g, look.text);
                out.target("history:bar-name", rect);
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !st.can_restore {
                let note = ui.label(egui::RichText::new(VIEWER_NOTE).size(text::NOTE).color(look.text));
                out.target("history:viewer-note", note.rect);
                if st.can_copy && !narrow {
                    let copy = ui.add(secondary_button(look, "Make a copy"));
                    out.target("history:copy", copy.rect);
                    if copy.clicked() {
                        out.actions.push(Action::Copy(r.v));
                    }
                }
                return;
            }
            if !current {
                let label = if st.restoring { "Restoring…" } else { "Restore" };
                let restore = ui.add_enabled(!st.restoring && !st.opening, primary_button(look, label));
                out.target("history:restore", restore.rect);
                if restore.clicked() {
                    st.restoring = true;
                    out.actions.push(Action::Restore(r.v));
                }
            }
            if narrow {
                let (m, mr) = ui.allocate_exact_size(vec2(MENU_COLUMN, MENU_COLUMN), Sense::click());
                dots(ui.painter(), look, m);
                out.target("history:bar-menu", m);
                if mr.clicked() {
                    st.menu = Some((r.v, m.left_bottom()));
                }
            } else if st.can_copy {
                let copy = ui.add(secondary_button(look, "Make a copy"));
                out.target("history:copy", copy.rect);
                if copy.clicked() {
                    out.actions.push(Action::Copy(r.v));
                }
            }
        });
    });
    out.rect = Rect::from_min_size(inner.response.rect.min, vec2(full, inner.response.rect.height()));
    let ctx = ui.ctx().clone();
    menu(&ctx, look, rows, st, &mut out);
    out
}

/// The strip over an older version: "Read only · 5 changes since previous version" and the
/// "Show changes" checkbox (on by default; tints against the previous version).
pub fn read_only_strip(ui: &mut Ui, look: &Look, changes: Option<usize>, st: &mut HistoryState) -> HistoryOut {
    let mut out = HistoryOut::default();
    let w = ui.available_width();
    let shown = egui::Frame::new().fill(c(tints(look).read_only)).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
        ui.set_width(w - 24.0);
        ui.horizontal(|ui| {
            let words = match changes {
                Some(1) => "Read only · 1 change since previous version".to_string(),
                Some(n) => format!("Read only · {n} changes since previous version"),
                None => "Read only".to_string(),
            };
            ui.label(egui::RichText::new(words).size(text::NOTE).color(look.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut on = st.show_changes;
                let cb = ui.checkbox(&mut on, egui::RichText::new("Show changes").size(text::NOTE).color(look.text));
                out.target("history:show-changes", cb.rect);
                if cb.changed() {
                    st.show_changes = on;
                    out.actions.push(Action::ShowChanges(on));
                }
            });
        });
    });
    out.rect = shown.response.rect;
    out
}

/// "Restored the 06:40 version. Your newer work is kept in history. Undo" on the shared message bar
/// (`message_bar`: same place, look and timer as every other app message). `area` is kept for callers.
pub fn restore_toast(ctx: &egui::Context, look: &Look, area: Rect, st: &mut HistoryState) -> HistoryOut {
    let _ = area;
    let mut out = HistoryOut::default();
    let id = egui::Id::unique(PANEL_ID).with("restore_message");
    let Some(time) = st.toast.clone() else {
        // Taken back by the app: the next restore, of the same version too, has a message with its own time.
        ctx.data_mut(|d| d.remove_temp::<Option<super::Message>>(id));
        return out;
    };
    let text = format!("Restored the {time} version. Your newer work is kept in history.");
    let mut msg = ctx
        .data(|d| d.get_temp::<Option<super::Message>>(id).flatten())
        .filter(|m| m.text == text)
        .or_else(|| Some(super::Message::new(ctx.input(|i| i.time), "history", &text, Some("Undo"))));
    let bar = super::message_bar(ctx, look, &mut msg);
    if let Some(r) = bar.action {
        out.target("history:undo", r);
    }
    if let Some(r) = bar.close {
        out.target("history:undo-close", r);
    }
    // The shared bar's own names, as every other app message publishes them (house.rs): real-input
    // checks look for "message-bar" / "message-bar:action", and without them the restore message
    // looked missing in Docs and Slides.
    for (name, r) in [("message-bar", bar.bar), ("message-bar:action", bar.action), ("message-bar:close", bar.close)] {
        if let Some(r) = r {
            out.target(name, r);
        }
    }
    if bar.action_clicked {
        out.actions.push(Action::Undo);
    }
    if bar.action_clicked || bar.closed || msg.is_none() {
        st.toast = None;
        msg = None;
    }
    ctx.data_mut(|d| d.insert_temp(id, msg));
    out.rect = bar.bar.unwrap_or(Rect::NOTHING);
    out
}

#[cfg(test)]
#[path = "version_history_tests.rs"]
mod tests;

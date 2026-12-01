//! File › Version history (card 151): the shared panel from `starbase_design` (the same one
//! Docs, Slides and Drive use). The open spreadsheet stays on the page; picking an older version
//! shows it read only in its place, with a bar on top (date, name, Make a copy, Restore) and the
//! "Read only" strip. People who can only view see the list and the preview but cannot restore
//! or name (the server says so in `can_restore`; never guessed here). After a restore the page
//! shows "Restored … Undo"; Undo restores the "Before restore" version the server kept.
//!
//! This module is the view only: what it asks for ([`Ask`]) is carried out by files.rs through
//! the server (`GET api/files/<id>/history[?before=<v>]`, `GET …/versions/<v>`,
//! `POST …/versions/<v>/name?name=`, `POST …/versions/<v>/restore`).

use egui::Ui;
use gridcraft_ui_egui::SheetApp;
use serde_json::Value;
use starbase_design::ui::version_history::{self as vh, Action, HistoryState, Mark, VersionRow, Ymd};

use crate::{house, theme};

/// The id the server gives the file as it is now.
pub const CURRENT: &str = "current";
/// The `auto` mark the server puts on the version it keeps just before a restore.
pub const BEFORE_RESTORE: &str = "before-restore";

/// One version: [`CURRENT`] or the server's id for an earlier one.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Version {
    pub id: String,
    /// When this content was saved (Unix seconds).
    pub saved: i64,
    /// Who saved it (username; empty when unknown).
    pub author: String,
    /// The name given to it, if any.
    pub name: String,
    /// It was made by restoring the version saved then (Unix seconds).
    pub restored_from: Option<i64>,
    /// "before-restore" for the version kept just before a restore.
    pub auto: String,
    /// "Edited 14 cells"; empty for versions saved before summaries existed.
    pub summary: String,
}

impl Version {
    fn from_json(id: &str, v: &Value) -> Self {
        // The server sends the author's saved account colour: the dot then matches their avatar.
        starbase_design::ui::know_person(v["author"].as_str().unwrap_or(""), v["colour"].as_str().unwrap_or(""));
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Version {
            id: id.to_string(),
            saved: v["saved"].as_i64().unwrap_or(0),
            author: s("author"),
            name: s("name"),
            restored_from: v["restored_from"].as_i64(),
            auto: s("auto"),
            summary: s("summary"),
        }
    }

    /// The version as the shared panel shows it; `v` is its place in the list (0 = current).
    fn row(&self, v: u64) -> VersionRow {
        let (y, m, d, h, mi) = parts(self.saved);
        let mark = if self.id == CURRENT {
            Mark::Current
        } else if self.auto == BEFORE_RESTORE {
            Mark::BeforeRestore
        } else if !self.name.is_empty() {
            Mark::Named
        } else {
            Mark::Saved
        };
        VersionRow {
            v,
            date: Ymd::new(i32::try_from(y).unwrap_or(1970), u8::try_from(m).unwrap_or(1), u8::try_from(d).unwrap_or(1)),
            time: format!("{h:02}:{mi:02}"),
            who: if self.author.is_empty() { "Someone".into() } else { self.author.clone() },
            name: (!self.name.is_empty()).then(|| self.name.clone()),
            summary: (!self.summary.is_empty()).then(|| self.summary.clone()),
            mark,
        }
    }
}

/// One page of the server's history reply.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Page {
    /// The current version first (first page only), then earlier ones, newest first.
    pub list: Vec<Version>,
    /// Older versions are left (`history?before=`).
    pub more: bool,
    pub can_restore: bool,
}

/// The server's history reply.
pub fn parse(v: &Value) -> Page {
    let mut list = vec![Version::from_json(CURRENT, &v["current"])];
    for e in v["versions"].as_array().into_iter().flatten() {
        if let Some(id) = e["v"].as_str() {
            list.push(Version::from_json(id, e));
        }
    }
    // Older servers had no flag and refused viewers outright: there, a reply means an editor.
    Page { list, more: v["more"].as_bool().unwrap_or(false), can_restore: v["can_restore"].as_bool().unwrap_or(true) }
}

/// What the view asks files.rs to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Fetch the list (first page).
    Load,
    /// Fetch the versions older than this one.
    More(String),
    /// Show this version (read-only), [`CURRENT`] for the file as it is now.
    Show(String),
    Restore(String),
    Copy(String),
    /// Name a version ([`CURRENT`] for the file as it is now); an empty name removes it.
    Name(String, String),
    /// Undo the last restore: restore the newest "Before restore" version.
    Undo,
    /// Back to editing.
    Close,
}

pub struct History {
    /// History mode is on (the panel, or on a narrow window the preview with "‹ Versions").
    pub open: bool,
    /// `None` while loading.
    pub list: Option<Vec<Version>>,
    pub error: Option<String>,
    /// The version shown ([`CURRENT`] = the file as it is now).
    pub selected: String,
    /// The shown version as a read-only spreadsheet; `None` while it loads.
    pub preview: Option<SheetApp>,
    /// The shared panel's state (selection by place in [`Self::list`]).
    pub panel: HistoryState,
    /// The preview's sheet tabs.
    bottom: crate::bottom::Bottom,
    asks: Vec<Ask>,
}

impl Default for History {
    fn default() -> Self {
        History {
            open: false,
            list: None,
            error: None,
            selected: String::new(),
            preview: None,
            panel: HistoryState { toast: take_toast(), ..HistoryState::new(today()) },
            bottom: Default::default(),
            asks: Vec::new(),
        }
    }
}

const TOAST_KEY: &str = "starsheets-history-restored";

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.session_storage().ok().flatten())
}

/// Keep the toast across the reload that follows a restore.
fn keep_toast(time: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(s) = storage() {
        let _ = s.set_item(TOAST_KEY, time);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (time, TOAST_KEY);
}

fn take_toast() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let s = storage()?;
        let t = s.get_item(TOAST_KEY).ok().flatten();
        let _ = s.remove_item(TOAST_KEY);
        t
    }
    #[cfg(not(target_arch = "wasm32"))]
    None
}

fn today() -> Ymd {
    let (y, m, d, ..) = parts(now());
    Ymd::new(i32::try_from(y).unwrap_or(1970), u8::try_from(m).unwrap_or(1), u8::try_from(d).unwrap_or(1))
}

impl History {
    /// File › Version history (and the clock beside Share).
    pub fn show(&mut self) {
        let toast = self.panel.toast.take();
        *self = History { open: true, selected: CURRENT.to_string(), asks: vec![Ask::Load, Ask::Show(CURRENT.into())], ..History::default() };
        self.panel.open = true;
        self.panel.selected = Some(0);
        self.panel.toast = toast;
    }

    /// The server's answer to [`Ask::Load`] (`more` = false) or [`Ask::More`] (`more` = true).
    pub fn loaded(&mut self, page: Result<Page, String>, more: bool) {
        self.panel.error = false;
        match page {
            Ok(p) => {
                self.panel.has_more = p.more;
                self.panel.can_restore = p.can_restore;
                let list = match (more, self.list.take()) {
                    (true, Some(mut l)) => {
                        l.extend(p.list.into_iter().filter(|v| v.id != CURRENT));
                        l
                    }
                    _ => p.list,
                };
                self.list = Some(list);
                self.error = None;
                if !self.list.iter().flatten().any(|v| v.id == self.selected) {
                    self.select(CURRENT);
                }
                self.sync_selected();
            }
            Err(e) => {
                if !more {
                    self.list = Some(Vec::new());
                }
                self.panel.error = true;
                self.error = Some(e);
            }
        }
    }

    /// What the view asked for since last time.
    pub fn take_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    fn id_of(&self, v: u64) -> Option<String> {
        self.list.as_ref()?.get(usize::try_from(v).ok()?).map(|x| x.id.clone())
    }

    fn sync_selected(&mut self) {
        let at = self.list.iter().flatten().position(|v| v.id == self.selected);
        self.panel.selected = at.map(|i| i as u64);
    }

    fn select(&mut self, id: &str) {
        if self.selected != id {
            self.selected = id.to_string();
            self.preview = None;
            self.asks.push(Ask::Show(id.to_string()));
        }
        self.sync_selected();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.panel.open = false;
        self.panel.preview = false;
        self.panel.menu = None;
        self.panel.naming = None;
        self.preview = None;
        self.asks.push(Ask::Close);
    }

    /// A restore went through: back to editing, with "Restored … Undo" on the page.
    pub fn restored(&mut self, id: &str) {
        let row = self.list.iter().flatten().position(|v| v.id == id).and_then(|i| self.list.as_ref().map(|l| l[i].row(i as u64)));
        self.close();
        self.asks.clear();
        match row {
            Some(r) => self.panel.restored(&r),
            None => self.panel.toast = Some(String::new()),
        }
        keep_toast(self.panel.toast.as_deref().unwrap_or(""));
    }

    /// The panel's rows, newest first.
    pub fn rows(&self) -> Vec<VersionRow> {
        self.list.iter().flatten().enumerate().map(|(i, v)| v.row(i as u64)).collect()
    }

    /// Turn what the panel reported into asks.
    pub fn act(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Select(v) | Action::Compare(v) => {
                    if let Some(id) = self.id_of(v) {
                        self.select(&id);
                    }
                    if matches!(a, Action::Compare(_)) {
                        self.panel.show_changes = true;
                    }
                }
                Action::Restore(v) if self.panel.can_restore => {
                    if let Some(id) = self.id_of(v).filter(|id| id != CURRENT) {
                        self.panel.restoring = true;
                        self.asks.push(Ask::Restore(id));
                    }
                }
                Action::Name(v, name) if self.panel.can_restore => {
                    if let Some(id) = self.id_of(v) {
                        self.asks.push(Ask::Name(id, name.trim().to_string()));
                    }
                }
                Action::Copy(v) => {
                    if let Some(id) = self.id_of(v) {
                        self.asks.push(Ask::Copy(id));
                    }
                }
                Action::Close => self.close(),
                Action::LoadMore => {
                    if let Some(last) = self.list.iter().flatten().last().filter(|v| v.id != CURRENT) {
                        self.asks.push(Ask::More(last.id.clone()));
                    }
                }
                Action::Retry => self.asks.push(Ask::Load),
                Action::Undo => self.asks.push(Ask::Undo),
                Action::ShowChanges(on) => self.panel.show_changes = on,
                Action::Restore(_) | Action::Name(..) => {}
                // Upload/Download of a picked version are Drive-only (the editors never offer them).
                Action::Upload | Action::Download(_) => {}
            }
        }
    }

    /// The history view in place of the spreadsheet: the bar and "Read only" strip over an older
    /// version, the version itself, and the shared panel on top.
    pub fn ui(&mut self, ui: &mut Ui) {
        if !self.open {
            return;
        }
        let look = theme::look();
        let rows = self.rows();
        let mut outs = Vec::new();
        let older = self.selected != CURRENT || self.panel.preview;
        if older {
            egui::Panel::top("starsheets_history_bar")
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(look.card).inner_margin(egui::Margin::symmetric(house::L as i8, house::S as i8)))
                .show(ui, |ui| {
                    outs.push(vh::history_bar(ui, look, &rows, &mut self.panel));
                    if self.selected != CURRENT {
                        outs.push(vh::read_only_strip(ui, look, None, &mut self.panel));
                    }
                });
        }
        let area = ui.available_rect_before_wrap();
        match self.preview.as_mut() {
            Some(p) => {
                self.bottom.ui(p, ui);
                p.ui(ui);
            }
            None => {
                egui::CentralPanel::default().frame(egui::Frame::NONE.fill(look.card)).show(ui, |ui| {
                    ui.centered_and_justified(|ui| house::note(ui, if self.error.is_some() { "" } else { "Loading this version…" }));
                });
            }
        }
        outs.push(vh::version_history(ui.ctx(), look, area, &rows, &mut self.panel));
        for o in outs {
            for (name, r) in &o.targets {
                house::target(ui.ctx(), name, *r);
            }
            if o.rect != egui::Rect::NOTHING && o.targets.iter().all(|t| t.0 != "history:panel") {
                house::target(ui.ctx(), "history:panel", o.rect);
            }
            self.act(o.actions);
        }
        // Narrow window: the panel steps aside while a version is shown; history stays on.
        if !self.panel.open && !self.panel.preview && self.open {
            self.close();
        }
    }

    /// "Restored … Undo", on the page after a restore (history itself is closed by then).
    pub fn toast(&mut self, ctx: &egui::Context) {
        if self.panel.toast.is_none() {
            return;
        }
        let o = vh::restore_toast(ctx, theme::look(), ctx.content_rect(), &mut self.panel);
        for (name, r) in &o.targets {
            house::target(ctx, name, *r);
        }
        self.act(o.actions);
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// (year, month 1-12, day, hour, minute) in the browser's time zone (UTC elsewhere).
fn parts(secs: i64) -> (i64, i64, i64, i64, i64) {
    #[cfg(target_arch = "wasm32")]
    {
        let t = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(secs as f64 * 1000.0));
        (i64::from(t.get_full_year()), i64::from(t.get_month()) + 1, i64::from(t.get_date()), i64::from(t.get_hours()), i64::from(t.get_minutes()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
        let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (yoe + era * 400 + i64::from(m <= 2), m, d, rem / 3600, rem % 3600 / 60)
    }
}

fn now() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }
}

/// "25 November, 14:05" (the year too when it isn't this one), as Sheets labels a version.
pub fn when(secs: i64) -> String {
    let (y, m, d, h, mi) = parts(secs);
    let month = MONTHS.get(usize::try_from(m - 1).unwrap_or(0)).copied().unwrap_or("");
    if y == parts(now()).0 { format!("{d} {month}, {h:02}:{mi:02}") } else { format!("{d} {month} {y}, {h:02}:{mi:02}") }
}

/// The heading a version is grouped under: "Today", "Yesterday", else its month ("November 2026").
#[cfg(test)]
fn day_heading(secs: i64, now: i64) -> String {
    let day = |s: i64| {
        let (y, m, d, ..) = parts(s);
        (y, m, d)
    };
    if day(secs) == day(now) {
        "Today".into()
    } else if day(secs) == day(now - 86_400) {
        "Yesterday".into()
    } else {
        let (y, m, _) = day(secs);
        format!("{} {y}", MONTHS.get(usize::try_from(m - 1).unwrap_or(0)).copied().unwrap_or(""))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn reply() -> Value {
        json!({
            "current": {"saved": 1_764_072_300, "author": "ann", "name": "", "restored_from": null},
            "versions": [
                {"v": "c.xlsx", "saved": 1_764_070_000, "author": "ann", "name": "", "auto": "before-restore"},
                {"v": "b.xlsx", "saved": 1_764_068_700, "author": "boss", "name": "Final", "summary": "Edited 14 cells"},
                {"v": "a.xlsx", "saved": 1_763_985_600, "author": "", "name": ""},
            ],
            "more": true,
            "can_restore": false,
        })
    }

    #[test]
    fn the_history_reply_becomes_panel_rows() {
        let p = parse(&reply());
        assert_eq!(p.list.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), [CURRENT, "c.xlsx", "b.xlsx", "a.xlsx"]);
        assert!(p.more && !p.can_restore);
        let rows: Vec<VersionRow> = p.list.iter().enumerate().map(|(i, v)| v.row(i as u64)).collect();
        assert_eq!(rows.iter().map(|r| r.mark).collect::<Vec<_>>(), [Mark::Current, Mark::BeforeRestore, Mark::Named, Mark::Saved]);
        assert_eq!(rows[2].second_line(), "Final");
        assert_eq!(rows[3].who, "Someone");
        assert_eq!(rows[0].time, "12:05");
        assert_eq!(rows[0].date, Ymd::new(2025, 11, 25));
        assert_eq!(parse(&json!({"current": {}})).can_restore, true, "an older server only answered editors");
    }

    #[test]
    fn versions_group_by_day_then_month() {
        let now = 1_764_072_300; // 25 Nov 2025, 12:05 UTC
        assert_eq!(day_heading(now - 3600, now), "Today");
        assert_eq!(day_heading(now - 20 * 86_400, now), "November 2025");
        assert_eq!(when(0), "1 January 1970, 00:00");
    }

    #[test]
    fn panel_clicks_become_asks() {
        let mut h = History::default();
        h.show();
        assert_eq!(h.take_asks(), vec![Ask::Load, Ask::Show(CURRENT.into())]);
        let mut p = parse(&reply());
        p.can_restore = true;
        h.loaded(Ok(p), false);
        h.act(vec![Action::Select(2), Action::Select(2), Action::Restore(2), Action::Name(1, " Mine ".into()), Action::Copy(3), Action::LoadMore]);
        assert_eq!(
            h.take_asks(),
            vec![
                Ask::Show("b.xlsx".into()),
                Ask::Restore("b.xlsx".into()),
                Ask::Name("c.xlsx".into(), "Mine".into()),
                Ask::Copy("a.xlsx".into()),
                Ask::More("a.xlsx".into())
            ]
        );
        assert_eq!(h.panel.selected, Some(2));
        assert!(h.panel.restoring);
        h.loaded(Ok(Page { list: vec![Version { id: "z.xlsx".into(), ..Version::default() }], more: false, can_restore: true }), true);
        assert_eq!(h.list.as_ref().map(Vec::len), Some(5), "the next page is added below");
        h.restored("b.xlsx");
        assert!(!h.open && h.panel.toast.is_some());
        h.act(vec![Action::Undo]);
        assert_eq!(h.take_asks(), vec![Ask::Undo]);
        h.show();
        assert!(h.panel.toast.is_some(), "opening history again keeps the Undo message");
    }

    #[test]
    fn viewers_cannot_restore_or_name() {
        let mut h = History::default();
        h.show();
        h.take_asks();
        h.loaded(Ok(parse(&reply())), false);
        h.act(vec![Action::Restore(2), Action::Name(2, "x".into()), Action::Select(2)]);
        assert_eq!(h.take_asks(), vec![Ask::Show("b.xlsx".into())]);
        assert!(!h.panel.can_restore);
        assert!(h.panel.snapshot().contains("\"can_restore\":false"));
    }

    #[test]
    fn a_gone_version_falls_back_to_current_and_close_asks_to_go_back() {
        let mut h = History::default();
        h.show();
        h.select("b.xlsx");
        h.take_asks();
        h.loaded(Ok(Page { list: vec![Version { id: CURRENT.into(), ..Version::default() }], more: false, can_restore: true }), false);
        assert_eq!(h.selected, CURRENT);
        h.act(vec![Action::Close]);
        assert!(!h.open);
        assert_eq!(h.take_asks(), vec![Ask::Show(CURRENT.into()), Ask::Close]);
    }
}

#[cfg(test)]
mod input_tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;

    use super::*;

    /// An older version on show: History with two versions, the older one picked and drawn.
    fn showing_older() -> History {
        let mut h = History::default();
        h.show();
        let reply = json!({
            "current": {"saved": 1_764_072_300, "author": "ann", "name": ""},
            "versions": [{"v": "b.xlsx", "saved": 1_764_068_700, "author": "ann", "name": ""}],
            "more": false, "can_restore": true,
        });
        h.loaded(Ok(parse(&reply)), false);
        h.select("b.xlsx");
        h.take_asks();
        let mut open = SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default());
        open.session.execute("file.new", json!({})).unwrap();
        let rows: Vec<Vec<String>> = (1..=200).map(|r| vec![format!("r{r}"); 6]).collect();
        open.session.execute("range.setValues", json!({"range": "A1", "values": rows})).unwrap();
        // As files.rs version_app sets a shown version up: read-only, no formula bar.
        open.session.read_only = true;
        open.session.prefs.formula_bar = false;
        open.fonts_ready = true;
        open.after_engine();
        h.preview = Some(open);
        h
    }

    fn active(h: &History) -> String {
        let d = h.preview.as_ref().unwrap().session.active().unwrap();
        format!("{:?}", d.selection.active)
    }

    /// Card 151 (verifier finding): with history open, clicks and the wheel on the shown version
    /// reach its grid (typing stays blocked: it is read-only), so people can look through it.
    #[test]
    fn the_shown_version_takes_clicks_and_the_wheel() {
        let mut hist = showing_older();
        let before = active(&hist);
        let ys = std::cell::Cell::new(None::<f32>);
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 700.0)).allow_missing_glyphs().build_ui(|ui| {
            if let Some(p) = hist.preview.as_mut() {
                p.logic(ui.ctx());
            }
            hist.ui(ui);
            let p = hist.preview.as_ref().unwrap();
            ys.set(crate::linkcard::cell_rect(p, p.session.active().unwrap().selection.active).map(|r| r.center().y));
        });
        h.run();
        let at = egui::pos2(400.0, 400.0);
        let layer = h.ctx.layer_id_at(at);
        assert_eq!(layer.map(|l| l.order), Some(egui::Order::Background), "the grid's layer is under the pointer, not {layer:?}");
        h.event(egui::Event::PointerMoved(at));
        h.run();
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
        h.run();
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
        h.run();
        let y0 = ys.get();
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -400.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run();
        let y1 = ys.get();
        drop(h);
        assert_ne!(active(&hist), before, "a click picks a cell in the shown version");
        assert!(y1.unwrap_or(f32::MIN) < y0.unwrap_or(0.0) - 20.0, "the wheel scrolls the shown version ({y0:?} -> {y1:?})");
    }

    /// Card 151: a restore closes history and puts "Restored … Undo" on the page, its Undo named
    /// `history:undo` for tests.
    #[test]
    fn a_person_keeps_one_colour() {
        assert_eq!(starbase_design::ui::account_colour("ada"), starbase_design::ui::account_colour("ada"));
    }

    #[test]
    fn a_restore_closes_history_and_offers_undo() {
        let mut hist = showing_older();
        hist.preview = None;
        hist.restored("b.xlsx");
        assert!(!hist.open && !hist.panel.open, "history closed after a restore");
        assert!(hist.panel.toast.as_deref().is_some_and(|t| !t.is_empty()), "toast set: {:?}", hist.panel.toast);
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 700.0)).allow_missing_glyphs().build_ui(|ui| hist.toast(ui.ctx()));
        h.run();
        let t = crate::house::targets(&h.ctx);
        assert!(t.get("history:undo").is_some_and(|v| !v.is_null()), "history:undo target: {t}");
        h.get_by_label_contains("Restored");
    }
}

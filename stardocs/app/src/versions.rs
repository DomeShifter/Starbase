//! File › Version history, as in Google Docs: a preview mode (the shell swaps its title,
//! menus and toolbar for [`History::top_bar`] and shows the document read-only) with a panel on
//! the right listing the document's
//! versions kept by the Starbase server (newest first: when, who saved it, its name), "Name
//! current version", and for an earlier version: show it (read-only, in Viewing), "Restore this
//! version" (the server keeps the current one as a version first, so nothing is lost) and "Make
//! a copy". Viewers see the list and can preview, but only editors restore or name (James
//! 2026-11-30; the server says which via `can_restore`).
//!
//! The panel, its bar, the read-only strip and the "Restored … Undo" message are the shared
//! `starbase_design::ui::version_history` (card 151), the same in every app. This module is the
//! glue to it and the naming dialog: what they ask for ([`Ask`]) is carried
//! out by the shell through the server link (`server::Link`: `GET api/files/<id>/history`,
//! `GET …/versions/<v>`, `POST …/versions/<v>/name?name=`, `POST …/versions/<v>/restore`).

use egui::Ui;
use serde_json::Value;
use starbase_design::ui::version_history as vh;

/// The id the server gives the file as it is now.
pub const CURRENT: &str = "current";

/// What the panel says when there is no server to keep versions.
pub const NO_SERVER: &str = "Version history needs a Starbase server: open the document from the home screen.";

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
    /// "before-restore" for the copy the server keeps just before a restore.
    pub auto: String,
    /// "Edited 3 paragraphs", when the server sent one.
    pub summary: Option<String>,
}

impl Version {
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the server link's and tests only"))]
    fn from_json(id: &str, v: &Value) -> Self {
        // The server sends the author's saved account colour: the dot then matches their avatar.
        starbase_design::ui::know_person(v["author"].as_str().unwrap_or(""), v["colour"].as_str().unwrap_or(""));
        Version {
            id: id.to_string(),
            saved: v["saved"].as_i64().unwrap_or(0),
            author: v["author"].as_str().unwrap_or("").to_string(),
            name: v["name"].as_str().unwrap_or("").to_string(),
            restored_from: v["restored_from"].as_i64(),
            auto: v["auto"].as_str().unwrap_or("").to_string(),
            summary: v["summary"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        }
    }
}

/// The server's history reply: the versions (current first, then the earlier ones, newest
/// first), whether this person may restore (from their role, never guessed) and whether older
/// versions are left to load.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Listing {
    pub versions: Vec<Version>,
    pub can_restore: bool,
    pub more: bool,
}

/// Reads the server's history reply.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the server link's and tests only"))]
pub fn parse(v: &Value) -> Listing {
    let mut versions = vec![Version::from_json(CURRENT, &v["current"])];
    for e in v["versions"].as_array().into_iter().flatten() {
        if let Some(id) = e["v"].as_str() {
            versions.push(Version::from_json(id, e));
        }
    }
    Listing { versions, can_restore: v["can_restore"].as_bool().unwrap_or(true), more: v["more"].as_bool().unwrap_or(false) }
}

/// What the panel asks the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Fetch the list (`true`: all of it, after "Load more").
    Load(bool),
    /// Show this version (read-only), or [`CURRENT`] to go back to the document.
    Show(String),
    Restore(String),
    /// Undo of a restore: put back the "Before restore" copy, with no new "Restored …" message.
    Undo(String),
    Copy(String),
    /// Name a version ([`CURRENT`] for the file as it is now); an empty name removes it.
    Name(String, String),
    /// The panel closed: back to the document.
    Close,
}

#[derive(Default)]
pub struct History {
    pub open: bool,
    /// `None` while loading.
    pub list: Option<Vec<Version>>,
    pub error: Option<String>,
    /// The version shown ([`CURRENT`] = the document itself).
    pub selected: String,
    /// The shared panel's own state (chips, groups, menu, toast, `can_restore`).
    pub st: Option<vh::HistoryState>,
    /// The naming dialog: which version, the name typed, and whether it takes the keyboard next.
    naming: Option<(String, String, bool)>,
    asks: Vec<Ask>,
}

impl History {
    fn state(&mut self) -> &mut vh::HistoryState {
        self.st.get_or_insert_with(|| vh::HistoryState::new(today()))
    }

    /// File › Version history › See version history (Ctrl+Alt+Shift+H).
    pub fn show(&mut self) {
        let mut st = vh::HistoryState::new(today());
        // The toast of a restore just made stays; everything else starts afresh.
        st.toast = self.st.as_ref().and_then(|s| s.toast.clone());
        st.open = true;
        st.selected = Some(0);
        *self = History { open: true, selected: CURRENT.to_string(), st: Some(st), asks: vec![Ask::Load(false)], ..History::default() };
    }

    /// File › Version history › Name current version.
    pub fn name_current(&mut self) {
        let name = self.list.as_ref().and_then(|l| l.first()).map(|v| v.name.clone()).unwrap_or_default();
        self.naming = Some((CURRENT.to_string(), name, true));
    }

    pub fn naming(&self) -> bool {
        self.naming.is_some()
    }

    /// The server's answer to [`Ask::Load`].
    pub fn loaded(&mut self, list: Result<Listing, String>) {
        match list {
            Ok(l) => {
                if !l.versions.iter().any(|v| v.id == self.selected) {
                    self.selected = CURRENT.to_string();
                }
                let st = self.state();
                st.can_restore = l.can_restore;
                st.has_more = l.more;
                st.error = false;
                self.list = Some(l.versions);
                self.error = None;
            }
            Err(e) => {
                self.state().error = true;
                self.list = Some(Vec::new());
                self.error = Some(e);
            }
        }
        let i = self.index(&self.selected.clone());
        self.state().selected = i;
    }

    /// What the panel and dialog asked for since last time.
    pub fn take_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    /// "Restore this version" was clicked: the history is done with (as in Google Docs), so the
    /// panel and its bar go, the document comes back editable, and "Restored the 06:40 version
    /// … Undo" shows. No [`Ask::Close`]: the restore itself ends the preview, and an early close
    /// would reread the document before the server has put the old version back.
    pub fn restoring(&mut self) {
        let row = self.state().selected.and_then(|i| self.rows().into_iter().find(|r| r.v == i));
        self.open = false;
        self.selected = CURRENT.to_string();
        self.naming = None;
        let st = self.state();
        match row {
            Some(r) => st.restored(&r),
            None => {
                st.open = false;
                st.selected = None;
            }
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.selected = CURRENT.to_string();
        let st = self.state();
        st.open = false;
        st.selected = None;
        st.menu = None;
        self.asks.push(Ask::Close);
    }

    /// The panel's number for version `id` (its place in the list; 0 = the current version).
    fn index(&self, id: &str) -> Option<u64> {
        self.list.iter().flatten().position(|v| v.id == id).map(|i| i as u64)
    }

    fn id(&self, i: u64) -> Option<String> {
        self.list.iter().flatten().nth(usize::try_from(i).ok()?).map(|v| v.id.clone())
    }

    /// The list as the shared panel takes it.
    pub fn rows(&self) -> Vec<vh::VersionRow> {
        self.list
            .iter()
            .flatten()
            .enumerate()
            .map(|(i, v)| {
                let (y, m, d, h, mi) = civil(v.saved);
                let mark = if i == 0 {
                    vh::Mark::Current
                } else if v.auto == "before-restore" {
                    vh::Mark::BeforeRestore
                } else if !v.name.is_empty() {
                    vh::Mark::Named
                } else {
                    vh::Mark::Saved
                };
                vh::VersionRow {
                    v: i as u64,
                    date: vh::Ymd::new(i32::try_from(y).unwrap_or(1970), u8::try_from(m).unwrap_or(1), u8::try_from(d).unwrap_or(1)),
                    time: format!("{h:02}:{mi:02}"),
                    who: if v.author.is_empty() { "someone".to_string() } else { v.author.clone() },
                    name: (!v.name.is_empty()).then(|| v.name.clone()),
                    summary: v.summary.clone(),
                    mark,
                }
            })
            .collect()
    }

    /// JSON for the test hook (`versions.panel`).
    pub fn snapshot(&self) -> serde_json::Value {
        self.st.as_ref().and_then(|s| serde_json::from_str(&s.snapshot()).ok()).unwrap_or(serde_json::Value::Null)
    }

    /// Carries out what the shared panel's clicks asked for.
    fn act(&mut self, actions: Vec<vh::Action>) {
        for a in actions {
            match a {
                vh::Action::Select(i) => {
                    if let Some(id) = self.id(i) {
                        self.selected = id.clone();
                        self.asks.push(Ask::Show(id));
                    }
                }
                vh::Action::Compare(i) => {
                    // Compare = show it with its changes tinted; the paragraph diff is a later card.
                    self.state().show_changes = true;
                    if let Some(id) = self.id(i) {
                        self.selected = id.clone();
                        self.asks.push(Ask::Show(id));
                    }
                }
                vh::Action::Restore(i) => {
                    if let Some(id) = self.id(i) {
                        self.asks.push(Ask::Restore(id));
                    }
                }
                vh::Action::Copy(i) => {
                    if let Some(id) = self.id(i) {
                        self.asks.push(Ask::Copy(id));
                    }
                }
                vh::Action::Name(i, n) => {
                    if let Some(id) = self.id(i) {
                        self.asks.push(Ask::Name(id, n.trim().to_string()));
                    }
                }
                vh::Action::Close => self.close(),
                vh::Action::LoadMore => self.asks.push(Ask::Load(true)),
                vh::Action::Retry => {
                    self.list = None;
                    self.asks.push(Ask::Load(false));
                }
                vh::Action::Undo => {
                    // Undo = put back the copy the server kept just before the restore.
                    self.state().toast = None;
                    if let Some(v) = self.list.iter().flatten().find(|v| v.auto == "before-restore") {
                        self.asks.push(Ask::Undo(v.id.clone()));
                    }
                }
                vh::Action::ShowChanges(on) => self.state().show_changes = on,
                // Upload/Download of a picked version are Drive-only (the editors never offer them).
                vh::Action::Upload | vh::Action::Download(_) => {}
            }
        }
    }

    /// The bar drawn in place of the title, menus and toolbar while the history is open: the
    /// shown version's date and name, Make a copy and Restore (or, for viewers, the note that
    /// only people who can change the file restore it), and the "Read only" strip under it. The
    /// panel's × is the only way out (no Back arrow, James 2026-11-30).
    pub fn top_bar(&mut self, ui: &mut Ui) {
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let rows = self.rows();
        let st = self.st.get_or_insert_with(|| vh::HistoryState::new(today()));
        let mut out = vh::history_bar(ui, look, &rows, st);
        if st.selected.is_some_and(|i| i != 0) {
            let strip = vh::read_only_strip(ui, look, None, st);
            out.actions.extend(strip.actions);
            out.targets.extend(strip.targets);
        } else if rows.is_empty() {
            ui.label(egui::RichText::new("Version history").size(22.0).color(look.text));
        }
        for (name, r) in &out.targets {
            crate::shell::target(ui.ctx(), name, *r);
        }
        self.act(out.actions);
    }

    /// The versions panel on the right (when open) and the "Restored … Undo" message. Call
    /// before the page is drawn: the page takes the room left.
    pub fn panel(&mut self, ui: &mut Ui) {
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let area = ui.available_rect_before_wrap();
        let ctx = ui.ctx().clone();
        let rows = self.rows();
        if self.open {
            starbase_design::ui::reserve_side_room(ui, vh::PANEL_ID, true);
        }
        let st = self.st.get_or_insert_with(|| vh::HistoryState::new(today()));
        st.open = self.open;
        let mut out = vh::version_history(&ctx, look, area, &rows, st);
        let toast = vh::restore_toast(&ctx, look, area, st);
        out.actions.extend(toast.actions);
        out.targets.extend(toast.targets);
        let closed = self.open && !st.open;
        for (name, r) in &out.targets {
            crate::shell::target(&ctx, name, *r);
        }
        if self.open {
            // "versions:*" are the names older real-input scripts use.
            crate::shell::target(&ctx, "history:panel", out.rect);
            crate::shell::target(&ctx, "versions:panel", out.rect);
            if let Some((_, r)) = out.targets.iter().find(|(n, _)| n == "history:close") {
                crate::shell::target(&ctx, "versions:close", *r);
            }
        }
        if closed && !out.actions.contains(&vh::Action::Close) {
            out.actions.push(vh::Action::Close);
        }
        self.act(out.actions);
    }

    /// The naming dialog, when open: Google's "Name current version", a title, one field and
    /// Cancel / Save, in our dialogs' look.
    pub fn dialog(&mut self, ctx: &egui::Context) {
        let Some((id, mut text, focus)) = self.naming.take() else { return };
        let mut done = None;
        let title = if id == CURRENT { "Name current version" } else { "Name this version" };
        let modal = egui::Modal::new(egui::Id::unique("stardocs_name_version")).frame(crate::looks::dialog_frame());
        let shown = modal.show(ctx, |ui| {
            ui.set_width(400.0);
            crate::looks::title(ui, title);
            ui.add_space(16.0);
            let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
            let r = starbase_design::ui::text_field(ui, look, "version_name", &mut text, "Version name");
            crate::shell::target(ui.ctx(), "version name: field", r.rect);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Version name"));
            if focus {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                done = Some(true);
            }
            let buttons = starbase_design::ui::dialog_footer(ui, look, &["Cancel", "Save"], true);
            crate::shell::target(ui.ctx(), "version name: cancel", buttons[0].rect);
            crate::shell::target(ui.ctx(), "version name: save", buttons[1].rect);
            if buttons[1].clicked() {
                done = Some(true);
            } else if buttons[0].clicked() {
                done = Some(false);
            }
        });
        if shown.should_close() {
            done.get_or_insert(false);
        }
        match done {
            Some(true) => self.asks.push(Ask::Name(id, text.trim().to_string())),
            Some(false) => {}
            None => self.naming = Some((id, text, false)),
        }
    }
}

/// "25 Nov 2026, 14:05" in the browser's time zone (UTC on the desktop's tests).
pub fn when(secs: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (y, m, d, h, mi) = civil(secs);
    let month = MONTHS.get(usize::try_from(m - 1).unwrap_or(0)).copied().unwrap_or("");
    format!("{d} {month} {y}, {h:02}:{mi:02}")
}

/// Today, for the panel's day headings.
fn today() -> vh::Ymd {
    #[cfg(target_arch = "wasm32")]
    let now = (js_sys::Date::now() / 1000.0) as i64;
    #[cfg(not(target_arch = "wasm32"))]
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let (y, m, d, ..) = civil(now);
    vh::Ymd::new(i32::try_from(y).unwrap_or(1970), u8::try_from(m).unwrap_or(1), u8::try_from(d).unwrap_or(1))
}

/// Year, month, day, hour, minute of `secs`, in the browser's time zone (UTC on the desktop).
fn civil(secs: i64) -> (i64, i64, i64, i64, i64) {
    #[cfg(target_arch = "wasm32")]
    let (y, m, d, h, mi) = {
        let t = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(secs as f64 * 1000.0));
        (i64::from(t.get_full_year()), i64::from(t.get_month()) + 1, i64::from(t.get_date()), i64::from(t.get_hours()), i64::from(t.get_minutes()))
    };
    #[cfg(not(target_arch = "wasm32"))]
    let (y, m, d, h, mi) = {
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
    };
    (y, m, d, h, mi)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;

    fn reply(can_restore: bool) -> serde_json::Value {
        json!({
            "current": {"saved": 1_764_072_300, "author": "ann", "name": "", "restored_from": null},
            "versions": [
                {"v": "c.docx", "saved": 1_764_070_000, "author": "ann", "name": "", "auto": "before-restore"},
                {"v": "b.docx", "saved": 1_764_068_700, "author": "boss", "name": "Final draft", "summary": "Edited 3 paragraphs"},
                {"v": "a.docx", "saved": 1_763_985_600, "author": "", "name": ""},
            ],
            "more": true,
            "can_restore": can_restore,
        })
    }

    fn history(can_restore: bool) -> History {
        let mut h = History::default();
        h.show();
        assert_eq!(h.take_asks(), vec![Ask::Load(false)]);
        h.loaded(Ok(parse(&reply(can_restore))));
        h
    }

    fn panel(h: History) -> Harness<'static, History> {
        let mut harness = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |ui, h: &mut History| {
                egui::Panel::top("bar").show(ui, |ui| h.top_bar(ui));
                h.panel(ui);
                h.dialog(ui.ctx());
            },
            h,
        );
        let mut fonts = egui::FontDefinitions::default();
        let plain = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
        fonts.families.insert(egui::FontFamily::Name("medium".into()), plain);
        harness.ctx.set_fonts(fonts);
        harness.run();
        harness
    }

    /// Clicks the control the panel registered as `name` (the same targets real-input tests use).
    fn click(h: &mut Harness<'static, History>, name: &str) {
        let t = crate::shell::targets(&h.ctx);
        let at = t[name].as_array().unwrap_or_else(|| panic!("no target {name}: {t}"));
        let pos = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
        h.input_mut().events.push(egui::Event::PointerMoved(pos));
        h.run();
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.run();
    }

    #[test]
    fn dates_read_plainly() {
        assert_eq!(when(1_764_072_300), "25 Nov 2025, 12:05");
        assert_eq!(when(0), "1 Jan 1970, 00:00");
    }

    #[test]
    fn the_reply_becomes_the_shared_rows() {
        let h = history(true);
        let rows = h.rows();
        assert_eq!(rows.len(), 4);
        let marks: Vec<_> = rows.iter().map(|r| r.mark).collect();
        assert_eq!(marks, vec![vh::Mark::Current, vh::Mark::BeforeRestore, vh::Mark::Named, vh::Mark::Saved]);
        assert_eq!((rows[0].date, rows[0].time.as_str()), (vh::Ymd::new(2025, 11, 25), "12:05"));
        assert_eq!(rows[2].second_line(), "Final draft");
        assert_eq!(rows[2].summary.as_deref(), Some("Edited 3 paragraphs"));
        assert_eq!(rows[3].who, "someone");
        let st = h.st.as_ref().unwrap();
        assert!(st.can_restore && st.has_more && st.open && st.selected == Some(0));
    }

    #[test]
    fn viewers_see_the_list_but_cannot_restore() {
        let h = panel(history(false));
        assert!(!h.state().st.as_ref().unwrap().can_restore);
        assert_eq!(h.state().snapshot()["can_restore"], false);
        let mut h = h;
        click(&mut h, "history:row-2");
        assert_eq!(h.state_mut().take_asks(), vec![Ask::Show("b.docx".into())]);
        h.get_by_label_contains(vh::VIEWER_NOTE);
        assert!(h.query_by_label("Restore").is_none(), "no Restore for viewers");
    }

    #[test]
    fn picking_restoring_and_undo() {
        let mut h = panel(history(true));
        click(&mut h, "history:row-2");
        assert_eq!(h.state_mut().take_asks(), vec![Ask::Show("b.docx".into())]);
        assert_eq!(h.state().selected, "b.docx");
        // The bar's Restore (the shared bar's target).
        let t = crate::shell::targets(&h.ctx);
        let restore = t.as_object().unwrap().keys().find(|k| k.contains("restore")).cloned().unwrap_or_else(|| panic!("{t}"));
        click(&mut h, &restore);
        assert_eq!(h.state_mut().take_asks(), vec![Ask::Restore("b.docx".into())]);
        // The shell answers by leaving the history; the toast offers Undo.
        h.state_mut().restoring();
        h.run();
        assert!(!h.state().open && h.state().selected == CURRENT);
        assert!(h.state().st.as_ref().unwrap().toast.is_some());
        assert!(h.state_mut().take_asks().is_empty(), "no Close: the restore ends the preview itself");
        h.state_mut().act(vec![vh::Action::Undo]);
        assert_eq!(h.state_mut().take_asks(), vec![Ask::Undo("c.docx".into())], "Undo puts back the Before restore copy");
        // The shell answers Undo without `restoring`: no second "Restored …" message.
        h.run();
        assert!(h.state().st.as_ref().unwrap().toast.is_none(), "no Restored message after Undo");
    }

    #[test]
    fn every_panel_action_maps_to_an_ask() {
        let mut h = history(true);
        let cases = [
            (vh::Action::Select(3), vec![Ask::Show("a.docx".into())]),
            (vh::Action::Compare(2), vec![Ask::Show("b.docx".into())]),
            (vh::Action::Restore(2), vec![Ask::Restore("b.docx".into())]),
            (vh::Action::Copy(1), vec![Ask::Copy("c.docx".into())]),
            (vh::Action::Name(0, " Sent ".into()), vec![Ask::Name(CURRENT.into(), "Sent".into())]),
            (vh::Action::LoadMore, vec![Ask::Load(true)]),
            (vh::Action::Retry, vec![Ask::Load(false)]),
            (vh::Action::ShowChanges(false), vec![]),
            (vh::Action::Close, vec![Ask::Close]),
        ];
        for (a, want) in cases {
            h.act(vec![a.clone()]);
            assert_eq!(h.take_asks(), want, "{a:?}");
        }
        assert!(!h.open);
    }

    #[test]
    fn the_panel_x_closes() {
        let mut h = panel(history(true));
        click(&mut h, "history:close");
        assert_eq!(h.state_mut().take_asks(), vec![Ask::Close]);
        assert!(!h.state().open);
    }

    #[test]
    fn naming_the_current_version() {
        let mut h = panel(history(true));
        h.state_mut().name_current();
        h.run();
        h.get_by_label("Version name").type_text("Sent for review");
        h.run();
        h.get_by_label("Save").click();
        h.run();
        assert_eq!(h.state_mut().take_asks(), vec![Ask::Name(CURRENT.into(), "Sent for review".into())]);
        assert!(!h.state().naming());
    }

    #[test]
    fn an_error_shows_try_again() {
        let mut h = History::default();
        h.show();
        h.loaded(Err(NO_SERVER.into()));
        assert!(h.st.as_ref().unwrap().error);
        let h = panel(h);
        h.get_by_label_contains("Couldn't load earlier versions");
    }
}

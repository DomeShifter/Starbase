//! File › Version history, as in Google Docs: a preview mode (the shell swaps its title,
//! menus and toolbar for [`History::top_bar`] and shows the document read-only) with a panel on
//! the right listing the document's versions kept by the Starbase server (newest first: when,
//! who saved it, its name), "Name current version", and for an earlier version: show it
//! (read-only, in Viewing), "Restore this version" (the server keeps the current one as a
//! version first, so nothing is lost) and "Make a copy". Viewers see the list and can preview,
//! but only editors restore or name (James 2026-11-30; the server says which via `can_restore`).
//!
//! Reading the server's reply, the rows, the dates, the requests and the restore/name/undo rules
//! are the shared `starbase_design::ui::version_client` (card 163), the same in every app; the
//! panel, its bar, the read-only strip and the "Restored … Undo" message are the shared
//! `version_history` (card 151). This module is the glue to them and the naming dialog: what the
//! client asks for ([`Req`]) is carried out by the shell through the server link
//! (`server::Link`), which builds its URLs with the shared `request`.

use std::ops::{Deref, DerefMut};

use egui::Ui;
use starbase_design::ui::version_client::Client;
pub use starbase_design::ui::version_client::{CURRENT, Listing, Req};
use starbase_design::ui::version_history as vh;

/// What the panel says when there is no server to keep versions.
pub const NO_SERVER: &str = "Version history needs a Starbase server: open the document from the home screen.";

#[derive(Default)]
pub struct History {
    /// What the apps share: the list, the selection, the panel state, the requests.
    client: Client,
    pub error: Option<String>,
    /// The naming dialog: which version, the name typed, and whether it takes the keyboard next.
    naming: Option<(String, String, bool)>,
}

impl Deref for History {
    type Target = Client;
    fn deref(&self) -> &Client {
        &self.client
    }
}

impl DerefMut for History {
    fn deref_mut(&mut self) -> &mut Client {
        &mut self.client
    }
}

impl History {
    /// File › Version history › See version history (Ctrl+Alt+Shift+H).
    pub fn show(&mut self) {
        self.client.show();
        self.error = None;
        self.naming = None;
    }

    /// File › Version history › Name current version.
    pub fn name_current(&mut self) {
        let name = self.client.list.as_ref().and_then(|l| l.first()).map(|v| v.name.clone()).unwrap_or_default();
        self.naming = Some((CURRENT.to_string(), name, true));
    }

    pub fn naming(&self) -> bool {
        self.naming.is_some()
    }

    /// The server's answer to [`Req::Load`] (`more` = false) or [`Req::More`] (`more` = true).
    pub fn loaded(&mut self, page: Result<Listing, String>, more: bool) {
        self.error = self.client.loaded(page, more);
    }

    /// "Restore this version" was clicked: the history is done with (as in Google Docs), so the
    /// panel and its bar go, the document comes back editable, and "Restored the 06:40 version
    /// … Undo" shows. The restore itself ends the preview: no early Close, which would reread the
    /// document before the server has put the old version back.
    pub fn restoring(&mut self, id: &str) {
        self.naming = None;
        self.client.restored(id);
        self.client.selected = CURRENT.to_string();
    }

    pub fn close(&mut self) {
        self.naming = None;
        self.client.close();
    }

    /// JSON for the test hook (`versions.panel`).
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::from_str(&self.client.panel.snapshot()).unwrap_or(serde_json::Value::Null)
    }

    /// The bar drawn in place of the title, menus and toolbar while the history is open: the
    /// shown version's date and name, Make a copy and Restore (or, for viewers, the note that
    /// only people who can change the file restore it), and the "Read only" strip under it. The
    /// panel's × is the only way out (no Back arrow, James 2026-11-30).
    pub fn top_bar(&mut self, ui: &mut Ui) {
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let rows = self.client.rows();
        let st = &mut self.client.panel;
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
        self.client.act(out.actions);
    }

    /// The versions panel on the right (when open) and the "Restored … Undo" message. Call
    /// before the page is drawn: the page takes the room left.
    pub fn panel(&mut self, ui: &mut Ui) {
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let area = ui.available_rect_before_wrap();
        let ctx = ui.ctx().clone();
        let rows = self.client.rows();
        let open = self.client.open;
        if open {
            starbase_design::ui::reserve_side_room(ui, vh::PANEL_ID, true);
        }
        let st = &mut self.client.panel;
        st.open = open;
        let mut out = vh::version_history(&ctx, look, area, &rows, st);
        let toast = vh::restore_toast(&ctx, look, area, st);
        out.actions.extend(toast.actions);
        out.targets.extend(toast.targets);
        let closed = open && !st.open;
        for (name, r) in &out.targets {
            crate::shell::target(&ctx, name, *r);
        }
        if open {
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
        self.client.act(out.actions);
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
            Some(true) => self.client.push(Req::Name(id, text.trim().to_string())),
            Some(false) => {}
            None => self.naming = Some((id, text, false)),
        }
    }
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;
    use starbase_design::ui::version_client::{Method, request};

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
        assert_eq!(h.take_reqs(), vec![Req::Load, Req::Show(CURRENT.into())]);
        h.loaded(Ok(Listing::parse(&reply(can_restore))), false);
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
    fn the_reply_becomes_the_shared_rows() {
        let h = history(true);
        let rows = h.rows();
        assert_eq!(rows.len(), 4);
        let marks: Vec<_> = rows.iter().map(|r| r.mark).collect();
        assert_eq!(marks, vec![vh::Mark::Current, vh::Mark::BeforeRestore, vh::Mark::Named, vh::Mark::Saved]);
        assert_eq!((rows[0].date, rows[0].time.as_str()), (vh::Ymd::new(2025, 11, 25), "12:05"));
        assert_eq!(rows[2].second_line(), "Final draft");
        assert_eq!(rows[2].summary.as_deref(), Some("Edited 3 paragraphs"));
        assert_eq!(rows[3].who, "Someone");
        let st = &h.panel;
        assert!(st.can_restore && st.has_more && st.open && st.selected == Some(0));
    }

    #[test]
    fn viewers_see_the_list_but_cannot_restore() {
        let h = panel(history(false));
        assert!(!h.state().panel.can_restore);
        assert_eq!(h.state().snapshot()["can_restore"], false);
        let mut h = h;
        click(&mut h, "history:row-2");
        assert_eq!(h.state_mut().take_reqs(), vec![Req::Show("b.docx".into())]);
        h.get_by_label_contains(vh::VIEWER_NOTE);
        assert!(h.query_by_label("Restore").is_none(), "no Restore for viewers");
    }

    #[test]
    fn picking_restoring_and_undo() {
        let mut h = panel(history(true));
        click(&mut h, "history:row-2");
        assert_eq!(h.state_mut().take_reqs(), vec![Req::Show("b.docx".into())]);
        assert_eq!(h.state().selected, "b.docx");
        // The bar's Restore (the shared bar's target).
        let t = crate::shell::targets(&h.ctx);
        let restore = t.as_object().unwrap().keys().find(|k| k.contains("restore")).cloned().unwrap_or_else(|| panic!("{t}"));
        click(&mut h, &restore);
        assert_eq!(h.state_mut().take_reqs(), vec![Req::Restore("b.docx".into())]);
        // The shell answers by leaving the history; the toast offers Undo.
        h.state_mut().restoring("b.docx");
        h.run();
        assert!(!h.state().open && h.state().selected == CURRENT);
        assert!(h.state().panel.toast.is_some());
        assert!(h.state_mut().take_reqs().is_empty(), "no Close: the restore ends the preview itself");
        h.state_mut().act(vec![vh::Action::Undo]);
        assert_eq!(h.state_mut().take_reqs(), vec![Req::Undo]);
        assert_eq!(h.state().undo_id().as_deref(), Some("c.docx"), "Undo puts back the Before restore copy");
        // The shell answers Undo without `restoring`: no second "Restored …" message.
        h.run();
        assert!(h.state().panel.toast.is_none(), "no Restored message after Undo");
    }

    #[test]
    fn every_panel_action_maps_to_a_request() {
        let mut h = history(true);
        let cases = [
            (vh::Action::Select(3), vec![Req::Show("a.docx".into())]),
            (vh::Action::Compare(2), vec![Req::Show("b.docx".into())]),
            (vh::Action::Restore(2), vec![Req::Restore("b.docx".into())]),
            (vh::Action::Undo, vec![Req::Undo]),
            (vh::Action::Copy(1), vec![Req::Copy("c.docx".into())]),
            (vh::Action::Name(0, " Sent ".into()), vec![Req::Name(CURRENT.into(), "Sent".into())]),
            (vh::Action::LoadMore, vec![Req::More("a.docx".into())]),
            (vh::Action::Retry, vec![Req::Load]),
            (vh::Action::ShowChanges(false), vec![]),
            (vh::Action::Close, vec![Req::Close]),
        ];
        for (a, want) in cases {
            h.client.open = true;
            h.act(vec![a.clone()]);
            assert_eq!(h.take_reqs(), want, "{a:?}");
        }
        assert!(!h.open);
    }

    #[test]
    fn the_panel_x_closes() {
        let mut h = panel(history(true));
        click(&mut h, "history:close");
        assert_eq!(h.state_mut().take_reqs(), vec![Req::Close]);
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
        assert_eq!(h.state_mut().take_reqs(), vec![Req::Name(CURRENT.into(), "Sent for review".into())]);
        assert!(!h.state().naming());
    }

    #[test]
    fn an_error_shows_try_again() {
        let mut h = History::default();
        h.show();
        h.loaded(Err(NO_SERVER.into()), false);
        assert!(h.panel.error);
        let h = panel(h);
        h.get_by_label_contains("Couldn't load earlier versions");
    }

    #[test]
    fn docs_requests_are_built_by_the_shared_client() {
        // The links the server link carries out come from the shared , never typed here.
        let get = |req: Req| request("api/files", "f1", &req);
        assert_eq!(get(Req::Load), Some((Method::Get, "api/files/f1/history".into())));
        assert_eq!(get(Req::More("a.docx".into())), Some((Method::Get, "api/files/f1/history?before=a.docx".into())));
        assert_eq!(get(Req::Show("b.docx".into())), Some((Method::Get, "api/files/f1/versions/b.docx".into())));
        assert_eq!(get(Req::Restore("b.docx".into())), Some((Method::Post, "api/files/f1/versions/b.docx/restore".into())));
        assert_eq!(
            get(Req::Name("b.docx".into(), "Final draft".into())),
            Some((Method::Post, "api/files/f1/versions/b.docx/name?name=Final%20draft".into()))
        );
        assert_eq!(get(Req::Show(CURRENT.into())), None, "the document as it is now needs no fetch");
        // And a viewer's Restore or Name never becomes a request at all.
        let mut h = history(false);
        h.act(vec![vh::Action::Restore(2), vh::Action::Name(2, "x".into())]);
        assert!(h.take_reqs().is_empty());
    }
}

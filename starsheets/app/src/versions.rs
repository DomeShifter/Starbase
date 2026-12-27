//! File › Version history (card 151, shared client card 163): the shared panel from
//! `starbase_design` (the same one Docs, Slides and Drive use) and the shared client behind it
//! (`version_client`: reading the server's reply, rows, dates, the requests, the restore/undo
//! rules). The open spreadsheet stays on the page; picking an older version shows it read only
//! in its place, with a bar on top (date, name, Make a copy, Restore) and the "Read only" strip.
//! People who can only view see the list and the preview but cannot restore or name (the server
//! says so in `can_restore`; never guessed here). After a restore the page shows "Restored …
//! Undo"; Undo restores the "Before restore" version the server kept.
//!
//! What stays here is Sheets' own: the preview of a version as a read-only spreadsheet and the
//! "Restored" message kept across the reload. What the view asks for ([`Req`]) is carried out by
//! files.rs through the server (URLs from `version_client::request`).

use std::ops::{Deref, DerefMut};

use egui::{Id, Key, Ui};
use gridcraft_ui_egui::SheetApp;
pub use starbase_design::ui::version_client::{CURRENT, Req};
use starbase_design::ui::version_client::{Client, Listing};
use starbase_design::ui::version_history::{self as vh};

use crate::{house, theme};

pub struct History {
    /// What the apps share: the list, the selection, the panel state, the requests.
    client: Client,
    pub error: Option<String>,
    /// The shown version as a read-only spreadsheet; `None` while it loads.
    pub preview: Option<SheetApp>,
    /// The preview's sheet tabs.
    bottom: crate::bottom::Bottom,
    typing: Typing,
}

/// History stands in the page's place, so the box that was being typed in isn't drawn and loses the keyboard. It gets
/// it back when the page does, whichever box it is.
#[derive(Default)]
enum Typing {
    /// No box was typed in: the page's own rules.
    #[default]
    Free,
    /// History is open, or the page is back for so many frames: this box had the keyboard.
    Box(Id, u8),
    /// The box is gone. The letters were never meant for a cell, so no cell gets them.
    Gone,
}

/// The text box that has the keyboard; the grid can have it too, and buttons.
fn text_box(ctx: &egui::Context) -> Option<Id> {
    ctx.memory(|m| m.focused()).filter(|id| egui::TextEdit::load_state(ctx, *id).is_some())
}

/// Whether the box stands in a window that has just shut, as the menu search has when it opens history: that box doesn't
/// come back, and the search itself gives the keyboard back to where it was before.
fn in_a_window(ctx: &egui::Context, id: Id) -> bool {
    let window = ctx.memory(|m| m.top_modal_layer());
    window.is_some() && ctx.read_response(id).map(|r| r.layer_id) == window
}

/// Frames a box has to show itself again (a card comes a frame after the cells it stands by).
const BACK: u8 = 3;
/// The keys that go to another cell.
const GOES: [Key; 10] =
    [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Tab, Key::Escape, Key::Home, Key::End, Key::PageUp, Key::PageDown];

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

impl Default for History {
    fn default() -> Self {
        let mut client = Client::default();
        client.panel.toast = take_toast();
        History { client, error: None, preview: None, bottom: Default::default(), typing: Typing::Free }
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

impl History {
    /// File › Version history (and the clock beside Share).
    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            self.typing = match (text_box(ctx).filter(|id| !in_a_window(ctx, *id)), &self.typing) {
                (Some(id), _) => Typing::Box(id, 0),
                (None, Typing::Box(id, _)) => Typing::Box(*id, 0),
                // Opened a second time, and still nobody has said that the cells are meant.
                (None, Typing::Gone) => Typing::Gone,
                (None, Typing::Free) => Typing::Free,
            };
        }
        self.client.show();
        self.error = None;
        self.preview = None;
    }

    /// The server's answer to [`Req::Load`] (`more` = false) or [`Req::More`] (`more` = true).
    pub fn loaded(&mut self, page: Result<Listing, String>, more: bool) {
        let before = self.client.selected.clone();
        match self.client.loaded(page, more) {
            None => self.error = None,
            Some(e) => self.error = Some(e),
        }
        if self.client.selected != before {
            self.preview = None;
        }
    }

    #[cfg(test)]
    fn select(&mut self, id: &str) {
        if self.client.select(id) {
            self.preview = None;
        }
    }

    pub fn close(&mut self) {
        self.client.close();
        self.preview = None;
    }

    /// A restore went through: back to editing, with "Restored … Undo" on the page.
    pub fn restored(&mut self, id: &str) {
        let toast = self.client.restored(id);
        self.preview = None;
        keep_toast(&toast);
    }

    /// Turn what the panel reported into requests.
    pub fn act(&mut self, actions: Vec<vh::Action>) {
        if self.client.act(actions) || !self.client.open {
            self.preview = None;
        }
    }

    /// Before Sheets' own keys: Ctrl+Shift+V (`sheets_keys`) pastes into the cells before [`History::page_keys`] is asked.
    pub fn page_paste(&self, ctx: &egui::Context) {
        if !matches!(self.typing, Typing::Free) && text_box(ctx).is_none() {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
        }
    }

    /// The page is back, and the cells are about to read the keys.
    pub fn page_keys(&mut self, ctx: &egui::Context) {
        let focused = text_box(ctx);
        let mut nowhere = false;
        match &mut self.typing {
            Typing::Free => return,
            Typing::Box(id, frames) => {
                if focused.is_some_and(|f| f != *id || ctx.read_response(f).is_some()) {
                    self.typing = Typing::Free;
                } else if *frames < BACK {
                    // In the first frame the letters are for the box, which can be drawn after the cells.
                    nowhere = *frames > 0;
                    *frames += 1;
                    ctx.memory_mut(|m| m.request_focus(*id));
                    ctx.request_repaint();
                } else {
                    ctx.memory_mut(|m| m.surrender_focus(*id));
                    self.typing = Typing::Gone;
                }
            }
            Typing::Gone if focused.is_some() || ctx.input(|i| i.pointer.any_pressed()) => self.typing = Typing::Free,
            Typing::Gone => {}
        }
        // A window above the cells has the keys (input.rs).
        if (nowhere || matches!(self.typing, Typing::Gone)) && !crate::input::modal_showing(ctx) {
            // Until a key that goes to another cell: from there on the cells are meant.
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    if matches!(e, egui::Event::Key { key, pressed: true, .. } if GOES.contains(key)) {
                        self.typing = Typing::Free;
                    }
                    matches!(self.typing, Typing::Free) || !crate::input::is_key(e)
                });
            });
        }
    }

    /// History in the place of `app`. When it closes, typing goes on where it was: in the box that had the keyboard, or
    /// in the cell left open by the menu.
    pub fn over(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        self.ui(ui);
        if self.open {
            return;
        }
        if let Typing::Box(id, _) = self.typing {
            ui.memory_mut(|m| m.request_focus(id));
        } else if let Some(e) = app.editor.as_mut() {
            e.request_focus = true;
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

#[cfg(test)]
mod tests {
    use serde_json::json;
    use starbase_design::ui::version_history::Action;

    use super::*;

    // The reply parsing, rows, dates, requests and the restore/undo rules are tested once in the
    // design crate (`version_client_tests.rs`); here only what Sheets adds on top.
    #[test]
    fn picking_a_version_drops_the_old_preview_and_a_restore_closes_history() {
        let mut h = History::default();
        h.show(&egui::Context::default());
        h.loaded(Ok(Listing::parse(&json!({"current": {"saved": 5}, "versions": [{"v": "a.xlsx", "saved": 3}], "can_restore": true}))), false);
        h.take_reqs();
        h.preview = Some(SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default()));
        h.act(vec![Action::Select(1)]);
        assert!(h.preview.is_none(), "the shown version changed");
        assert_eq!(h.take_reqs(), vec![Req::Show("a.xlsx".into())]);
        h.loaded(Err("down".into()), false);
        assert_eq!(h.error.as_deref(), Some("down"));
        h.restored("a.xlsx");
        assert!(!h.open && h.panel.toast.is_some());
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
        h.show(&egui::Context::default());
        let reply = json!({
            "current": {"saved": 1_764_072_300, "author": "ann", "name": ""},
            "versions": [{"v": "b.xlsx", "saved": 1_764_068_700, "author": "ann", "name": ""}],
            "more": false, "can_restore": true,
        });
        h.loaded(Ok(Listing::parse(&reply)), false);
        h.select("b.xlsx");
        h.take_reqs();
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

//! Notes the Google Sheets way: a cell with a note has a small black corner (GridCraft draws it);
//! hovering over it or selecting it shows the note as a white card beside the cell. Insert › Note
//! (or a click on the card) edits it there; clicking away saves it, and an emptied note is
//! deleted. The grip in the card's bottom-right corner resizes it, and the size is kept in the
//! file. Comments (threaded, with replies) have their own card: `comments.rs`.

use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Stroke, vec2};
use gridcraft_engine::KeptComments;
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::{NoteBox, NoteCorner};
use gridcraft_ui_egui::SheetApp;
use serde_json::json;
#[cfg(any(test, target_arch = "wasm32"))]
use {gridcraft_engine::model::Workbook, starsheets_sync::Change, starsheets_sync::queue::Heard};

use crate::messages::NOT_ENTERED;
use crate::ownsheet::{At, Lost, OwnSheet, Where, say_lost};

mod comments;
pub(crate) mod mentions;

/// Asks for a new comment on the active cell (Insert › Comment, Ctrl+Alt+M).
pub use comments::REQUEST as COMMENT_REQUEST;
/// Who may delete a comment thread, for GridCraft (`Session::thread_rule`, card 400).
pub use comments::thread_rule;

/// Asks to edit the active cell's note (Insert › Note), through egui's memory.
pub const REQUEST: &str = "starsheets_note";
/// Somebody changed the note while it was being written (card 580).
const BOTH_TEXTS: &str = "Someone changed this note while you were writing. Both texts are in it now.";
const DEFAULT: (f32, f32) = (230.0, 100.0);
const MIN: (f32, f32) = (120.0, 48.0);
const TEXT: Color32 = Color32::from_rgb(0x3C, 0x40, 0x43);

/// A note being written.
#[derive(Clone, Debug, PartialEq)]
struct Writing {
    at: At,
    text: String,
    /// The note as the box opened with it.
    was: String,
}

impl Writing {
    /// Whether closing it would lose something.
    fn typed(&self) -> bool {
        !self.text.trim().is_empty() && self.text != self.was
    }
}

#[derive(Default)]
pub struct Notes {
    /// The note being written.
    editing: Option<Writing>,
    /// A size being dragged with the grip: (cell, width, height).
    resizing: Option<(At, f32, f32)>,
    /// Where that drag began: (pointer, width, height). Sizes come from this, not from per-frame
    /// deltas, which egui can apply twice when a frame is laid out twice.
    drag_start: Option<(Pos2, f32, f32)>,
    focus: bool,
    /// The card shown last frame (cell, rect): it stays while the pointer is over it, so it can be
    /// clicked, scrolled or resized after leaving the cell.
    last: Option<(CellRef, Rect)>,
    /// The file is being moved (web.rs): nobody may write until that ends.
    pub moving: bool,
    /// Comment threads, drawn as their own cards.
    comments: comments::Comments,
    /// Deletes that left something, to be told.
    kept: Vec<KeptComments>,
    /// The one a delete left: its card shows, so that the new words can be read, until a press elsewhere.
    look: Option<At>,
    /// A menu was open in the last frame.
    menu: bool,
}

impl Notes {
    /// Takes over GridCraft's note dialog (right-click › Insert note, Shift+F2) and Insert › Note.
    pub fn intercept(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        let asked = ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(REQUEST))).is_some();
        // GridCraft names its form "note" (a note) or "comment" (a threaded comment).
        let comment = ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(COMMENT_REQUEST))).is_some()
            || app.dialog.as_ref().is_some_and(|d| d.name == "comment");
        let dialog = app.dialog.as_ref().is_some_and(|d| d.name == "note");
        if dialog || comment {
            app.dialog = None;
        }
        // A cell keeps one comment: on a thread's cell a note request opens the thread's reply box
        // (a note there would replace the thread; an emptied one would delete it).
        let on_thread =
            app.session.active().is_some_and(|d| d.wb.active().and_then(|sh| sh.comments.get(&d.selection.active)).is_some_and(comments::is_comment));
        if comment || asked || dialog {
            // The one still open (scrolled out of view, or this is a shortcut) is saved first.
            self.save(app, ctx);
        }
        if comment || ((asked || dialog) && on_thread) {
            self.comments.start(app);
            return;
        }
        if (asked || dialog)
            && self.editing.is_none()
            && let Some(d) = app.session.active()
        {
            let at = d.selection.active;
            // Only a note's text is edited here (a thread's cell went to its reply box above).
            let text =
                d.wb.active().and_then(|sh| sh.comments.get(&at)).filter(|c| !comments::is_comment(c)).map(|c| c.text.clone()).unwrap_or_default();
            self.editing = At::in_front(app, at).map(|at| Writing { at, was: text.clone(), text });
            self.focus = true;
        }
    }

    /// Something from the server is on screen (`opencell::arrived`): each box goes with its cell.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn arrived(&mut self, app: &mut SheetApp, shown: Option<&Workbook>, change: Option<&Change>, heard: &Heard) {
        self.kept.extend(heard.kept.iter().cloned());
        let Some(shown) = shown else { return };
        // What is chosen in a menu that is open now is about what stood there before (card 580).
        if self.menu && app.session.looked_at.is_none() {
            app.session.looked_at = Some(std::sync::Arc::new(shown.clone()));
        }
        self.places().for_each(|at| at.arrived(app, shown, change, heard));
    }

    /// Rows or columns moved back when something of this person's was refused.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn cells_moved(&mut self) {
        self.places().for_each(|at| at.sheet.lose_cell());
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    fn places(&mut self) -> impl Iterator<Item = &mut At> {
        let own = self.editing.as_mut().map(|w| &mut w.at).into_iter().chain(self.resizing.as_mut().map(|r| &mut r.0)).chain(self.look.as_mut());
        own.chain(self.comments.places())
    }

    /// Another sheet came in front: the note being written is saved to its own. When that is gone,
    /// a box shows the text.
    fn settle(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        if self.resizing.as_mut().is_some_and(|r| r.0.sheet.look(app) != Where::InFront) {
            (self.resizing, self.drag_start) = (None, None);
        }
        let Some(w) = &mut self.editing else { return };
        match w.at.sheet.look(app) {
            Where::InFront => {}
            Where::Behind => self.save(app, ctx),
            why => {
                if !w.typed() || say_lost(app, ctx, &[Lost { at: &w.at, why, what: "note", text: &w.text }]) {
                    self.editing = None;
                }
            }
        }
    }

    /// Says that a delete left what somebody changed since the person looked, and opens its card.
    fn tell_kept(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        self.kept.extend(app.session.kept.take());
        for kept in std::mem::take(&mut self.kept) {
            let Some(d) = app.session.active() else { continue };
            // Not one that is gone since: the person deleted it again already.
            let Some(sh) = d.wb.sheets.iter().find(|sh| sh.name == kept.sheet) else { continue };
            let cells: Vec<(CellRef, bool)> = kept.cells.iter().filter(|(at, _)| sh.comments.contains_key(at)).copied().collect();
            let Some((first, _)) = cells.first() else { continue };
            let front = d.wb.active().is_some_and(|f| f.name == kept.sheet);
            let in_view = |r: Rect| app.grid.cells_rect.is_none_or(|cells| cells.intersects(r));
            let shows = front && crate::linkcard::cell_rect(app, *first).is_some_and(in_view);
            let place = (!shows).then(|| if front { first.a1() } else { format!("{} of {}", first.a1(), kept.sheet) });
            crate::house::toast(ctx, &kept_text(&cells, kept.gone, place.as_deref()));
            if shows {
                self.look = At::in_front(app, *first);
            }
            ctx.request_repaint();
        }
    }

    /// Whether closing the page would lose a note or a comment.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn typed(&self) -> bool {
        self.editing.as_ref().is_some_and(Writing::typed) || self.comments.typed()
    }

    /// Saves the note being written, if any, to its own sheet and cell; an emptied one is deleted.
    /// The command says what the note was (`was`), so a change by somebody else is kept, here and
    /// on the server.
    fn save(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        let Some(w) = &mut self.editing else { return };
        if w.at.sheet.look(app).gone() {
            return; // `settle` shows it
        }
        let Some(Writing { mut at, text, was }) = self.editing.take() else { return };
        if text == was {
            return; // only looked at
        }
        let now = at.sheet.of(app).and_then(|sh| sh.comments.get(&at.cell));
        let delete = emptied_note_deletes(now);
        // Somebody's comment made it a thread: it stays, and that is told as for any other delete.
        let thread = now.is_some() && !delete;
        // Somebody's words that are in neither text of this person's.
        let theirs = now.is_some_and(|n| !n.text.trim().is_empty() && n.text != was && n.text != text);
        let mut p = at.params(app);
        p["was"] = json!(was);
        if text.trim().is_empty() {
            if delete {
                app.run_or_alert("review.deleteComment", p);
            } else if thread {
                self.kept.push(KeptComments { sheet: at.sheet.name().to_string(), cells: vec![(at.cell, true)], gone: 0 });
            }
            self.tell_kept(app, ctx);
            return;
        }
        p["text"] = json!(&text);
        match app.run("review.newNote", p) {
            Ok(_) if theirs => crate::house::toast(ctx, BOTH_TEXTS),
            Ok(_) => {}
            Err(e) => {
                let why = crate::messages::plain_error(&gridcraft_ui_egui::clean_error(&e));
                app.message = Some((NOT_ENTERED.into(), format!("{why}\n\nYour note on {} was not entered:\n\n{text}", at.cell.a1())));
            }
        }
    }

    pub fn ui(&mut self, app: &mut SheetApp, ui: &mut egui::Ui) {
        let waiting = app.message.is_some();
        self.menu = app.grid.context_menu.is_some() || egui::Popup::is_any_open(ui.ctx());
        if !self.menu {
            app.session.looked_at = None;
        }
        if ui.input(|i| i.pointer.any_pressed() || i.key_pressed(egui::Key::Escape)) {
            self.look = None;
        }
        self.settle(app, ui.ctx());
        self.tell_kept(app, ui.ctx());
        let look = self.look.as_mut().and_then(|at| (at.sheet.look(app) == Where::InFront).then_some(at.cell));
        // A note asked for while a comment is being written has the place; then the comment is back.
        if self.editing.is_none() {
            self.comments.ui(app, ui, self.moving, look);
            if app.session.kept.is_some() {
                ui.ctx().request_repaint(); // Delete on the card: told in the next frame
            }
        }
        if !waiting && app.message.is_some() {
            // Messages are drawn before this, so on the next frame.
            ui.ctx().request_repaint();
        }
        if self.editing.is_none() && self.comments.writing() {
            return;
        }
        let Some(own) = OwnSheet::in_front(app) else { return };
        let Some(d) = app.session.active() else { return };
        let Some(sh) = d.wb.active() else { return };
        // Which note shows: the one being written, else the hovered cell's, else the selected one's.
        let editing = self.editing.as_ref().map(|w| w.at.cell);
        let is_note = |c: &CellRef| sh.comments.get(c).is_some_and(|n| !comments::is_comment(n));
        let hovered = app.grid.hover_cell.filter(&is_note);
        let selected = Some(d.selection.active).filter(|c| is_note(c) && app.editor.is_none());
        let pointer = ui.ctx().pointer_hover_pos();
        let over_card = self.last.filter(|(c, r)| is_note(c) && pointer.is_some_and(|p| r.contains(p))).map(|l| l.0);
        self.last = None;
        let Some(cell) = editing.or(self.resizing.as_ref().map(|r| r.0.cell)).or(over_card).or(look.filter(&is_note)).or(hovered).or(selected) else {
            return;
        };
        let note = sh.comments.get(&cell);
        let text = note.map(|n| n.text.clone()).unwrap_or_default();
        let (mut w, mut h) =
            note.and_then(|n| n.note_box.as_ref()).and_then(|b| b.size_pt).map_or(DEFAULT, |(w, h)| ((w / 0.75) as f32, (h / 0.75) as f32));
        if let Some((at, rw, rh)) = &self.resizing
            && at.cell == cell
        {
            (w, h) = (*rw, *rh);
        }
        let in_view = |r: &Rect| app.grid.cells_rect.is_none_or(|cells| cells.intersects(*r));
        let Some(cell_rect) = crate::linkcard::cell_rect(app, cell).filter(in_view) else {
            // Scrolled out of view: any press is one outside the card (not one on a message, as below).
            if editing.is_some() && !starbase_design::ui::message_bar::on_notice_bar(ui.ctx()) && ui.input(|i| i.pointer.any_pressed()) {
                self.save(app, ui.ctx());
            }
            return;
        };
        let at = cell_rect.right_top() + vec2(6.0, 0.0);
        let mut commit = false;
        let mut start_edit = false;
        let mut new_size = None;
        let area = egui::Area::new(egui::Id::unique("starsheets_note_card"))
            .fixed_pos(at)
            .constrain(false)
            .pivot(Align2::LEFT_TOP)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                let writing = editing.is_some();
                let frame = crate::house::card_frame().inner_margin(egui::Margin::same(crate::house::M as i8)).show(ui, |ui| {
                    ui.set_min_size(vec2(w - 24.0, h - 24.0));
                    ui.set_max_size(vec2(w - 24.0, h - 24.0));
                    if let Some(note) = self.editing.as_mut() {
                        let r = ui.add(
                            egui::TextEdit::multiline(&mut note.text)
                                .frame(egui::Frame::NONE)
                                .text_color(TEXT)
                                .desired_width(w - 24.0)
                                .desired_rows(3)
                                .font(egui::FontId::proportional(14.0)),
                        );
                        if self.focus {
                            r.request_focus();
                            self.focus = false;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            commit = true;
                        }
                    } else {
                        ui.add(egui::Label::new(RichText::new(&text).size(14.0).color(TEXT)).wrap().selectable(false));
                    }
                });
                // A click anywhere on the card starts writing, as in Sheets.
                if !writing
                    && ui
                        .interact(frame.response.rect, egui::Id::unique("starsheets_note_card_click"), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::Text)
                        .clicked()
                {
                    start_edit = true;
                }
                // The resize grip: three short diagonal lines in the bottom-right corner, on the card's
                // own layer (registered last, so it wins over the text under it).
                let card = ui.min_rect();
                let grip = Rect::from_min_size(card.right_bottom() - vec2(16.0, 16.0), vec2(14.0, 14.0));
                for k in [4.0, 8.0, 12.0] {
                    ui.painter().line_segment(
                        [Pos2::new(grip.right() - k, grip.bottom()), Pos2::new(grip.right(), grip.bottom() - k)],
                        Stroke::new(1.0, Color32::from_gray(0x80)),
                    );
                }
                let g = ui.interact(grip, egui::Id::unique("starsheets_note_grip_drag"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeNwSe);
                (g.dragged(), g.drag_stopped(), g.interact_pointer_pos())
            });
        let card = area.response.rect;
        self.last = Some((cell, card.expand(8.0)));
        let (dragging, stopped, pointer) = area.inner;
        if dragging && let Some(p) = pointer {
            let (from, sw, sh) = *self.drag_start.get_or_insert((p, w, h));
            self.resizing = Some((At { sheet: own.clone(), cell }, (sw + p.x - from.x).max(MIN.0), (sh + p.y - from.y).max(MIN.1)));
        }
        if stopped {
            self.drag_start = None;
            new_size = self.resizing.take();
        }
        // A press outside the card while writing saves the note (not one on a message that came by itself).
        if self.editing.is_some()
            && !starbase_design::ui::message_bar::on_notice_bar(ui.ctx())
            && ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p| !card.contains(p)))
        {
            commit = true;
        }
        if start_edit {
            self.editing = Some(Writing { at: At { sheet: own, cell }, was: text.clone(), text });
            self.focus = true;
        }
        if commit {
            self.save(app, ui.ctx());
        }
        if let Some((At { cell: c, .. }, rw, rh)) = new_size
            && let Some(d) = app.session.active_mut()
        {
            let si = d.wb.active_sheet();
            if let Some(note) = std::sync::Arc::make_mut(&mut d.wb).sheet_mut(si).and_then(|sh| sh.comments.get_mut(&c)) {
                note.note_box = Some(note_box(rw, rh));
            }
        }
    }
}

/// What the person is told when a delete left `cells` (whether it was about a note there) and `gone`
/// others went. `place`: where the one is, when it isn't on screen.
fn kept_text(cells: &[(CellRef, bool)], gone: usize, place: Option<&str>) -> String {
    let notes = cells.iter().filter(|(_, note)| *note).count();
    let n = cells.len();
    if n == 1 && gone == 0 {
        let what = if notes == 1 { "note" } else { "comment" };
        let which = place.map_or(format!("this {what}"), |at| format!("the {what} on {at}"));
        return format!("Someone changed {which} just now. Delete it again if you still want to.");
    }
    let what = match (notes, n) {
        (1, 1) => "1 note",
        (0, 1) => "1 comment",
        (a, b) if a == b => &format!("{n} notes"),
        (0, _) => &format!("{n} comments"),
        _ => &format!("{n} notes and comments"),
    };
    let them = if n == 1 { "it" } else { "them" };
    format!("{what} stayed, because someone changed {them} just now. Delete {them} again if you still want to.")
}

/// Whether saving an emptied note box deletes what the cell holds `now`: only a note. A thread
/// written on the cell meanwhile (another tab) is never deleted by it; a typed note is still sent,
/// and GridCraft refuses it there with its reason.
fn emptied_note_deletes(now: Option<&gridcraft_engine::model::Comment>) -> bool {
    now.is_some_and(|n| !comments::is_comment(n))
}

/// A note box of `w` x `h` pixels next to its cell, as the file stores it.
fn note_box(w: f32, h: f32) -> NoteBox {
    NoteBox {
        from: NoteCorner { col: 1, col_px: 15, row: 0, row_px: 2 },
        to: NoteCorner { col: 1 + (w / 100.0).ceil() as i64, col_px: 15, row: (h / 21.0).ceil() as i64, row_px: 2 },
        size_pt: Some((f64::from(w) * 0.75, f64::from(h) * 0.75)),
    }
}

#[cfg(test)]
#[path = "notes/note_on_thread_tests.rs"]
mod note_on_thread_tests;

//! The wall of note cards, the box that takes a new note, and the dialog that edits one.

use egui::{RichText, Ui, vec2};

use super::{
    app::{Editor, Notes, new_id, now},
    book::{self, Note},
};
use crate::{house, theme};

/// The narrowest a card gets before the wall drops a column.
const CARD: f32 = 240.0;
const PREVIEW_LINES: usize = 10;
const PREVIEW_CHARS: usize = 600;

fn shown(note: &Note) -> String {
    book::preview(&note.text, PREVIEW_LINES, PREVIEW_CHARS)
}

/// A card's height before it is drawn, near enough to share the cards out between the columns.
fn estimate(note: &Note, inner: f32) -> f32 {
    let per_line = (inner / 7.0).max(8.0);
    let lines: f32 = shown(note).lines().map(|line| (line.chars().count() as f32 / per_line).ceil().max(1.0)).sum();
    let title = if note.title.is_empty() { 0.0 } else { 22.0 };
    2.0 * house::M + title + lines * 18.0
}

fn card(ui: &mut Ui, index: usize, note: &Note, inner: f32) -> bool {
    let frame = house::card_frame().inner_margin(egui::Margin::same(house::M as i8)).show(ui, |ui| {
        ui.set_width(inner);
        if !note.title.is_empty() {
            ui.add(egui::Label::new(RichText::new(&note.title).size(house::BODY).strong().color(theme::text())).wrap().selectable(false));
        }
        let text = shown(note);
        if !text.is_empty() {
            ui.add(egui::Label::new(RichText::new(text).size(house::BODY).color(theme::text())).wrap().selectable(false));
        }
    });
    let rect = frame.response.rect;
    house::target(ui.ctx(), &format!("notes:card:{index}"), rect);
    let id = ui.scope_id().with(("notes_card", &note.id));
    ui.interact(rect, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

impl Notes {
    pub(super) fn body(&mut self, ui: &mut Ui) {
        if let Some(error) = &self.error {
            ui.colored_label(house::ERROR, error);
        }
        if self.finding || (self.pending && self.book.is_none()) {
            let _ = house::status_line(ui, house::Status::Loading, "Opening your notebook…");
            return;
        }
        if self.book.is_none() {
            return;
        }
        if self.newer {
            house::note(ui, "This notebook was made by a newer Starbase Notes, so it is view-only here.");
        } else if !self.writable {
            house::note(ui, "View only: you can read this notebook but not change it.");
        }
        let can_edit = self.can_edit();
        egui::ScrollArea::vertical().id_salt("notes_wall").auto_shrink([false, false]).show(ui, |ui| {
            if can_edit {
                self.capture(ui);
                self.undo_line(ui);
            }
            self.wall(ui, can_edit);
        });
    }

    /// The box at the top: click, type, click away (or "Add note", or Ctrl+Enter) and the note is kept.
    fn capture(&mut self, ui: &mut Ui) {
        let width = ui.available_width().min(560.0);
        let pad = ((ui.available_width() - width) / 2.0).max(0.0);
        let inner = width - 2.0 * house::L;
        let open = self.draft_open || !self.draft_title.is_empty() || !self.draft_text.is_empty();
        let (mut add, mut focused) = (false, false);
        ui.add_space(house::S);
        let row = ui.horizontal_top(|ui| {
            ui.add_space(pad);
            house::card_frame()
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(inner);
                        if open {
                            let title = ui.add(
                                house::field(&mut self.draft_title, house::BODY)
                                    .id_salt("notes_new_title")
                                    .hint_text("Title")
                                    .desired_width(f32::INFINITY),
                            );
                            house::target(ui.ctx(), "notes:new-title", title.rect);
                            focused |= title.has_focus();
                        }
                        let rows = if open { 3 } else { 1 };
                        let text = ui.add(
                            // Own ids: the title appears above only once the box is open, and must not take over the focus of the text.
                            egui::TextEdit::multiline(&mut self.draft_text)
                                .id_salt("notes_new_text")
                                .hint_text("Take a note…")
                                .desired_rows(rows)
                                .desired_width(f32::INFINITY),
                        );
                        house::target(ui.ctx(), "notes:new-text", text.rect);
                        focused |= text.has_focus();
                        if open {
                            ui.horizontal(|ui| {
                                let button = ui.add(house::primary("Add note"));
                                house::target(ui.ctx(), "notes:add", button.rect);
                                add = button.clicked();
                            });
                        }
                    });
                })
                .response
                .rect
        });
        let rect = row.inner;
        house::target(ui.ctx(), "notes:new", rect);
        let away = open && ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p)));
        let keyed = focused && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        if add || away || keyed {
            self.commit_draft();
        } else {
            self.draft_open = focused || !self.draft_title.is_empty() || !self.draft_text.is_empty();
        }
    }

    fn commit_draft(&mut self) {
        let (title, text) = (std::mem::take(&mut self.draft_title), std::mem::take(&mut self.draft_text));
        self.draft_open = false;
        if let Some(book) = &mut self.book
            && book.add(&new_id(), &title, &text, &now())
        {
            self.dirty = true;
            self.undo = None;
        }
    }

    /// After a delete: the note is in the notebook's bin, and one click brings it back.
    fn undo_line(&mut self, ui: &mut Ui) {
        let Some(id) = self.undo.clone() else { return };
        ui.add_space(house::S);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Note moved to the bin.").size(house::NOTE).color(theme::text_dim()));
            let undo = ui.add(house::link("Undo"));
            house::target(ui.ctx(), "notes:undo", undo.rect);
            if undo.clicked()
                && let Some(book) = &mut self.book
                && book.restore(&id, &now())
            {
                self.dirty = true;
                self.undo = None;
            }
        });
    }

    fn wall(&mut self, ui: &mut Ui, can_edit: bool) {
        let Some(book) = &self.book else { return };
        let notes: Vec<&Note> = book.active().collect();
        ui.add_space(house::L);
        if notes.is_empty() {
            let text = if can_edit { "No notes yet. Write your first one in the box above." } else { "This notebook has no notes." };
            ui.label(RichText::new(text).size(house::BODY).color(theme::text_dim()));
            return;
        }
        let gap = house::L;
        // The cards' soft shadow needs a little room at the right edge.
        let room = (ui.available_width() - house::M).max(CARD);
        let count = (((room + gap) / (CARD + gap)).floor() as usize).clamp(1, 8);
        let width = (room - gap * (count as f32 - 1.0)) / count as f32;
        let inner = width - 2.0 * house::M;
        let heights: Vec<f32> = notes.iter().map(|note| estimate(note, inner)).collect();
        let columns = book::columns(&heights, count, gap);
        let mut open = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for column in &columns {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    for &i in column {
                        if card(ui, i, notes[i], inner) {
                            open = Some(i);
                        }
                    }
                });
            }
        });
        ui.add_space(house::L);
        if let Some(i) = open {
            let note = notes[i];
            self.editor = Some(Editor { id: note.id.clone(), title: note.title.clone(), text: note.text.clone() });
        }
    }

    /// A note opened from the wall. Closing it any way keeps the changes; "Delete" moves it to the bin.
    pub(super) fn edit_ui(&mut self, ctx: &egui::Context) {
        let can_edit = self.can_edit();
        let Some(editor) = &mut self.editor else { return };
        let (mut close, mut done, mut delete) = (false, false, false);
        house::dialog(ctx, "notes_note", 460.0, "Note", Some(&mut close), |ui| {
            ui.add_enabled_ui(can_edit, |ui| {
                let title = ui.add(house::field(&mut editor.title, house::BODY).hint_text("Title").desired_width(f32::INFINITY));
                house::target(ui.ctx(), "notes:note-title", title.rect);
                egui::ScrollArea::vertical().id_salt("notes_note_text").max_height(320.0).show(ui, |ui| {
                    let text = ui.add(egui::TextEdit::multiline(&mut editor.text).hint_text("Note").desired_rows(8).desired_width(f32::INFINITY));
                    house::target(ui.ctx(), "notes:note-text", text.rect.intersect(ui.clip_rect()));
                });
            });
            house::gap(ui);
            ui.horizontal(|ui| {
                let button = ui.add(house::primary("Done"));
                house::target(ui.ctx(), "notes:note-done", button.rect);
                done = button.clicked();
                if can_edit {
                    let button = ui.add(house::secondary("Delete"));
                    house::target(ui.ctx(), "notes:note-delete", button.rect);
                    delete = button.clicked();
                }
            });
        });
        if !(close || done || delete || ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            return;
        }
        let Some(editor) = self.editor.take() else { return };
        let Some(book) = &mut self.book else { return };
        if !can_edit {
            return;
        }
        let now = now();
        // A note emptied of all its words goes to the bin as it was, like a deleted one.
        if delete || (editor.title.trim().is_empty() && editor.text.trim().is_empty()) {
            if book.bin(&editor.id, &now) {
                self.dirty = true;
                self.undo = Some(editor.id);
            }
        } else if book.edit(&editor.id, &editor.title, &editor.text, &now) {
            self.dirty = true;
        }
    }
}

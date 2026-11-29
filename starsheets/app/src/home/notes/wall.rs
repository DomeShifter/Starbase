//! The wall of note cards, the box that takes a new note, and the dialog that edits one.

use egui::{Color32, RichText, Ui, vec2};

use super::{
    app::{Editor, Notes, new_id, now},
    book::{self, Note},
};
use crate::{house, theme};

/// The narrowest a card gets before the wall drops a column.
const CARD: f32 = 240.0;
const PREVIEW_LINES: usize = 10;
const PREVIEW_CHARS: usize = 600;
/// The height of one checklist row.
const ROW: f32 = 24.0;

/// What a click on a card asked for.
enum Act {
    Open,
    /// Tick or untick a checklist row (its place in the note's `items`).
    Tick(usize),
    Pin(bool),
    Colour(Option<String>),
}

fn shown(note: &Note) -> String {
    book::preview(&note.text, PREVIEW_LINES, PREVIEW_CHARS)
}

/// A note colour's shade in the look that is showing (light or dark); none for no colour.
fn tint(colour: Option<&str>) -> Option<Color32> {
    let [r, g, b] = book::shade(colour?, theme::photo_dark())?;
    Some(Color32::from_rgb(r, g, b))
}

/// The colour choices in a row, "no colour" first. Answers the one clicked.
fn swatches(ui: &mut Ui, current: Option<&str>) -> Option<Option<String>> {
    let current = current.filter(|name| book::shade(name, false).is_some());
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(house::XS, house::XS);
        for name in std::iter::once(None).chain(book::COLOURS.iter().map(|colour| Some(colour.0))) {
            let (rect, response) = ui.allocate_exact_size(vec2(ROW, ROW), egui::Sense::click());
            let stroke = if current == name { egui::Stroke::new(2.0, house::BLUE) } else { egui::Stroke::new(1.0, theme::divider()) };
            ui.painter().circle(rect.center(), 10.0, tint(name).unwrap_or_else(theme::card), stroke);
            if name.is_none() {
                let reach = vec2(6.0, -6.0);
                ui.painter().line_segment([rect.center() - reach, rect.center() + reach], egui::Stroke::new(1.0, theme::text_dim()));
            }
            house::target(ui.ctx(), &format!("notes:colour:{}", name.unwrap_or("none")), rect);
            let tip = match name {
                Some(name) => format!("{}{}", name[..1].to_uppercase(), &name[1..]),
                None => "No colour".to_string(),
            };
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                picked = Some(name.map(str::to_string));
            }
        }
    });
    picked
}

/// A card's height before it is drawn, near enough to share the cards out between the columns.
fn estimate(note: &Note, inner: f32) -> f32 {
    let per_line = (inner / 7.0).max(8.0);
    let title = if note.title.is_empty() { 0.0 } else { 22.0 };
    let body = if note.is_list() {
        note.items.len().min(PREVIEW_LINES + 1) as f32 * ROW
    } else {
        shown(note).lines().map(|line| (line.chars().count() as f32 / per_line).ceil().max(1.0)).sum::<f32>() * 18.0
    };
    2.0 * house::M + title + body
}

fn card(ui: &mut Ui, index: usize, note: &Note, inner: f32, can_edit: bool) -> Option<Act> {
    let mut act = None;
    let fill = tint(note.colour.as_deref());
    // The card itself takes the click; the tick boxes inside it are drawn after, so they come first.
    let builder = egui::UiBuilder::new().id_salt(("notes_card", &note.id)).sense(egui::Sense::click());
    let scope = ui.scope_builder(builder, |ui| {
        let frame = house::card_frame().inner_margin(egui::Margin::same(house::M as i8));
        fill.map_or(frame, |fill| frame.fill(fill)).show(ui, |ui| {
            ui.set_width(inner);
            if !note.title.is_empty() {
                let title =
                    ui.add(egui::Label::new(RichText::new(&note.title).size(house::BODY).strong().color(theme::text())).wrap().selectable(false));
                house::target(ui.ctx(), &format!("notes:card:{index}:title"), title.rect);
            }
            if note.is_list() {
                let order = book::shown_order(&note.items);
                for (row, &i) in order.iter().take(PREVIEW_LINES).enumerate() {
                    let mut on = note.items[i].0;
                    let words = RichText::new(&note.items[i].1).size(house::BODY);
                    let words = if on { words.color(theme::text_dim()).strikethrough() } else { words.color(theme::text()) };
                    let tick = ui.add_enabled(can_edit, egui::Checkbox::new(&mut on, words));
                    house::target(ui.ctx(), &format!("notes:card:{index}:item:{row}"), tick.rect);
                    if tick.changed() {
                        act = Some(Act::Tick(i));
                    }
                }
                if order.len() > PREVIEW_LINES {
                    let more = format!("+ {} more", order.len() - PREVIEW_LINES);
                    ui.label(RichText::new(more).size(house::NOTE).color(theme::text_dim()));
                }
            } else {
                let text = shown(note);
                if !text.is_empty() {
                    ui.add(egui::Label::new(RichText::new(text).size(house::BODY).color(theme::text())).wrap().selectable(false));
                }
            }
        });
    });
    let response = scope.response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let rect = response.rect;
    house::target(ui.ctx(), &format!("notes:card:{index}"), rect);
    if response.clicked() && act.is_none() {
        act = Some(Act::Open);
    }
    if !can_edit {
        return act;
    }
    response.context_menu(|ui| {
        house::menu(ui, 240.0);
        if house::menu_row(ui, None, if note.pinned { "Unpin" } else { "Pin to top" }, "", true) {
            act = Some(Act::Pin(!note.pinned));
            ui.close();
        }
        house::menu_sep(ui);
        ui.horizontal(|ui| {
            ui.add_space(f32::from(house::MENU_INSET));
            if let Some(colour) = swatches(ui, note.colour.as_deref()) {
                act = Some(Act::Colour(colour));
                ui.close();
            }
        });
        ui.add_space(house::S);
    });
    // "Pin" / "Unpin" in the card's top right corner while the pointer is over the card.
    if ui.rect_contains_pointer(rect) {
        let spot = egui::Rect::from_min_size(egui::pos2(rect.right() - 54.0, rect.top() + house::XS), vec2(50.0, 22.0));
        let pin =
            ui.interact(spot, ui.scope_id().with(("notes_pin", &note.id)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let back = if pin.hovered() { theme::hover() } else { fill.unwrap_or_else(theme::card) };
        ui.painter().rect_filled(spot, 11.0, back);
        let words = if note.pinned { "Unpin" } else { "Pin" };
        ui.painter().text(spot.center(), egui::Align2::CENTER_CENTER, words, egui::FontId::proportional(house::NOTE), theme::text());
        house::target(ui.ctx(), &format!("notes:card:{index}:pin"), spot);
        if pin.clicked() {
            act = Some(Act::Pin(!note.pinned));
        }
    }
    act
}

/// One group of cards (the pinned ones, or the others) laid out in columns. `first` is the number of
/// the group's first card on the whole wall. Answers the card clicked and what the click asked for.
fn grid(ui: &mut Ui, notes: &[&Note], first: usize, can_edit: bool) -> Option<(String, Act)> {
    let gap = house::L;
    // The cards' soft shadow needs a little room at the right edge.
    let room = (ui.available_width() - house::M).max(CARD);
    let count = (((room + gap) / (CARD + gap)).floor() as usize).clamp(1, 8);
    let width = (room - gap * (count as f32 - 1.0)) / count as f32;
    let inner = width - 2.0 * house::M;
    let heights: Vec<f32> = notes.iter().map(|note| estimate(note, inner)).collect();
    let columns = book::columns(&heights, count, gap);
    let mut asked = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for column in &columns {
            ui.vertical(|ui| {
                ui.set_width(width);
                for &i in column {
                    if let Some(act) = card(ui, first + i, notes[i], inner, can_edit) {
                        asked = Some((notes[i].id.clone(), act));
                    }
                }
            });
        }
    });
    asked
}

/// The rows of a checklist in the note dialog: a grip to drag a row, its tick box, its words and a
/// button to remove it; ticked rows sink under "Done"; a last field adds a row.
fn list_rows(ui: &mut Ui, editor: &mut Editor) {
    let order = book::shown_order(&editor.items);
    let open = editor.items.iter().filter(|item| !item.0).count();
    let mut places: Vec<(usize, egui::Rect)> = Vec::new();
    let mut remove = None;
    for (row, &i) in order.iter().enumerate() {
        let done = editor.items[i].0;
        if row == open {
            house::caps(ui, "Done");
        }
        let line = ui.horizontal(|ui| {
            let (spot, grip) = ui.allocate_exact_size(vec2(16.0, ROW), if done { egui::Sense::hover() } else { egui::Sense::drag() });
            if !done {
                for x in [-3.0, 3.0] {
                    for y in [-5.0, 0.0, 5.0] {
                        ui.painter().circle_filled(spot.center() + vec2(x, y), 1.5, theme::text_dim());
                    }
                }
                house::target(ui.ctx(), &format!("notes:item:{row}:grip"), spot);
                if grip.drag_started() {
                    editor.drag = Some(i);
                }
                let _ = grip.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text("Drag to move");
            }
            let tick = ui.checkbox(&mut editor.items[i].0, "");
            house::target(ui.ctx(), &format!("notes:item:{row}:tick"), tick.rect);
            let width = (ui.available_width() - 44.0).max(60.0);
            let words = ui.add(house::field(&mut editor.items[i].1, house::BODY).id_salt(("notes_item", i)).desired_width(width));
            house::target(ui.ctx(), &format!("notes:item:{row}:text"), words.rect);
            let cut = ui.add(house::quiet_with(Some("close"), "", false)).on_hover_text("Remove item");
            house::target(ui.ctx(), &format!("notes:item:{row}:remove"), cut.rect);
            if cut.clicked() {
                remove = Some(i);
            }
        });
        if !done {
            places.push((i, line.response.rect));
        }
    }
    if let Some(from) = editor.drag {
        // The row nearest the pointer is where the dragged row lands: a line shows the place.
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let nearest = |a: &&(usize, egui::Rect), b: &&(usize, egui::Rect), y: f32| (a.1.center().y - y).abs().total_cmp(&(b.1.center().y - y).abs());
        let target = pointer.and_then(|p| places.iter().min_by(|a, b| nearest(a, b, p.y)).copied());
        if let Some((to, rect)) = target
            && to != from
        {
            let below = places.iter().position(|place| place.0 == to) > places.iter().position(|place| place.0 == from);
            let y = if below { rect.bottom() } else { rect.top() };
            ui.painter().hline(rect.x_range(), y, egui::Stroke::new(2.0, house::BLUE));
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            if let Some((to, _)) = target {
                book::move_item(&mut editor.items, from, to);
            }
            editor.drag = None;
        }
    }
    if let Some(i) = remove.filter(|i| *i < editor.items.len()) {
        editor.items.remove(i);
    }
    let add = ui.add(house::field(&mut editor.new_item, house::BODY).id_salt("notes_item_new").hint_text("List item").desired_width(f32::INFINITY));
    house::target(ui.ctx(), "notes:item-new", add.rect);
    if add.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        keep_new_item(editor);
        add.request_focus();
    }
}

/// The words in the "List item" field become the checklist's last row.
fn keep_new_item(editor: &mut Editor) {
    let words = std::mem::take(&mut editor.new_item);
    if !words.trim().is_empty() && editor.items.len() < book::MAX_ITEMS {
        editor.items.push((false, words));
    }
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
        let open = self.draft_open || self.draft_list || !self.draft_title.is_empty() || !self.draft_text.is_empty();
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
                                .hint_text(if self.draft_list { "One list item on each line" } else { "Take a note…" })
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
                                let list = ui.add(house::quiet_with(Some("check_box"), "Checklist", self.draft_list));
                                house::target(ui.ctx(), "notes:new-list", list.rect);
                                if list.on_hover_text("Make this note a checklist: every line becomes a row to tick").clicked() {
                                    self.draft_list = !self.draft_list;
                                }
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
            self.draft_open = focused || self.draft_list || !self.draft_title.is_empty() || !self.draft_text.is_empty();
        }
    }

    fn commit_draft(&mut self) {
        let (title, text) = (std::mem::take(&mut self.draft_title), std::mem::take(&mut self.draft_text));
        let list = std::mem::take(&mut self.draft_list);
        self.draft_open = false;
        if let Some(book) = &mut self.book
            && (if list { book.add_list(&new_id(), &title, &book::to_items(&text), &now()) } else { book.add(&new_id(), &title, &text, &now()) })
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
        let (pinned, others): (Vec<&Note>, Vec<&Note>) = book.active().partition(|note| note.pinned);
        ui.add_space(house::L);
        if pinned.is_empty() && others.is_empty() {
            let text = if can_edit { "No notes yet. Write your first one in the box above." } else { "This notebook has no notes." };
            ui.label(RichText::new(text).size(house::BODY).color(theme::text_dim()));
            return;
        }
        // Pinned notes stay in their own group at the top; the same order as `Notebook::wall_order`.
        let mut asked = None;
        if !pinned.is_empty() {
            house::caps(ui, "Pinned");
            ui.add_space(house::S);
            asked = grid(ui, &pinned, 0, can_edit);
            ui.add_space(house::L);
            if !others.is_empty() {
                house::caps(ui, "Others");
                ui.add_space(house::S);
            }
        }
        if !others.is_empty() {
            asked = grid(ui, &others, pinned.len(), can_edit).or(asked);
        }
        ui.add_space(house::L);
        let Some((id, act)) = asked else { return };
        let Some(book) = &mut self.book else { return };
        let now = now();
        let changed = match act {
            Act::Open => {
                self.editor = book.get(&id).map(Editor::of);
                false
            }
            Act::Tick(index) => can_edit && book.tick(&id, index, &now),
            Act::Pin(on) => can_edit && book.pin(&id, on, &now),
            Act::Colour(colour) => can_edit && book.colour(&id, colour.as_deref(), &now),
        };
        if changed {
            self.dirty = true;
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
                    if editor.list {
                        list_rows(ui, editor);
                    } else {
                        let text = ui.add(egui::TextEdit::multiline(&mut editor.text).hint_text("Note").desired_rows(8).desired_width(f32::INFINITY));
                        house::target(ui.ctx(), "notes:note-text", text.rect.intersect(ui.clip_rect()));
                    }
                });
                house::gap(ui);
                ui.horizontal(|ui| {
                    let list = ui.add(house::quiet_with(Some("check_box"), "Checklist", editor.list));
                    house::target(ui.ctx(), "notes:note-list", list.rect);
                    if list.on_hover_text("Switch between a checklist and plain text: every line is a row").clicked() {
                        // One or the other: the lines become rows, or the rows become lines.
                        if editor.list {
                            keep_new_item(editor);
                            editor.text = book::to_text(&editor.items);
                            editor.items.clear();
                        } else {
                            editor.items = book::to_items(&editor.text);
                            editor.text.clear();
                        }
                        editor.list = !editor.list;
                        editor.drag = None;
                    }
                    let pin = ui.add(house::quiet_with(None, if editor.pinned { "Pinned" } else { "Pin to top" }, editor.pinned));
                    house::target(ui.ctx(), "notes:note-pin", pin.rect);
                    if pin.clicked() {
                        editor.pinned = !editor.pinned;
                    }
                });
                if let Some(colour) = swatches(ui, editor.colour.as_deref()) {
                    editor.colour = colour;
                }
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
        let Some(mut editor) = self.editor.take() else { return };
        let Some(book) = &mut self.book else { return };
        if !can_edit {
            return;
        }
        let now = now();
        // A note emptied of all its words goes to the bin as it was, like a deleted one.
        if editor.list {
            keep_new_item(&mut editor);
        }
        let items = if editor.list { book::tidy(&editor.items) } else { Vec::new() };
        if delete || (editor.title.trim().is_empty() && editor.text.trim().is_empty() && items.is_empty()) {
            if book.bin(&editor.id, &now) {
                self.dirty = true;
                self.undo = Some(editor.id);
            }
        } else {
            // A checklist left with no rows is kept as a text note with its title.
            let mut changed = if items.is_empty() {
                book.edit(&editor.id, &editor.title, &editor.text, &now)
            } else {
                book.edit_list(&editor.id, &editor.title, &items, &now)
            };
            changed |= book.pin(&editor.id, editor.pinned, &now);
            // A colour name from a newer version is left as it is.
            changed |= book.colour(&editor.id, editor.colour.as_deref(), &now);
            self.dirty |= changed;
        }
    }
}

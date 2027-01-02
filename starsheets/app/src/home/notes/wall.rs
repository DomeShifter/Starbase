//! The wall of note cards, the box that takes a new note, and the dialog that edits one.

use egui::{Color32, RichText, Ui, vec2};

use super::{
    book::{self, Note, State, View},
    cursor::Field,
    keep_copy,
    state::{
        BookRow, Closing, Editor, FULL, Leave, MOVING_KEEPS_BOX, MOVING_KEEPS_OPEN, Notes, Reach, ShareUi, ShelfRow, Sure, TYPED_IS_NEW, Todo, now,
    },
};
use crate::{house, theme};
use starbase_design::half_written::{SavedAsTyped, WindowField, edit_lines};

/// The narrowest a card gets before the wall drops a column.
const CARD: f32 = 240.0;
const PREVIEW_LINES: usize = 10;
const PREVIEW_CHARS: usize = 600;
/// The height of one checklist row.
const ROW: f32 = 24.0;
/// How wide the cards are when the wall is switched to a list.
const LIST_WIDTH: f32 = 640.0;

/// What a click on a card asked for.
enum Act {
    Open,
    /// Tick or untick a checklist row (its place in the note's `items`).
    Tick(usize),
    Pin(bool),
    Colour(Option<String>),
    Archive,
    Unarchive,
    Bin,
    Restore,
    Forever,
    /// Give the note a label, or take it off.
    Label(String, bool),
}

/// One row of the side menu (the shared [`house::side_row`]); a count only above 0.
fn side_item(ui: &mut Ui, target: &str, icon: &str, name: &str, count: Option<usize>, selected: bool) -> egui::Response {
    let count = count.filter(|c| *c > 0).map(|c| c.to_string());
    let out = house::side_row(
        ui,
        house::SideRow {
            indent: 6.0,
            arrow: None,
            icon: crate::icons::icon(icon),
            icon_colour: None,
            busy: false,
            name,
            note: None,
            count: count.as_deref(),
            sub: None,
            selected,
            bad: false,
        },
    );
    house::target(ui.ctx(), target, out.response.rect);
    out.response
}

fn shown(note: &Note) -> String {
    book::preview(&note.text, PREVIEW_LINES, PREVIEW_CHARS)
}

/// What a question calls a note: its title, else the first words in it.
pub(super) fn called(note: &Note) -> String {
    let text = note.text.trim();
    let first = if text.is_empty() { note.items.iter().map(|i| i.1.trim()).find(|w| !w.is_empty()).unwrap_or("") } else { text };
    book::preview(if note.title.trim().is_empty() { first } else { note.title.trim() }, 1, 40)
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
            if response.on_hover_text(tip).clicked() {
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
    let chips = if note.labels.is_empty() { 0.0 } else { 26.0 };
    let actions = match note.state {
        State::Active => 0.0,
        State::Binned => 54.0,
        _ => 36.0,
    };
    2.0 * house::M + title + body + chips + actions
}

/// What the cards of a wall offer.
#[derive(Clone, Copy)]
struct Offer<'a> {
    can_edit: bool,
    /// The notebook's owner: only they delete for good.
    owner: bool,
    /// The notebook's labels.
    catalog: &'a [String],
}

fn card(ui: &mut Ui, index: usize, note: &Note, inner: f32, offer: Offer<'_>) -> Option<Act> {
    let Offer { can_edit, owner, catalog } = offer;
    let mut act = None;
    let fill = tint(note.colour.as_deref());
    // The card itself takes the click; the tick boxes inside it are drawn after, so they come first.
    let builder = egui::UiBuilder::new().id_salt(("notes_card", &note.id)).sense(egui::Sense::click());
    let scope = ui.scope_builder(builder, |ui| {
        let frame = house::card_frame().inner_margin(egui::Margin::same(house::M as i8));
        // A plain card sits on the panel's own colour: a hairline edge shows where it is, as in Keep
        // (verify 2026-12-03: default cards were invisible in dark and light).
        let frame = match fill {
            Some(fill) => frame.fill(fill),
            None => frame.stroke(egui::Stroke::new(1.0, theme::divider())),
        };
        frame.show(ui, |ui| {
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
                    let tick = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let tick = ui.add_enabled_ui(can_edit, |ui| house::checkbox(ui, &mut on, "")).inner;
                            ui.add(egui::Label::new(words).selectable(false));
                            tick
                        })
                        .inner;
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
            if !note.labels.is_empty() {
                ui.add_space(house::XS);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(house::XS, house::XS);
                    for (j, name) in note.labels.iter().enumerate() {
                        let chip = egui::Frame::NONE
                            .stroke(egui::Stroke::new(1.0, theme::divider()))
                            .corner_radius(10)
                            .inner_margin(egui::Margin::symmetric(6, 1))
                            .show(ui, |ui| {
                                ui.add(egui::Label::new(RichText::new(name).size(house::NOTE).color(theme::text_dim())).selectable(false))
                            });
                        house::target(ui.ctx(), &format!("notes:card:{index}:label:{j}"), chip.response.rect);
                    }
                });
            }
            // Card 148 (2h): a binned note says how long it has left, as the Kanban Bin does.
            if note.state == State::Binned {
                let days =
                    starbase_design::days::bin_days_left(note.extra.get("binned").and_then(|b| b.as_str()), crate::datepicker::today_utc_serial());
                let colour = if days < 3 { house::ERROR } else { theme::text_dim() };
                let r = ui.add(
                    egui::Label::new(RichText::new(starbase_design::days::days_left_words(days)).size(house::NOTE).color(colour)).selectable(false),
                );
                house::target(ui.ctx(), &format!("notes:card:{index}:days"), r.rect);
            }
            // The archive and the bin have their actions on the card itself, always in view.
            if can_edit && note.state != State::Active {
                ui.add_space(house::XS);
                ui.horizontal(|ui| {
                    let (first, second) = if note.state == State::Binned { ("Restore", "Delete forever") } else { ("Unarchive", "Move to bin") };
                    let one = ui.add(house::quiet(first));
                    house::target(
                        ui.ctx(),
                        &format!("notes:card:{index}:{}", if note.state == State::Binned { "restore" } else { "unarchive" }),
                        one.rect,
                    );
                    if one.clicked() {
                        act = Some(if note.state == State::Binned { Act::Restore } else { Act::Unarchive });
                    }
                    if note.state == State::Binned && !owner {
                        return;
                    }
                    let two = ui.add(house::quiet(second));
                    house::target(ui.ctx(), &format!("notes:card:{index}:{}", if note.state == State::Binned { "forever" } else { "bin" }), two.rect);
                    if two.clicked() {
                        act = Some(if note.state == State::Binned { Act::Forever } else { Act::Bin });
                    }
                });
            }
        });
    });
    let response = scope.response;
    let rect = response.rect;
    house::target(ui.ctx(), &format!("notes:card:{index}"), rect);
    if response.clicked() && act.is_none() && note.state != State::Binned {
        act = Some(Act::Open);
    }
    if !can_edit || note.state == State::Binned {
        return act;
    }
    crate::house::context_menu(&response, |ui| {
        house::menu(ui, 240.0);
        if house::menu_row(ui, None, "Open", "", true) {
            act = Some(Act::Open);
            ui.close();
        }
        house::menu_sep(ui);
        if note.state == State::Active {
            if house::menu_row(ui, None, if note.pinned { "Unpin" } else { "Pin to top" }, "", true) {
                act = Some(Act::Pin(!note.pinned));
                ui.close();
            }
            if house::menu_row(ui, None, "Archive", "", true) {
                act = Some(Act::Archive);
                ui.close();
            }
        } else if house::menu_row(ui, None, "Unarchive", "", true) {
            act = Some(Act::Unarchive);
            ui.close();
        }
        if !catalog.is_empty() {
            house::menu_sep(ui);
            for name in catalog {
                let has = note.labels.contains(name);
                let row = if has { format!("Remove label {name}") } else { format!("Add label {name}") };
                if house::menu_row(ui, None, &row, "", true) {
                    act = Some(Act::Label(name.clone(), !has));
                    ui.close();
                }
            }
        }
        house::menu_sep(ui);
        ui.horizontal(|ui| {
            ui.add_space(f32::from(house::MENU_INSET));
            if let Some(colour) = swatches(ui, note.colour.as_deref()) {
                act = Some(Act::Colour(colour));
                ui.close();
            }
        });
        // File actions come last, and "Move to bin" is the very last row, in red.
        house::menu_sep(ui);
        if house::menu_row_danger(ui, None, "Move to bin", "", true) {
            act = Some(Act::Bin);
            ui.close();
        }
    });
    // "Pin" / "Unpin" in the card's top right corner while the pointer is over the card.
    if note.state == State::Active && ui.rect_contains_pointer(rect) {
        let spot = egui::Rect::from_min_size(egui::pos2(rect.right() - 54.0, rect.top() + house::XS), vec2(50.0, 22.0));
        let pin = ui.interact(spot, ui.scope_id().with(("notes_pin", &note.id)), egui::Sense::click());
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
fn grid(ui: &mut Ui, notes: &[&Note], first: usize, offer: Offer<'_>, one_column: bool) -> Option<(String, Act)> {
    let gap = house::L;
    // The cards' soft shadow needs a little room at the right edge.
    let room = (ui.available_width() - house::M).max(CARD);
    // The list: one column of wide cards instead of the wall.
    let room = if one_column { room.min(LIST_WIDTH) } else { room };
    let count = if one_column { 1 } else { (((room + gap) / (CARD + gap)).floor() as usize).clamp(1, 8) };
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
                    if let Some(act) = card(ui, first + i, notes[i], inner, offer) {
                        asked = Some((notes[i].id.clone(), act));
                    }
                }
            });
        }
    });
    asked
}

/// The rows of a checklist in the note dialog: a grip to drag a row, its tick box, its words and a
/// button to remove it; ticked rows sink under "Done"; a last field adds a row, or it is said why not.
fn list_rows(ui: &mut Ui, editor: &mut Editor) -> Option<&'static str> {
    editor.count_rows();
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
            let tick = house::checkbox(ui, &mut editor.items[i].0, "");
            house::target(ui.ctx(), &format!("notes:item:{row}:tick"), tick.rect);
            let width = (ui.available_width() - 44.0).max(60.0);
            let (row_id, id) = (editor.row_ids[i], ui.make_persistent_id(("notes_item", editor.row_ids[i])));
            let mut text = SavedAsTyped(&mut editor.items[i].1);
            let field = house::field(&mut text, house::BODY).desired_width(width);
            let words = editor.keyboard.field(ui, Field::Row(row_id), id, field);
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
            if let Some((to, _)) = target
                && book::move_item(&mut editor.items, from, to)
            {
                let id = editor.row_ids.remove(from);
                editor.row_ids.insert(to, id);
            }
            editor.drag = None;
        }
    }
    if let Some(i) = remove.filter(|i| *i < editor.items.len()) {
        editor.items.remove(i);
        editor.row_ids.remove(i);
    }
    let id = ui.make_persistent_id(("notes_item_new", editor.opening));
    let mut text = SavedAsTyped(&mut editor.new_item);
    let field = house::field(&mut text, house::BODY).hint_text("List item").desired_width(f32::INFINITY);
    let add = editor.keyboard.field(ui, Field::NewRow, id, field);
    house::target(ui.ctx(), "notes:item-new", add.rect);
    if add.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        add.request_focus();
        return editor.enter_row();
    }
    None
}

/// The notebook's labels as buttons to switch on or off for the open note, and a field for a new one, or it is said why not.
fn label_picker(ui: &mut Ui, editor: &mut Editor, catalog: &[String]) -> Option<&'static str> {
    let known: Vec<String> = catalog.iter().chain(editor.created.iter()).cloned().collect();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(house::XS, house::XS);
        for (i, name) in known.iter().enumerate() {
            let on = editor.labels.contains(name);
            let button = ui.add(house::quiet_with(Some("label"), name, on));
            house::target(ui.ctx(), &format!("notes:note-label:{i}"), button.rect);
            if button.clicked() {
                if on {
                    editor.labels.retain(|l| l != name);
                } else {
                    editor.labels.push(name.clone());
                }
            }
        }
    });
    let field = ui.add(
        house::field(&mut SavedAsTyped(&mut editor.new_label), house::BODY)
            .id_salt(("notes_note_label_new", editor.opening))
            .hint_text("New label")
            .desired_width(f32::INFINITY),
    );
    house::target(ui.ctx(), "notes:note-label-new", field.rect);
    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        field.request_focus();
        return editor.enter_label(catalog);
    }
    None
}

const LABEL_THERE: &str = "There is already a label with that name.";

impl Notes {
    pub(super) fn body(&mut self, ui: &mut Ui, books: &[BookRow], can_create: bool, narrow: bool) -> Option<Leave> {
        if let Some(error) = self.bar_words().filter(|_| !self.copying.runs()) {
            // The save-problem bar (card 125: the top bar has no save icon any more).
            ui.horizontal_wrapped(|ui| {
                // The words stand in the middle of the buttons.
                ui.set_row_height(house::BUTTON_HEIGHT);
                ui.add(starbase_design::ui::copyable(egui::RichText::new(error).color(house::ERROR)));
                if self.unsent() && self.can_edit() {
                    let again = ui.add(house::secondary("Try again"));
                    house::target(ui.ctx(), "notes:retry", again.rect);
                    self.retry |= again.clicked();
                }
                if self.can_keep() {
                    let keep = ui.add(house::secondary(keep_copy::KEEP));
                    house::target(ui.ctx(), "notes:keep", keep.rect);
                    if keep.clicked() {
                        self.copy_press();
                    }
                }
            });
            if self.delete_waits() {
                let words = "The note you deleted isn't in the bin yet: it goes there once your changes are saved.";
                ui.label(RichText::new(words).color(house::ERROR));
            }
        }
        self.book_undo_line(ui.ctx());
        self.share_ui(ui.ctx());
        self.rename_ui(ui.ctx());
        self.confirm_ui(ui.ctx());
        if self.shelf.bin_open {
            return self.bin_page(ui);
        }
        let opening = self.todo.iter().any(|t| matches!(t, Todo::Open(_)));
        if self.opens_another() {
            // Also while the old notebook is still being saved: words typed there now would be missed (card 700).
            let words = match () {
                _ if self.copying.runs() => keep_copy::KEEPING,
                _ if self.deleting.is_some() => "Deleting the notebook…",
                _ => "Opening your notebook…",
            };
            let _ = house::status_line(ui, house::Status::Loading, words);
            return None;
        }
        if self.book.is_none()
            && ((self.finding && self.shelf.reach != Reach::Unavailable) || self.pending || opening || self.shelf.reach == Reach::Loading)
        {
            let _ = house::status_line(ui, house::Status::Loading, "Opening your notebook…");
            return None;
        }
        if self.book.is_none() {
            if !self.not_here_page(ui) {
                self.shelf_page(ui);
            }
            return None;
        }
        let leave = self.title_row(ui, books, can_create, narrow);
        if self.newer {
            house::note(ui, "This notebook was made by a newer Starbase Notes, so it is view-only here.");
        } else if !self.writable {
            house::note(ui, "View only: you can read this notebook but not change it.");
        }
        // Card 177 B4: under the title row while the notebook's folder is being moved.
        starbase_design::ui::message_bar::moving_bar(ui.ctx(), theme::look(), self.moving.on(), ui.min_rect().bottom());
        let can_edit = self.can_edit();
        let wall = egui::ScrollArea::vertical().id_salt("notes_wall").auto_shrink([false, false]).show(ui, |ui| {
            if can_edit && self.view == View::Notes {
                self.capture(ui);
            }
            if can_edit {
                self.undo_line(ui);
            }
            self.wall(ui, can_edit);
        });
        self.wall_scroll = wall.state.clamped_offset().y;
        leave
    }

    /// The box at the top: click, type, click away (or "Add note", or Ctrl+Enter) and the note is kept.
    fn capture(&mut self, ui: &mut Ui) {
        let width = ui.available_width().min(560.0);
        let pad = ((ui.available_width() - width) / 2.0).max(0.0);
        let inner = width - 2.0 * house::L;
        // Behind an open note it shows the words that wait there.
        let waits = self.box_waits.is_some();
        let open = self.note_box().is_some() || waits;
        let e = if waits { self.box_waits.take() } else { self.editor.take_if(|e| e.boxed) };
        if self.box_next == 0 {
            self.box_next = house::next_opening();
        }
        let mut e = e.unwrap_or_else(|| {
            let mut closed = Editor::boxed();
            closed.opening = self.box_next;
            closed
        });
        e.keyboard.draws();
        let (mut add, mut focused, mut in_text) = (false, false, false);
        ui.add_space(house::S);
        let row = ui.horizontal_top(|ui| {
            ui.add_space(pad);
            // As drawn: one rounded box with an outline and a soft shadow (not a field inside a
            // card), the hint on the left and a checklist button at the right while closed.
            starbase_design::ui::raised_box(theme::card(), theme::edge())
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(inner);
                        if open {
                            let id = ui.make_persistent_id(("notes_new_title", e.opening, e.fields.0));
                            let mut words = SavedAsTyped(&mut e.title);
                            let field =
                                house::field(&mut words, house::BODY).frame(egui::Frame::NONE).hint_text("Title").desired_width(f32::INFINITY);
                            let title = e.keyboard.field(ui, Field::Title, id, field);
                            house::target(ui.ctx(), "notes:new-title", title.rect);
                            focused |= title.has_focus();
                        }
                        let rows = if open { 3 } else { 1 };
                        let text_w = if open { inner } else { inner - house::ICON - 16.0 };
                        let text = ui
                            .horizontal(|ui| {
                                // Own ids: the title appears above only once the box is open, and must not take over the focus of the text.
                                let id = ui.make_persistent_id(("notes_new_text", e.opening, e.fields.1));
                                if self.draft_focus {
                                    // Before it is drawn: it gets the keys of this frame too, typed right after Ctrl+Enter.
                                    ui.memory_mut(|m| m.request_focus(id));
                                }
                                let mut lines = e.lines();
                                let mut words = SavedAsTyped(&mut lines);
                                let field = edit_lines(&mut words)
                                    .hint_text(self.box_hint(e.list))
                                    .desired_rows(rows)
                                    .frame(egui::Frame::NONE)
                                    .desired_width(text_w);
                                let text = e.keyboard.field(ui, Field::Text, id, field);
                                if text.changed() {
                                    e.set_lines(lines);
                                }
                                if !open {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let list = house::icon_button(ui, "check_box", "New checklist", false);
                                        house::target(ui.ctx(), "notes:new-list", list.rect);
                                        if list.clicked() {
                                            e.set_list(true);
                                            self.draft_focus = true;
                                        }
                                    });
                                }
                                text
                            })
                            .inner;
                        house::target(ui.ctx(), "notes:new-text", text.rect);
                        if std::mem::take(&mut self.draft_focus) {
                            text.request_focus();
                            focused = true;
                        }
                        in_text = text.has_focus();
                        focused |= in_text;
                        if open {
                            ui.horizontal(|ui| {
                                let button = ui.add(house::primary("Add note"));
                                house::target(ui.ctx(), "notes:add", button.rect);
                                add = button.clicked();
                                let list = ui.add(house::quiet_with(Some("check_box"), "Checklist", e.list));
                                house::target(ui.ctx(), "notes:new-list", list.rect);
                                if list.on_hover_text("Make this note a checklist: every line becomes a row to tick").clicked() {
                                    self.said = e.set_list(!e.list).map(Into::into).or(self.said.take());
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
        self.draft_focused = focused;
        // Ctrl+Enter read from the key event's own modifiers: a slow frame (Firefox) can hold Ctrl down, Enter and
        // both releases at once, so the frame-end `i.modifiers` no longer shows Ctrl and the note was not added.
        let keyed = focused && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        let holds = e.list || !e.id.is_empty() || !e.title.is_empty() || !e.text.is_empty();
        if waits {
            self.box_waits = Some(e);
        } else if self.editor.is_none() && (focused || holds) {
            if e.opening == self.box_next {
                // Begun: the note after this one is another.
                self.box_next = house::next_opening();
            }
            self.editor = Some(e);
        }
        if (add || away || keyed) && self.commit_draft() && keyed && in_text {
            // The next note is typed on in the empty box, also when this one's field was a new one (somebody else's words).
            self.draft_focus = true;
        }
    }

    /// The Take-a-note box, while it is open.
    pub(super) fn note_box(&self) -> Option<&Editor> {
        self.editor.as_ref().filter(|e| e.boxed)
    }

    /// The Take-a-note box's words become a note, if they aren't one yet, and the box closes. False if they can't now
    /// (the notebook is being moved, or full): they stay in the box.
    pub(super) fn commit_draft(&mut self) -> bool {
        self.note_box().is_none() || self.close_note(Closing::Done)
    }

    /// The note that stands in the box and is in the notebook already.
    fn in_box(&self) -> Option<&Note> {
        // While the notebook is being moved the box isn't shown.
        let e = self.note_box().or(self.box_waits.as_ref()).filter(|_| self.can_edit())?;
        self.book.as_ref()?.get(&e.id)
    }

    /// The notes of this view, as on the wall. What is still in the box isn't there a second time.
    pub(super) fn shown(&self) -> Vec<&Note> {
        let mut shown = self.book.as_ref().map(|b| b.shown(self.view, &self.filter)).unwrap_or_default();
        if let Some(own) = self.in_box().filter(|_| self.view == View::Notes) {
            shown.retain(|n| n.id != own.id);
        }
        shown
    }

    /// How many notes there are, without the one that is still in the box.
    pub(super) fn active_count(&self) -> usize {
        let Some(book) = &self.book else { return 0 };
        let in_box = self.in_box().is_some_and(|n| n.state == State::Active);
        book.count(State::Active) - usize::from(in_box)
    }

    /// Opens a note from the wall. What is in the box goes into the notebook first; if it can't, that is said and the box
    /// waits behind the note.
    pub(super) fn open_from_wall(&mut self, id: &str) {
        let kept = self.commit_draft();
        if !kept && self.moving.on() {
            self.said = Some(MOVING_KEEPS_BOX.into());
        }
        let Some(note) = self.book.as_ref().and_then(|b| b.get(id)).map(Editor::of) else { return };
        let before = self.editor.replace(note);
        if !kept {
            self.box_waits = before;
        }
        // With what others wrote in it since: two windows side by side are never hidden.
        self.look = true;
    }

    /// After a delete: the note is in the notebook's bin, and Undo on the shared message bar
    /// brings it back.
    fn undo_line(&mut self, ui: &mut Ui) {
        use starbase_design::ui::message_bar as bar;
        let ctx = ui.ctx().clone();
        let Some(id) = self.undo.clone() else {
            if self.undo_said.take().is_some() {
                bar::clear(&ctx, "notes");
            }
            return;
        };
        let words = if self.delete_waits() { "The note goes to the bin once your changes are saved." } else { "Note moved to the bin." };
        if self.undo_said.as_ref().is_none_or(|(said, w)| (said, *w) != (&id, words)) {
            bar::say(&ctx, "notes", words, Some("Undo"));
            self.undo_said = Some((id.clone(), words));
        }
        if bar::take_action(&ctx, "notes") {
            if let Some(book) = &mut self.book
                && book.restore(&id, &now())
            {
                self.dirty = true;
                self.queue_op(&id, "restore");
            }
            self.undo = None;
        } else if bar::current(&ctx).is_none_or(|m| m.owner != "notes") {
            self.undo = None;
            self.undo_said = None;
        }
        house::show_message(&ctx);
    }

    fn wall(&mut self, ui: &mut Ui, can_edit: bool) {
        let owner = self.is_owner();
        let Some(book) = &self.book else { return };
        // A filter on a label that is gone (deleted or renamed) is dropped.
        if self.filter.label.as_ref().is_some_and(|l| !book.labels.contains(l)) {
            self.filter.label = None;
        }
        let (view, one_column) = (self.view, self.list_mode);
        let shown = self.shown();
        let (pinned, others): (Vec<&Note>, Vec<&Note>) =
            if view == View::Notes { shown.iter().copied().partition(|note| note.pinned) } else { (Vec::new(), shown.clone()) };
        ui.add_space(house::L);
        let mut empty_bin = false;
        // An empty bin shows only the shared empty page (its hint says the same thing).
        if view == View::Bin && book.count(State::Binned) > 0 {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Notes in the bin are deleted for good after 30 days.").size(house::NOTE).color(theme::text_dim()));
                if can_edit && owner {
                    let button = ui.add(house::secondary("Empty bin"));
                    house::target(ui.ctx(), "notes:empty-bin", button.rect);
                    empty_bin = button.clicked();
                }
            });
            ui.add_space(house::S);
        }
        if pinned.is_empty() && others.is_empty() {
            let (icon, text) = match (self.filter.is_set(), view) {
                (true, _) => ("search", ("No matches", "No notes match the search and filters.")),
                (_, View::Archive) => ("archive", ("Nothing is archived", "Archive a note to keep it out of the way.")),
                (_, View::Bin) => ("delete", ("The bin is empty", "Notes you delete wait here for 30 days, then they are deleted for good.")),
                (_, View::Notes) if can_edit => ("sticky_note_2", ("No notes yet", "Write your first one in the box above.")),
                _ => ("sticky_note_2", ("No notes", "This notebook has no notes.")),
            };
            let (title, hint) = text;
            house::empty_state(ui, Some(icon), title, hint, None);
            self.apply_bin(empty_bin);
            return;
        }
        // Pinned notes stay in their own group at the top; the same order as `Notebook::shown`.
        let mut asked = None;
        let catalog = book.labels.clone();
        let offer = Offer { can_edit, owner, catalog: &catalog };
        if !pinned.is_empty() {
            house::caps(ui, "Pinned");
            ui.add_space(house::S);
            asked = grid(ui, &pinned, 0, offer, one_column);
            ui.add_space(house::L);
            if !others.is_empty() {
                house::caps(ui, "Others");
                ui.add_space(house::S);
            }
        }
        if !others.is_empty() {
            asked = grid(ui, &others, pinned.len(), offer, one_column).or(asked);
        }
        ui.add_space(house::L);
        self.apply_bin(empty_bin);
        let Some((id, act)) = asked else { return };
        if matches!(act, Act::Open) {
            return self.open_from_wall(&id);
        }
        let Some(book) = &mut self.book else { return };
        let now = now();
        let act_op = match act {
            Act::Restore => Some("restore"),
            Act::Bin => Some("bin"),
            _ => None,
        };
        let changed = match act {
            Act::Open => false,
            Act::Tick(index) => can_edit && book.tick(&id, index, &now),
            Act::Pin(on) => can_edit && book.pin(&id, on, &now),
            Act::Colour(colour) => can_edit && book.colour(&id, colour.as_deref(), &now),
            Act::Archive => can_edit && book.archive(&id, &now),
            Act::Unarchive => can_edit && book.unarchive(&id, &now),
            Act::Restore => can_edit && book.restore(&id, &now),
            Act::Forever => {
                // Asked first: the confirm dialog does the deleting (`confirm_ui`).
                if can_edit {
                    self.confirm = Some(Sure::Forever(id.clone()));
                }
                false
            }
            Act::Label(name, on) => can_edit && book.set_label(&id, &name, on, &now),
            Act::Bin => {
                let binned = can_edit && book.bin(&id, &now);
                if binned {
                    self.undo = Some(id.clone());
                }
                binned
            }
        };
        if changed {
            // Card 148 step 2d: deleting and restoring are the server's item ops, never just a save.
            if let Some(what) = act_op {
                self.queue_op(&id, what);
            }
            self.dirty = true;
        }
    }

    fn apply_bin(&mut self, empty: bool) {
        if empty
            && self.can_edit()
            && let Some(book) = &self.book
        {
            let there = book.notes.iter().filter(|n| n.state == State::Binned).map(|n| n.id.clone()).collect();
            self.confirm = Some(Sure::EmptyBin(there));
        }
    }

    /// The "can't be undone" dialog for Delete forever and Empty bin.
    pub(super) fn confirm_ui(&mut self, ctx: &egui::Context) {
        let Some(sure) = self.confirm.clone() else { return };
        let named;
        let (title, line, action) = match &sure {
            Sure::Forever(id) => {
                named = match self.book.as_ref().and_then(|b| b.get(id)).map(called) {
                    Some(name) if !name.is_empty() => format!("Delete “{name}” forever?"),
                    _ => "Delete this note forever?".into(),
                };
                (named.as_str(), "It can't be restored after this.", "Delete forever")
            }
            Sure::EmptyBin(_) => ("Empty the bin?", "Every note in the bin is deleted forever. This can't be undone.", "Empty bin"),
            Sure::BookForever(_) => ("Delete this notebook forever?", "It can't be restored after this.", "Delete forever"),
            Sure::EmptyBooks(_) => {
                ("Empty the Notes Bin?", "Every notebook in the Notes Bin is deleted forever. This can't be undone.", "Empty Notes Bin")
            }
        };
        match house::confirm(ctx, "notes:confirm", title, line, action) {
            starbase_design::ui::Confirm::Open => {}
            starbase_design::ui::Confirm::Cancel => self.confirm = None,
            starbase_design::ui::Confirm::Yes => {
                self.confirm = None;
                match &sure {
                    Sure::BookForever(key) => {
                        self.todo.push(Todo::Forever(key.clone()));
                        return;
                    }
                    Sure::EmptyBooks(keys) => {
                        self.todo.push(Todo::EmptyBin(keys.clone()));
                        return;
                    }
                    _ => {}
                }
                if !self.can_edit() {
                    return;
                }
                if !self.is_owner() {
                    // Card 148: only the notebook's owner deletes forever (the server says the same).
                    self.said = Some("Only the owner of this notebook can delete it forever.".into());
                    return;
                }
                let gone = match sure {
                    Sure::Forever(id) => vec![id],
                    Sure::EmptyBin(ids) => ids,
                    Sure::BookForever(_) | Sure::EmptyBooks(_) => Vec::new(),
                };
                for id in gone {
                    if self.book.as_ref().and_then(|b| b.get(&id)).is_none_or(|n| n.state != State::Binned) {
                        continue; // restored or gone since it was asked
                    }
                    self.queue_op(&id, "forget");
                    if let Some(book) = &mut self.book {
                        book.delete_forever(&id);
                    }
                    self.dirty = true;
                    self.undo = None;
                }
            }
        }
    }

    /// Nothing is open: the list could not be read ("can't be reached", never "no notebooks"), there
    /// really are no notebooks, or none is chosen yet.
    /// The notebook the address names can't be opened: said, in place of a notebook (card 647).
    fn not_here_page(&mut self, ui: &mut Ui) -> bool {
        use starbase_design::ui::not_open::{Act, NotOpen, Thing, not_open_page};
        let Some((id, why)) = self.not_here.clone() else { return false };
        let page = NotOpen { thing: Thing::Notebook, why: &why, keeps_trying: false, kept: &[] };
        let (pressed, targets) = not_open_page(ui, theme::look(), &page);
        for (name, rect) in targets {
            house::target(ui.ctx(), &name, rect);
        }
        match pressed {
            Some(Act::Again) => self.look_for(&id),
            Some(Act::Home) => {
                // As "Notes" in the app switcher: the one used last.
                (self.not_here, self.finding) = (None, true);
                self.todo.push(Todo::List);
            }
            _ => {}
        }
        true
    }

    fn shelf_page(&mut self, ui: &mut Ui) {
        if self.shelf.reach == Reach::Unavailable {
            if house::empty_view(
                ui,
                "notes-unreachable",
                "cloud_off",
                "Notes can't be reached right now",
                "Your notebooks are safe. Try again in a moment.",
                Some("Try again"),
                None,
            )
            .is_some()
            {
                self.shelf.reach = Reach::Loading;
                self.todo.push(Todo::List);
            }
        } else if self.shelf.rows.is_empty() {
            if house::empty_view(ui, "notes-none", "notebook", "No notebooks yet", "Make one to start keeping notes.", Some("New notebook"), None)
                .is_some()
            {
                self.ask_new_book();
            }
        } else {
            house::empty_view(ui, "notes-pick", "notebook", "Choose a notebook", "Pick one from the menu on the left.", None, None);
        }
    }

    /// The Notes Bin: deleted notebooks wait here 30 days; the owner restores or deletes them for good.
    fn bin_page(&mut self, ui: &mut Ui) -> Option<Leave> {
        house::page_title_row(ui, "notes-bin", "Notebook Bin", |ui| {
            let some = !self.shelf.bin.is_empty() && self.shelf.bin_reach == Reach::Ready;
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(house::M);
                house::note(ui, "Items are deleted after 30 days.");
            });
            if some {
                let empty = ui.add(house::link("Empty Notes Bin"));
                house::target(ui.ctx(), "notes:bin:empty", empty.rect);
                if empty.clicked() {
                    self.confirm = Some(Sure::EmptyBooks(self.shelf.bin.iter().map(|b| b.ticket.clone()).collect()));
                }
            }
        });
        match self.shelf.bin_reach {
            Reach::Loading => {
                let _ = house::status_line(ui, house::Status::Loading, "Opening the Notes Bin…");
            }
            Reach::Unavailable => {
                house::empty_view(
                    ui,
                    "notes-bin-unreachable",
                    "cloud_off",
                    "Notes can't be reached right now",
                    "Your deleted notebooks are safe.",
                    None,
                    None,
                );
            }
            Reach::Ready if self.shelf.bin.is_empty() => {
                house::empty_view(
                    ui,
                    "notes-bin-empty",
                    "delete",
                    "The Notes Bin is empty",
                    "Notebooks you delete wait here for 30 days.",
                    None,
                    None,
                );
            }
            Reach::Ready => {
                for (i, b) in self.shelf.bin.clone().iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(book::title_of(&b.name)).size(house::BODY).color(theme::text()));
                        let colour = if b.days_left < 3 { house::ERROR } else { theme::text_dim() };
                        let left = if b.days_left == 1 { "1 day left".to_string() } else { format!("{} days left", b.days_left) };
                        ui.label(RichText::new(left).size(house::NOTE).color(colour));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let purge = ui.add(egui::Button::new(RichText::new("Delete forever").color(house::ERROR)).frame(false));
                            house::target(ui.ctx(), &format!("notes:bin:forever:{i}"), purge.rect);
                            if purge.clicked() {
                                self.confirm = Some(Sure::BookForever(b.ticket.clone()));
                            }
                            let restore = ui.add(house::secondary("Restore"));
                            house::target(ui.ctx(), &format!("notes:bin:restore:{i}"), restore.rect);
                            if restore.clicked() {
                                self.todo.push(Todo::Restore(b.key.clone()));
                                self.shelf.bin_open = false;
                            }
                        });
                    });
                }
            }
        }
        None
    }

    /// The bar after deleting a notebook: "Notebook moved to the Notes Bin. Undo".
    fn book_undo_line(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::message_bar as bar;
        if let Some(said) = self.said.take() {
            house::toast(ctx, &said);
        }
        let Some(key) = self.book_undo.clone() else {
            if self.book_undo_said.take().is_some() {
                bar::clear(ctx, "notes-book");
            }
            return;
        };
        // The Undo lasts its own time (8 s) until clicked or closed. Another message (a toast, the
        // note bar) may cover it meanwhile: it comes back once that one has gone, if time is left.
        const OWNER: &str = "notes-book";
        const WORDS: &str = "Notebook moved to the Notes Bin.";
        let now = ctx.input(|i| i.time);
        let say = |n: &mut Self| {
            bar::say(ctx, OWNER, WORDS, Some("Undo"));
            n.book_undo_said = Some(key.clone());
        };
        if bar::take_action(ctx, OWNER) {
            self.todo.push(Todo::Restore(key.clone()));
            (self.book_undo, self.book_undo_said, self.book_undo_until) = (None, None, None);
        } else {
            match (self.book_undo_until, bar::current(ctx)) {
                (None, _) => {
                    self.book_undo_until = Some(starbase_design::ui::Message::new(now, OWNER, WORDS, Some("Undo")).until);
                    say(self);
                }
                (Some(_), Some(m)) if m.owner == OWNER => {}
                (Some(_), Some(_)) => self.book_undo_said = None,
                (Some(until), None) if self.book_undo_said.is_none() && now < until => say(self),
                (Some(_), None) => (self.book_undo, self.book_undo_said, self.book_undo_until) = (None, None, None),
            }
        }
        if self.book.is_none() || !self.can_edit() {
            house::show_message(ctx);
        }
    }

    /// The shared Share window: named people only, Can view / Can edit, no links.
    pub(super) fn share_ui(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::share_dialog::ShareEvent;
        let Some(s) = self.share.as_mut() else { return };
        let out = s.dialog.show(ctx, &house::house_look(), "notes_share");
        // Test targets, named as in Drive's Share window (share.rs), so a browser check can tick a person and press Done.
        if let Some(r) = out.dialog {
            house::target(ctx, "share:dialog", r);
        }
        for (u, tick, menu) in &out.rows {
            house::target(ctx, &format!("share: add {u}"), *tick);
            house::target(ctx, &format!("share: role {u}"), *menu);
        }
        for (u, w, r) in &out.options {
            house::target(ctx, &format!("share: option {u} {w}"), *r);
        }
        if s.dialog.loaded
            && let Some(r) = out.buttons.get(1)
        {
            house::target(ctx, "share: save", *r);
        }
        starbase_design::typing::consume_escape(ctx);
        let id = s.id.clone();
        match out.event {
            Some(ShareEvent::Close) => self.share = None,
            Some(ShareEvent::Save { people, .. }) => {
                s.dialog.busy = true;
                self.todo.push(Todo::ShareSave(id, people));
            }
            Some(ShareEvent::Retry) => {
                s.dialog.error = None;
                self.todo.push(Todo::ShareLoad(id));
            }
            Some(ShareEvent::CopyLink) | None => {}
        }
    }

    /// The Rename dialog (owner only).
    fn rename_ui(&mut self, ctx: &egui::Context) {
        let Some(name) = &mut self.renaming else { return };
        let (mut close, mut go) = (false, false);
        let ready = !name.trim().is_empty();
        house::dialog(ctx, "notes_rename", 380.0, "Rename notebook", Some(&mut close), |ui| {
            house::label(ui, "Name", "");
            let field = ui.add(house::field(&mut WindowField(name), house::BODY).desired_width(f32::INFINITY));
            house::target(ui.ctx(), "notes:rename-name", field.rect);
            house::gap(ui);
            let button = ui.add_enabled(ready, house::primary("Rename"));
            house::target(ui.ctx(), "notes:rename-go", button.rect);
            go = button.clicked() || (ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        });
        if go && let Some(name) = self.renaming.take() {
            self.todo.push(Todo::Rename(self.id.clone(), name.trim().to_string()));
        } else if close || starbase_design::typing::escape_pressed(ctx) {
            self.renaming = None;
        }
    }

    /// Share, and Rename / Delete in the Notebook menu: greyed with the reason for anyone but the owner (Share also for people who can edit).
    fn notebook_actions(&mut self, ui: &mut Ui) {
        let owner = self.is_owner();
        let can_share = owner || starbase_design::Role::parse(self.role()).is_some_and(|r| r.can_edit());
        let share =
            ui.add_enabled(can_share, house::secondary("Share")).on_disabled_hover_text("Only people who can change this notebook can share it.");
        house::target(ui.ctx(), "notes:share", share.rect);
        if share.clicked() {
            let dialog =
                starbase_design::ui::share_dialog::ShareDialog::new(starbase_design::ui::share_dialog::Kind::Notebook, book::title_of(&self.name));
            self.share = Some(ShareUi { id: self.id.clone(), dialog, share: None, users: None });
            self.todo.push(Todo::ShareLoad(self.id.clone()));
        }
        let menu = ui.add(house::secondary("Notebook"));
        house::target(ui.ctx(), "notes:notebook-menu", menu.rect);
        egui::Popup::menu(&menu).show(|ui| {
            house::menu(ui, 220.0);
            if house::menu_row(ui, Some("edit"), "Rename", "", owner) {
                self.renaming = Some(book::title_of(&self.name).to_string());
                ui.close();
            }
            if house::menu_row(ui, Some("delete"), "Delete notebook", "", owner) {
                self.delete_book();
                ui.close();
            }
            if !owner {
                ui.label(RichText::new("Only the owner can rename or delete this notebook.").size(house::NOTE).color(theme::text_dim()));
            }
        });
    }

    /// "+ New": a note, a checklist or a notebook (side menu, and the title row when narrow).
    fn new_menu(&mut self, button: &egui::Response, can_create: bool) {
        egui::Popup::menu(button).show(|ui| {
            house::menu(ui, 220.0);
            let mut draft = None;
            if house::menu_row(ui, Some("sticky_note_2"), "Note", "", true) {
                draft = Some(false);
            }
            if house::menu_row(ui, Some("check_box"), "Checklist", "", true) {
                draft = Some(true);
            }
            if house::menu_row(ui, Some("notebook"), "Notebook", "", can_create) {
                self.ask_new_book();
                self.drawer = false;
                ui.close();
            }
            if let Some(list) = draft {
                self.view = View::Notes;
                if self.commit_draft() && self.editor.is_none() {
                    let mut e = Editor::boxed();
                    e.set_list(list);
                    self.editor = Some(e);
                }
                self.draft_focus = true;
                self.drawer = false;
                ui.close();
            }
        });
    }

    /// The page's title row (card 125): the notebook's name (or Archive / Bin) and how many notes,
    /// then at the right the Colour filter and the list / grid switch. Narrow: the Menu drawer
    /// button first and "+ New" in the row.
    fn title_row(&mut self, ui: &mut Ui, books: &[BookRow], can_create: bool, narrow: bool) -> Option<Leave> {
        let book = self.book.as_ref()?;
        let (title, count) = match self.view {
            View::Notes => (book::title_of(&self.name).to_string(), self.active_count()),
            View::Archive => ("Archive".to_string(), book.count(State::Archived)),
            View::Bin => ("Bin".to_string(), book.count(State::Binned)),
        };
        let count = if count == 1 { "1 note".to_string() } else { format!("{count} notes") };
        let can_edit = self.can_edit();
        let mut leave = None;
        ui.horizontal(|ui| {
            if narrow {
                let was = self.drawer;
                let mut open = was;
                crate::foldertree::drawer_ui(ui, "notes", &mut open, |ui, _room| {
                    leave = self.side(ui, books, can_create, true);
                });
                // Open = the Menu button's toggle, unless a row inside closed it this frame (`side` clears
                // self.drawer); `open && self.drawer` alone kept a closed drawer closed for ever.
                self.drawer = open && (self.drawer || !was);
            }
            house::page_title_row(ui, "notes", &title, |ui| {
                self.notebook_actions(ui);
                let chosen = if self.list_mode { 0 } else { 1 };
                if let Some(i) = house::icon_pair(ui, "notes:layout", ["view_list", "grid_view"], ["Show as a list", "Show as a wall"], chosen) {
                    self.list_mode = i == 0;
                }
                let colour = self.filter.colour.clone();
                let button = if narrow {
                    house::icon_button(ui, "palette", "Show only notes of one colour", colour.is_some())
                } else {
                    ui.add(house::secondary("Colour").icon(crate::icons::icon("palette"))).on_hover_text("Show only notes of one colour")
                };
                house::target(ui.ctx(), "notes:filter-colour", button.rect);
                egui::Popup::menu(&button).show(|ui| {
                    house::menu(ui, 240.0);
                    ui.add_space(house::S);
                    if let Some(picked) = swatches(ui, colour.as_deref()) {
                        self.filter.colour = picked;
                        ui.close();
                    }
                    ui.add_space(house::S);
                });
                if narrow && can_edit {
                    let new = crate::home::header::pill_button(ui, "notes:title:new", "add", "New");
                    self.new_menu(&new, can_create);
                }
                if self.filter.is_set() {
                    let clear = ui.add(house::link("Clear filters"));
                    house::target(ui.ctx(), "notes:filter-clear", clear.rect);
                    if clear.clicked() {
                        self.filter = book::Filter::default();
                    }
                }
                // Card 148 (2h): narrow, the count has no room in the row (it wrapped under "New"
                // and was clipped), so it goes on its own line under the row.
                if !narrow {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add_space(house::M);
                        let r = ui.label(RichText::new(&count).size(house::NOTE).color(theme::text_dim()));
                        house::target(ui.ctx(), "notes:title:count", r.rect);
                    });
                }
            });
        });
        if narrow {
            let r = ui.label(RichText::new(&count).size(house::NOTE).color(theme::text_dim()));
            house::target(ui.ctx(), "notes:title:count", r.rect);
        }
        ui.add_space(house::S);
        leave
    }

    /// The shared side menu's parts (card 125, as drawn): "+ New", then Notes, Archive and Bin with
    /// counts, a line, "Notebooks" (+ makes one) with the open one outlined, a line, the labels and
    /// "Edit labels". Returns the notebook to open.
    pub(super) fn side(&mut self, ui: &mut Ui, books: &[BookRow], can_create: bool, drawer: bool) -> Option<Leave> {
        let (catalog, counts) = match &self.book {
            Some(book) => (book.labels.clone(), [self.active_count(), book.count(State::Archived), book.count(State::Binned)]),
            None => (Vec::new(), [0; 3]),
        };
        let has_book = self.book.is_some();
        let can_edit = self.can_edit();
        self.side_books = books.to_vec();
        let mut leave = None;
        let mut acted = false;
        let new = ui.add_enabled_ui(can_edit, |ui| house::side_top_button(ui, "notes:menu:new", "add", "New")).inner;
        self.new_menu(&new, can_create);
        ui.add_space(house::S);
        let views =
            [(View::Notes, "notes", "sticky_note_2", "Notes"), (View::Archive, "archive", "archive", "Archive"), (View::Bin, "bin", "delete", "Bin")];
        for ((view, key, icon, name), count) in views.into_iter().zip(counts).filter(|_| has_book) {
            let on = self.view == view && (view != View::Notes || self.filter.label.is_none()) && !self.shelf.bin_open;
            if side_item(ui, &format!("notes:nav:{key}"), icon, name, Some(count), on).clicked() {
                self.view = view;
                self.filter.label = None;
                self.shelf.bin_open = false;
                acted = true;
            }
        }
        if has_book {
            house::side_line(ui);
        }
        let add = if can_create { Some(("add", "notes:new-notebook")) } else { None };
        if house::side_heading(ui, "Notebooks", add).is_some_and(|r| r.clicked()) {
            self.ask_new_book();
            acted = true;
        }
        // A count on every notebook row, as drawn: the server's count of active notes in the file
        // list (no note bodies), the live count for the open one (fresher than the last list).
        for (i, (id, name, listed)) in books.iter().enumerate() {
            let open = *id == self.id && has_book;
            let count = if open { Some(counts[0]) } else { *listed };
            let r = side_item(ui, &format!("notes:notebook:{i}"), "notebook", book::title_of(name), count, false);
            if open {
                house::side_outline(ui, r.rect);
            }
            if r.clicked() && (!open || self.shelf.bin_open) {
                if open && self.deleting.is_some() {
                    self.shelf.bin_open = false; // not opened anew while its delete is out (card 700)
                } else {
                    leave = Some(Leave::Book(id.clone()));
                }
                acted = true;
            }
        }
        let shared: Vec<ShelfRow> = self.shelf.rows.iter().filter(|r| !r.mine()).cloned().collect();
        if !shared.is_empty() {
            house::side_line(ui);
            house::side_heading(ui, "Shared with me", None);
            for (i, r) in shared.iter().enumerate() {
                let title = book::title_of(&r.name);
                let label = if r.reachable() { format!("{title} ({})", r.owner) } else { format!("{title}: can't be reached right now") };
                let row = ui
                    .add_enabled_ui(r.reachable(), |ui| {
                        side_item(ui, &format!("notes:shared:{i}"), "notebook", &label, r.count, r.id == self.id && has_book)
                    })
                    .inner;
                if row.clicked() && (r.id != self.id || self.shelf.bin_open) {
                    leave = Some(Leave::Book(r.id.clone()));
                    acted = true;
                }
            }
        }
        house::side_line(ui);
        if side_item(ui, "notes:nav:notebook-bin", "delete", "Notebook Bin", Some(self.shelf.bin.len()), self.shelf.bin_open).clicked() {
            self.shelf.bin_open = true;
            self.shelf.bin_reach = Reach::Loading;
            self.todo.push(Todo::BinList);
            acted = true;
        }
        if has_book {
            house::side_line(ui);
            house::side_heading(ui, "Labels", None);
        }
        for (i, name) in catalog.iter().enumerate() {
            let on = self.view == View::Notes && self.filter.label.as_ref() == Some(name);
            if side_item(ui, &format!("notes:nav:label:{i}"), "label", name, None, on).clicked() {
                self.view = View::Notes;
                self.filter.label = if on { None } else { Some(name.clone()) };
                acted = true;
            }
        }
        if can_edit && !self.opens_another() && side_item(ui, "notes:edit-labels", "edit", "Edit labels", None, false).clicked() {
            self.labels_ui = Some(super::state::LabelsUi { rows: catalog.iter().map(|l| (l.clone(), l.clone())).collect(), ..Default::default() });
            acted = true;
        }
        if drawer && acted {
            self.drawer = false;
        }
        leave
    }

    /// "Edit labels": add a label, rename one (Enter or click away) or delete one.
    pub(super) fn labels_ui(&mut self, ctx: &egui::Context) {
        let can_edit = self.can_edit();
        let Some(ui_state) = &mut self.labels_ui else { return };
        let Some(book) = &mut self.book else { return };
        let (mut close, mut changed, mut finished) = (false, false, false);
        let now = now();
        let mut rebuild = false;
        let mut why = None;
        // In place of the list, so that the question is the only window (card 700).
        if let Some(name) = ui_state.asks.clone() {
            let line = match book.labelled(&name) {
                1 => "It comes off 1 note. The note stays.".to_string(),
                n => format!("It comes off {n} notes. The notes stay."),
            };
            let answer = house::confirm(ctx, "notes:label-delete", &format!("Delete the label “{name}”?"), &line, "Delete label");
            if answer != starbase_design::ui::Confirm::Open {
                ui_state.asks = None;
            }
            if answer == starbase_design::ui::Confirm::Yes && can_edit && book.delete_label(&name, &now) {
                ui_state.rows = book.labels.iter().map(|l| (l.clone(), l.clone())).collect();
                self.dirty = true;
            }
            return;
        }
        house::dialog(ctx, "notes_labels", 380.0, "Edit labels", Some(&mut close), |ui| {
            let field = ui.add(
                house::field(&mut WindowField(&mut ui_state.new), house::BODY)
                    .id_salt("notes_label_new")
                    .hint_text("Create a label")
                    .desired_width(f32::INFINITY),
            );
            house::target(ui.ctx(), "notes:label-new", field.rect);
            let add = ui.add_enabled(can_edit && !ui_state.new.trim().is_empty(), house::primary("Add label"));
            house::target(ui.ctx(), "notes:label-add", add.rect);
            if add.clicked() || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                if book.add_label(&ui_state.new) {
                    ui_state.new.clear();
                    changed = true;
                    rebuild = true;
                } else if !ui_state.new.trim().is_empty() {
                    why = book::no_room_for_label(&ui_state.new, book.labels.len()).filter(|_| !book.has_label(&ui_state.new)).or(Some(LABEL_THERE));
                }
            }
            house::gap(ui);
            for (i, (name, typed)) in ui_state.rows.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 44.0).max(60.0);
                    let words = ui.add(house::field(&mut WindowField(typed), house::BODY).id_salt(("notes_label_row", &*name)).desired_width(width));
                    words.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, format!("Name of label {name}")));
                    house::target(ui.ctx(), &format!("notes:label-row:{i}"), words.rect);
                    if can_edit && words.lost_focus() && typed.trim() != name.as_str() {
                        if book.rename_label(name, typed, &now) {
                            changed = true;
                        } else {
                            // Blank, too long or taken: back to the name it had.
                            if !typed.trim().is_empty() {
                                why = Some(book::no_room_for_label(typed, 0).unwrap_or(LABEL_THERE));
                            }
                            *typed = name.clone();
                        }
                        rebuild = true;
                    }
                    let cut = ui.add_enabled(can_edit, house::quiet_with(Some("delete"), "", false)).on_hover_text("Delete label");
                    cut.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can_edit, format!("Delete label {name}")));
                    house::target(ui.ctx(), &format!("notes:label-row:{i}:delete"), cut.rect);
                    if cut.clicked() && book.labelled(name) > 0 {
                        ui_state.asks = Some(name.clone());
                    } else if cut.clicked() && book.delete_label(name, &now) {
                        changed = true;
                        rebuild = true;
                    }
                });
            }
            house::gap(ui);
            let done = ui.add(house::primary("Done"));
            house::target(ui.ctx(), "notes:labels-done", done.rect);
            finished = done.clicked();
        });
        close |= finished || starbase_design::typing::escape_pressed(ctx);
        // Typed, and no Enter: only "Done" takes it.
        if finished && can_edit && !ui_state.new.trim().is_empty() && !book.has_label(&ui_state.new) {
            if book.add_label(&ui_state.new) {
                changed = true;
            } else {
                why = book::no_room_for_label(&ui_state.new, book.labels.len());
                close = false;
            }
        }
        if let Some(why) = why {
            self.said = Some(why.into());
        }
        if rebuild {
            ui_state.rows = book.labels.iter().map(|l| (l.clone(), l.clone())).collect();
        }
        if changed {
            self.dirty = true;
        }
        if close {
            self.labels_ui = None;
        }
    }

    /// A note opened from the wall. Closing it any way keeps the changes; "Delete" moves it to the bin.
    pub(super) fn edit_ui(&mut self, ctx: &egui::Context) {
        let can_edit = self.can_edit();
        let Some(editor) = self.editor.as_mut().filter(|e| !e.boxed) else { return };
        let (mut close, mut done, mut delete, mut archive) = (false, false, false, false);
        let mut why = None;
        let catalog = self.book.as_ref().map(|b| b.labels.clone()).unwrap_or_default();
        house::dialog(ctx, "notes_note", 460.0, "Note", Some(&mut close), |ui| {
            ui.add_enabled_ui(can_edit, |ui| {
                editor.keyboard.draws();
                let id = ui.make_persistent_id(("notes_note_title", editor.opening, editor.fields.0));
                let mut words = SavedAsTyped(&mut editor.title);
                let field = house::field(&mut words, house::BODY).hint_text("Title").desired_width(f32::INFINITY);
                let title = editor.keyboard.field(ui, Field::Title, id, field);
                house::target(ui.ctx(), "notes:note-title", title.rect);
                egui::ScrollArea::vertical().id_salt("notes_note_text").max_height(320.0).show(ui, |ui| {
                    if editor.list {
                        why = list_rows(ui, editor);
                    } else {
                        let id = ui.make_persistent_id(("notes_note_text", editor.opening, editor.fields.1));
                        let mut words = SavedAsTyped(&mut editor.text);
                        let field = edit_lines(&mut words).hint_text("Note").desired_rows(8).desired_width(f32::INFINITY);
                        let text = editor.keyboard.field(ui, Field::Text, id, field);
                        house::target(ui.ctx(), "notes:note-text", text.rect.intersect(ui.clip_rect()));
                    }
                });
                house::gap(ui);
                ui.horizontal(|ui| {
                    let list = ui.add(house::quiet_with(Some("check_box"), "Checklist", editor.list));
                    house::target(ui.ctx(), "notes:note-list", list.rect);
                    if list.on_hover_text("Switch between a checklist and plain text: every line is a row").clicked() {
                        why = editor.turn();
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
                why = label_picker(ui, editor, &catalog).or(why);
            });
            house::gap(ui);
            ui.horizontal(|ui| {
                let button = ui.add(house::primary("Done"));
                house::target(ui.ctx(), "notes:note-done", button.rect);
                done = button.clicked();
                if can_edit {
                    let button = ui.add(house::secondary(if editor.archived { "Unarchive" } else { "Archive" }));
                    house::target(ui.ctx(), "notes:note-archive", button.rect);
                    archive = button.clicked();
                    let button = ui.add(house::secondary("Delete"));
                    house::target(ui.ctx(), "notes:note-delete", button.rect);
                    delete = button.clicked();
                }
            });
        });
        if let Some(why) = why {
            self.said = Some(why.into());
        }
        if !(close || done || delete || archive || starbase_design::typing::escape_pressed(ctx)) {
            return;
        }
        let closing = match (delete, archive) {
            (true, _) => Closing::Delete,
            (_, true) => Closing::Archive,
            _ => Closing::Done,
        };
        if !self.close_note(closing) && self.moving.on() {
            self.said = Some(MOVING_KEEPS_OPEN.into());
        }
    }

    /// Closes the open note, or the box, and puts what was typed into the notebook: Done, "Add note", and every way of
    /// leaving (card 545). False if it can't go there now: the note stays open with its text.
    pub(super) fn close_note(&mut self, how: Closing) -> bool {
        let closed = self.closes(how);
        if closed && self.editor.is_none() {
            self.editor = self.box_waits.take();
        }
        closed
    }

    fn closes(&mut self, how: Closing) -> bool {
        let can_edit = self.can_edit();
        let Some(mut editor) = self.editor.take() else { return true };
        let Some(book) = &mut self.book else { return true };
        let typed = self.writable && editor.typed(Some(book));
        if !can_edit {
            if typed {
                self.editor = Some(editor);
            }
            return !typed;
        }
        let now = now();
        let (delete, archive) = (how == Closing::Delete, how == Closing::Archive);
        if let Some(why) = editor.ready(&book.labels, delete) {
            self.said = Some(why.into());
            self.editor = Some(editor);
            return false;
        }
        // A note emptied of all its words goes to the bin as it was, like a deleted one.
        let items = if editor.list { book::tidy(&editor.items) } else { Vec::new() };
        let mut added = false;
        // Undone here a moment ago: the server's answer to the delete shows it in the Bin until the restore is
        // answered. It is the same note still (a refused restore makes its own copy: `keep_typed`).
        let coming_back = self.ops.iter().any(|o| o.what == "restore" && o.note == editor.id);
        if book.get(&editor.id).is_none_or(|n| n.state == State::Binned && !coming_back) {
            // Deleted meanwhile (another tab, another person): what was typed goes on as a new note.
            let empty = editor.title.trim().is_empty() && editor.text.trim().is_empty() && items.is_empty();
            if !typed || empty {
                return true;
            }
            let first = editor.id.is_empty();
            added = editor.goes_on_new(book, self.filter.label.as_ref());
            if !added {
                self.said = Some(FULL.into());
                self.editor = Some(editor);
                return false;
            }
            if !delete && !first {
                self.said = Some(TYPED_IS_NEW.into());
            }
        }
        let emptied = editor.title.trim().is_empty() && editor.text.trim().is_empty() && items.is_empty();
        if emptied && !delete && editor.moved_on(book) {
            // Not with somebody else's words that this dialog never showed.
            self.said = book.get(&editor.id).map(|n| format!("“{}” was also changed somewhere else, so it was not deleted.", called(n)));
            return true;
        }
        let mut copy = None;
        if emptied {
            // Before `queue_op`, which sends the words ahead of the delete if there is something to save.
            self.dirty |= !editor.moved_on(book) && editor.put_back(book);
        } else {
            let Some(laid) = editor.lay_over(book) else {
                self.said = Some(FULL.into());
                self.editor = Some(editor);
                return false;
            };
            copy = laid.copy;
            let mut changed = laid.changed || added;
            if archive {
                for id in [Some(&editor.id), copy.as_ref().map(|c| &c.copy)].into_iter().flatten() {
                    changed |= if editor.archived { book.unarchive(id, &now) } else { book.archive(id, &now) };
                }
            }
            self.dirty |= changed;
            if editor.boxed {
                self.undo = None;
            }
        }
        // Deleted: with what was typed just now, which `queue_op` lets go first.
        if delete || emptied {
            if let Some(c) = &copy
                && book.bin(&c.copy, &now)
            {
                self.queue_op(&c.copy, "bin");
            }
            if self.book.as_mut().is_some_and(|b| b.bin(&editor.id, &now)) {
                self.queue_op(&editor.id, "bin");
                self.dirty = true;
                self.undo = Some(editor.id);
            }
        }
        if let Some(copied) = copy {
            self.tell_later(copied);
        }
        true
    }
}

impl Notes {
    /// Opens the shared New popup for a notebook (card 293 step 6): the wall's "+" › Notebook,
    /// the side list's "+" and the empty list's "New notebook".
    pub(super) fn ask_new_book(&mut self) {
        use starbase_design::ui::new_dialog::{NewKind, NewState};
        self.new_book = Some(NewState::new(NewKind::Notebook, "", "", &super::state::new_id()));
    }

    /// The popup, each frame while it is open. No "Save in" (notebooks have no folder, card 311)
    /// and no templates (James, card 293 Q3+Q6). Create sends one `api/notes` create whose request
    /// is the popup's token; Cancel, ✕ and Esc make nothing.
    pub(super) fn new_book_ui(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::new_dialog::{NewEvent, NewView, clean_stem, new_dialog};
        let Some(mut p) = self.new_book.take() else { return };
        // No clash note: two notebooks may share a name (the server does not number them).
        let view =
            NewView { place_words: "", place_name: "My notebooks", taken: &[], view_only: None, fell_back_from: None, choices: &[], new_tab: false };
        let out = new_dialog(ctx, theme::look(), &mut p, &view, &|n, c| crate::icons::icon_in(n, c));
        for (name, rect) in &out.targets {
            house::target(ctx, name, *rect);
        }
        let mut keep = true;
        for e in out.events {
            match e {
                NewEvent::Create(ask) => self.todo.push(Todo::Create(clean_stem(ask.kind, &ask.name), ask.token)),
                NewEvent::Cancel => keep = false,
                _ => {}
            }
        }
        if keep {
            self.new_book = Some(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::notes::state::{ItemOp, Response, Words};
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    fn binned_notes() -> Notes {
        let mut notes = Notes { writable: true, book: Some(book::Notebook::default()), ..Notes::default() };
        let book = notes.book.as_mut().unwrap();
        for id in ["a", "b"] {
            assert!(book.add(id, id, "words", "t1"));
            assert!(book.bin(id, "t2"));
        }
        notes
    }

    /// Drives `confirm_ui` through its two buttons (by their test-hook names) and answers the
    /// state it left.
    fn answer(sure: Sure, button: &str) -> Notes {
        let mut h = Harness::builder().with_size(egui::vec2(700.0, 500.0)).build_ui_state(|ui, notes: &mut Notes| notes.confirm_ui(ui.ctx()), {
            let mut n = binned_notes();
            n.confirm = Some(sure);
            n
        });
        h.run();
        h.get_by_label(button).click();
        h.run();
        h.run();
        h.into_state()
    }

    /// Card 177 B4: a notebook in a moving folder shows the band under the title row and cannot be
    /// changed (no Take-a-note box, no actions); when the move ends the band goes and editing is back.
    #[test]
    fn a_notebook_in_a_moving_folder_shows_the_band_and_cannot_be_changed() {
        const BAND: &str = "This file is being moved. Changes are paused until the move ends.";
        let mut nb = book::Notebook::default();
        nb.add("a", "Milk", "", "2026-01-01T00:00:00.000Z");
        let mut h = Harness::builder().with_size(egui::vec2(1280.0, 700.0)).build_ui_state(
            |ui, notes: &mut Notes| {
                notes.body(ui, &[], true, false);
            },
            Notes { id: "f1".into(), writable: true, book: Some(nb), ..Notes::default() },
        );
        h.run();
        assert!(h.query_by_label(BAND).is_none(), "no band normally");
        assert!(h.state().can_edit(), "editable normally");
        h.state_mut().moving.set(true);
        h.run_steps(3);
        assert!(h.query_by_label(BAND).is_some(), "the band shows");
        assert!(!h.state().can_edit(), "nothing can be changed");
        h.state_mut().moving.set(false);
        h.run_steps(3);
        assert!(h.query_by_label(BAND).is_none(), "the band goes");
        assert!(h.state().can_edit(), "editing is back");
    }

    #[test]
    fn delete_forever_asks_first_cancel_keeps_the_note_ok_removes_it() {
        let kept = answer(Sure::Forever("a".into()), "Cancel");
        assert!(kept.confirm.is_none() && kept.book.as_ref().unwrap().get("a").is_some() && !kept.dirty, "Cancel keeps it");
        let gone = answer(Sure::Forever("a".into()), "Delete forever");
        assert!(gone.confirm.is_none() && gone.book.as_ref().unwrap().get("a").is_none() && gone.dirty, "OK removes it");
        assert!(gone.book.as_ref().unwrap().get("b").is_some(), "only that note");
    }

    #[test]
    fn empty_bin_asks_first() {
        assert_eq!(answer(Sure::EmptyBin(vec!["a".into(), "b".into()]), "Cancel").book.unwrap().count(State::Binned), 2);
        assert_eq!(answer(Sure::EmptyBin(vec!["a".into(), "b".into()]), "Empty bin").book.unwrap().count(State::Binned), 0);
    }

    #[test]
    fn card125_side_menu_lists_views_notebooks_and_labels_and_opens_another_notebook() {
        let mut nb = book::Notebook::default();
        nb.add("a", "Milk", "", "2026-01-01T00:00:00.000Z");
        nb.add("b", "Bread", "", "2026-01-01T00:00:00.000Z");
        nb.add_label("House");
        let books = vec![("f1".to_string(), "Home.notes".to_string(), Some(9)), ("f2".to_string(), "Garden.notes".to_string(), Some(4))];
        let mut h = Harness::builder().with_size(egui::vec2(300.0, 700.0)).build_ui_state(
            |ui, (notes, books, out): &mut (Notes, Vec<BookRow>, Option<Leave>)| {
                if let Some(l) = notes.side(ui, books, true, false) {
                    *out = Some(l);
                }
            },
            (Notes { id: "f1".into(), writable: true, book: Some(nb), ..Notes::default() }, books, None),
        );
        h.run();
        for word in ["New", "Notes", "Archive", "Bin", "New Notebooks", "Home", "Garden", "House", "Edit labels"] {
            assert!(h.query_all_by_label(word).next().is_some(), "{word} is in the side menu");
        }
        assert_eq!(h.state().0.side_books.len(), 2, "both notebooks listed");
        h.get_by_label("Garden").click();
        h.run();
        assert!(matches!(&h.state().2, Some(Leave::Book(id)) if id == "f2"), "a click opens the other notebook");
        h.get_by_label("Archive").click();
        h.run();
        assert!(h.state().0.view == View::Archive);
    }

    #[test]
    fn an_empty_bin_and_an_empty_wall_use_the_shared_empty_page() {
        for (view, title) in [(View::Bin, "The bin is empty"), (View::Archive, "Nothing is archived"), (View::Notes, "No notes yet")] {
            let mut h = Harness::builder().with_size(egui::vec2(700.0, 500.0)).build_ui_state(
                |ui, notes: &mut Notes| notes.wall(ui, true),
                Notes { writable: true, book: Some(book::Notebook::default()), view, ..Notes::default() },
            );
            h.run();
            h.get_by_label(title);
        }
    }

    // ---- Card 311 slice C: the app on api/notes (the screens, through the real state) ----

    fn row(id: &str, name: &str, role: &str, owner: &str) -> serde_json::Value {
        serde_json::json!({ "id": id, "name": name, "role": role, "owner": owner, "state": "ok", "notes": 2 })
    }

    fn listed(rows: Vec<serde_json::Value>) -> Notes {
        let mut n = Notes::default();
        n.reply("list", 200, &serde_json::json!({ "state": "ok", "rows": rows }));
        n
    }

    fn body_of(n: Notes) -> Harness<'static, Notes> {
        body_in(n, 600.0)
    }

    /// The same, in a window tall enough for a note card's buttons: the side list is drawn above the body in
    /// this harness, so in 600 px the card's Restore / Move to bin sit off screen and a click never reaches them.
    fn body_in(n: Notes, height: f32) -> Harness<'static, Notes> {
        let mut h = Harness::builder().with_size(egui::vec2(900.0, height)).build_ui_state(
            |ui, n: &mut Notes| {
                let books = n.shelf.mine();
                n.side(ui, &books, true, false);
                n.body(ui, &books, true, false);
            },
            n,
        );
        h.run();
        h
    }

    /// The list: my notebooks and the "Shared with me" group (owner named), and the Notes Bin entry.
    #[test]
    fn card311_the_list_shows_mine_and_shared_with_me() {
        let mut n = listed(vec![row("a1", "Work", "owner", ""), row("b2", "Plans", "view", "Bob")]);
        n.id = "a1".into();
        n.book = Some(book::Notebook::default());
        n.writable = true;
        let h = body_of(n);
        h.get_by_label("Work");
        h.get_by_label("Plans (Bob)");
        h.get_by_label("Notebook Bin");
    }

    /// The list plus the New popup, as the app draws them (app.rs is browser-only).
    fn with_popup(n: Notes) -> Harness<'static, Notes> {
        let mut h = Harness::builder().with_size(egui::vec2(900.0, 600.0)).build_ui_state(
            |ui, n: &mut Notes| {
                let books = n.shelf.mine();
                n.side(ui, &books, true, false);
                n.body(ui, &books, true, false);
                n.new_book_ui(ui.ctx());
            },
            n,
        );
        h.run();
        h
    }

    fn created(h: &Harness<'static, Notes>) -> Vec<(String, String)> {
        h.state().todo.iter().filter_map(|t| if let Todo::Create(n, r) = t { Some((n.clone(), r.clone())) } else { None }).collect()
    }

    /// Card 293 S6 (fail-first: the old dialog had no Cancel and no token): "New notebook" opens
    /// the shared popup (no Save in, no templates); Create sends one create carrying the popup's
    /// token even when pressed twice, and the made notebook closes it.
    #[test]
    fn s6_new_notebook_uses_the_shared_popup_and_creates_once() {
        let mut h = with_popup(listed(vec![]));
        h.get_by_label("New notebook").click();
        h.run_steps(3);
        let token = h.state().new_book.as_ref().map(|p| p.token.clone()).expect("the popup is open");
        assert_eq!(h.get_all_by_label("New notebook").count(), 2, "the popup's title beside the empty list's button");
        assert!(h.query_by_label("Save in").is_none() && h.query_by_label("Start from").is_none(), "Name only (card 311, Q3+Q6)");
        h.get_by_label("Create").click();
        h.run_steps(3);
        h.get_by_label("Create").click();
        h.run_steps(3);
        assert_eq!(created(&h), vec![("Untitled notebook".to_string(), token)], "one create, the popup's token");
        h.state_mut().todo.clear();
        h.state_mut().reply("create", 201, &serde_json::json!({ "id": "nb1" }));
        h.run_steps(3);
        assert!(h.state().new_book.is_none(), "made: the popup is gone");
        assert_eq!(h.state().want.as_deref(), Some("nb1"), "and the new notebook opens");
    }

    /// Card 293 S6, test 17 for notebooks: Cancel makes nothing; a refused create keeps the popup
    /// with the reason, and Create again sends the same token.
    #[test]
    fn s6_notebook_cancel_makes_nothing_and_a_failure_keeps_the_token() {
        let mut h = with_popup(listed(vec![]));
        h.get_by_label("New notebook").click();
        h.run_steps(3);
        h.get_by_label("Cancel").click();
        h.run_steps(3);
        assert!(h.state().new_book.is_none() && created(&h).is_empty(), "nothing made");
        h.get_by_label("New notebook").click();
        h.run_steps(3);
        h.get_by_label("Create").click();
        h.run_steps(3);
        let first = created(&h);
        h.state_mut().todo.clear();
        h.state_mut().reply("create", 403, &serde_json::json!({ "error": "Not allowed." }));
        h.run_steps(3);
        assert!(h.state().new_book.is_some(), "kept open");
        h.get_by_label("Not allowed.");
        h.get_by_label("Create").click();
        h.run_steps(3);
        assert_eq!(created(&h), first, "the retry reuses the token");
    }

    /// The empty state: a really empty list says so and offers a new notebook; nothing is made on its own.
    #[test]
    fn card311_an_empty_list_offers_a_new_notebook_and_makes_none() {
        let mut h = body_of(listed(vec![]));
        h.get_by_label("No notebooks yet");
        assert!(h.state().todo.is_empty(), "no notebook is made over an empty answer");
        h.get_by_label("New notebook").click();
        h.run_steps(3);
        assert!(h.state().new_book.is_some());
    }

    /// Can't be reached: never "no notebooks", nothing made, and "Try again" asks again.
    /// Notes opened by an address that names `id`, once the list has come.
    fn named(id: &str, rows: Vec<serde_json::Value>) -> Notes {
        let mut n = Notes { last_used: Some("nb1".into()), ..Notes::default() };
        n.look_for(id);
        assert_eq!(std::mem::take(&mut n.todo), [Todo::List]);
        n.reply("list", 200, &serde_json::json!({ "state": "ok", "rows": rows }));
        n
    }

    #[test]
    fn card647_an_address_never_opens_another_notebook_in_silence() {
        let mine = || vec![row("nb1", "Mine", "owner", "me")];
        let n = named("nb1", mine());
        assert!(n.todo.contains(&Todo::Open("nb1".into())), "control: the one it names opens");
        let mut h = body_of(named("gone", mine()));
        assert!(!h.state().todo.iter().any(|t| matches!(t, Todo::Open(_))), "no other one opens");
        assert!(h.query_by_label("This notebook isn't open").is_some());
        assert!(h.query_by_label_contains("may have been deleted").is_some());
        h.get_by_label("Open Notes").click();
        h.run_steps(3); // it asks again, and a sign turns meanwhile
        h.state_mut().reply("list", 200, &serde_json::json!({ "state": "ok", "rows": mine() }));
        assert!(h.state().todo.contains(&Todo::Open("nb1".into())), "asked for, so the one used last");
    }

    #[test]
    fn card647_a_notebook_that_cannot_be_read_now_is_not_called_gone() {
        let mut r = row("nb2", "Away", "owner", "me");
        r["state"] = "unavailable".into();
        let mut h = body_of(named("nb2", vec![row("nb1", "Mine", "owner", "me"), r]));
        assert!(h.query_by_label_contains("deleted").is_none());
        h.get_by_label("Try again").click();
        h.run_steps(3); // it asks again, and a sign turns meanwhile
        assert_eq!(h.state().want.as_deref(), Some("nb2"), "the same one again");
        h.state_mut().reply("list", 200, &serde_json::json!({ "state": "ok", "rows": [row("nb2", "Back", "owner", "me")] }));
        assert!(h.state().todo.contains(&Todo::Open("nb2".into())));
    }

    #[test]
    fn card647_a_server_that_is_away_says_nothing_about_the_notebook() {
        let mut n = Notes::default();
        n.look_for("nb2");
        n.reply("list", 0, &serde_json::Value::Null);
        let mut h = body_of(n);
        assert!(h.query_by_label("This notebook isn't open").is_none());
        assert!(h.query_by_label("Notes can't be reached right now").is_some());
        // Once it answers, the one the address names opens after all.
        h.state_mut().reply(
            "list",
            200,
            &serde_json::json!({ "state": "ok", "rows": [row("nb1", "Mine", "owner", "me"), row("nb2", "Named", "owner", "me")] }),
        );
        assert!(h.state().todo.contains(&Todo::Open("nb2".into())));
    }

    /// The list still had it, and the server says that it isn't there.
    #[test]
    fn card647_a_notebook_deleted_since_the_list_came_says_so() {
        let mut n = listed(vec![row("nb1", "Mine", "owner", "me"), row("nb2", "Gone", "owner", "me")]);
        n.id = "nb2".into();
        n.take_answers(vec![("nb2".into(), Response::NotHere("not yours".into()))]);
        assert!(body_of(n).query_by_label("This notebook isn't open").is_some());
        // Deleted while it is open: what is on the page stays, and the refusal is said.
        let mut n = listed(vec![row("nb1", "Mine", "owner", "me")]);
        n.id = "nb1".into();
        n.book = Some(book::Notebook::default());
        n.take_answers(vec![("nb1".into(), Response::NotHere("not yours".into()))]);
        assert_eq!((n.not_here.is_none(), n.error.as_deref()), (true, Some("not yours")));
    }

    /// Back or Forward to a notebook that is gone: the list, the Bin and an Undo stay.
    #[test]
    fn card647_looking_for_another_notebook_keeps_what_is_known_of_all() {
        let mut open = listed(vec![row("nb1", "Mine", "owner", "me")]);
        open.id = "nb1".into();
        open.book_undo = Some("key".into());
        let next = open.find_named("gone");
        assert!(next.id.is_empty() && next.book.is_none());
        assert_eq!((next.shelf.rows.len(), next.book_undo.as_deref()), (1, Some("key")));
        assert_eq!((next.want.as_deref(), next.named), (Some("gone"), true));
    }

    #[test]
    fn card311_an_unreachable_list_says_so_and_never_creates() {
        for (status, v) in [
            (503, serde_json::json!({ "state": "unavailable" })),
            (0, serde_json::Value::Null),
            (200, serde_json::json!({ "state": "unavailable", "rows": [] })),
        ] {
            let mut n = Notes::default();
            n.reply("list", status, &v);
            let mut h = body_of(n);
            h.get_by_label("Notes can't be reached right now");
            assert!(h.query_by_label("No notebooks yet").is_none(), "{status}");
            assert!(h.state().todo.is_empty() && h.state().new_book.is_none());
            h.get_by_label("Try again").click();
            h.run_steps(3);
            assert_eq!(h.state().todo, vec![Todo::List], "{status}");
        }
        // A shared notebook the server could not read is "can't be reached", not empty or gone.
        let mut n =
            listed(vec![serde_json::json!({ "id": "x", "name": "A shared notebook", "role": "view", "owner": "Bob", "state": "unavailable" })]);
        n.shelf.rows[0].state = "unavailable".into();
        body_of(n).get_by_label("A shared notebook: can't be reached right now");
    }

    /// The Notes Bin: rows with days left, Restore and Delete forever (confirmed), Empty Notes Bin.
    #[test]
    fn card311_the_bin_lists_deleted_notebooks_and_restores_one() {
        let mut n = listed(vec![row("a1", "Work", "owner", "")]);
        n.shelf.bin_open = true;
        n.reply("bin", 200, &serde_json::json!({ "state": "ok", "items": [{ "key": "k1", "name": "Old plans", "days_left": 12 }, { "key": "k2", "name": "Recipes", "days_left": 2 }] }));
        let mut h = body_of(n);
        assert!(h.get_all_by_label("Notebook Bin").count() >= 1);
        h.get_by_label("Items are deleted after 30 days.");
        h.get_by_label("Old plans");
        h.get_by_label("12 days left");
        h.get_by_label("2 days left");
        h.get_by_label("Empty Notes Bin");
        h.get_all_by_label("Delete forever").next().unwrap().click();
        h.run();
        assert_eq!(h.state().confirm, Some(Sure::BookForever("k1".into())));
        h.state_mut().confirm = None;
        h.get_all_by_label("Restore").next().unwrap().click();
        h.run();
        assert_eq!(h.state().todo, vec![Todo::Restore("k1".into())]);
        // Unreachable Bin is "can't be reached", not "empty".
        let mut n = listed(vec![]);
        n.shelf.bin_open = true;
        n.reply("bin", 503, &serde_json::json!({ "state": "unavailable" }));
        let h = body_of(n);
        h.get_by_label("Notes can't be reached right now");
        assert!(h.query_by_label("The Notes Bin is empty").is_none());
    }

    /// Review 1: Empty Notes Bin names the keys that were shown (the server refuses a bare DELETE with 400).
    #[test]
    fn card311_empty_notes_bin_names_the_shown_keys() {
        let mut n = listed(vec![row("a1", "Work", "owner", "")]);
        n.shelf.bin_open = true;
        n.reply("bin", 200, &serde_json::json!({ "state": "ok", "items": [{ "key": "k1", "name": "Old", "days_left": 12 }, { "key": "k2", "name": "Recipes", "days_left": 2 }] }));
        let mut h = body_of(n);
        h.get_by_label("Empty Notes Bin").click();
        h.run();
        assert_eq!(h.state().confirm, Some(Sure::EmptyBooks(vec!["k1".into(), "k2".into()])));
        h.get_all_by_label("Empty Notes Bin").last().unwrap().click();
        h.run();
        let todo = h.state().todo.clone();
        assert_eq!(todo, vec![Todo::EmptyBin(vec!["k1".into(), "k2".into()])]);
        assert_eq!(crate::home::notes::state::empty_bin_url(&["k1".into(), "k2".into()]), "api/notes/bin?ids=k1,k2");
    }

    /// Review 2 (round 2: through the same drain the browser runs): a list/Bin/share answer is not the answer to a save in flight.
    #[test]
    fn card311_a_list_answer_does_not_end_a_save_in_flight() {
        use crate::home::notes::state::Response;
        let mut n = listed(vec![row("a1", "Work", "owner", "")]);
        n.id = "a1".into();
        n.pending = true;
        n.dirty = true;
        let answers = vec![
            ("a1".to_string(), Response::Reply("list", 200, serde_json::json!({ "state": "ok", "rows": [row("a1", "Work", "owner", "")] }))),
            ("a1".to_string(), Response::Reply("bin", 200, serde_json::json!({ "state": "ok", "items": [] }))),
            ("a1".to_string(), Response::Reply("share", 200, serde_json::json!({}))),
        ];
        n.take_answers(answers);
        assert!(n.pending, "only the save's own answer clears pending");
        assert!(n.dirty);
        // Another notebook's save answer is dropped too.
        n.take_answers(vec![("zz".to_string(), Response::Saved("v9".into()))]);
        assert!(n.pending && n.dirty);
        // The matching save answer ends it.
        n.take_answers(vec![("a1".to_string(), Response::Saved("v2".into()))]);
        assert!(!n.pending && !n.dirty);
        assert_eq!(n.version, "v2");
    }

    /// Card 311 D (silent loss): a change made while a save is in flight is not marked saved by that save's answer.
    #[test]
    fn card311d_a_second_change_during_a_save_is_sent_next() {
        use crate::home::notes::state::Response;
        let mut n = Notes { writable: true, id: "a1".into(), book: Some(book::Notebook::default()), ..Notes::default() };
        n.book.as_mut().unwrap().add("n1", "First", "one", "2026-01-01T00:00:00Z");
        n.dirty = true;
        let first = n.begin_save().expect("bytes to send");
        n.pending = true;
        // A second change while the first save is still in flight.
        n.book.as_mut().unwrap().add("n2", "Second", "two", "2026-01-01T00:00:01Z");
        n.dirty = true;
        n.take_answers(vec![("a1".to_string(), Response::Saved("v2".into()))]);
        assert!(!n.pending && n.dirty, "the first save's answer must not mark the second change saved");
        assert_eq!(n.version, "v2");
        // The next tick (dirty and not pending) sends the whole notebook, second change included.
        let second = n.begin_save().expect("bytes to send");
        assert_ne!(first, second);
        assert!(String::from_utf8_lossy(&second).contains("Second"));
        n.pending = true;
        n.take_answers(vec![("a1".to_string(), Response::Saved("v3".into()))]);
        assert!(!n.pending && !n.dirty, "nothing changed since the second save: now saved");
    }

    /// Card 311 D: a change that is typed and undone while saving leaves nothing to send; a failed save keeps it dirty.
    #[test]
    fn card311d_unchanged_during_a_save_is_clean_and_a_failed_save_stays_dirty() {
        use crate::home::notes::state::Response;
        let mut n = Notes { writable: true, id: "a1".into(), book: Some(book::Notebook::default()), ..Notes::default() };
        n.dirty = true;
        n.begin_save();
        n.pending = true;
        n.take_answers(vec![("a1".to_string(), Response::Saved("v2".into()))]);
        assert!(!n.dirty, "nothing changed while saving");
        n.dirty = true;
        n.begin_save();
        n.pending = true;
        n.take_answers(vec![("a1".to_string(), Response::Failed("no".into()))]);
        assert!(n.dirty && !n.pending && n.error.is_some() && n.sent.is_none());
    }

    /// Card 311 D (the delete path): deleting the open notebook drops its unsaved state; a late save answer cannot revive it.
    #[test]
    fn card311d_deleting_the_notebook_drops_a_save_in_flight() {
        use crate::home::notes::state::Response;
        let mut n = Notes { writable: true, id: "a1".into(), book: Some(book::Notebook::default()), ..Notes::default() };
        n.dirty = true;
        n.begin_save();
        n.pending = true;
        n.reply("delete", 200, &serde_json::json!({ "ok": true, "bin": "k9" }));
        assert!(!n.dirty && n.book.is_none() && n.sent.is_none());
        n.take_answers(vec![("a1".to_string(), Response::Saved("v2".into()))]);
        assert!(!n.dirty, "a late answer for the deleted notebook is dropped");
    }

    /// Review round 2 (10): no "Empty Notes Bin" while the Bin can't be reached (the rows are an old list).
    #[test]
    fn card311_empty_notes_bin_is_hidden_when_the_bin_cannot_be_reached() {
        let mut n = listed(vec![row("a1", "Work", "owner", "")]);
        n.shelf.bin_open = true;
        n.reply("bin", 200, &serde_json::json!({ "state": "ok", "items": [{ "key": "k1", "name": "Old", "days_left": 12 }] }));
        n.reply("bin", 503, &serde_json::json!({ "state": "unavailable" }));
        let h = body_of(n);
        h.get_by_label("Notes can't be reached right now");
        assert!(h.query_by_label("Empty Notes Bin").is_none());
    }

    /// Review round 2 (11): Delete forever / Empty send the ticket of the binning that was shown, not just the key.
    #[test]
    fn card311_bin_deletes_send_the_ticket_of_the_binning_shown() {
        let mut n = listed(vec![row("a1", "Work", "owner", "")]);
        n.shelf.bin_open = true;
        n.reply("bin", 200, &serde_json::json!({ "state": "ok", "items": [{ "key": "k1", "ticket": "k1.b1", "name": "Old", "days_left": 12 }] }));
        let mut h = body_of(n);
        h.get_by_label("Delete forever").click();
        h.run();
        assert_eq!(h.state().confirm, Some(Sure::BookForever("k1.b1".into())));
        h.state_mut().confirm = None;
        h.get_by_label("Empty Notes Bin").click();
        h.run();
        assert_eq!(h.state().confirm, Some(Sure::EmptyBooks(vec!["k1.b1".into()])));
    }

    /// Review 3: the notebook the list chose (after create, restore, Undo) waits for unsaved edits like any other leave.
    #[test]
    fn card311_the_next_notebook_waits_for_unsaved_edits() {
        let mut n = listed(vec![row("b2", "Home", "owner", "")]);
        n.pending_open = n.shelf.row("b2").cloned();
        n.dirty = true;
        assert!(n.take_open().is_none(), "typed and not saved yet");
        n.dirty = false;
        n.pending = true;
        assert!(n.take_open().is_none(), "a save is in flight");
        n.pending = false;
        assert_eq!(n.take_open().map(|r| r.id), Some("b2".to_string()));
        n.pending_open = n.shelf.row("b2").cloned();
        n.dirty = true;
        n.error = Some("could not save".into());
        assert!(n.take_open().is_none());
        n.dirty = false;
        assert!(n.take_open().is_none(), "dropped once the save failed");
    }

    /// Shared with me as Can view: no edit, rename, delete or share.
    #[test]
    fn card311_a_notebook_shared_as_can_view_cannot_be_changed() {
        let mut n = listed(vec![row("b2", "Plans", "view", "Bob")]);
        n.id = "b2".into();
        n.book = Some(book::Notebook::default());
        n.writable = false;
        let mut h = body_of(n);
        h.get_by_label("View only: you can read this notebook but not change it.");
        assert!(h.get_by_label("Share").accesskit_node().is_disabled(), "Share greyed");
        assert!(h.query_by_label("Take a note…").is_none(), "no box to add notes");
        h.get_by_label("Notebook").click();
        h.run();
        assert!(h.get_by_label("Rename").accesskit_node().is_disabled());
        assert!(h.get_by_label("Delete notebook").accesskit_node().is_disabled());
        assert!(h.state().todo.is_empty() && h.state().renaming.is_none() && h.state().share.is_none());
    }

    /// The owner deletes a notebook: it goes to the Notes Bin with "Undo", and Undo asks for the restore.
    #[test]
    fn card311_undo_after_deleting_a_notebook_restores_it() {
        let mut n = listed(vec![row("a1", "Work", "owner", "")]);
        n.id = "a1".into();
        n.book = Some(book::Notebook::default());
        n.writable = true;
        let mut h = body_of(n);
        h.get_by_label("Notebook").click();
        h.run();
        h.get_by_label("Delete notebook").click();
        h.run_steps(3); // "Deleting the notebook…" turns until the answer
        assert_eq!(h.state().todo, vec![Todo::Delete("a1".into())]);
        h.state_mut().todo.clear();
        h.state_mut().reply("delete", 200, &serde_json::json!({ "ok": true, "bin": "k9" }));
        h.run_steps(3);

        assert!(h.state().book.is_none(), "the deleted notebook is closed");
        assert!(h.state().todo.contains(&Todo::BinList), "the Bin is asked for again after a delete: {:?}", h.state().todo);
        h.get_by_label("Notebook moved to the Notes Bin.");
        h.get_by_label("Undo").click();
        h.run_steps(3);
        assert!(h.state().todo.contains(&Todo::Restore("k9".into())), "{:?}", h.state().todo);
    }

    /// Delete a notebook while another is left: the list answer opens the other one (a new screen,
    /// as `app.rs` swaps it), and the Bin answer comes before or after that. Either way the Undo bar
    /// shows, the Bin counts the deleted one and Undo asks for its restore (the browser run of
    /// 4aed0103 found Bin 0 and no Undo).
    #[test]
    fn card311_delete_keeps_undo_and_bin_across_the_next_notebook_opening() {
        for bin_first in [false, true] {
            let rows = || vec![row("a1", "Work", "owner", ""), row("b2", "Home", "owner", "")];
            let mut n = listed(rows());
            n.id = "a1".into();
            n.book = Some(book::Notebook::default());
            n.writable = true;
            let mut h = body_of(n);
            h.get_by_label("Notebook").click();
            h.run();
            h.get_by_label("Delete notebook").click();
            h.run_steps(3); // "Deleting the notebook…" turns until the answer
            assert_eq!(h.state().todo, vec![Todo::Delete("a1".into())]);
            h.state_mut().todo.clear();
            // The calls in flight hold this inbox; each answer is tagged with the notebook open when asked.
            let wire = h.state().inbox.clone();
            let answer = |what: &'static str, v: serde_json::Value| (String::from("a1"), Response::Reply(what, 200, v));
            wire.borrow_mut().push_back(answer("delete", serde_json::json!({ "ok": true, "bin": "k9" })));
            let drain = |n: &mut Notes| {
                let answers: Vec<_> = n.inbox.borrow_mut().drain(..).collect();
                for (from, r) in answers {
                    if let Response::Reply(what, status, v) = r {
                        n.reply_from(&from, what, status, &v);
                    }
                }
            };
            drain(h.state_mut());
            h.run_steps(2);
            assert_eq!(h.state().todo, vec![Todo::List, Todo::BinList]);
            h.state_mut().todo.clear();
            let list = answer("list", serde_json::json!({ "state": "ok", "rows": [row("b2", "Home", "owner", "")] }));
            let bin = || answer("bin", serde_json::json!({ "state": "ok", "items": [{ "key": "k9", "name": "Work", "days_left": 30 }] }));
            if bin_first {
                wire.borrow_mut().push_back(bin());
            }
            wire.borrow_mut().push_back(list);
            drain(h.state_mut());
            assert_eq!(h.state().todo, vec![Todo::Open("b2".into())], "the list opens the notebook left");
            // app.rs: the Open becomes a new screen for that notebook.
            let next = {
                let n = h.state_mut();
                n.todo.clear();
                let r = n.shelf.row("b2").cloned().expect("b2 listed");
                n.next_book(&r)
            };
            *h.state_mut() = next;
            if !bin_first {
                wire.borrow_mut().push_back(bin());
            }
            drain(h.state_mut());
            h.run_steps(3);
            assert_eq!(h.state().shelf.bin.len(), 1, "bin_first={bin_first}: the Bin counts the deleted notebook");
            h.get_by_label("Notebook moved to the Notes Bin.");
            // A toast in between covers the Undo; it comes back once the toast has gone.
            house::toast(&h.ctx, "Sharing saved");
            h.run_steps(2);
            assert!(h.state().book_undo.is_some(), "bin_first={bin_first}: another message does not end the Undo");
            starbase_design::ui::message_bar::clear(&h.ctx, "app");
            h.run_steps(2);
            h.get_by_label("Notebook moved to the Notes Bin.");
            h.get_by_label("Undo").click();
            h.run_steps(3);
            assert!(h.state().todo.contains(&Todo::Restore("k9".into())), "bin_first={bin_first}: {:?}", h.state().todo);
        }
    }

    /// A made (or restored) notebook is opened once the refreshed list has its row (the first browser run found it stayed on the old one).
    #[test]
    fn card311_a_new_notebook_opens_once_the_list_has_it() {
        let mut n = listed(vec![row("a1", "Work", "owner", "")]);
        n.reply("create", 201, &serde_json::json!({ "id": "b2" }));
        assert_eq!(n.todo, vec![Todo::List], "one call at a time: the browser keeps one answer");
        n.todo.clear();
        n.reply("list", 200, &serde_json::json!({ "state": "ok", "rows": [row("a1", "Work", "owner", ""), row("b2", "Fresh", "owner", "")] }));
        assert_eq!(n.todo, vec![Todo::Open("b2".into()), Todo::BinList]);
    }

    /// Share opens the shared window for the owner (named people only: the notebook kind has no link).
    #[test]
    fn card311_share_opens_the_shared_dialog_for_the_owner() {
        let mut n = listed(vec![row("a1", "Work", "owner", "")]);
        n.id = "a1".into();
        n.book = Some(book::Notebook::default());
        n.writable = true;
        let mut h = body_of(n);
        h.get_by_label("Share").click();
        h.run();
        assert_eq!(h.state().todo, vec![Todo::ShareLoad("a1".into())]);
        assert!(h.state().share.is_some());
        assert!(!starbase_design::ui::share_dialog::Kind::Notebook.general(), "no General access, no link");
    }

    // ---- Card 148 step 2d: the Notes UI uses the server's item ops ----

    /// Notebook "f1" (role `role`) open with note "a" in the Bin (deleted from the Archive) and "b" archived.
    fn bin_book(role: &str) -> Notes {
        let mut n = listed(vec![row("f1", "Work", role, "")]);
        n.id = "f1".into();
        n.version = "v1".into();
        n.writable = starbase_design::Role::parse(role).is_some_and(|r| r.can_edit());
        let mut b = book::Notebook::default();
        assert!(b.add("a", "Milk", "words", "t1") && b.add("b", "Eggs", "words", "t1"));
        assert!(b.archive("a", "t1") && b.bin("a", "t2") && b.archive("b", "t2"));
        let a = b.notes.iter_mut().find(|x| x.id == "a").unwrap();
        a.extra.insert("from_state".into(), serde_json::json!("archived"));
        a.extra.insert("binned".into(), serde_json::json!("2026-12-01T00:00:00Z"));
        n.book = Some(b);
        n
    }

    /// Done when (2h): the Notes Bin says notes go for good after 30 days and each note shows its days left,
    /// in the Kanban Bin's words.
    #[test]
    fn card148_2h_notes_bin_says_thirty_days_and_shows_days_left() {
        let mut n = bin_book("owner");
        n.view = View::Bin;
        let today = crate::datepicker::today_serial();
        let (y, m, d) = starbase_design::days::ymd(today - 10);
        n.book
            .as_mut()
            .unwrap()
            .notes
            .iter_mut()
            .find(|x| x.id == "a")
            .unwrap()
            .extra
            .insert("binned".into(), serde_json::json!(format!("{y:04}-{m:02}-{d:02}T00:00:00Z")));
        let h = body_in(n, 1400.0);
        h.get_by_label("Notes in the bin are deleted for good after 30 days.");
        h.get_by_label("20 days left");
        assert!(h.query_by_label("Notes in the bin stay here until you empty it.").is_none());
    }

    /// Done when (2h): at 640 px the Notes Bin's note count is not clipped under New.
    #[test]
    fn card148_2h_notes_bin_header_count_is_not_clipped_at_640() {
        let mut n = bin_book("owner");
        n.view = View::Bin;
        let h = body_in(n, 640.0);
        let count = h.get_by_label("1 note");
        let all = h.get_by_label("New");
        assert!(
            count.rect().min.y >= all.rect().max.y - 1.0 || count.rect().max.x <= all.rect().min.x,
            "count {:?} vs New {:?}",
            count.rect(),
            all.rect()
        );
        assert!(count.rect().max.x <= 640.0 && count.rect().min.x >= 0.0, "count inside the window: {:?}", count.rect());
    }

    fn item_answer(n: &mut Notes, status: u16, v: serde_json::Value) {
        n.take_answers(vec![("f1".into(), Response::Reply("item", status, v))]);
    }

    /// Done when: Restore in the Bin is the server's `restore` item op (not a save), the note goes back to
    /// the Archive it came from, and the app takes the op's new version only if the op started from its own.
    #[test]
    fn card148_restore_is_an_item_op_and_goes_back_to_the_archive() {
        let mut n = bin_book("owner");
        n.view = View::Bin;
        let mut h = body_in(n, 1400.0);
        h.get_by_label("Restore").click();
        h.run();
        let mut n = h.into_state();
        assert_eq!(n.ops, vec![ItemOp { note: "a".into(), what: "restore", binned: Some("2026-12-01T00:00:00Z".into()), words: Words::Saved }]);
        assert_eq!(n.book.as_ref().unwrap().get("a").unwrap().state, State::Archived, "back where it came from, at once");
        n.pending = true;
        assert_eq!(n.next_op(), None, "never while a save is in flight");
        n.pending = false;
        assert_eq!(n.next_op(), Some(ItemOp { note: "a".into(), what: "restore", binned: Some("2026-12-01T00:00:00Z".into()), words: Words::Saved }));
        assert_eq!(n.next_op(), None, "one at a time");
        item_answer(&mut n, 200, serde_json::json!({ "ok": true, "was": "v1", "etag": "v2", "note": { "id": "a", "state": "archived" } }));
        assert!(n.ops.is_empty() && !n.op_out && n.version == "v2", "the op's version is taken: {}", n.version);
        let a = n.book.as_ref().unwrap().get("a").unwrap();
        assert!(a.state == State::Archived && !a.extra.contains_key("from_state") && !a.extra.contains_key("binned"), "{a:?}");
        // Someone saved meanwhile: the op's version is not taken, so the next save still gets "reload".
        n.dirty = false;
        n.queue_op("b", "bin");
        assert!(n.next_op().is_some());
        item_answer(
            &mut n,
            200,
            serde_json::json!({ "ok": true, "was": "v9", "etag": "v10", "note": { "id": "b", "state": "binned", "from_state": "archived" } }),
        );
        assert_eq!(n.version, "v2");
        let b = n.book.as_ref().unwrap().get("b").unwrap();
        assert!(b.state == State::Binned && b.extra["from_state"] == "archived", "the server's Bin fields: {b:?}");
    }

    /// Done when: "Move to bin" is the `bin` item op; Delete forever and Empty bin are `forget` ops (owner only).
    #[test]
    fn card148_delete_and_delete_forever_are_item_ops() {
        let mut n = bin_book("owner");
        n.view = View::Archive;
        let mut h = body_in(n, 1400.0);
        h.get_by_label("Move to bin").click();
        h.run();
        let n = h.into_state();
        assert_eq!(n.ops, vec![ItemOp { note: "b".into(), what: "bin", binned: None, words: Words::Saved }]);
        assert_eq!(n.undo.as_deref(), Some("b"), "Undo is offered");
        let gone = answer(Sure::Forever("a".into()), "Delete forever");
        assert_eq!(gone.ops, vec![ItemOp { note: "a".into(), what: "forget", binned: None, words: Words::Saved }]);
        let emptied = answer(Sure::EmptyBin(vec!["a".into(), "b".into()]), "Empty bin");
        // Every binned note gets its own forget op (the order they go in does not matter).
        let mut forgotten: Vec<_> = emptied.ops.iter().map(|o| (o.note.clone(), o.what)).collect();
        forgotten.sort();
        assert_eq!(forgotten, vec![("a".to_string(), "forget"), ("b".to_string(), "forget")]);
        // Someone the notebook is shared with (Can edit) can't delete forever: nothing is removed or sent.
        let mut n = bin_book("edit");
        n.confirm = Some(Sure::Forever("a".into()));
        let mut h = Harness::builder().with_size(egui::vec2(700.0, 500.0)).build_ui_state(|ui, n: &mut Notes| n.confirm_ui(ui.ctx()), n);
        h.run();
        h.get_by_label("Delete forever").click();
        h.run();
        let n = h.into_state();
        assert!(n.ops.is_empty() && n.book.as_ref().unwrap().get("a").is_some(), "kept");
        assert_eq!((n.said.as_deref(), n.error), (Some("Only the owner of this notebook can delete it forever."), None));
    }

    /// Done when: a delete made while the server can't be reached stays queued as the item op and is sent
    /// again after "Try again" (never turned into a save).
    #[test]
    fn card148_an_offline_delete_waits_and_is_sent_again_as_an_item_op() {
        let mut n = bin_book("owner");
        n.queue_op("b", "bin");
        assert!(n.next_op().is_some());
        item_answer(&mut n, 0, serde_json::Value::Null);
        assert_eq!(n.ops, vec![ItemOp { note: "b".into(), what: "bin", binned: None, words: Words::Saved }], "kept");
        assert!(n.op_held && n.next_op().is_none(), "held until Try again");
        assert_eq!(n.problem(), Some(super::super::state::UNREACHABLE));
        let mut h = body_of(n);
        h.get_by_label("Try again").click();
        h.run();
        let mut n = h.into_state();
        assert!(n.retry, "Try again was clicked");
        n.op_held = false; // what the browser side does with `retry`
        assert_eq!(n.next_op(), Some(ItemOp { note: "b".into(), what: "bin", binned: None, words: Words::Saved }));
        item_answer(&mut n, 200, serde_json::json!({ "ok": true, "was": "v1", "etag": "v2", "note": { "id": "b", "state": "binned" } }));
        assert!(n.ops.is_empty() && n.problem().is_none() && n.version == "v2");
    }

    /// Done when: a note deleted for good on the server shows "That note was deleted for good." and leaves this tab too.
    #[test]
    fn card148_a_note_forgotten_on_the_server_says_deleted_for_good() {
        let mut n = bin_book("owner");
        n.queue_op("a", "restore");
        assert!(n.next_op().is_some());
        item_answer(&mut n, 404, serde_json::json!({ "error": "That note was deleted for good.", "gone": "note" }));
        assert!(n.ops.is_empty() && n.book.as_ref().unwrap().get("a").is_none(), "gone here too");
        assert_eq!(n.said.as_deref(), Some(super::super::state::GONE_FOR_GOOD));
        // A forget that finds it already gone is fine: nothing to say.
        let mut n = bin_book("owner");
        n.queue_op("a", "forget");
        assert!(n.next_op().is_some());
        item_answer(&mut n, 404, serde_json::json!({ "error": "That note was deleted for good.", "gone": "note" }));
        assert!(n.said.is_none() && n.error.is_none());
    }

    /// Done when (data review 1): a Bin op queued, out or held for "Try again" stops switching notebook
    /// and leaving the app, exactly as unsaved typing does (it is never lost by walking away).
    #[test]
    fn card148_unsent_bin_ops_block_switching_notebook_and_leaving() {
        let mut n = bin_book("owner");
        n.queue_op("b", "bin");
        n.pending_open = n.shelf.row("f1").cloned();
        assert!(n.take_open().is_none(), "queued: waits");
        let mut exit = Some(Leave::Drive);
        assert!(n.hold_leave(&mut exit).is_none() && exit.is_none(), "queued: leaving waits");
        assert!(n.next_op().is_some());
        item_answer(&mut n, 0, serde_json::Value::Null);
        assert!(n.op_held && !n.dirty);
        n.pending_open = n.shelf.row("f1").cloned();
        assert!(n.take_open().is_none(), "held for Try again: no switch");
        n.leave_after_save = None;
        let mut exit = Some(Leave::Drive);
        assert!(n.hold_leave(&mut exit).is_none() && exit.is_none(), "held: no leaving");
        assert!(n.confirm_close.is_some(), "held: asks, like a failed save");
        // Once the op is answered, leaving goes ahead.
        n.confirm_close = None;
        let (op, _) = n.next_send(true);
        assert!(op.is_some());
        item_answer(&mut n, 200, serde_json::json!({ "ok": true, "was": "v1", "etag": "v2", "note": { "id": "b", "state": "binned" } }));
        let mut exit = Some(Leave::Drive);
        assert!(n.hold_leave(&mut exit).is_none() && exit.is_some(), "nothing unsent: the exit goes ahead at once");
    }

    /// Done when (data review 2): queued Bin ops are sent before any save, and no save goes while an op
    /// is queued, out or held.
    #[test]
    fn card148_bin_ops_go_before_a_save_and_never_alongside_one() {
        let mut n = bin_book("owner");
        n.queue_op("b", "bin");
        n.dirty = true;
        let (op, save) = n.next_send(false);
        assert!(op.is_some() && !save, "the op first, no save with it");
        assert_eq!(n.next_send(false), (None, false), "op out: no save");
        item_answer(&mut n, 0, serde_json::Value::Null);
        assert_eq!(n.next_send(false), (None, false), "op held: no save");
        let (op, save) = n.next_send(true);
        assert!(op.is_some() && !save, "Try again resends the op, still no save");
        item_answer(&mut n, 200, serde_json::json!({ "ok": true, "was": "v1", "etag": "v2", "note": { "id": "b", "state": "binned" } }));
        assert_eq!(n.next_send(false), (None, true), "all answered: now the save");
    }

    /// Done when (data review 3): a restore the server refuses for any reason but 404/409 stays held with
    /// the error and "Try again", never dropped while the screen shows the note restored.
    #[test]
    fn card148_a_failed_restore_stays_held_with_try_again() {
        let mut n = bin_book("owner");
        assert!(n.book.as_mut().unwrap().restore("a", "t3"));
        n.queue_op("a", "restore");
        assert!(n.next_op().is_some());
        item_answer(&mut n, 500, serde_json::json!({ "error": "The server's disk is full." }));
        assert_eq!(n.ops.len(), 1, "kept");
        assert!(n.op_held && n.next_op().is_none(), "held until Try again");
        assert_eq!(n.error.as_deref(), Some("The server's disk is full."));
        let h = body_of(n);
        let _ = h.get_by_label("Try again");
    }

    /// Done when (data review 4): a restore names the delete it undoes; a 409 "deleted again since" shows the
    /// note binned again, and a restore queued behind an unanswered delete takes that delete's server time.
    #[test]
    fn card148_a_restore_names_the_delete_it_undoes() {
        let mut n = bin_book("owner");
        n.queue_op("b", "bin");
        n.queue_op("b", "restore");
        assert_eq!(n.ops[1].binned, None, "the delete isn't answered yet");
        assert!(n.next_op().is_some());
        item_answer(
            &mut n,
            200,
            serde_json::json!({ "ok": true, "was": "v1", "etag": "v2", "note": { "id": "b", "state": "binned", "binned": "2026-12-09T10:00:00Z" } }),
        );
        assert_eq!(n.ops[0].binned.as_deref(), Some("2026-12-09T10:00:00Z"));
        assert!(n.next_op().is_some());
        let again = serde_json::json!({ "error": "That note was deleted again since. Nothing has been changed.", "note": { "id": "b", "state": "binned", "binned": "2026-12-09T11:00:00Z" } });
        item_answer(&mut n, 409, again);
        let b = n.book.as_ref().unwrap().get("b").unwrap();
        assert!(b.state == State::Binned && b.extra["binned"] == "2026-12-09T11:00:00Z", "{b:?}");
        assert!(n.ops.is_empty());
    }

    /// Card 148 L7: a queued restore answered 409 "deleted again since" keeps what was typed into the restored note
    /// here on screen as a new active note, and an editor still open on the note moves to it. It is saved by itself
    /// (card 700: a save refused as out of date is put together with the other tab's notebook).
    #[test]
    fn card148_l7_typing_after_a_restore_409_stays_on_screen_and_is_saved() {
        let mut n = bin_book("owner");
        n.queue_op("a", "restore");
        {
            let a = n.book.as_mut().unwrap().notes.iter_mut().find(|x| x.id == "a").unwrap();
            a.state = State::Archived;
            a.text = "typed after the restore".into();
        }
        n.dirty = true;
        n.editor = Some(crate::home::notes::state::Editor::of(n.book.as_ref().unwrap().get("a").unwrap()));
        assert!(n.next_op().is_some());
        let stored = serde_json::json!({ "id": "a", "title": "Milk", "text": "words", "state": "binned", "binned": "2026-12-09T11:00:00Z", "from_state": "archived" });
        item_answer(&mut n, 409, serde_json::json!({ "error": "That note was deleted again since. Nothing has been changed.", "note": stored }));
        let book = n.book.as_ref().unwrap();
        assert_eq!(book.get("a").unwrap().state, State::Binned);
        let copy = book.notes.iter().find(|x| x.id != "a" && x.id != "b").expect("the typed text stays on screen");
        assert_eq!((copy.title.as_str(), copy.text.as_str(), copy.state), ("Milk", "typed after the restore", State::Active));
        assert!(!copy.extra.contains_key("binned") && !copy.extra.contains_key("deleted_by"));
        assert_eq!(n.editor.as_ref().map(|e| e.id.clone()), Some(copy.id.clone()), "the open editor writes to the copy");
        assert!(n.ops.is_empty());
        assert_eq!((n.error.as_deref(), n.said.as_deref()), (None, Some(crate::home::notes::state::TYPED_IS_KEPT)));
        assert!(n.todo.is_empty(), "no reload: {:?}", n.todo);
        assert_eq!(n.next_send(false), (None, true), "the new note is saved");
        assert!(n.dirty);
    }

    /// Card 148 M1 (review N1): restore A, type in A, edit another note B, then the 409: the notebook still
    /// holds A's typed text AND B's edit (nothing replaced), and leaving waits for the save of both.
    #[test]
    fn card148_m1_a_restore_409_keeps_every_edit_of_this_tab_and_leaving_waits() {
        let mut n = bin_book("owner");
        n.queue_op("a", "restore");
        {
            let book = n.book.as_mut().unwrap();
            book.notes.iter_mut().find(|x| x.id == "a").unwrap().text = "typed into A".into();
            book.notes.iter_mut().find(|x| x.id == "b").unwrap().text = "edited B".into();
        }
        n.dirty = true;
        assert!(n.next_op().is_some());
        item_answer(
            &mut n,
            409,
            serde_json::json!({ "error": "That note was deleted again since.", "note": { "id": "a", "text": "words", "state": "binned" } }),
        );
        let book = n.book.as_ref().unwrap();
        assert!(book.notes.iter().any(|x| x.text == "typed into A" && x.state == State::Active), "A's typed text: {:?}", book.notes);
        assert_eq!(book.get("b").unwrap().text, "edited B", "B's edit is still in the notebook");
        assert!(n.error.is_none() && n.said.is_some() && n.todo.is_empty());
        let mut exit = Some(Leave::Drive);
        assert!(n.hold_leave(&mut exit).is_none() && exit.is_none(), "leaving waits");
        assert!(matches!(n.leave_after_save, Some(Leave::Drive)) && n.confirm_close.is_none(), "until both are saved");
        assert_eq!(n.next_send(false), (None, true));
    }

    /// Card 148 L1: the editor open on the note but nothing typed since the restore: no copy, the plain message.
    #[test]
    fn card148_l1_an_open_editor_without_typing_makes_no_copy() {
        let mut n = bin_book("owner");
        n.queue_op("a", "restore");
        n.editor = Some(crate::home::notes::state::Editor::of(n.book.as_ref().unwrap().get("a").unwrap()));
        assert!(n.next_op().is_some());
        item_answer(
            &mut n,
            409,
            serde_json::json!({ "error": "That note was deleted again since.", "note": { "id": "a", "text": "other tab's text", "state": "binned" } }),
        );
        assert_eq!(n.book.as_ref().unwrap().notes.len(), 2, "no copy");
        assert_eq!(n.said.as_deref(), Some("That note was deleted again since."));
        assert!(n.todo.is_empty() && n.error.is_none());
    }

    /// Card 148 L1: text typed in the open editor (not yet written back) counts, and the copy carries it.
    #[test]
    fn card148_l1_typing_in_the_open_editor_is_kept() {
        let mut n = bin_book("owner");
        n.queue_op("a", "restore");
        let mut e = crate::home::notes::state::Editor::of(n.book.as_ref().unwrap().get("a").unwrap());
        e.text = "typed in the dialog".into();
        n.editor = Some(e);
        assert!(n.next_op().is_some());
        item_answer(&mut n, 409, serde_json::json!({ "error": "x", "note": { "id": "a", "text": "words", "state": "binned" } }));
        let copy = n.book.as_ref().unwrap().notes.iter().find(|x| x.id != "a" && x.id != "b").expect("kept").clone();
        assert_eq!(copy.text, "typed in the dialog");
        assert_eq!(n.editor.as_ref().unwrap().id, copy.id);
    }

    /// Card 148 L7: nothing typed and no editor open: a 409 adds no copy (the note just shows binned again).
    #[test]
    fn card148_l7_no_copy_when_nothing_was_typed() {
        let mut n = bin_book("owner");
        n.queue_op("a", "restore");
        assert!(n.next_op().is_some());
        let stored = serde_json::to_value(n.book.as_ref().unwrap().get("a").unwrap()).unwrap();
        item_answer(&mut n, 409, serde_json::json!({ "error": "That note was deleted again since. Nothing has been changed.", "note": stored }));
        assert_eq!(n.book.as_ref().unwrap().notes.len(), 2);
        assert_eq!(n.said.as_deref(), Some("That note was deleted again since. Nothing has been changed."));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "wall_pointer_tests.rs"]
mod pointer_tests;

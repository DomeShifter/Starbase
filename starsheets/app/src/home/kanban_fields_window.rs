//! Card 595, part 1B: the "Fields" window of a board, where its fields and their tags are made,
//! renamed, ordered, coloured, deleted and brought back. No browser code, so the tests click on it
//! for real. Everything open in it is kept by id: a newer board can arrive at any moment.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use egui::{Align2, FontId, Key, Layout, PopupCloseBehavior, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use starbase_design::current::{space, text};
use starbase_design::half_written::WindowField;
use starbase_design::typing::consume_escape_over_text;
use starbase_design::ui as blocks;

use super::kanban_model::Board;
use super::kanban_model::tags::{self, At, FieldView, Kind, TagView};
use super::kanban_open::own_ids;
use crate::{house, theme};

/// Without the space round it (560 in all).
const WIDTH: f32 = 512.0;
const FIELD_ROW: f32 = 44.0;
const TAG_ROW: f32 = 36.0;
const INDENT: f32 = 36.0;
/// Where the columns start, from the left of the rows.
const NAME_X: f32 = 24.0;
const TYPE_X: f32 = 225.0;
const FRONT_X: f32 = 347.0;
const FRONT_W: f32 = 76.0;
/// The colour window.
const LOOK_W: f32 = 264.0;
/// Under the title: people come here from one card.
const WHOLE_BOARD: &str = "Fields are for the whole board: every card gets them.";

/// A name being typed.
struct Draft {
    what: Name,
    /// The name when the box opened: typed text that is still the same renames nothing.
    was: String,
    text: String,
    /// Just opened: takes the keys.
    fresh: bool,
}

#[derive(Clone, PartialEq, Eq)]
enum Name {
    Of(At),
    /// A new tag of this field.
    NewTag(String),
}

struct NewField {
    name: String,
    multi: bool,
    fresh: bool,
}

#[derive(Default)]
pub(super) struct FieldsWindow {
    /// The field whose tags show.
    open: Option<String>,
    draft: Option<Draft>,
    new: Option<NewField>,
    deleted: bool,
    /// To be deleted; `asks` once the question is there, which then waits for its answer whatever
    /// happens to the cards.
    ask: Option<At>,
    asks: bool,
    /// Held by its dots.
    held: Option<At>,
    /// Why something wasn't done.
    said: String,
}

/// "Fields" above the board; true when it is clicked. Not there for somebody who may only look.
pub(super) fn button(ui: &mut Ui, editable: bool) -> bool {
    editable && {
        let r = ui.add(house::quiet_with(Some("tune"), "Fields", false));
        house::target(ui.ctx(), "kanban:fields", r.rect);
        r.clicked()
    }
}

/// "+ Add a field" under the fields of an open card, by the same rule.
pub(super) fn add_row(ui: &mut Ui, editable: bool) -> bool {
    editable && {
        let r = ui.add(house::quiet("+ Add a field"));
        house::target(ui.ctx(), "kanban:add-field", r.rect);
        r.clicked()
    }
}

/// What a frame of the window did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Out {
    pub(super) changed: bool,
    pub(super) close: bool,
}

impl FieldsWindow {
    /// Opened by "+ Add a field" on a card: straight to the new field's name.
    pub(super) fn new_field() -> Self {
        Self { new: Some(NewField { name: String::new(), multi: false, fresh: true }), ..Self::default() }
    }

    /// For the test hook: what is open in the window.
    pub(super) fn state(&self) -> serde_json::Value {
        serde_json::json!({
            "field": self.open, "typing": self.draft.as_ref().map(|d| &d.text), "new": self.new.as_ref().map(|n| &n.name),
            "deleted": self.deleted, "asks": self.ask.is_some(), "said": self.said,
        })
    }

    /// Draws the window over everything and does what is clicked. `now`: the time a deleted thing gets.
    pub(super) fn show(&mut self, ctx: &egui::Context, board: &mut Board, now: &str) -> Out {
        let mut out = Out::default();
        self.follow(board);
        if self.ask.is_none() && !egui::Popup::is_any_open(ctx) {
            self.escape(ctx);
        }
        let shown = blocks::pick_dialog(ctx, theme::look(), "kanban-fields", WIDTH, "Fields", WHOLE_BOARD, |ui| {
            house::form_style(ui);
            crate::input::note_modal(ctx);
            if self.deleted {
                self.deleted_ui(ui, board, &mut out);
            } else {
                self.list_ui(ui, board, &mut out);
            }
        });
        house::target(ctx, "kanban:fields-window", shown.rect);
        out.close |= shown.dismiss && self.ask.is_none();
        if out.close {
            // A name still being typed counts; one that can't be used keeps the window open.
            out.close = self.finish_name(board, &mut out.changed);
        }
        self.ask_ui(ctx, board, now, &mut out);
        out
    }

    /// Lets go of what somebody else took away meanwhile.
    fn follow(&mut self, board: &Board) {
        let fields = tags::live(board);
        let there = |at: &At| {
            let field = fields.iter().find(|f| f.id == at.field);
            field.is_some_and(|f| at.tag.as_ref().is_none_or(|t| f.tags().any(|x| x.id == *t)))
        };
        if self.open.as_ref().is_some_and(|id| !there(&At::field(id))) {
            self.open = None;
        }
        let known = |name: &Name| match name {
            Name::Of(at) => there(at),
            Name::NewTag(field) => there(&At::field(field)),
        };
        if self.draft.as_ref().is_some_and(|d| !known(&d.what))
            && let Some(draft) = self.draft.take().filter(|d| d.text.trim() != d.was)
        {
            self.said = match draft.what {
                Name::Of(_) => format!("Someone else deleted \u{201c}{}\u{201d}. The name you typed is not saved.", draft.was),
                Name::NewTag(_) => "Someone else deleted this field. The tag you typed is not saved.".into(),
            };
        }
        self.ask = self.ask.take().filter(there);
        self.asks &= self.ask.is_some();
        self.held = self.held.take().filter(there);
        self.deleted &= !tags::gone(board).is_empty();
    }

    /// Escape takes back one thing at a time: the name being typed, the new field, "Deleted". What it
    /// does here, the window under it doesn't see.
    fn escape(&mut self, ctx: &egui::Context) {
        if (self.draft.is_some() || self.new.is_some() || self.deleted || self.held.is_some()) && consume_escape_over_text(ctx) {
            self.said.clear();
            if self.held.take().is_none() && self.draft.take().is_none() && self.new.take().is_none() {
                self.deleted = false;
            }
        }
    }

    /// Takes the name being typed; false if it can't be used (and says why).
    fn finish_name(&mut self, board: &mut Board, changed: &mut bool) -> bool {
        let Some(draft) = self.draft.take() else { return true };
        self.said.clear();
        // Nothing typed: no new tag, and the old name stays.
        // The same for a name nobody changed: somebody else may have renamed it meanwhile.
        if draft.text.trim().is_empty() || draft.text.trim() == draft.was.trim() {
            return true;
        }
        let done = match &draft.what {
            Name::Of(at) => tags::rename(board, at, &draft.text),
            Name::NewTag(field) => tags::add_tag(board, field, &draft.text).map(|_| true),
        };
        match done {
            Ok(did) => {
                *changed |= did;
                true
            }
            Err(why) => {
                self.said = why;
                self.draft = Some(draft);
                false
            }
        }
    }

    /// A box for the name being typed. Enter and leaving it take the name.
    fn name_box(&mut self, ui: &mut Ui, board: &mut Board, rect: Rect, hint: &str, target: &str, out: &mut Out) {
        let Some(draft) = self.draft.as_mut() else { return };
        let id = ui.scope_id().with("name");
        let r = blocks::line_field_at(ui, theme::look(), rect, &mut WindowField(&mut draft.text), id, text::BODY, hint);
        house::target(ui.ctx(), target, rect);
        let fresh = std::mem::take(&mut draft.fresh);
        // A press elsewhere ends it.
        blocks::keep_keys(ui, &r, Rect::NOTHING, fresh);
        if fresh || !r.lost_focus() {
            return;
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let new_tag = match &draft.what {
            Name::NewTag(field) if !draft.text.trim().is_empty() => Some(field.clone()),
            _ => None,
        };
        let taken = self.finish_name(board, &mut out.changed);
        if !taken {
            // Still there to be put right, also when it was left by a click.
            if let Some(draft) = self.draft.as_mut() {
                draft.fresh = true;
            }
        } else if enter && let Some(field) = new_tag {
            self.draft = Some(Draft { what: Name::NewTag(field), was: String::new(), text: String::new(), fresh: true });
        }
    }

    fn list_ui(&mut self, ui: &mut Ui, board: &mut Board, out: &mut Out) {
        let look = theme::look();
        let fields = tags::live(board);
        let adding = self.new.is_some();
        if fields.is_empty() && !adding {
            ui.add(egui::Label::new("This board has no fields yet.").wrap());
            house::note(ui, "A field is something you want to see or choose on every card, such as Stage, Size or Place.");
        } else if !fields.is_empty() {
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
            for (x, words) in [(NAME_X + space::S, "Field"), (TYPE_X, "Type"), (FRONT_X, "Show on card")] {
                ui.painter().text(pos2(head.left() + x, head.center().y), Align2::LEFT_CENTER, words, FontId::proportional(text::NOTE), look.dim);
            }
            line(ui, head.bottom());
            ui.add_space(-ui.spacing().item_spacing.y);
            let most = (ui.ctx().content_rect().height() - if adding { 525.0 } else { 285.0 }).max(FIELD_ROW * 2.0);
            let area = egui::ScrollArea::vertical().max_height(most).auto_shrink([false, true]).id_salt("kanban-fields");
            blocks::dialog_scroll(ui, area, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.rows(ui, board, &fields, out);
            });
        }
        if adding {
            self.new_field_ui(ui, board, out);
            return;
        }
        blocks::inline_message(ui, look, blocks::MessageTone::Problem, &self.said);
        let gone = tags::gone(board).len();
        let ((add, deleted), buttons) = footer(ui, |ui| {
            blocks::dialog_footer_left_ui(ui, look, &["Done"], true, |ui| {
                let add = ui.add(blocks::secondary_button(look, "+ New field"));
                (add, (gone > 0).then(|| ui.add(house::quiet(&format!("Deleted ({gone})")))))
            })
        });
        house::target(ui.ctx(), "kanban:new-field", add.rect);
        house::target(ui.ctx(), "kanban:fields-done", buttons[0].rect);
        let done = buttons[0].clicked();
        let deleted = deleted.is_some_and(|r| {
            house::target(ui.ctx(), "kanban:fields-deleted", r.rect);
            r.clicked()
        });
        if (add.clicked() || deleted) && self.finish_name(board, &mut out.changed) {
            if deleted {
                self.deleted = true;
            } else {
                *self = Self::new_field();
            }
        }
        out.close |= done;
    }

    fn rows(&mut self, ui: &mut Ui, board: &mut Board, fields: &[FieldView], out: &mut Out) {
        let base = ui.scope_id().with("kanban-field-row");
        let mut spots = Vec::with_capacity(fields.len());
        for field in fields {
            let spot = own_ids(ui, base.with(&field.id), |ui| {
                self.field_row(ui, board, field, out);
                if self.open.as_deref() == Some(field.id.as_str()) {
                    self.tag_rows(ui, board, field, out);
                }
                line(ui, ui.min_rect().bottom());
                ui.min_rect()
            });
            spots.push(spot);
        }
        let held = self.held.clone().filter(|at| at.tag.is_none());
        self.drop_held(ui, board, held, &spots, out);
    }

    /// The line where the held row would go, and the move when it is let go.
    fn drop_held(&mut self, ui: &Ui, board: &mut Board, held: Option<At>, spots: &[Rect], out: &mut Out) {
        let (Some(at), Some(p)) = (held, ui.input(|i| i.pointer.interact_pos())) else { return };
        let (Some(first), Some(last)) = (spots.first(), spots.last()) else { return };
        let to = spots.iter().filter(|r| r.center().y < p.y).count();
        if ui.input(|i| i.pointer.primary_down()) {
            let y = spots.get(to).map_or(last.bottom(), |r| r.top());
            ui.painter().hline(first.x_range(), y, Stroke::new(2.0, theme::look().accent));
            return;
        }
        self.held = None;
        out.changed |= tags::move_to(board, &at, to);
    }

    fn field_row(&mut self, ui: &mut Ui, board: &mut Board, field: &FieldView, out: &mut Out) {
        let look = theme::look();
        let name = &field.name;
        let is_open = self.open.as_deref() == Some(field.id.as_str());
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), FIELD_ROW), Sense::hover());
        let known = field.kind != Kind::Newer;
        let whole = ui.interact(rect, ui.scope_id().with("row"), if known { Sense::click() } else { Sense::hover() });
        house::target(ui.ctx(), &format!("kanban:field-row:{name}"), rect);
        let at = |x: f32, w: f32| Rect::from_min_size(pos2(rect.left() + x, rect.top()), vec2(w, FIELD_ROW));
        let part = |ui: &mut Ui, name: &str, r: Rect| {
            let id = ui.scope_id().with(name);
            ui.new_child(UiBuilder::new().max_rect(r).scope_id(id).layout(Layout::left_to_right(egui::Align::Center)))
        };
        self.grip(&mut part(ui, "grip", at(0.0, 20.0)), At::field(&field.id), name);
        let name_rect = Rect::from_center_size(at(NAME_X, 190.0).center(), vec2(190.0, 32.0));
        if is_open {
            let own = Name::Of(At::field(&field.id));
            if self.draft.as_ref().is_some_and(|d| d.what == own) {
                self.name_box(ui, board, name_rect, "Name", "kanban:field-name", out);
            } else {
                let mut text = name.clone();
                let id = ui.scope_id().with("name");
                let r = blocks::line_field_at(ui, look, name_rect, &mut WindowField(&mut text), id, text::BODY, "Name");
                house::target(ui.ctx(), "kanban:field-name", name_rect);
                if r.gained_focus() || r.changed() {
                    let taken = self.finish_name(board, &mut out.changed);
                    if taken {
                        self.draft = Some(Draft { what: own, was: text.clone(), text, fresh: false });
                    }
                }
            }
        } else {
            words(ui, pos2(rect.left() + NAME_X + space::S, rect.center().y), name, TYPE_X - NAME_X - 21.0, look.text);
        }
        let room = if known { FRONT_X - TYPE_X - 8.0 } else { rect.width() - TYPE_X };
        words(ui, pos2(rect.left() + TYPE_X, rect.center().y), field.kind.words(), room, look.dim);
        if !known {
            return;
        }
        let mut front = field.front;
        let tick =
            blocks::tick_box(&mut part(ui, "front", at(FRONT_X + FRONT_W / 2.0 - 10.0, 24.0)), look, &mut front, "").on_hover_text("Show on card");
        house::target(ui.ctx(), &format!("kanban:field-front:{name}"), tick.rect);
        if tick.changed() {
            out.changed |= tags::set_front(board, &field.id, front);
        }
        let (icon, tip) = if is_open { ("keyboard_arrow_up", "Close") } else { ("keyboard_arrow_down", "Open") };
        let mut end = part(ui, "arrow", at(rect.width() - house::BUTTON_HEIGHT, house::BUTTON_HEIGHT));
        let arrow = house::icon_button(&mut end, icon, tip, false);
        house::target(ui.ctx(), &format!("kanban:field-open:{name}"), arrow.rect);
        if (arrow.clicked() || (whole.clicked() && !is_open)) && self.finish_name(board, &mut out.changed) {
            self.open = (!is_open).then(|| field.id.clone());
        }
    }

    fn grip(&mut self, ui: &mut Ui, at: At, name: &str) {
        let r = blocks::grip_dots(ui, theme::look(), vec2(20.0, 28.0), Some("Drag to move"));
        let what = if at.tag.is_some() { "tag" } else { "field" };
        house::target(ui.ctx(), &format!("kanban:{what}-grip:{name}"), r.rect);
        if r.drag_started() {
            self.held = Some(at);
        }
    }

    fn tag_rows(&mut self, ui: &mut Ui, board: &mut Board, field: &FieldView, out: &mut Out) {
        let look = theme::look();
        let counts = tags::counts(board, &field.id);
        let base = ui.scope_id().with("tag-row");
        let mut spots = Vec::new();
        for tag in field.tags() {
            let n = counts.get(&tag.id).copied().unwrap_or(0);
            spots.push(own_ids(ui, base.with(&tag.id), |ui| self.tag_row(ui, board, field, tag, n, out)));
        }
        let held = self.held.clone().filter(|at| at.tag.is_some() && at.field == field.id);
        self.drop_held(ui, board, held, &spots, out);
        let new = Name::NewTag(field.id.clone());
        if self.draft.as_ref().is_some_and(|d| d.what == new) {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), TAG_ROW), Sense::hover());
            let field_rect = Rect::from_center_size(pos2(rect.left() + INDENT + 150.0, rect.center().y), vec2(300.0, 32.0));
            own_ids(ui, base.with("new"), |ui| self.name_box(ui, board, field_rect, "Name of the tag", "kanban:tag-name", out));
        }
        ui.horizontal(|ui| {
            ui.add_space(INDENT - 12.0);
            let add = ui.add(blocks::text_button(look, "+ Add tag"));
            house::target(ui.ctx(), "kanban:add-tag", add.rect);
            if add.clicked() && self.finish_name(board, &mut out.changed) {
                self.draft = Some(Draft { what: new, was: String::new(), text: String::new(), fresh: true });
            }
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let delete = ui.add(blocks::danger_text_button(look, "Delete field"));
                house::target(ui.ctx(), "kanban:delete-field", delete.rect);
                if delete.clicked() && self.finish_name(board, &mut out.changed) {
                    self.ask = Some(At::field(&field.id));
                }
            });
        });
        ui.add_space(space::S);
    }

    fn tag_row(&mut self, ui: &mut Ui, board: &mut Board, field: &FieldView, tag: &TagView, n: usize, out: &mut Out) -> Rect {
        let look = theme::look();
        let name = &tag.look.name;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), TAG_ROW), Sense::hover());
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.with_min_x(rect.left() + INDENT - 4.0))
                .scope_id(ui.scope_id().with("in"))
                .layout(Layout::left_to_right(egui::Align::Center)),
        );
        self.grip(&mut row, At::tag(&field.id, &tag.id), name);
        let circle = blocks::tag_colour_button(&mut row, look, &tag.look);
        house::target(ui.ctx(), &format!("kanban:tag-colour:{name}"), circle.rect);
        egui::Popup::menu(&circle).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(LOOK_W);
            egui::Frame::NONE.inner_margin(egui::Margin::same(space::L as i8)).show(ui, |ui| {
                let mut chosen = tag.look.clone();
                let shown = blocks::tag_look(ui, look, &mut chosen);
                for (colour, r) in blocks::LABEL_COLOURS.iter().zip(&shown.colours) {
                    house::target(ui.ctx(), &format!("kanban:tag-look:{}", colour.name), r.rect);
                }
                house::target(ui.ctx(), "kanban:tag-look:none", shown.plain.rect);
                house::target(ui.ctx(), "kanban:tag-look:stand-out", shown.stand_out.rect);
                if shown.changed {
                    out.changed |= tags::set_look(board, &field.id, &tag.id, &chosen);
                }
            });
        });
        let at = At::tag(&field.id, &tag.id);
        let left = circle.rect.right() + space::S;
        let name_rect = Rect::from_min_max(pos2(left, rect.top() + 2.0), pos2(rect.right() - 120.0, rect.bottom() - 2.0));
        if self.draft.as_ref().is_some_and(|d| d.what == Name::Of(at.clone())) {
            self.name_box(ui, board, name_rect.with_min_x(left - space::S), "Name", "kanban:tag-name", out);
        } else {
            let r = ui.interact(name_rect, ui.scope_id().with("rename"), Sense::click()).on_hover_cursor(egui::CursorIcon::Text);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Rename {name}")));
            words(ui, pos2(left, rect.center().y), name, name_rect.width(), look.text);
            house::target(ui.ctx(), &format!("kanban:tag-row:{name}"), name_rect);
            if r.clicked() && self.finish_name(board, &mut out.changed) {
                self.draft = Some(Draft { what: Name::Of(at.clone()), was: name.clone(), text: name.clone(), fresh: true });
            }
        }
        let id = ui.scope_id().with("end");
        let mut end = ui.new_child(UiBuilder::new().max_rect(rect).scope_id(id).layout(Layout::right_to_left(egui::Align::Center)));
        let x = blocks::remove_button(&mut end, look, "Delete tag");
        house::target(ui.ctx(), &format!("kanban:tag-delete:{name}"), x.rect);
        end.label(RichText::new(tags::cards_words(n)).size(text::NOTE).color(look.dim));
        if x.clicked() && self.finish_name(board, &mut out.changed) {
            self.ask = Some(at);
        }
        rect
    }

    /// The new field's name and type, under the fields that are there.
    fn new_field_ui(&mut self, ui: &mut Ui, board: &mut Board, out: &mut Out) {
        let look = theme::look();
        let Some(new) = self.new.as_mut() else { return };
        ui.add_space(space::S);
        ui.label(RichText::new("New field").font(starbase_design::header::bold(ui.ctx(), text::BODY)).color(look.text));
        ui.add_space(space::S);
        ui.label("Name");
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        let id = ui.scope_id().with("new-name");
        let r = blocks::line_field_at(ui, look, rect, &mut WindowField(&mut new.name), id, text::BODY, "");
        house::target(ui.ctx(), "kanban:new-field-name", rect);
        blocks::keep_keys(ui, &r, Rect::EVERYTHING, std::mem::take(&mut new.fresh));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.add_space(space::S);
        ui.label("Type");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::M;
            let width = (ui.available_width() - space::M) / 2.0;
            let kinds =
                [(false, Kind::Select, "One tag per card", &["Small"][..]), (true, Kind::Multi, "As many tags as you like", &["Menus", "Settings"])];
            for (multi, kind, note, tags) in kinds {
                let r = blocks::choice_card(ui, look, width, new.multi == multi, kind.words(), note, tags);
                house::target(ui.ctx(), &format!("kanban:new-field:{}", kind.words()), r.rect);
                if r.clicked() {
                    new.multi = multi;
                }
            }
        });
        house::note(ui, "You add the tags afterwards, here or on a card.");
        blocks::inline_message(ui, look, blocks::MessageTone::Problem, &self.said);
        let named = !new.name.trim().is_empty();
        let buttons = footer(ui, |ui| blocks::dialog_footer(ui, look, &["Cancel", "Add field"], named));
        house::target(ui.ctx(), "kanban:new-field-cancel", buttons[0].rect);
        house::target(ui.ctx(), "kanban:new-field-add", buttons[1].rect);
        if buttons[0].clicked() {
            self.new = None;
            self.said.clear();
        } else if buttons[1].clicked() || enter {
            let (name, kind) = (new.name.clone(), if new.multi { Kind::Multi } else { Kind::Select });
            // A name being typed in the list above comes first.
            if !self.finish_name(board, &mut out.changed) {
                return;
            }
            match tags::add_field(board, &name, kind) {
                Ok(id) => {
                    out.changed = true;
                    let draft = Draft { what: Name::NewTag(id.clone()), was: String::new(), text: String::new(), fresh: true };
                    *self = Self { open: Some(id), draft: Some(draft), ..Self::default() };
                }
                Err(why) => {
                    self.said = why;
                    if let Some(new) = self.new.as_mut() {
                        new.fresh = true;
                    }
                }
            }
        }
    }

    fn deleted_ui(&mut self, ui: &mut Ui, board: &mut Board, out: &mut Out) {
        let look = theme::look();
        ui.label(RichText::new("Deleted").font(starbase_design::header::bold(ui.ctx(), text::BODY)).color(look.text));
        house::note(ui, "Cards keep what was filled in. It shows again when you bring it back.");
        let most = (ui.ctx().content_rect().height() - 305.0).max(160.0);
        let area = egui::ScrollArea::vertical().max_height(most).auto_shrink([false, true]).id_salt("kanban-fields-deleted");
        let base = ui.scope_id().with("deleted");
        blocks::dialog_scroll(ui, area, |ui| {
            for gone in tags::gone(board) {
                own_ids(ui, base.with((&gone.at.field, &gone.at.tag)), |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), FIELD_ROW), Sense::hover());
                    let kind = gone.of.as_ref().map_or_else(|| "Field".to_string(), |of| format!("Tag of {of}"));
                    words(ui, pos2(rect.left(), rect.center().y), &gone.name, TYPE_X - 16.0, look.text);
                    words(ui, pos2(rect.left() + TYPE_X, rect.center().y), &kind, 160.0, look.dim);
                    let id = ui.scope_id().with("end");
                    let mut end = ui.new_child(UiBuilder::new().max_rect(rect).scope_id(id).layout(Layout::right_to_left(egui::Align::Center)));
                    let back = end.add(blocks::text_button(look, "Restore"));
                    house::target(ui.ctx(), &format!("kanban:restore:{}", gone.name), back.rect);
                    line(ui, rect.bottom());
                    if back.clicked() {
                        match tags::restore(board, &gone.at) {
                            Ok(()) => {
                                out.changed = true;
                                self.said.clear();
                            }
                            Err(why) => self.said = why,
                        }
                    }
                });
            }
        });
        blocks::inline_message(ui, look, blocks::MessageTone::Problem, &self.said);
        let buttons = blocks::dialog_footer(ui, look, &["Back to the fields"], true);
        house::target(ui.ctx(), "kanban:deleted-back", buttons[0].rect);
        if buttons[0].clicked() {
            self.deleted = false;
            self.said.clear();
        }
    }

    /// Something no card has goes at once; otherwise the question says how many cards have it.
    fn ask_ui(&mut self, ctx: &egui::Context, board: &mut Board, now: &str, out: &mut Out) {
        let Some(at) = self.ask.clone() else { return };
        let n = tags::cards_with(board, &at);
        let fields = tags::live(board);
        let field = fields.iter().find(|f| f.id == at.field);
        let (what, name) = match &at.tag {
            None => ("field", field.map(|f| f.name.clone())),
            Some(tag) => ("tag", field.and_then(|f| f.tags().find(|t| t.id == *tag)).map(|t| t.look.name.clone())),
        };
        let answer = if n == 0 && !self.asks {
            blocks::Confirm::Yes
        } else {
            let title = format!("Delete the {what} \u{201c}{}\u{201d}?", name.unwrap_or_default());
            let verb = if n == 1 { "uses" } else { "use" };
            let line = match n {
                0 => "No card uses it any more. You can bring it back under Fields > Deleted.".to_string(),
                _ => format!("{} {verb} it, and will no longer show it. You can bring it back under Fields > Deleted.", tags::cards_words(n)),
            };
            self.asks = true;
            house::confirm(ctx, "kanban_field_delete", &title, &line, "Delete")
        };
        match answer {
            blocks::Confirm::Yes => {
                out.changed |= tags::delete(board, &at, now);
                (self.ask, self.asks) = (None, false);
            }
            blocks::Confirm::Cancel => (self.ask, self.asks) = (None, false),
            blocks::Confirm::Open => {}
        }
    }
}

/// The buttons at the bottom keep their ids when the message above them comes or goes: a typed name is
/// taken in the frame of the click that left it, and that click must still count.
fn footer<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.scope_id().with("footer");
    own_ids(ui, id, add)
}

/// One line of words, cut to `room`.
fn words(ui: &Ui, left: egui::Pos2, words: &str, room: f32, colour: egui::Color32) {
    let (galley, _) = blocks::one_line(ui.painter(), words, FontId::proportional(text::BODY), colour, room);
    ui.painter().galley(left - vec2(0.0, galley.size().y / 2.0), galley, colour);
}

/// The thin line between rows.
fn line(ui: &Ui, y: f32) {
    let x = ui.max_rect().x_range();
    ui.painter().hline(x, y, Stroke::new(1.0, blocks::menu_line(ui.visuals().dark_mode)));
}

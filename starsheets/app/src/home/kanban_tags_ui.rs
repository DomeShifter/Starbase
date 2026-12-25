//! Card 595, part 1B: the tags of a board's own fields on the front of a card and in the card
//! window, where they are chosen and made. No browser code, so the tests click on it for real.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use egui::{CornerRadius, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use starbase_design::current::{radius, space, text};
use starbase_design::ui::{self as blocks, Look, SuggestRow, Tag};

use super::kanban_model::tags::{self, FieldView, Kind, TagView};
use super::kanban_model::{Board, Card};
use super::kanban_open::own_ids;
use crate::house;

/// The rows of a list before it scrolls: more would cover "Done" in a small window.
const ROWS: usize = 6;
/// The hint in the list's last row.
const HINT: &str = "Type to find a tag or make a new one";
const CREATE: &str = "create";
/// The list's own name.
pub(crate) const TAG_LIST: &str = "kanban-tags";
/// In a field's box: the space round the tags, the room of the arrow, the least room to type in.
const PAD: f32 = 6.0;
const ARROW: f32 = 28.0;
const TYPING: f32 = 56.0;

/// The tags that go on the front of a card, in the order of the board's fields.
pub(super) fn front_of(fields: &[FieldView], card: &Card) -> Vec<Tag> {
    fields.iter().filter(|f| f.front).flat_map(|f| f.on(card)).map(|t| t.look).collect()
}

/// How many of these chips fit in two lines of `room`, with a "+N" of width `more` if not all do.
fn fit(widths: &[f32], room: f32, more: f32) -> usize {
    let fits = |widths: &mut dyn Iterator<Item = f32>| {
        let (mut line, mut x) = (0, 0.0);
        for w in widths {
            if x > 0.0 && x + w > room {
                (line, x) = (line + 1, 0.0);
            }
            x += w + space::S;
        }
        line < 2
    };
    if fits(&mut widths.iter().copied()) {
        return widths.len();
    }
    (0..widths.len()).rev().find(|n| fits(&mut widths[..*n].iter().copied().chain([more]))).unwrap_or(0)
}

/// Draws a card's tags in the caller's wrapped row: two lines at most, then "+3" that names the
/// rest. `at` names them for the tests ("0:2").
pub(super) fn front(ui: &mut Ui, look: &Look, tags: &[Tag], at: &str) {
    let widths: Vec<f32> = tags.iter().map(|t| blocks::tag_width(ui, look, t, false)).collect();
    let more = |n: usize| format!("+{n}");
    let more_w = ui.painter().layout_no_wrap(more(tags.len()), egui::FontId::proportional(text::CHIP), look.dim).size().x + 20.0;
    let shown = fit(&widths, ui.available_width(), more_w);
    // A card outside the window keeps its height, but nothing is drawn for it.
    let (top, seen) = (ui.cursor().top(), ui.clip_rect().y_range());
    if top > seen.max || top + 3.0 * blocks::chip::CHIP_HEIGHT < seen.min {
        for w in widths[..shown].iter().copied().chain((shown < tags.len()).then_some(more_w)) {
            ui.allocate_exact_size(vec2(w, blocks::chip::CHIP_HEIGHT), Sense::hover());
        }
        return;
    }
    for tag in &tags[..shown] {
        let (r, _) = blocks::tag_chip(ui, look, tag, None);
        house::target(ui.ctx(), &format!("kanban:chip-tag:{at}:{}", tag.name), r.rect);
    }
    if shown < tags.len() {
        let names: Vec<&str> = tags[shown..].iter().map(|t| t.name.as_str()).collect();
        let r = blocks::icon_chip(ui, look, blocks::ChipIcon::None, &more(names.len()), blocks::ChipTone::Plain).on_hover_text(names.join(", "));
        house::target(ui.ctx(), &format!("kanban:chip-more:{at}"), r.rect);
    }
}

/// Which field's list of tags is open in the card window, and what is typed in it.
#[derive(Default)]
pub(super) struct TagList {
    open: Option<Open>,
}

struct Open {
    field: String,
    /// What the card had when the list opened: these come first, and stay there while you choose.
    first: Vec<String>,
    query: String,
    /// The lit row by its tag's id (or [`CREATE`]): rows can move while the list is open.
    lit: Option<String>,
    /// Takes the keyboard in the next frame: just opened, a tag picked, or the list itself pressed.
    fresh: bool,
    /// Left once with words that name no tag: the list stayed, with "Create". The next time it closes.
    asked: bool,
    /// The card window waited for it once ([`TagList::keeps_card`]).
    kept: bool,
}

impl TagList {
    pub(super) fn close(&mut self) {
        self.open = None;
    }

    /// Whether the card window waits with closing, once: the list still holds words that name no tag.
    pub(super) fn keeps_card(&mut self) -> bool {
        self.open.as_mut().is_some_and(|o| !o.query.trim().is_empty() && !std::mem::replace(&mut o.kept, true))
    }

    /// The list is left by a press elsewhere, the arrow or Tab. Typed words that name exactly one tag
    /// put it on the card, as Enter does; other words stay once, with "Create" in sight.
    fn leave(&mut self, field: &FieldView, card: &mut Card) -> Option<Act> {
        let open = self.open.as_mut()?;
        let typed = open.query.trim().to_lowercase();
        let named: Vec<String> = field.tags().filter(|t| t.look.name.trim().to_lowercase() == typed).map(|t| t.id.clone()).collect();
        if typed.is_empty() || open.asked {
            self.open = None;
            return None;
        }
        let [tag] = named.as_slice() else {
            (open.asked, open.fresh) = (true, true);
            return None;
        };
        self.open = None;
        if field.on(card).iter().any(|t| t.id == *tag) {
            return None;
        }
        tags::toggle(card, field, tag);
        Some(Act::Picked)
    }

    /// For the test hook: the open field's id and the typed text.
    pub(super) fn state(&self) -> Option<(&str, &str)> {
        self.open.as_ref().map(|o| (o.field.as_str(), o.query.as_str()))
    }
}

/// What the card window has to do after the fields were drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Act {
    /// A tag was put on the card or taken off.
    Picked,
    /// Make this tag in this field and put it on the card.
    Create { field: String, name: String },
}

/// The card's fields, one under the other: name, box with its tags, and the list of the open one.
pub(super) fn boxes(ui: &mut Ui, look: &Look, board: &Board, card: &mut Card, writable: bool, list: &mut TagList) -> Option<Act> {
    let fields = tags::live(board);
    // Its field was deleted, or the card can only be read now.
    if !writable || list.open.as_ref().is_some_and(|o| !fields.iter().any(|f| f.id == o.field && f.kind != Kind::Newer)) {
        list.close();
    }
    let mut act = None;
    let base = ui.scope_id().with("kanban_field");
    for field in &fields {
        own_ids(ui, base.with(&field.id), |ui| {
            ui.add(egui::Label::new(&field.name).truncate());
            if let Some(did) = field_box(ui, look, board, field, card, writable, list) {
                act = Some(did);
            }
            ui.add_space(space::S - 2.0);
        });
    }
    act
}

/// Where each chip goes in a box of `room`, where the typing goes, and the box's height.
fn arrange(widths: &[f32], room: f32, typing: bool) -> (Vec<Pos2>, Rect, f32) {
    let step = blocks::chip::CHIP_HEIGHT + 4.0;
    let (mut x, mut y) = (0.0, 0.0);
    let mut spots = Vec::with_capacity(widths.len());
    for w in widths {
        if x > 0.0 && x + w > room {
            (x, y) = (0.0, y + step);
        }
        spots.push(pos2(x, y));
        x += w + space::S;
    }
    if typing && x > 0.0 && x + TYPING > room {
        (x, y) = (0.0, y + step);
    }
    let edit = Rect::from_min_size(pos2(x, y), vec2((room - x).max(0.0), blocks::chip::CHIP_HEIGHT));
    (spots, edit, y + blocks::chip::CHIP_HEIGHT + 2.0 * PAD)
}

fn field_box(ui: &mut Ui, look: &Look, board: &Board, field: &FieldView, card: &mut Card, writable: bool, list: &mut TagList) -> Option<Act> {
    let on = field.on(card);
    let multi = field.kind == Kind::Multi;
    let known = field.kind != Kind::Newer;
    let is_open = list.open.as_ref().is_some_and(|o| o.field == field.id);
    let removable = multi && writable;
    let widths: Vec<f32> = on.iter().map(|t| blocks::tag_width(ui, look, &t.look, removable)).collect();
    let (spots, edit, height) = arrange(&widths, ui.available_width() - PAD - ARROW, is_open);
    let id = ui.scope_id().with("box");
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let target = format!("kanban:field:{}", field.name);
    house::target(ui.ctx(), &target, rect);
    // The box first: the crosses on its tags lie over it.
    let whole = ui.interact(rect, id, if writable && known { Sense::click() } else { Sense::hover() });
    whole.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, writable && known, &field.name));
    let stroke = if is_open { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    ui.painter().rect(rect, CornerRadius::same(radius::FIELD), look.card, stroke, StrokeKind::Inside);
    let start = rect.min + vec2(PAD, PAD);
    if !known {
        let p = ui.painter();
        p.text(
            pos2(rect.left() + space::M, rect.center().y),
            egui::Align2::LEFT_CENTER,
            field.kind.words(),
            egui::FontId::proportional(text::BODY),
            look.dim,
        );
        return None;
    }
    // Typing needs the room.
    if writable && !list.open.as_ref().is_some_and(|o| is_open && !o.query.is_empty()) {
        blocks::paint_dropdown_arrow(ui.painter(), pos2(rect.right() - 17.0, rect.top() + 18.0), look.text);
    }
    let (mut act, mut open_it) = (None, whole.clicked());
    for (tag, spot) in on.iter().zip(&spots) {
        let at = Rect::from_min_size(start + spot.to_vec2(), vec2(blocks::chip::LABEL_MAX_W, blocks::chip::CHIP_HEIGHT));
        let mut child = ui.new_child(UiBuilder::new().max_rect(at).scope_id(id.with(&tag.id)));
        let (r, off) = blocks::tag_chip(&mut child, look, &tag.look, removable.then_some("Take off"));
        house::target(ui.ctx(), &format!("{target}:{}", tag.look.name), r.rect);
        if off {
            tags::take_off(card, &field.id, &tag.id);
            act = Some(Act::Picked);
        } else {
            open_it |= writable && r.clicked();
        }
    }
    if !is_open {
        // Words typed in another field's list come first (see `leave`).
        let free = list.open.as_ref().is_none_or(|o| o.query.trim().is_empty());
        if open_it && act.is_none() && free {
            list.open = Some(Open {
                field: field.id.clone(),
                first: on.iter().map(|t| t.id.clone()).collect(),
                query: String::new(),
                lit: None,
                fresh: true,
                asked: false,
                kept: false,
            });
            ui.ctx().request_repaint();
        }
        return act;
    }
    let edit = edit.translate(start.to_vec2());
    let clicked_arrow = whole.clicked() && whole.interact_pointer_pos().is_some_and(|p| p.x > rect.right() - ARROW);
    let did = open_list(ui, look, board, field, card, list, (rect, edit), clicked_arrow);
    act.or(did)
}

/// The rows for what is typed: which tag each one is, and the last row that makes a new one.
fn rows(
    field: &FieldView,
    on: &[TagView],
    first: &[String],
    query: &str,
    counts: &std::collections::HashMap<String, usize>,
) -> (Vec<SuggestRow>, Vec<String>) {
    let mut all: Vec<&TagView> = field.tags().collect();
    let typed = query.trim();
    if typed.is_empty() {
        all.sort_by_key(|t| !first.contains(&t.id));
    }
    let shown = if typed.is_empty() { (0..all.len()).collect() } else { blocks::match_order(all.iter().map(|t| t.look.name.as_str()), typed) };
    let mut rows = Vec::with_capacity(shown.len() + 1);
    let mut keys = Vec::with_capacity(shown.len() + 1);
    for tag in shown.into_iter().map(|i| all[i]) {
        let count = tags::cards_words(counts.get(&tag.id).copied().unwrap_or(0));
        rows.push(SuggestRow {
            label: tag.look.name.clone(),
            chip: Some(tag.look.clone()),
            key: Some(tag.id.clone()),
            tick: Some(on.iter().any(|t| t.id == tag.id)),
            note: (!count.is_empty()).then_some(count),
            ..SuggestRow::default()
        });
        keys.push(tag.id.clone());
    }
    if typed.is_empty() {
        rows.push(SuggestRow { quiet: Some(HINT.into()), key: Some("hint".into()), ..SuggestRow::default() });
    } else if !all.iter().any(|t| t.look.name.trim().to_lowercase() == typed.to_lowercase()) {
        rows.push(SuggestRow { label: format!("Create \u{201c}{typed}\u{201d}"), key: Some(CREATE.into()), create: true, ..SuggestRow::default() });
        keys.push(CREATE.into());
    }
    (rows, keys)
}

#[allow(clippy::too_many_arguments)]
fn open_list(
    ui: &mut Ui,
    look: &Look,
    board: &Board,
    field: &FieldView,
    card: &mut Card,
    list: &mut TagList,
    (rect, edit): (Rect, Rect),
    clicked_arrow: bool,
) -> Option<Act> {
    let ctx = ui.ctx().clone();
    // Escape closes the list; the card window under it stays. Another window over the card closes it too.
    if blocks::is_covered(ui) || starbase_design::typing::consume_escape_over_text(&ctx) {
        list.close();
        return None;
    }
    if clicked_arrow {
        return list.leave(field, card);
    }
    let open = list.open.as_mut()?;
    let id = ui.scope_id().with("find");
    let mut child = ui.new_child(UiBuilder::new().max_rect(edit).scope_id(id.with("in")).layout(egui::Layout::left_to_right(egui::Align::Center)));
    // Read what was typed first: text and Enter can come in the same frame.
    let field_edit = house::field(&mut open.query, text::BODY).id(id).frame(egui::Frame::NONE).desired_width(edit.width()).return_key(None);
    let r = child.add(field_edit);
    house::target(&ctx, "kanban:tag-find", edit);
    if std::mem::take(&mut open.fresh) {
        r.request_focus();
    }
    let counts = tags::counts(board, &field.id);
    let (rows, keys) = rows(field, &field.on(card), &open.first, &open.query, &counts);
    if r.changed() {
        (open.asked, open.kept) = (false, false);
        open.lit = if open.query.trim().is_empty() { None } else { keys.first().cloned() };
    }
    let was = open.lit.as_ref().and_then(|lit| keys.iter().position(|k| k == lit));
    let (down, up) = ctx.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp)));
    let mut lit = was.unwrap_or(if down { keys.len().saturating_sub(1) } else { 0 });
    let enter = blocks::suggest_keys(ui, keys.len(), &mut lit, false);
    let lit = (was.is_some() || down || up).then_some(lit);
    open.lit = lit.and_then(|i| keys.get(i).cloned());
    let last_stays = rows.last().is_some_and(|r| r.chip.is_none());
    let out = blocks::suggest_list_with(&ctx, look, TAG_LIST, rect, &rows, lit.unwrap_or(usize::MAX), ROWS, last_stays, |_, _, _| {});
    house::target(&ctx, "kanban:tag-list", out.area);
    for (row, r) in rows.iter().zip(&out.rows) {
        let name = if row.create { CREATE.to_string() } else { format!("tag:{}", row.label) };
        house::target(&ctx, &format!("kanban:tag-list:{name}"), *r);
    }
    let picked = out.picked.or(lit.filter(|_| enter)).and_then(|i| keys.get(i).cloned());
    if let Some(key) = picked {
        let act = if key == CREATE {
            Act::Create { field: field.id.clone(), name: open.query.trim().to_string() }
        } else {
            tags::toggle(card, field, &key);
            Act::Picked
        };
        if field.kind == Kind::Multi {
            open.query.clear();
            (open.lit, open.fresh, open.asked) = (None, true, false);
        } else {
            list.close();
        }
        ctx.request_repaint();
        return Some(act);
    }
    let (used, at) = ctx.input(|i| (i.pointer.any_pressed() || i.pointer.any_released(), i.pointer.interact_pos()));
    let own = at.is_some_and(|p| out.area.contains(p) || rect.contains(p));
    // A press on the list (its bar, its last line) takes the keyboard off the box; it comes back. So does
    // the press that found words without a tag.
    open.fresh |= used && (own || open.asked);
    let pressed_elsewhere = at.is_some() && !own && ctx.input(|i| i.pointer.primary_pressed());
    if pressed_elsewhere || ctx.input(|i| i.key_pressed(Key::Tab)) {
        ctx.request_repaint();
        return list.leave(field, card);
    }
    None
}

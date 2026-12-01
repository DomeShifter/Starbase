//! House style, step 1 (starsheets/docs/house-style.md, card 139): the new house pieces and the
//! component gallery. Reached as `house::…` (this file is a child module of house.rs).
//!
//! Every piece takes its colours from `deep_space` (via [`super::palette`]), its sizes from
//! `guide`, and registers a test-hook target for real-click tests.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use egui::{Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use serde_json::{Value, json};
use starbase_design::deep_space::{self, Palette};
use starbase_design::guide::{radius, space, text};

use super::{house_look, palette, target};
use crate::theme::{rgb, rgba};

/// Hit area of an icon button, a checkbox and a radio (house style: 40 px).
const HIT: f32 = 40.0;
/// One-line and two-line list rows.
const ROW_ONE: f32 = 48.0;
const ROW_TWO: f32 = 56.0;
/// The column a list row's leading icon sits in.
const LEAD: f32 = 56.0;
const GLYPH: f32 = 20.0;

fn c(h: starbase_design::Hex) -> Color32 {
    rgb(h)
}

/// `colour` at `percent` % opacity.
fn alpha(colour: Color32, percent: u8) -> Color32 {
    let [r, g, b, _] = colour.to_srgba_unmultiplied();
    rgba([r, g, b, (u16::from(percent) * 255 / 100) as u8])
}

fn shadow(level: deep_space::Shadow, p: &Palette) -> egui::epaint::Shadow {
    let a = (u16::from(level.alpha) * u16::from(p.shadow_percent) / 100).min(255) as u8;
    egui::epaint::Shadow { offset: [0, level.y], blur: level.blur, spread: 0, color: rgba([0, 0, 0, a]) }
}

fn small(ui: &mut Ui, s: &str, colour: Color32) -> egui::Response {
    ui.label(RichText::new(s).size(text::SMALL).color(colour))
}

/// Paints an icon from `crate::icons` in `colour`, centred in `rect`; a text glyph if there is none.
fn paint_icon(ui: &Ui, name: &str, fallback: &str, rect: Rect, colour: Color32) {
    match crate::icons::icon(name) {
        Some(img) => img.tint(colour).paint_at(ui, Rect::from_center_size(rect.center(), vec2(GLYPH, GLYPH))),
        None => {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, fallback, FontId::proportional(text::BODY), colour);
        }
    }
}

// ---------------------------------------------------------------- buttons

/// The confirming button of a confirm (house style "Danger"): `error` fill, `on_error` text. Never
/// red at rest anywhere else.
pub fn danger(label: &str) -> starbase_design::ui::Pill {
    let p = palette();
    starbase_design::ui::danger_button(&starbase_design::ui::Look { on_accent: c(p.on_error), ..house_look() }, label)
}

/// Low-emphasis action in and under lists: navy text, no edge, at least 64 × 36.
pub fn text_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label.to_string()).size(text::BODY).color(c(palette().accent)))
        .frame(false)
        .min_size(vec2(64.0, super::BUTTON_HEIGHT))
}

/// "+ Add folder": a text button with a plus icon, directly under its list (8 px above).
pub fn add_button(label: &str) -> egui::Button<'static> {
    let accent = c(palette().accent);
    let words = RichText::new(label.to_string()).size(text::BODY).color(accent);
    let b = match crate::icons::icon("add") {
        Some(img) => egui::Button::image_and_text(img.tint(accent).fit_to_exact_size(vec2(GLYPH, GLYPH)), words),
        None => egui::Button::new(RichText::new(format!("+ {label}")).size(text::BODY).color(accent)),
    };
    b.frame(false).min_size(vec2(64.0, super::BUTTON_HEIGHT))
}

// ---------------------------------------------------------------- icon buttons

/// What a row's icon button does (house style "Icon buttons").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Pencil: edit or rename.
    Edit,
    /// ✕: take it off this list (the thing itself stays).
    Remove,
    /// Bin: delete for good, or move to the bin.
    Delete,
    /// ⋮: more actions.
    More,
}

impl Action {
    pub const ALL: [Action; 4] = [Action::Edit, Action::Remove, Action::Delete, Action::More];

    fn icon(self) -> (&'static str, &'static str) {
        match self {
            Action::Edit => ("edit", "✏"),
            Action::Remove => ("close", "✕"),
            Action::Delete => ("delete", "🗑"),
            Action::More => ("more_vert", "⋮"),
        }
    }

    /// The name used in test-hook targets (`<row>:<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Action::Edit => "edit",
            Action::Remove => "remove",
            Action::Delete => "delete",
            Action::More => "more",
        }
    }
}

/// A row's icon button: 20 px glyph in a 40 px round hit area, `muted` at rest, `text` and a `pill`
/// circle on hover, a 2 px `focus` ring with the keyboard. `tip` is verb + object ("Remove from list").
pub fn row_action(ui: &mut Ui, target_name: &str, action: Action, tip: &str) -> egui::Response {
    let p = palette();
    let (rect, r) = ui.allocate_exact_size(vec2(HIT, HIT), Sense::click());
    let enabled = ui.is_enabled();
    let lit = enabled && (r.hovered() || r.is_pointer_button_down_on());
    if lit {
        let fill = if r.is_pointer_button_down_on() { alpha(c(p.text), deep_space::STATE_PRESSED) } else { c(p.pill) };
        ui.painter().circle_filled(rect.center(), HIT / 2.0, fill);
    }
    if r.has_focus() {
        ui.painter().circle_stroke(rect.center(), HIT / 2.0 - 1.0, Stroke::new(2.0, c(p.focus)));
    }
    let ink = if !enabled {
        alpha(c(p.text), deep_space::DISABLED_TEXT)
    } else if lit {
        c(p.text)
    } else {
        c(p.muted)
    };
    let (icon, glyph) = action.icon();
    paint_icon(ui, icon, glyph, rect, ink);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    target(ui.ctx(), target_name, rect);
    r.on_hover_text(tip)
}

// ---------------------------------------------------------------- sections

/// A full-width 1 px `line` divider between sections: 24 px above, 32 px below.
pub fn divider(ui: &mut Ui) {
    ui.add_space(space::XL);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, c(palette().line));
    ui.add_space(space::XXL);
}

/// A settings section: 16 px bold heading, one 12 px `muted` help line 4 px under it, then `body`
/// 16 px below. Split sections with [`divider`].
pub fn settings_section<R>(ui: &mut Ui, title: &str, help: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette();
    ui.label(RichText::new(title).size(text::SECTION_TITLE).strong().color(c(p.text)));
    if !help.is_empty() {
        ui.add_space(space::XS);
        small(ui, help, c(p.muted));
    }
    ui.add_space(space::L);
    body(ui)
}

// ---------------------------------------------------------------- lists

/// One outlined list card: 12 px corners, 1 px `line`, `chrome` fill; rows inside sit flush, split by lines.
pub fn list<R>(ui: &mut Ui, target_name: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette();
    let corner = CornerRadius::same(radius::LARGE);
    let out = Frame::new().fill(c(p.chrome)).corner_radius(corner).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.set_width(ui.available_width());
        body(ui)
    });
    // The edge goes on top of the rows: the last row's split line and hover fill would otherwise
    // paint over the bottom edge and rounded corners, so the card looked cut off under it.
    ui.painter().rect_stroke(out.response.rect, corner, Stroke::new(1.0, c(p.line)), egui::StrokeKind::Inside);
    target(ui.ctx(), target_name, out.response.rect);
    out.inner
}

/// The one line inside an empty list card ("No folders yet").
pub fn list_empty(ui: &mut Ui, line: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_ONE), Sense::hover());
    let font = FontId::proportional(text::BODY);
    ui.painter().text(pos2(rect.left() + space::L, rect.center().y), Align2::LEFT_CENTER, line, font, c(palette().muted));
}

/// One row of a [`list`].
pub struct Row<'a> {
    /// Leading icon (`crate::icons` name), in a 56 px column.
    pub icon: Option<&'a str>,
    pub name: &'a str,
    /// Second line (path, size); empty = a one-line (48 px) row.
    pub detail: &'a str,
    /// The second line is a problem ("Not available: …"): warning look in `error`.
    pub problem: bool,
    /// Icon buttons at the right, with their tooltips. At most 2 plus `More`.
    pub actions: &'a [(Action, &'a str)],
}

/// A top-down child for a row's words (name, optional second line 2 px under it), padded so the
/// block sits vertically centred in a row of height `h`: equal space above and below, level with the
/// icon and buttons. Main-axis centring does not reach a fixed-height child, so it is done by hand.
fn words_ui(ui: &mut Ui, rect: Rect, h: f32, two_lines: bool) -> Ui {
    let line = |size: f32| ui.fonts_mut(|f| f.row_height(&FontId::proportional(size)));
    let used = line(text::BODY) + if two_lines { 2.0 + line(text::SMALL) } else { 0.0 };
    let mut w = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
    w.spacing_mut().item_spacing.y = 2.0;
    w.add_space(((h - used) / 2.0).max(0.0));
    w
}

/// Draws a list row (48 px, 56 with a second line; whole row `pill` on hover) and returns the
/// action clicked. Targets: `<target_name>` for the row, `<target_name>:<action>` for each button.
pub fn list_row(ui: &mut Ui, target_name: &str, row: &Row) -> Option<Action> {
    let p = palette();
    let h = if row.detail.is_empty() { ROW_ONE } else { ROW_TWO };
    // Rows sit flush in the card, so only the first one starts at the card's top.
    let first = ui.cursor().top() <= ui.max_rect().top() + 0.5;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    if ui.is_enabled() && ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(rect, 0.0, c(p.pill));
    }
    // Split line ABOVE every row but the first: nothing is drawn under the last row, so no line
    // crosses the card's rounded bottom corners (card 139, light theme).
    if !first {
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, c(p.line)));
        target(ui.ctx(), &format!("{target_name}:divider"), Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 1.0)));
    }
    target(ui.ctx(), target_name, rect);
    let mut x = rect.left() + space::L;
    if let Some(icon) = row.icon {
        let lead = Rect::from_min_size(pos2(rect.left(), rect.top()), vec2(LEAD, h));
        paint_icon(ui, icon, "▪", lead, c(p.muted));
        x = rect.left() + LEAD;
    }
    let n = row.actions.len() as f32;
    let actions_w = if n > 0.0 { n * HIT + (n - 1.0) * space::S + space::L } else { space::L };
    let words = Rect::from_min_max(pos2(x, rect.top()), pos2((rect.right() - actions_w).max(x), rect.bottom()));
    let mut text_ui = words_ui(ui, words, h, !row.detail.is_empty());
    let mut block = text_ui.add(egui::Label::new(RichText::new(row.name).size(text::BODY).color(c(p.text))).truncate()).rect;
    if !row.detail.is_empty() {
        let (ink, prefix) = if row.problem { (c(p.error), "⚠ ") } else { (c(p.muted), "") };
        block =
            block.union(text_ui.add(egui::Label::new(RichText::new(format!("{prefix}{}", row.detail)).size(text::SMALL).color(ink)).truncate()).rect);
    }
    target(ui.ctx(), &format!("{target_name}:words"), block);
    let mut clicked = None;
    if !row.actions.is_empty() {
        let buttons = Rect::from_min_max(pos2(rect.right() - actions_w, rect.top()), pos2(rect.right() - space::L, rect.bottom()));
        let mut right = ui.new_child(UiBuilder::new().max_rect(buttons).layout(Layout::right_to_left(Align::Center)));
        right.spacing_mut().item_spacing.x = space::S;
        for (action, tip) in row.actions.iter().rev() {
            if row_action(&mut right, &format!("{target_name}:{}", action.name()), *action, tip).clicked() {
                clicked = Some(*action);
            }
        }
    }
    clicked
}

/// A list row (icon, name, second line, like [`list_row`]) with one secondary button at the
/// right instead of icon buttons, all centred on the row (design check F11). Target
/// `<target_name>` for the button.
pub fn list_button_row(ui: &mut Ui, target_name: &str, icon: Option<&str>, name: &str, detail: &str, button: &str, enabled: bool) -> egui::Response {
    let p = palette();
    let h = if detail.is_empty() { ROW_ONE } else { ROW_TWO };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, c(p.line)));
    let mut x = rect.left() + space::L;
    if let Some(icon) = icon {
        paint_icon(ui, icon, "\u{25aa}", Rect::from_min_size(rect.min, vec2(LEAD, h)), c(p.muted));
        x = rect.left() + LEAD;
    }
    let inner = Rect::from_min_max(pos2(x, rect.top()), pos2(rect.right() - space::L, rect.bottom()));
    let mut right = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    let r = right.add_enabled(enabled, crate::house::secondary(button));
    target(ui.ctx(), target_name, r.rect);
    let words = Rect::from_min_max(inner.min, pos2((r.rect.left() - space::S).max(x), inner.bottom()));
    let mut text_ui = ui.new_child(UiBuilder::new().max_rect(words).layout(Layout::top_down(Align::Min).with_main_align(Align::Center)));
    text_ui.spacing_mut().item_spacing.y = 2.0;
    if detail.is_empty() {
        let line = text_ui.fonts_mut(|f| f.row_height(&egui::FontId::proportional(text::BODY)));
        text_ui.add_space(((h - line) / 2.0).max(0.0));
    }
    text_ui.add(egui::Label::new(RichText::new(name).size(text::BODY).color(c(p.text))).truncate());
    if !detail.is_empty() {
        text_ui.add(egui::Label::new(RichText::new(detail).size(text::SMALL).color(c(p.muted))).truncate());
    }
    r
}

/// Confirm in the row (rare + large consequences, inside a settings list): the row turns into the
/// question, a `muted` line on what stays safe, Cancel (text button) and `action` as a danger
/// button. 56 px. `Some(true)` = confirmed, `Some(false)` = cancelled. Targets `<t>:confirm`, `<t>:cancel`.
pub fn confirm_inline(ui: &mut Ui, target_name: &str, question: &str, safe: &str, action: &str) -> Option<bool> {
    let p = palette();
    let first = ui.cursor().top() <= ui.max_rect().top() + 0.5;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_TWO), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, c(p.sel));
    if !first {
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, c(p.line)));
    }
    target(ui.ctx(), target_name, rect);
    let inner = rect.shrink2(vec2(space::L, 0.0));
    let mut out = None;
    let mut right = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = space::S;
    let yes = right.add(danger(action));
    target(ui.ctx(), &format!("{target_name}:confirm"), yes.rect);
    if yes.clicked() {
        out = Some(true);
    }
    let no = right.add(text_button("Cancel"));
    target(ui.ctx(), &format!("{target_name}:cancel"), no.rect);
    if no.clicked() {
        out = Some(false);
    }
    let left = Rect::from_min_max(inner.min, pos2((no.rect.left() - space::S).max(inner.left()), inner.bottom()));
    let mut words = words_ui(ui, left, ROW_TWO, !safe.is_empty());
    words.add(egui::Label::new(RichText::new(question).size(text::BODY).color(c(p.sel_text))).truncate());
    if !safe.is_empty() {
        words.add(egui::Label::new(RichText::new(safe).size(text::SMALL).color(c(p.muted))).truncate());
    }
    out
}

// ---------------------------------------------------------------- choices

/// A checkbox: 18 px box (4 px corners) in a 40 px hit area, `fill` with an `on` tick when on,
/// 2 px `outline` edge when off. The label is part of the hit area.
pub fn checkbox(ui: &mut Ui, on: &mut bool, label: &str) -> egui::Response {
    let p = palette();
    let enabled = ui.is_enabled();
    let ink = if enabled { c(p.text) } else { alpha(c(p.text), deep_space::DISABLED_TEXT) };
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(text::BODY), ink);
    let width = HIT + if label.is_empty() { 0.0 } else { galley.size().x + space::S };
    let (rect, mut r) = ui.allocate_exact_size(vec2(width, HIT), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let hit = Rect::from_min_size(rect.min, vec2(HIT, HIT));
    if enabled && r.hovered() {
        ui.painter().circle_filled(hit.center(), HIT / 2.0, alpha(c(p.text), deep_space::STATE_HOVER));
    }
    if r.has_focus() {
        ui.painter().circle_stroke(hit.center(), HIT / 2.0 - 1.0, Stroke::new(2.0, c(p.focus)));
    }
    let bx = Rect::from_center_size(hit.center(), vec2(18.0, 18.0));
    let corner = CornerRadius::same(radius::SMALL);
    if *on {
        let fill = if enabled { c(p.fill) } else { alpha(c(p.text), deep_space::DISABLED_TEXT) };
        ui.painter().rect_filled(bx, corner, fill);
        let tick = [pos2(bx.left() + 4.0, bx.center().y), pos2(bx.left() + 7.5, bx.bottom() - 5.0), pos2(bx.right() - 4.0, bx.top() + 5.0)];
        ui.painter().line(tick.to_vec(), Stroke::new(2.0, c(p.on)));
    } else {
        let edge = if enabled { c(p.outline) } else { alpha(c(p.text), deep_space::DISABLED_TEXT) };
        ui.painter().rect_stroke(bx.shrink(1.0), corner, Stroke::new(2.0, edge), egui::StrokeKind::Inside);
    }
    ui.painter().galley(pos2(hit.right(), rect.center().y - galley.size().y / 2.0), galley, ink);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, label));
    r
}

/// One of up to 5 choices that stay visible (more = a drop-down): 20 px radio in a 40 px hit area,
/// 48 px row (56 with a hint). Clicking anywhere on the row picks `value`.
pub fn radio_row(ui: &mut Ui, target_name: &str, current: &mut usize, value: usize, label: &str, hint: &str) -> egui::Response {
    let p = palette();
    let enabled = ui.is_enabled();
    let h = if hint.is_empty() { ROW_ONE } else { ROW_TWO };
    let (rect, mut r) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    if r.clicked() && *current != value {
        *current = value;
        r.mark_changed();
    }
    let picked = *current == value;
    let centre = pos2(rect.left() + HIT / 2.0, rect.center().y);
    if enabled && r.hovered() {
        ui.painter().circle_filled(centre, HIT / 2.0, alpha(c(p.text), deep_space::STATE_HOVER));
    }
    if r.has_focus() {
        ui.painter().circle_stroke(centre, HIT / 2.0 - 1.0, Stroke::new(2.0, c(p.focus)));
    }
    let mark = if !enabled {
        alpha(c(p.text), deep_space::DISABLED_TEXT)
    } else if picked {
        c(p.accent)
    } else {
        c(p.outline)
    };
    ui.painter().circle_stroke(centre, 9.0, Stroke::new(2.0, mark));
    if picked {
        ui.painter().circle_filled(centre, 5.0, mark);
    }
    let ink = if enabled { c(p.text) } else { alpha(c(p.text), deep_space::DISABLED_TEXT) };
    let words = Rect::from_min_max(pos2(rect.left() + HIT + space::S, rect.top()), rect.max);
    let mut w = ui.new_child(UiBuilder::new().max_rect(words).layout(Layout::top_down(Align::Min)));
    w.spacing_mut().item_spacing.y = 2.0;
    // Centre the words on the circle by hand (main-axis centring does not reach a fixed-height child).
    let line = |size: f32| ui.fonts_mut(|f| f.row_height(&FontId::proportional(size)));
    let used = line(text::BODY) + if hint.is_empty() { 0.0 } else { 2.0 + line(text::SMALL) };
    w.add_space(((h - used) / 2.0).max(0.0));
    w.add(egui::Label::new(RichText::new(label).size(text::BODY).color(ink)).truncate().selectable(false));
    if !hint.is_empty() {
        w.add(egui::Label::new(RichText::new(hint).size(text::SMALL).color(c(p.muted))).truncate().selectable(false));
    }
    target(ui.ctx(), target_name, rect);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, picked, label));
    r
}

// ---------------------------------------------------------------- field errors

/// Turns the next text fields' outline `error` (call inside a scope around the field).
pub fn mark_error(ui: &mut Ui) {
    let err = c(palette().error);
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_stroke = Stroke::new(1.0, err);
    w.hovered.bg_stroke = Stroke::new(1.0, err);
    ui.visuals_mut().selection.stroke = Stroke::new(2.0, err);
}

/// The 12 px `error` line right under a field. Nothing when `text` is empty.
pub fn field_error(ui: &mut Ui, text: &str) {
    if !text.is_empty() {
        ui.add_space(space::XS);
        small(ui, text, c(palette().error));
    }
}

// ---------------------------------------------------------------- snackbar

struct Snack {
    text: String,
    action: Option<String>,
    until: f64,
}

static SNACK: std::sync::Mutex<Option<Snack>> = std::sync::Mutex::new(None);

/// Shows a snackbar for something that already happened ("Moved to Reports"), bottom-left: 4 s,
/// 8 s with an action (Undo), and it stays while hovered. A new one replaces the old.
pub fn snackbar(ctx: &egui::Context, text: &str, action: Option<&str>) {
    let ms = if action.is_some() { deep_space::motion::SNACKBAR_ACTION } else { deep_space::motion::SNACKBAR };
    let until = ctx.input(|i| i.time) + f64::from(ms) / 1000.0;
    *SNACK.lock().unwrap_or_else(|e| e.into_inner()) = Some(Snack { text: text.to_string(), action: action.map(str::to_string), until });
    ctx.request_repaint();
}

/// The snackbar showing now, for the test hook: `{ "text", "action" }` or null.
pub fn snackbar_state() -> Value {
    match SNACK.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        Some(s) => json!({ "text": s.text, "action": s.action }),
        None => Value::Null,
    }
}

/// The snackbar's box: `toast_bg`, 8 px corners, elevation 1, 344–480 px wide, 48 high. Returns
/// the action's response, if it has one.
fn snack_body(ui: &mut Ui, p: &Palette, words: &str, action: Option<&str>) -> Option<egui::Response> {
    let mut out = None;
    Frame::new()
        .fill(c(p.toast_bg))
        .corner_radius(CornerRadius::same(radius::MEDIUM))
        .shadow(shadow(deep_space::shadow::MENU, p))
        .inner_margin(egui::Margin::symmetric(space::L as i8, 0))
        .show(ui, |ui| {
            ui.set_min_size(vec2(344.0 - 2.0 * space::L, ROW_ONE));
            ui.set_max_width(480.0 - 2.0 * space::L);
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(words).size(text::BODY).color(c(p.toast_text)));
                if let Some(a) = action {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let b = egui::Button::new(RichText::new(a).size(text::BODY).strong().color(c(p.toast_action))).frame(false);
                        out = Some(ui.add(b));
                    });
                }
            });
        });
    out
}

/// Draws the current snackbar, if any; true when its action (Undo) was clicked this frame (the
/// snackbar then closes). Call once a frame. Targets `snackbar`, `snackbar:action`.
pub fn show_snackbar(ctx: &egui::Context) -> bool {
    show_snackbar_in(ctx, None)
}

/// Like [`show_snackbar`], but anchored to the bottom-left of `inside` (a dialog), so the Undo
/// sits on the dialog's own edge instead of the window's (card 116).
pub fn show_snackbar_in(ctx: &egui::Context, inside: Option<egui::Rect>) -> bool {
    let now = ctx.input(|i| i.time);
    let (words, action) = {
        let mut snack = SNACK.lock().unwrap_or_else(|e| e.into_inner());
        match snack.as_ref() {
            Some(s) if now < s.until => (s.text.clone(), s.action.clone()),
            Some(_) => {
                *snack = None;
                return false;
            }
            None => return false,
        }
    };
    let p = palette();
    let mut clicked = false;
    let area = egui::Area::new(egui::Id::unique("house_snackbar")).order(egui::Order::Foreground);
    let area = match inside {
        Some(r) => area.pivot(Align2::LEFT_BOTTOM).fixed_pos(r.left_bottom() + vec2(space::L, -space::L)),
        None => area.anchor(Align2::LEFT_BOTTOM, vec2(space::XL, -space::XL)),
    };
    let area = area.show(ctx, |ui| {
        if let Some(r) = snack_body(ui, &p, &words, action.as_deref()) {
            target(ctx, "snackbar:action", r.rect);
            clicked = r.clicked();
        }
    });
    target(ctx, "snackbar", area.response.rect);
    let mut snack = SNACK.lock().unwrap_or_else(|e| e.into_inner());
    if clicked {
        *snack = None;
    } else if area.response.contains_pointer()
        && let Some(s) = snack.as_mut()
    {
        s.until = s.until.max(now + 1.0);
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(200));
    clicked
}

// ---------------------------------------------------------------- gallery

/// The gallery's forced states (`?gallery&test`): which one is showing.
pub const GALLERY_STATES: [&str; 3] = ["rest", "disabled", "error"];

#[derive(Default)]
struct Gallery {
    shown: bool,
    state: usize,
    checks: [bool; 2],
    radio: usize,
    switch: bool,
    field: String,
    confirming: bool,
    last: String,
}

static GALLERY: std::sync::Mutex<Option<Gallery>> = std::sync::Mutex::new(None);

fn with_gallery<R>(f: impl FnOnce(&mut Gallery) -> R) -> R {
    let mut g = GALLERY.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(|| Gallery { checks: [true, false], ..Default::default() }))
}

/// Whether the gallery page is showing (the test hook reports `screen: "gallery"`).
pub fn gallery_shown() -> bool {
    with_gallery(|g| g.shown)
}

/// The gallery's state for the test hook.
pub fn gallery_state() -> Value {
    with_gallery(|g| {
        json!({
            "state": GALLERY_STATES[g.state],
            "states": GALLERY_STATES,
            "checks": g.checks,
            "radio": g.radio,
            "switch": g.switch,
            "confirming": g.confirming,
            "field": g.field,
            "last": g.last,
            "columns": ["light", "dark"],
        })
    })
}

/// WCAG contrast of two palette colours, for the swatches (the shared rule in the design crate).
fn contrast(a: starbase_design::Hex, b: starbase_design::Hex) -> f32 {
    starbase_design::contrast(a, b)
}

/// The hidden component gallery (`?gallery` with the test hook on, no menu entry): every house piece
/// in light and dark side by side, in the state picked at the top. Targets are `gallery:<mode>:<piece>`.
pub fn gallery(ui: &mut Ui) {
    with_gallery(|g| g.shown = true);
    let was_dark = crate::theme::photo_dark();
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(ui.max_rect(), 0.0, c(deep_space::LIGHT.bg));
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        ui.add_space(space::L);
        ui.horizontal(|ui| {
            ui.add_space(space::XL);
            ui.label(RichText::new("House style gallery").size(text::PAGE_TITLE).color(c(deep_space::LIGHT.text)));
            ui.add_space(space::XL);
            let state = with_gallery(|g| g.state);
            for (i, name) in GALLERY_STATES.iter().enumerate() {
                let b = if i == state { ui.add(super::primary(name)) } else { ui.add(super::secondary(name)) };
                target(&ctx, &format!("gallery:state:{name}"), b.rect);
                if b.clicked() {
                    with_gallery(|g| g.state = i);
                }
            }
        });
        ui.add_space(space::L);
        ui.horizontal_top(|ui| {
            for dark in [false, true] {
                crate::theme::set_photo_dark(dark);
                ui.vertical(|ui| column(ui, dark));
            }
        });
    });
    crate::theme::set_photo_dark(was_dark);
    show_snackbar(&ctx);
}

/// One gallery column (light or dark).
fn column(ui: &mut Ui, dark: bool) {
    let p = deep_space::palette(dark);
    let mode = if dark { "dark" } else { "light" };
    let ctx = ui.ctx().clone();
    let t = |piece: &str| format!("gallery:{mode}:{piece}");
    Frame::new().fill(c(p.bg)).inner_margin(egui::Margin::same(space::XL as i8)).show(ui, |ui| {
        ui.set_width(520.0);
        if dark {
            ui.visuals_mut().dark_mode = true;
        }
        let state = with_gallery(|g| g.state);
        if GALLERY_STATES[state] == "disabled" {
            ui.disable();
        }
        ui.label(RichText::new(if dark { "Dark (also Photos)" } else { "Light" }).size(text::SECTION_TITLE).strong().color(c(p.text)));
        ui.add_space(space::S);
        // Type: the six sizes.
        for (name, size) in [
            ("Page title 22", text::PAGE_TITLE),
            ("File name 18", text::FILE_NAME),
            ("Section 16", text::SECTION_TITLE),
            ("Body 14", text::BODY),
            ("Small 12", text::SMALL),
            ("Tiny 11", text::TINY),
        ] {
            ui.label(RichText::new(name).size(size).color(c(p.text)));
        }
        divider(ui);
        // Palette swatches with their contrast on the page.
        ui.horizontal_wrapped(|ui| {
            for (name, h) in [
                ("accent", p.accent),
                ("text", p.text),
                ("muted", p.muted),
                ("outline", p.outline),
                ("error", p.error),
                ("success", p.success),
                ("warning", p.warning),
                ("focus", p.focus),
            ] {
                let (rect, _) = ui.allocate_exact_size(vec2(56.0, 40.0), Sense::hover());
                ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(56.0, 20.0)), CornerRadius::same(radius::SMALL), c(h));
                let words = format!("{name} {:.1}", contrast(h, p.bg));
                ui.painter().text(pos2(rect.left(), rect.bottom()), Align2::LEFT_BOTTOM, words, FontId::proportional(text::TINY), c(p.muted));
            }
        });
        divider(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            for (piece, r) in [
                ("primary", ui.add(super::primary("Save"))),
                ("secondary", ui.add(super::secondary("Cancel"))),
                ("text_button", ui.add(text_button("Restore"))),
                ("danger", ui.add(danger("Remove"))),
            ] {
                target(&ctx, &t(piece), r.rect);
                if r.clicked() {
                    with_gallery(|g| g.last = t(piece));
                }
            }
        });
        ui.horizontal(|ui| {
            for a in Action::ALL {
                if row_action(ui, &t(&format!("row_action:{}", a.name())), a, a.name()).clicked() {
                    with_gallery(|g| g.last = t(&format!("row_action:{}", a.name())));
                }
            }
        });
        divider(ui);
        settings_section(ui, "Folders", "Starbase shows files from these folders. Your files stay where they are.", |ui| {
            let confirming = with_gallery(|g| g.confirming);
            list(ui, &t("list"), |ui| {
                let acts = [(Action::Edit, "Change folder"), (Action::Remove, "Remove from list")];
                if let Some(a) =
                    list_row(ui, &t("list_row:0"), &Row { icon: Some("folder"), name: "Photos", detail: "/Photos", problem: false, actions: &acts })
                {
                    with_gallery(|g| {
                        g.last = t(&format!("list_row:0:{}", a.name()));
                        g.confirming = a == Action::Remove;
                    });
                }
                if confirming {
                    if let Some(yes) =
                        confirm_inline(ui, &t("confirm_inline"), "Take \"Music\" off this list?", "Your files stay where they are.", "Remove")
                    {
                        with_gallery(|g| {
                            g.confirming = false;
                            g.last = t(if yes { "confirm_inline:confirm" } else { "confirm_inline:cancel" });
                        });
                        if yes {
                            snackbar(&ctx, "Removed \"Music\" from the list", Some("Undo"));
                        }
                    }
                } else if let Some(a) = list_row(
                    ui,
                    &t("list_row:1"),
                    &Row { icon: Some("folder"), name: "Music", detail: "Not available: the folder was moved", problem: true, actions: &acts },
                ) {
                    with_gallery(|g| {
                        g.last = t(&format!("list_row:1:{}", a.name()));
                        g.confirming = a == Action::Remove;
                    });
                }
            });
            ui.add_space(space::S);
            let r = ui.add(add_button("Add folder"));
            target(&ctx, &t("add_button"), r.rect);
            if r.clicked() {
                with_gallery(|g| g.last = t("add_button"));
            }
        });
        ui.add_space(space::S);
        list(ui, &t("list_empty"), |ui| list_empty(ui, "No folders yet"));
        divider(ui);
        settings_section(ui, "Choices", "", |ui| {
            let (mut checks, mut radio, mut sw) = with_gallery(|g| (g.checks, g.radio, g.switch));
            ui.horizontal(|ui| {
                for (i, label) in ["Include sub-folders", "Show hidden files"].iter().enumerate() {
                    let r = checkbox(ui, &mut checks[i], label);
                    target(&ctx, &t(&format!("checkbox:{i}")), r.rect);
                }
            });
            for (i, (label, hint)) in [("Match system", "Follows the browser"), ("Light", ""), ("Dark", "")].iter().enumerate() {
                radio_row(ui, &t(&format!("radio_row:{i}")), &mut radio, i, label, hint);
            }
            super::switch_row(ui, &t("switch"), "Show thumbnails", "Pictures instead of icons", &mut sw, true);
            with_gallery(|g| {
                g.checks = checks;
                g.radio = radio;
                g.switch = sw;
            });
        });
        divider(ui);
        settings_section(ui, "Field", "", |ui| {
            let error = GALLERY_STATES[state] == "error";
            let mut field = with_gallery(|g| std::mem::take(&mut g.field));
            ui.scope(|ui| {
                if error {
                    mark_error(ui);
                }
                let r = super::text_box(ui, &t("field"), &mut field, "Folder name");
                target(&ctx, &t("field"), r.rect);
            });
            field_error(ui, if error { "Enter a folder name" } else { "" });
            with_gallery(|g| g.field = field);
        });
        divider(ui);
        // The snackbar as it looks (the live one shows bottom-left after "Remove").
        if let Some(r) = snack_body(ui, &p, "Moved to Reports", Some("Undo")) {
            target(&ctx, &t("snackbar:action"), r.rect);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    fn targets(h: &Harness<'_>) -> Value {
        super::super::targets(&h.ctx)
    }

    /// Two-line rows: the words block is centred in the row (card 139: the name touched the top).
    #[test]
    fn two_line_row_words_are_centred() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 2400.0)).build_ui(gallery);
        h.run();
        let t = targets(&h);
        let y = |k: &str| t[k][1].as_f64().unwrap_or_else(|| panic!("{k} missing"));
        let mut seen = 0;
        for key in t.as_object().unwrap().keys().filter(|k| k.ends_with("list_row:0") || k.ends_with("list_row:1")) {
            let off = y(&format!("{key}:words")) - y(key);
            assert!(off.abs() <= 1.0, "{key}: words sit {off} px off the row centre");
            seen += 1;
        }
        assert!(seen >= 2, "no list rows in the gallery");
    }

    /// Dividers go between rows only: none above the first row and none under the last one, so
    /// no line crosses the card's rounded corners (card 139), in light and dark.
    #[test]
    fn list_dividers_only_between_rows() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 2400.0)).build_ui(gallery);
        h.run();
        let t = targets(&h);
        for mode in ["light", "dark"] {
            let y = |k: &str| t[&format!("gallery:{mode}:{k}")][1].as_f64().unwrap_or_else(|| panic!("{mode} {k} missing"));
            assert!(t.get(format!("gallery:{mode}:list_row:0:divider")).is_none(), "{mode}: line above the first row");
            let (d, r0, r1) = (y("list_row:1:divider"), y("list_row:0"), y("list_row:1"));
            assert!(d > r0 && d < r1, "{mode}: divider {d} not between rows {r0} and {r1}");
        }
    }

    /// The gallery draws every step-1 piece in both columns, each with a test-hook target.
    #[test]
    fn gallery_shows_every_piece_light_and_dark() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 2400.0)).build_ui(gallery);
        h.run();
        let t = targets(&h);
        let pieces = [
            "primary",
            "secondary",
            "text_button",
            "danger",
            "row_action:edit",
            "row_action:remove",
            "row_action:delete",
            "row_action:more",
            "list",
            "list_row:0",
            "list_row:0:edit",
            "list_row:0:remove",
            "list_row:1",
            "list_empty",
            "add_button",
            "checkbox:0",
            "checkbox:1",
            "radio_row:0",
            "radio_row:2",
            "switch",
            "field",
            "snackbar:action",
        ];
        let mut missing = Vec::new();
        for mode in ["light", "dark"] {
            for piece in pieces {
                let name = format!("gallery:{mode}:{piece}");
                if t.get(&name).is_none() {
                    missing.push(name);
                }
            }
        }
        assert!(missing.is_empty(), "missing from the gallery: {missing:?}");
        assert!(gallery_shown());
        assert_eq!(gallery_state()["columns"], json!(["light", "dark"]));
        // The page's own look is restored after the dark column.
        assert!(!crate::theme::photo_dark());
    }

    /// Main buttons are navy in both looks; danger uses `error` with `on_error` text.
    #[test]
    fn buttons_use_the_navy_tokens() {
        crate::theme::set_photo_dark(false);
        assert_eq!(super::super::house_look().accent, rgb(deep_space::LIGHT.fill));
        assert_eq!(super::super::house_look().on_accent, rgb(deep_space::LIGHT.on));
        crate::theme::set_photo_dark(true);
        assert_eq!(super::super::house_look().accent, rgb(deep_space::DARK.fill));
        assert_eq!(super::super::house_look().danger, rgb(deep_space::DARK.error));
        crate::theme::set_photo_dark(false);
    }

    /// A snackbar with Undo lasts 8 s, a plain one 4 s; a new one replaces the old.
    #[test]
    fn snackbar_replaces_and_reports() {
        let ctx = egui::Context::default();
        snackbar(&ctx, "Link copied", None);
        assert_eq!(snackbar_state()["text"], "Link copied");
        snackbar(&ctx, "Moved to Reports", Some("Undo"));
        assert_eq!(snackbar_state(), json!({ "text": "Moved to Reports", "action": "Undo" }));
        let until = SNACK.lock().unwrap().as_ref().map(|s| s.until).unwrap_or_default();
        assert!((until - 8.0).abs() < 0.5, "Undo snackbar lasts 8 s, got {until}");
        *SNACK.lock().unwrap() = None;
    }

    /// Clicking a radio row picks it; clicking a checkbox flips it.
    #[test]
    fn radio_and_checkbox_respond_to_clicks() {
        use egui_kittest::kittest::Queryable;
        let mut state = (0usize, false);
        let mut h = Harness::builder().with_size(vec2(600.0, 300.0)).build_ui_state(
            |ui, s: &mut (usize, bool)| {
                radio_row(ui, "r0", &mut s.0, 0, "First", "");
                radio_row(ui, "r1", &mut s.0, 1, "Second", "");
                checkbox(ui, &mut s.1, "Tick me");
            },
            state,
        );
        h.run();
        h.get_all_by_label("Second").next().expect("the Second row").click();
        h.run();
        h.get_by_label("Tick me").click();
        h.run();
        state = *h.state();
        assert_eq!(state, (1, true));
    }

    /// One colour per person: the shared avatar's initial is readable (4.5:1) on its colour in
    /// light and dark, and the same person gets the same colour each time.
    #[test]
    fn avatar_initials_readable_light_and_dark() {
        use egui_kittest::kittest::Queryable;
        use starbase_design::people;
        for dark in [false, true] {
            let mut h = Harness::builder().with_size(vec2(400.0, 120.0)).build_ui(move |ui| {
                ui.ctx().set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
                ui.horizontal(|ui| {
                    starbase_design::ui::avatar(ui, "Ada Lovelace", "", 32.0);
                    starbase_design::ui::avatar(ui, "Old Orange", "#E37400", 32.0);
                });
            });
            h.run();
            h.get_by_label("Avatar Ada Lovelace");
            let drawn = starbase_design::ui::avatars_drawn();
            for (name, css) in &drawn {
                let fill = people::parse(css).unwrap();
                assert!(people::contrast(fill, people::INITIALS) >= 4.5, "{name} {css} (dark {dark})");
            }
            let ada = drawn.iter().find(|d| d.0 == "Ada Lovelace").unwrap();
            assert_eq!(people::parse(&ada.1), Some(people::person_colour("Ada Lovelace")));
        }
    }
}

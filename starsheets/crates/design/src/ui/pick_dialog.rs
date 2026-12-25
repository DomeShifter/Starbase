//! A medium dialog with a title, a close X, a dim line and any body (card 260 Compare details),
//! and the choice row it lists: a radio, the value, a dim note and a dim right-hand label in a
//! rounded box, filled when chosen. Shared so any app's "pick one value per field" uses the same.

use super::*;

/// What [`pick_dialog`] drew and whether it should close (X, Escape, a click on the dim page).
pub struct PickDialogOut<R> {
    pub inner: R,
    pub rect: Rect,
    pub dismiss: bool,
}

/// The dialog, `width` wide: title + close X on the top row, `line` under it (dim), then `body`.
pub fn pick_dialog<R>(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    width: f32,
    title: &str,
    line: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> PickDialogOut<R> {
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
    let w = width.min(ctx.content_rect().width() - 2.0 * space::XL);
    let mut closed = false;
    let shown = egui::Modal::new(egui::Id::unique(("starbase_pick_dialog", id))).frame(frame).backdrop_color(scrim()).show(ctx, |ui| {
        ui.set_width(w);
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(text::TITLE).color(look.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                closed = close_button(ui, look, "dialog").clicked();
            });
        });
        if !line.is_empty() {
            ui.label(RichText::new(line).size(text::BODY).color(look.dim));
        }
        ui.add_space(space::M);
        body(ui)
    });
    PickDialogOut { rect: shown.response.rect, dismiss: closed || shown.should_close(), inner: shown.inner }
}

/// One choice: a radio, `main` (strong when chosen), a dim `note` after it and a dim `right` label
/// at the right edge, in a full-width rounded box (filled `look.selected` when `on`).
pub fn choice_row(ui: &mut Ui, look: &Look, on: bool, main: &str, note: &str, right: &str) -> Response {
    let h = 40.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let p = ui.painter_at(rect.expand(1.0));
    let r = CornerRadius::same(8);
    if on {
        p.rect_filled(rect, r, look.selected);
    } else {
        let fill = if resp.hovered() { look.hover } else { Color32::TRANSPARENT };
        p.rect(rect, r, fill, Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
    }
    let c = egui::pos2(rect.left() + 20.0, rect.center().y);
    p.circle_stroke(c, 8.0, Stroke::new(1.5, if on { look.accent } else { look.dim }));
    if on {
        p.circle_filled(c, 4.5, look.accent);
    }
    let font = egui::FontId::proportional(text::BODY);
    let g = p.layout_no_wrap(main.to_string(), font.clone(), look.text);
    let x = rect.left() + 44.0;
    let main_w = g.size().x;
    p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, look.text);
    let small = egui::FontId::proportional(text::NOTE);
    if !note.is_empty() {
        p.text(egui::pos2(x + main_w + space::L, rect.center().y), egui::Align2::LEFT_CENTER, note, small.clone(), look.dim);
    }
    if !right.is_empty() {
        p.text(egui::pos2(rect.right() - space::L, rect.center().y), egui::Align2::RIGHT_CENTER, right, small, look.dim);
    }
    resp
}

/// One of a few choices side by side, `width` wide: a radio, `main` in bold, a dim `note` under it and
/// example tags. The chosen one has the accent frame.
pub fn choice_card(ui: &mut Ui, look: &Look, width: f32, on: bool, main: &str, note: &str, tags: &[&str]) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 102.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, main));
    let p = ui.painter_at(rect);
    let fill = if resp.hovered() && !on { look.hover } else { Color32::TRANSPARENT };
    let frame = if on { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    p.rect(rect, CornerRadius::same(8), fill, frame, egui::StrokeKind::Inside);
    let c = rect.min + vec2(23.0, 22.0);
    p.circle_stroke(c, 9.0, Stroke::new(2.0, if on { look.accent } else { look.dim }));
    if on {
        p.circle_filled(c, 5.0, look.accent);
    }
    let x = rect.left() + 43.0;
    p.text(egui::pos2(x, c.y), egui::Align2::LEFT_CENTER, main, crate::header::bold(ui.ctx(), text::BODY), look.text);
    p.text(egui::pos2(x, rect.top() + 47.0), egui::Align2::LEFT_CENTER, note, egui::FontId::proportional(text::NOTE), look.dim);
    let mut at = egui::pos2(x, rect.top() + 77.0);
    for name in tags {
        let tag = Tag { name: (*name).into(), ..Tag::default() };
        super::chip::paint_tag(ui, look, at, &tag, rect.right() - space::S - at.x);
        at.x += tag_width(ui, look, &tag, false) + space::S;
    }
    resp
}

/// A plain line for a detail that has one value only (nothing to choose): the value, a quieter
/// note after it, and where it came from at the right. `colour` (green for an added value, with
/// the "+" the caller put in front) replaces the text colour.
pub fn detail_line(ui: &mut Ui, look: &Look, main: &str, note: &str, right: &str, colour: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let p = ui.painter_at(rect);
    let colour = colour.unwrap_or(look.text);
    let g = p.layout_no_wrap(main.to_string(), egui::FontId::proportional(text::BODY), colour);
    let x = rect.left() + 24.0;
    let w = g.size().x;
    p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, colour);
    let small = egui::FontId::proportional(text::NOTE);
    if !note.is_empty() {
        p.text(egui::pos2(x + w + space::L, rect.center().y), egui::Align2::LEFT_CENTER, note, small.clone(), look.dim);
    }
    if !right.is_empty() {
        p.text(egui::pos2(rect.right() - space::L, rect.center().y), egui::Align2::RIGHT_CENTER, right, small, look.dim);
    }
    resp
}

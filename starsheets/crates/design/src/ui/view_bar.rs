//! The dark viewer bar's buttons and the Info panel's pieces (card-info option A), shared by
//! Photos' viewer and (later) Drive's details panel: a 40 px round toggle, a 40 px pill (icon + word,
//! or the icon alone when narrow), a section heading with an accent icon, and a label/value row.
//!
//! Icons are painted by the caller (`paint`: painter, square, colour), so each app keeps its own
//! icon set; [`share_icon`] is the shared Share drawing (three connected nodes, as in the header).

use crate::current::{house, size, space, text};
use egui::{Color32, CornerRadius, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

const fn rgb(hex: crate::Hex) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Text on the viewer bar.
pub const VIEW_TEXT: Color32 = rgb(house::VIEW_BAR_TEXT);
/// Secondary text and labels on the viewer bar.
pub const VIEW_DIM: Color32 = rgb(house::VIEW_BAR_DIM);
/// Links and the accent on the viewer bar.
pub const VIEW_LINK: Color32 = rgb(house::VIEW_BAR_LINK);
const HOVER: Color32 = rgb(house::VIEW_BAR_BTN_HOVER);
const ON: Color32 = rgb(house::VIEW_BAR_ON);
const OUTLINE: Color32 = rgb(house::VIEW_BAR_OUTLINE);
const HEAD: Color32 = rgb(house::VIEW_BAR_HEAD);

/// Paints an icon into a square in a colour.
pub type PaintIcon<'a> = &'a dyn Fn(&Ui, Rect, Color32);

/// The shared Share icon (three connected nodes), for [`view_bar_pill`] / [`view_bar_round`].
pub fn share_icon(ui: &Ui, r: Rect, c: Color32) {
    crate::header::nodes(ui.painter(), r, c);
}

/// A magnifying glass (search boxes), centred in `r`.
pub fn search_icon(ui: &Ui, r: Rect, c: Color32) {
    let s = r.width().min(r.height());
    let stroke = Stroke::new((s * 0.09).max(1.5), c);
    let centre = r.center() - egui::vec2(s * 0.08, s * 0.08);
    let rad = s * 0.27;
    ui.painter().circle_stroke(centre, rad, stroke);
    let d = std::f32::consts::FRAC_1_SQRT_2;
    let a = centre + egui::vec2(rad * d, rad * d);
    ui.painter().line_segment([a, a + egui::vec2(s * 0.2, s * 0.2)], stroke);
}

/// Two linked chain loops (Copy link), centred in `r`.
pub fn link_icon(ui: &Ui, r: Rect, c: Color32) {
    let s = r.width().min(r.height());
    let loop_size = egui::vec2(s * 0.5, s * 0.36);
    let stroke = Stroke::new((s * 0.09).max(1.5), c);
    let p = ui.painter();
    for dx in [-0.2, 0.2] {
        let b = Rect::from_center_size(r.center() + egui::vec2(s * dx, 0.0), loop_size);
        p.rect_stroke(b, CornerRadius::same((loop_size.y / 2.0) as u8), stroke, egui::StrokeKind::Middle);
    }
}

/// A downward arrow onto a tray (Download), centred in `r`.
pub fn download_icon(ui: &Ui, r: Rect, c: Color32) {
    let s = r.width().min(r.height());
    let stroke = Stroke::new((s * 0.09).max(1.5), c);
    let p = ui.painter();
    let at = |x: f32, y: f32| r.center() + vec2(s * x, s * y);
    p.line_segment([at(0.0, -0.28), at(0.0, 0.14)], stroke);
    p.line_segment([at(-0.17, -0.03), at(0.0, 0.14)], stroke);
    p.line_segment([at(0.17, -0.03), at(0.0, 0.14)], stroke);
    p.line_segment([at(-0.26, 0.28), at(0.26, 0.28)], stroke);
}

/// A globe (Public link: anyone on the internet), centred in `r`.
pub fn globe_icon(ui: &Ui, r: Rect, c: Color32) {
    let s = r.width().min(r.height());
    let stroke = Stroke::new((s * 0.09).max(1.5), c);
    let rad = s * 0.42;
    let p = ui.painter();
    p.circle_stroke(r.center(), rad, stroke);
    p.line_segment([r.center() - vec2(rad, 0.0), r.center() + vec2(rad, 0.0)], stroke);
    let meridian: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::TAU * (i as f32 / 16.0);
            pos2(r.center().x + a.cos() * rad * 0.45, r.center().y + a.sin() * rad)
        })
        .collect();
    p.add(egui::Shape::closed_line(meridian, stroke));
}

/// Two people (General access open to everyone signed in here), centred in `r`.
pub fn group_icon(ui: &Ui, r: Rect, c: Color32) {
    let s = r.width().min(r.height());
    let p = ui.painter();
    for (dx, k) in [(-0.2, 0.85), (0.2, 1.0)] {
        let x = r.center().x + s * dx;
        p.circle_filled(pos2(x, r.center().y - s * 0.16 * k), s * 0.13 * k, c);
        let body = Rect::from_center_size(pos2(x, r.center().y + s * 0.22), vec2(s * 0.34 * k, s * 0.2));
        p.rect_filled(body, CornerRadius::same((s * 0.1) as u8), c);
    }
}

/// A padlock (owner row, General access "Restricted", Link settings), centred in `r`.
pub fn lock_icon(ui: &Ui, r: Rect, c: Color32) {
    let s = r.width().min(r.height());
    let body = Rect::from_center_size(r.center() + egui::vec2(0.0, s * 0.14), egui::vec2(s * 0.62, s * 0.46));
    let p = ui.painter();
    p.rect_filled(body, CornerRadius::same((s * 0.08) as u8), c);
    let arc = Rect::from_center_size(egui::pos2(body.center().x, body.top() - s * 0.08), egui::vec2(s * 0.38, s * 0.34));
    let pts: Vec<egui::Pos2> = (0..=12)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 12.0);
            egui::pos2(arc.center().x - a.cos() * arc.width() / 2.0, arc.center().y - a.sin() * arc.height() / 2.0)
        })
        .collect();
    let mut shackle = vec![egui::pos2(arc.left(), body.top())];
    shackle.extend(pts);
    shackle.push(egui::pos2(arc.right(), body.top()));
    p.add(egui::Shape::line(shackle, Stroke::new((s * 0.1).max(1.5), c)));
}

fn round() -> CornerRadius {
    CornerRadius::same((size::VIEW_BAR_BTN / 2.0) as u8)
}

/// The hover fill and focus ring every viewer bar control shares.
fn back(ui: &Ui, r: &Response, fill: Option<Color32>) {
    if let Some(f) = fill.or(r.hovered().then_some(HOVER)) {
        ui.painter().rect_filled(r.rect, round(), f);
    }
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, round(), Stroke::new(2.0, VIEW_LINK), StrokeKind::Outside);
    }
}

/// A 40 px round toggle: on = navy fill and an accent icon, off = no fill and a white icon.
pub fn view_bar_round(ui: &mut Ui, paint: PaintIcon<'_>, tip: &str, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size::VIEW_BAR_BTN, size::VIEW_BAR_BTN), Sense::click());
    let r = r.on_hover_text(tip);
    back(ui, &r, on.then_some(ON));
    paint(ui, Rect::from_center_size(rect.center(), vec2(size::ICON, size::ICON)), if on { VIEW_LINK } else { VIEW_TEXT });
    r
}

/// The width a [`view_bar_pill`] takes.
pub fn view_bar_pill_width(width: f32, words: bool) -> f32 {
    if words { width } else { size::VIEW_BAR_BTN }
}

/// A 40 px pill: icon + word (`width` wide), or the icon alone in a 40 px circle when `words` is
/// false. `outline`: a 1 px grey outline (Edit; never drawn "selected").
pub fn view_bar_pill(ui: &mut Ui, paint: PaintIcon<'_>, label: &str, width: f32, tip: &str, outline: bool, words: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(view_bar_pill_width(width, words), size::VIEW_BAR_BTN), Sense::click());
    let r = r.on_hover_text(tip);
    back(ui, &r, None);
    if outline {
        ui.painter().rect_stroke(rect.shrink(0.5), round(), Stroke::new(1.0, OUTLINE), StrokeKind::Inside);
    }
    let pad = space::M;
    let icon_at = if words { rect.left() + pad + size::ICON / 2.0 } else { rect.center().x };
    paint(ui, Rect::from_center_size(pos2(icon_at, rect.center().y), vec2(size::ICON, size::ICON)), VIEW_TEXT);
    if words {
        let x = rect.left() + pad + size::ICON + size::VIEW_BAR_GAP;
        ui.painter().text(pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(text::LABEL), VIEW_TEXT);
    }
    r
}

/// An Info panel section heading: accent icon, then the heading (15 px, strong, light grey).
pub fn info_heading(ui: &mut Ui, heading: &str, paint: PaintIcon<'_>) -> Response {
    ui.add_space(space::L);
    let r = ui
        .horizontal(|h| {
            h.spacing_mut().item_spacing.x = space::S;
            let (r, _) = h.allocate_exact_size(vec2(size::INFO_HEAD_ICON, size::INFO_HEAD_ICON), Sense::hover());
            paint(h, r, VIEW_LINK);
            h.label(RichText::new(heading).size(text::INFO_HEAD).strong().color(HEAD));
        })
        .response;
    ui.add_space(space::M);
    r
}

/// One Info panel row: the dim label in an 88 px column, then `value` fills the rest.
pub fn info_row<R>(ui: &mut Ui, label: &str, value: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_top(|row| {
        row.spacing_mut().item_spacing.x = 0.0;
        let (lab, _) = row.allocate_exact_size(vec2(size::INFO_LABEL_W, text::BODY + space::XS), Sense::hover());
        row.painter().text(pos2(lab.left(), lab.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(text::NOTE), VIEW_DIM);
        row.vertical(|val| {
            val.set_width(val.available_width());
            val.spacing_mut().item_spacing.y = space::XS;
            value(val)
        })
        .inner
    })
    .inner
}

/// A plain Info value (wraps), which can be copied.
pub fn info_text(ui: &mut Ui, v: &str) -> Response {
    ui.add(super::copyable(RichText::new(v).size(text::BODY).color(VIEW_TEXT)).wrap())
}

/// A small grey line under an Info value.
pub fn info_note(ui: &mut Ui, v: &str) -> Response {
    ui.label(RichText::new(v).size(text::NOTE).color(VIEW_DIM))
}

/// An Info value that is a link: accent colour, hand pointer, underlined under the pointer.
pub fn info_link(ui: &mut Ui, v: &str) -> Response {
    let r = ui.add(egui::Label::new(RichText::new(v).size(text::BODY).color(VIEW_LINK)).sense(Sense::click()));
    link_hover(ui, r, v)
}

/// The link look (hand pointer, underline on hover) for any response, e.g. an icon + name row; `name` says
/// where it goes.
pub fn link_hover(ui: &Ui, r: Response, name: &str) -> Response {
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, ui.is_enabled(), name));
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.hovered() {
        ui.painter().hline(r.rect.x_range(), r.rect.bottom(), Stroke::new(1.0, VIEW_LINK));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, f: &mut dyn FnMut(&mut Ui)) {
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 200.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| f(ui));
        out.textures_delta.clear();
    }

    #[test]
    fn bar_buttons_are_40_px_and_click() {
        let ctx = egui::Context::default();
        let mut rects = Vec::new();
        let mut clicks = 0;
        let mut run = |events: Vec<egui::Event>, rects: &mut Vec<Rect>, clicks: &mut i32| {
            frame(&ctx, events, &mut |ui| {
                ui.horizontal(|h| {
                    let a = view_bar_round(h, &share_icon, "Info", true);
                    let b = view_bar_pill(h, &share_icon, "Share", 100.0, "Share", false, true);
                    let c = view_bar_pill(h, &share_icon, "Edit", 100.0, "Edit", true, false);
                    *clicks += i32::from(a.clicked());
                    *rects = vec![a.rect, b.rect, c.rect];
                });
            });
        };
        run(vec![], &mut rects, &mut clicks);
        assert_eq!(rects[0].size(), vec2(40.0, 40.0));
        assert_eq!(rects[1].size(), vec2(100.0, 40.0));
        assert_eq!(rects[2].size(), vec2(40.0, 40.0), "narrow pill = icon only");
        let at = rects[0].center();
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        run(vec![egui::Event::PointerMoved(at), press(true)], &mut rects, &mut clicks);
        run(vec![press(false)], &mut rects, &mut clicks);
        assert_eq!(clicks, 1, "the round toggle clicks");
    }

    #[test]
    fn info_row_puts_value_after_label_column() {
        let ctx = egui::Context::default();
        let mut got = Rect::NOTHING;
        frame(&ctx, vec![], &mut |ui| {
            info_heading(ui, "Details", &share_icon);
            got = info_row(ui, "Size", |v| info_text(v, "3 MB").rect);
        });
        assert!(got.left() >= size::INFO_LABEL_W, "value starts after the 88 px label column: {got:?}");
    }
}

/// A tag chip on the dark Info panel (card-info option A): the word in a round outline and, when
/// `removable`, a small × inside it. Returns the chip and the × (None when not removable).
pub fn info_chip(ui: &mut Ui, label: &str, removable: bool) -> (Response, Option<Response>) {
    let mut x = None;
    // A chip never wraps inside itself: when it will not fit the rest of the row, the whole chip
    // starts the next row (the frame's insides would otherwise inherit the row's wrapping).
    let word_w = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(text::NOTE), VIEW_TEXT).size().x;
    let chip_w = space::M + word_w + if removable { space::XS + 20.0 + space::XS } else { space::M } + 2.0;
    if ui.available_width() < chip_w {
        ui.end_row();
    }
    let r = egui::Frame::new()
        .stroke(Stroke::new(1.0, OUTLINE))
        .corner_radius(CornerRadius::same(CHIP_H as u8 / 2))
        .inner_margin(egui::Margin { left: space::M as i8, right: if removable { space::XS as i8 } else { space::M as i8 }, top: 0, bottom: 0 })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(CHIP_H);
                ui.spacing_mut().item_spacing.x = space::XS;
                ui.add(egui::Label::new(RichText::new(label).size(text::NOTE).color(VIEW_TEXT)).extend());
                if removable {
                    let (b, r) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    let r = r.on_hover_text(format!("Remove \"{label}\""));
                    if r.hovered() {
                        ui.painter().circle_filled(b.center(), 10.0, HOVER);
                    }
                    let (c, s) = (b.center(), 4.0);
                    let st = Stroke::new(1.5, VIEW_TEXT);
                    ui.painter().line_segment([c + vec2(-s, -s), c + vec2(s, s)], st);
                    ui.painter().line_segment([c + vec2(-s, s), c + vec2(s, -s)], st);
                    x = Some(r);
                }
            })
        })
        .response;
    (r, x)
}

/// The "+ Add tag" pill on the dark Info panel: an outlined round button with an icon and a word.
pub fn info_add_pill(ui: &mut Ui, paint: PaintIcon<'_>, label: &str) -> Response {
    let font = egui::FontId::proportional(text::NOTE);
    let w = ui.painter().layout_no_wrap(label.to_string(), font.clone(), VIEW_TEXT).size().x;
    let (rect, r) = ui.allocate_exact_size(vec2(space::M + 16.0 + space::XS + w + space::M, CHIP_H), Sense::click());
    back(ui, &r, None);
    ui.painter().rect_stroke(rect.shrink(0.5), CornerRadius::same(CHIP_H as u8 / 2), Stroke::new(1.0, OUTLINE), StrokeKind::Inside);
    paint(ui, Rect::from_center_size(pos2(rect.left() + space::M + 8.0, rect.center().y), vec2(16.0, 16.0)), VIEW_TEXT);
    ui.painter().text(pos2(rect.left() + space::M + 16.0 + space::XS, rect.center().y), egui::Align2::LEFT_CENTER, label, font, VIEW_TEXT);
    r
}

/// The height of a tag chip and the Add tag pill.
pub const CHIP_H: f32 = 28.0;

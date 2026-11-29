//! Ready-made egui pieces (card #70): page and section titles, the two button kinds, text and
//! search fields, list rows and the empty state. They take every size, gap, corner and colour from
//! this crate's tokens, so a page built from them can't drift from the design guide.
//!
//! Each piece takes a [`Look`]: [`Look::LIGHT`] or [`Look::DARK`]. The app picks one from its own
//! dark-mode switch (Sheets: `theme::look()`). Only built with the `egui` feature, so the rest of
//! the crate stays free of egui.
//!
//! `testing`'s design-blocks check (`blocks_check.rs`) fails when new app code sizes text by hand or
//! builds raw buttons / text boxes instead of using these.

use crate::current::{house, radius, size, space, text};
use egui::{Color32, CornerRadius, Frame, Margin, Response, RichText, Sense, Stroke, Ui, vec2};

mod side_panel;
pub use side_panel::*;

const fn rgb(hex: crate::Hex) -> Color32 {
    let [r, g, b] = crate::parts(hex);
    Color32::from_rgb(r, g, b)
}

/// The colours the pieces use, light or dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Titles, labels, typed text.
    pub text: Color32,
    /// Hints, placeholders, second lines.
    pub dim: Color32,
    /// Main button fill and secondary button text.
    pub accent: Color32,
    /// Text on the main button.
    pub on_accent: Color32,
    /// Field and secondary button background.
    pub card: Color32,
    /// Field and secondary button outline.
    pub edge: Color32,
    /// List row under the pointer.
    pub hover: Color32,
    /// List row that is picked.
    pub selected: Color32,
}

impl Look {
    pub const LIGHT: Look = Look {
        text: rgb(crate::current::sheets::TEXT),
        dim: rgb(crate::current::sheets::TEXT_DIM),
        accent: rgb(crate::deep_space::LIGHT.fill),
        on_accent: rgb(crate::deep_space::LIGHT.on),
        card: rgb(crate::current::sheets::CARD),
        edge: rgb(crate::current::sheets::BOX),
        hover: rgb(crate::current::sheets::MENU_HOVER),
        selected: rgb(house::SELECTED),
    };

    pub const DARK: Look = Look {
        text: rgb(crate::current::sheets::dark::TEXT),
        dim: rgb(crate::current::sheets::dark::TEXT_DIM),
        accent: rgb(crate::deep_space::DARK.fill),
        on_accent: rgb(crate::deep_space::DARK.on),
        card: rgb(crate::current::sheets::dark::CARD),
        edge: rgb(crate::current::sheets::dark::EDGE),
        hover: rgb(crate::current::sheets::dark::MENU_HOVER),
        selected: rgb(crate::current::sheets::dark::DRIVE_SELECTION),
    };

    /// [`Look::DARK`] when `dark`, else [`Look::LIGHT`].
    pub const fn pick(dark: bool) -> &'static Look {
        if dark { &Look::DARK } else { &Look::LIGHT }
    }
}

/// Text size of a page title (Photos, Albums, Kanban boards…).
pub const PAGE_TITLE: f32 = text::TITLE;
/// Text size of a section title inside a page.
pub const SECTION_TITLE: f32 = text::SEARCH;
/// Smallest width of a button, so short labels still make a comfortable target.
pub const BUTTON_MIN_WIDTH: f32 = 88.0;
/// Height of a [`list_row`]: the comfortable 40 px of the guide (36-44 px), not the dense grid row.
pub const LIST_ROW_HEIGHT: f32 = 40.0;

/// The title of a page: one per page, top left, [`PAGE_TITLE`] size.
pub fn page_title(ui: &mut Ui, look: &Look, title: &str) -> Response {
    ui.label(RichText::new(title).size(PAGE_TITLE).color(look.text))
}

/// The title of a section inside a page, [`SECTION_TITLE`] size, bold.
pub fn section_title(ui: &mut Ui, look: &Look, title: &str) -> Response {
    ui.label(RichText::new(title).size(SECTION_TITLE).strong().color(look.text))
}

/// The main button of a page or dialog: an accent pill with light text, the label exactly in the
/// middle (painted at the pill's centre, not laid out from the left). One per place.
pub fn primary_button(look: &Look, label: &str) -> Pill {
    Pill { label: label.to_string(), fill: look.accent, text: look.on_accent, stroke: Stroke::NONE, off: look.dim }
}

/// Any other button: a card-coloured pill with an outline and accent text, label centred.
pub fn secondary_button(look: &Look, label: &str) -> Pill {
    Pill { label: label.to_string(), fill: look.card, text: look.accent, stroke: Stroke::new(1.0, look.edge), off: look.dim }
}

/// A pill button from [`primary_button`] / [`secondary_button`]; add it with `ui.add` or
/// `ui.add_enabled` (disabled = greyed fill and text).
#[must_use = "add it with ui.add(…)"]
pub struct Pill {
    label: String,
    fill: Color32,
    text: Color32,
    stroke: Stroke,
    off: Color32,
}

impl egui::Widget for Pill {
    fn ui(self, ui: &mut Ui) -> Response {
        let font = egui::FontId::proportional(text::BODY);
        let galley = ui.painter().layout_no_wrap(self.label.clone(), font, self.text);
        let width = (galley.size().x + 2.0 * space::L).max(BUTTON_MIN_WIDTH);
        let (rect, response) = ui.allocate_exact_size(vec2(width, size::BUTTON_HEIGHT), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &self.label));
        if ui.is_rect_visible(rect) {
            let enabled = ui.is_enabled();
            let fill = if !enabled {
                self.off.gamma_multiply(0.25)
            } else if response.is_pointer_button_down_on() {
                self.fill.gamma_multiply(0.8)
            } else if response.hovered() {
                self.fill.gamma_multiply(0.9)
            } else {
                self.fill
            };
            let colour = if enabled { self.text } else { self.off };
            let painter = ui.painter();
            painter.rect(rect, CornerRadius::same(radius::BUTTON), fill, self.stroke, egui::StrokeKind::Inside);
            let pos = rect.center() - galley.size() / 2.0;
            painter.galley(pos, galley, colour);
        }
        if ui.is_enabled() { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
    }
}

/// The frame around a field: card fill, an outline (accent and thicker while typing), rounded,
/// padded [`space::M`] at the sides.
fn field_frame(look: &Look, focused: bool, corner: u8) -> Frame {
    let stroke = if focused { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    Frame::new()
        .fill(look.card)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(corner))
        .inner_margin(Margin::symmetric(space::M as i8, space::XS as i8))
}

fn framed_field(ui: &mut Ui, look: &Look, edit: egui::TextEdit<'_>, id: egui::Id, font: f32, hint: &str, corner: u8) -> Response {
    let focused = ui.memory(|m| m.has_focus(id));
    field_frame(look, focused, corner)
        .show(ui, |ui| {
            ui.set_min_height(size::FIELD_HEIGHT - 2.0 * space::XS);
            ui.add(
                edit.id(id)
                    .frame(Frame::NONE)
                    .font(egui::FontId::proportional(font))
                    .text_color(look.text)
                    .hint_text(RichText::new(hint).size(font).color(look.dim))
                    .desired_width(f32::INFINITY)
                    .align(egui::Align2::LEFT_CENTER),
            )
        })
        .inner
}

/// A one-line text field: rounded, padded, [`text::BODY`] text, the placeholder in the dim colour.
/// `id_salt` keeps two fields on one page apart. Returns the text box's response.
pub fn text_field(ui: &mut Ui, look: &Look, id_salt: &str, value: &mut dyn egui::TextBuffer, hint: &str) -> Response {
    let id = ui.scope_id().with(("starbase_field", id_salt));
    framed_field(ui, look, egui::TextEdit::singleline(value), id, text::BODY, hint, radius::FIELD)
}

/// A text box that grows with what is typed (a note, a comment): like [`text_field`], several lines.
pub fn text_area(ui: &mut Ui, look: &Look, id_salt: &str, value: &mut dyn egui::TextBuffer, hint: &str) -> Response {
    let id = ui.scope_id().with(("starbase_area", id_salt));
    framed_field(ui, look, egui::TextEdit::multiline(value).desired_rows(1), id, text::BODY, hint, radius::PANEL)
}

/// A search bar: a fully rounded field with [`text::SEARCH`] text.
pub fn search_field(ui: &mut Ui, look: &Look, id_salt: &str, value: &mut dyn egui::TextBuffer, hint: &str) -> Response {
    let id = ui.scope_id().with(("starbase_search", id_salt));
    framed_field(ui, look, egui::TextEdit::singleline(value), id, text::SEARCH, hint, radius::BUTTON)
}

/// One row of a list (boards, albums, settings): the full width, [`LIST_ROW_HEIGHT`] tall, the
/// label at the left and an optional dim second text at the right; a soft fill under the pointer
/// and when `selected`. Click it like a button.
pub fn list_row(ui: &mut Ui, look: &Look, label: &str, detail: Option<&str>, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, LIST_ROW_HEIGHT), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let fill = if selected {
            look.selected
        } else if response.hovered() {
            look.hover
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, CornerRadius::same(radius::FIELD), fill);
        // A hairline divider under every row, inset like the text (hidden under a filled row).
        if fill == Color32::TRANSPARENT {
            let y = rect.bottom() - 0.5;
            painter.hline((rect.left() + space::L)..=(rect.right() - space::L), y, Stroke::new(1.0, look.edge.gamma_multiply(0.6)));
        }
        let font = egui::FontId::proportional(text::BODY);
        let left = rect.left_center() + vec2(space::L, 0.0);
        painter.text(left, egui::Align2::LEFT_CENTER, label, font, look.text);
        if let Some(detail) = detail {
            let right = rect.right_center() - vec2(space::L, 0.0);
            painter.text(right, egui::Align2::RIGHT_CENTER, detail, egui::FontId::proportional(text::NOTE), look.dim);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The empty state of a page: centred, [`space::XL`] from the top, a bold title, one dim hint
/// line and, when `button` is given, one main button. Returns that button's response, if any.
pub fn empty_state(ui: &mut Ui, look: &Look, title: &str, hint: &str, button: Option<&str>) -> Option<Response> {
    let mut clicked = None;
    ui.add_space(space::XL);
    ui.vertical_centered(|ui| {
        if !title.is_empty() {
            ui.label(RichText::new(title).size(text::BODY).strong().color(look.text));
        }
        if !hint.is_empty() {
            ui.add_space(space::XS);
            ui.label(RichText::new(hint).size(text::NOTE).color(look.dim));
        }
        if let Some(b) = button {
            ui.add_space(space::L);
            clicked = Some(ui.add(primary_button(look, b)));
        }
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(c: Color32) -> u32 {
        (u32::from(c.r()) * 3 + u32::from(c.g()) * 6 + u32::from(c.b())) / 10
    }

    #[test]
    fn looks_are_light_and_dark() {
        let (l, d) = (Look::LIGHT, Look::DARK);
        assert!(lum(l.card) > 200 && lum(l.text) < 60, "light: dark text on a light card");
        assert!(lum(d.card) < 60 && lum(d.text) > 200, "dark: light text on a dark card");
        assert!(lum(l.dim) > lum(l.text) && lum(d.dim) < lum(d.text), "placeholders are dimmer than text");
        assert_eq!(Look::pick(true), &Look::DARK);
        assert_eq!(Look::pick(false), &Look::LIGHT);
    }

    #[test]
    fn every_piece_takes_the_token_sizes() {
        for look in [&Look::LIGHT, &Look::DARK] {
            let ctx = egui::Context::default();
            let mut rects = Vec::new();
            let (mut a, mut b, mut c) = (String::new(), String::new(), String::new());
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                rects.push(("page", page_title(ui, look, "Albums").rect));
                rects.push(("section", section_title(ui, look, "Recent").rect));
                rects.push(("primary", ui.add(primary_button(look, "New")).rect));
                rects.push(("secondary", ui.add(secondary_button(look, "Cancel")).rect));
                rects.push(("field", text_field(ui, look, "a", &mut a, "Name").rect));
                rects.push(("area", text_area(ui, look, "b", &mut b, "Take a note…").rect));
                rects.push(("search", search_field(ui, look, "c", &mut c, "Search").rect));
                rects.push(("row", list_row(ui, look, "Board", Some("Folder"), false).rect));
                assert!(empty_state(ui, look, "Nothing yet", "Make one.", Some("New")).is_some());
            });
            out.textures_delta.clear();
            let get = |name: &str| rects.iter().find(|(n, _)| *n == name).unwrap().1;
            assert!(get("page").height() > get("section").height(), "{rects:?}");
            assert!(get("section").height() > 0.0);
            for name in ["primary", "secondary"] {
                assert!(get(name).height() >= size::BUTTON_HEIGHT - 0.5, "{name}: {rects:?}");
                assert!(get(name).width() >= BUTTON_MIN_WIDTH - 0.5, "{name}: {rects:?}");
            }
            assert!((get("row").height() - LIST_ROW_HEIGHT).abs() < 0.5, "{rects:?}");
            assert!(get("row").width() > 100.0, "rows take the full width: {rects:?}");
            for name in ["field", "area", "search"] {
                assert!(get(name).height() > 10.0, "{name}: {rects:?}");
            }
        }
    }
}

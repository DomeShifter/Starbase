//! The ONE drop-down arrow and the drop-down button (card 589).
//!
//! Everything that opens a menu shows the same small triangle: Material's `arrow_drop_down` (the
//! one in Docs' toolbar), painted (so no font or icon file is needed), taking its colour from the
//! caller. Do not type a "▾", draw a triangle or load `arrow_drop_down` anywhere else: the
//! design-blocks check (`blocks_check.rs`) refuses it. Variations are the exception, decided case
//! by case, and are listed in that check with a reason.
//!
//! [`Dropdown`] is the button: `[icon] word arrow` with an even [`PAD`] left and right, the usual
//! [`GAP`] between icon, word and triangle. It is as wide as its content (a longer word makes a
//! wider button; nothing is stretched), or exactly `width` wide with the word cut short and the
//! arrow at the right edge (Docs' zoom, style and font boxes).

use super::Look;
use crate::current::{radius, size, space, text};
use egui::{Color32, CornerRadius, Image, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Widget, pos2, vec2};

/// The box the arrow sits in, square: the toolbar icon's 20 px.
pub const ARROW_BOX: f32 = 20.0;
/// The triangle inside the box (Material's `arrow_drop_down`: 400 × 200 of a 960 grid).
const TRI_W: f32 = ARROW_BOX * 400.0 / 960.0;
const TRI_H: f32 = ARROW_BOX * 200.0 / 960.0;
/// The empty space left and right of the triangle inside [`ARROW_BOX`].
const TRI_SIDE: f32 = (ARROW_BOX - TRI_W) / 2.0;
/// Space between the button's edge and its first/last visible thing (icon, word or triangle).
pub const PAD: f32 = space::M;
/// Space between the icon, the word and the triangle.
pub const GAP: f32 = space::S;

/// Paints the drop-down arrow with its box centred on `centre`.
pub fn paint_dropdown_arrow(painter: &Painter, centre: Pos2, colour: Color32) {
    // Material's triangle sits 20/960 of the box below the middle.
    let c = centre + vec2(0.0, ARROW_BOX * 20.0 / 960.0);
    let pts = vec![c + vec2(-TRI_W / 2.0, -TRI_H / 2.0), c + vec2(TRI_W / 2.0, -TRI_H / 2.0), c + vec2(0.0, TRI_H / 2.0)];
    painter.add(Shape::convex_polygon(pts, colour, Stroke::NONE));
}

/// How far the triangle's centre is from the right edge of a button that ends with it.
pub fn arrow_inset() -> f32 {
    PAD - TRI_SIDE + ARROW_BOX / 2.0
}

/// The width the arrow takes after a word, with the usual [`GAP`] between them (for a part that
/// lays out its own word, such as the status bar's items).
pub fn arrow_after_word() -> f32 {
    (GAP - TRI_SIDE).max(0.0) + ARROW_BOX
}

/// A button that opens a menu. Build it, `ui.add` it, open the menu from the response with
/// [`dropdown_menu`] or `egui::Popup::menu(&r)`.
#[must_use = "add it with ui.add(…) and open its menu from the response"]
pub struct Dropdown {
    icon: Option<Image<'static>>,
    label: String,
    name: Option<String>,
    colour: Color32,
    size: f32,
    frame: Option<(Color32, Color32)>,
    hover: Option<Color32>,
    min_width: f32,
    width: Option<f32>,
    height: f32,
    corner: u8,
}

impl Dropdown {
    /// A quiet button (no frame, lit when hovered) with `label` in `colour`.
    pub fn new(label: impl Into<String>, colour: Color32) -> Self {
        Self {
            icon: None,
            name: None,
            label: label.into(),
            colour,
            size: text::BODY,
            frame: None,
            hover: None,
            min_width: 0.0,
            width: None,
            height: size::ROW_HEIGHT,
            corner: radius::BUTTON,
        }
    }
    /// The outlined look of a form button: card fill, edge line, normal text colour.
    pub fn outlined(look: &Look, label: impl Into<String>) -> Self {
        let mut d = Self::new(label, look.text);
        d.frame = Some((look.card, look.edge));
        d.hover = Some(look.hover);
        d
    }
    /// A quiet button that lights up with `hover` under the pointer.
    pub fn quiet(look: &Look, label: impl Into<String>) -> Self {
        let mut d = Self::new(label, look.text);
        d.hover = Some(look.hover);
        d
    }
    /// An outline and fill of the caller's (a chip that is tinted when it filters).
    pub fn frame(mut self, fill: Color32, edge: Color32) -> Self {
        self.frame = Some((fill, edge));
        self
    }
    /// A corner other than [`radius::BUTTON`] (round chips).
    pub fn corner(mut self, corner: u8) -> Self {
        self.corner = corner;
        self
    }
    /// What a screen reader and the tests call a button that shows only the arrow.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn icon(mut self, icon: Option<Image<'static>>) -> Self {
        self.icon = icon;
        self
    }
    pub fn colour(mut self, colour: Color32) -> Self {
        self.colour = colour;
        self
    }
    /// A text size other than [`text::BODY`] (a token, never a number).
    pub fn text_size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    /// The hover fill of a quiet button.
    pub fn hover_fill(mut self, hover: Color32) -> Self {
        self.hover = Some(hover);
        self
    }
    /// Never narrower than this (only for a button that must line up with others).
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = w;
        self
    }
    /// Exactly this wide: the word is cut short with "…" and the arrow is at the right edge.
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    /// The width this button takes with `label_width` of word (for the layout, and the tests).
    fn natural_width(&self, label_width: f32) -> f32 {
        self.width_with(self.icon.is_some(), label_width)
    }

    fn width_with(&self, has_icon: bool, label_width: f32) -> f32 {
        let icon = if has_icon { super::ICON_SIZE + GAP } else { 0.0 };
        if self.label.is_empty() && !has_icon {
            // Only the arrow: its own box and a little room (it sits beside the button it belongs to).
            return (ARROW_BOX + space::XS).max(self.min_width);
        }
        // Visible gap word → triangle is GAP: the box's own empty side counts.
        let word_to_arrow = (GAP - TRI_SIDE).max(0.0);
        (PAD + icon + label_width + word_to_arrow + ARROW_BOX + (PAD - TRI_SIDE)).max(self.min_width)
    }
}

impl Widget for Dropdown {
    fn ui(self, ui: &mut Ui) -> Response {
        let font = super::ui_font(ui.style(), self.size);
        let word_w = if self.label.is_empty() { 0.0 } else { ui.painter().layout_no_wrap(self.label.clone(), font.clone(), self.colour).size().x };
        let w = self.width.unwrap_or_else(|| self.natural_width(word_w));
        let (rect, r) = ui.allocate_exact_size(vec2(w, self.height), Sense::click());
        let label = self.name.clone().unwrap_or_else(|| self.label.clone());
        let enabled = ui.is_enabled();
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.clone()));
        if ui.is_rect_visible(rect) {
            let corner = CornerRadius::same(self.corner);
            let p = ui.painter();
            let lit = r.hovered() && enabled;
            match self.frame {
                Some((fill, edge)) => {
                    p.rect_filled(rect, corner, if lit { self.hover.unwrap_or(fill) } else { fill });
                    p.rect_stroke(rect, corner, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
                }
                None if lit => {
                    if let Some(h) = self.hover {
                        p.rect_filled(rect, corner, h);
                    }
                }
                None => {}
            }
            let colour = if enabled { self.colour } else { ui.visuals().weak_text_color() };
            let mut x = rect.left() + PAD;
            if let Some(img) = &self.icon {
                let at = Rect::from_min_size(pos2(x, rect.center().y - super::ICON_SIZE / 2.0), vec2(super::ICON_SIZE, super::ICON_SIZE));
                img.clone().tint(colour).paint_at(ui, at);
                x += super::ICON_SIZE + GAP;
            }
            let arrow_centre_x = if self.label.is_empty() && self.icon.is_none() { rect.center().x } else { rect.right() - arrow_inset() };
            if !self.label.is_empty() {
                let room = (arrow_centre_x - ARROW_BOX / 2.0 - x).max(0.0);
                let shown = if self.width.is_some() && word_w > room {
                    truncated(ui, &self.label, self.size, colour, room)
                } else {
                    ui.painter().layout_no_wrap(self.label.clone(), font, colour)
                };
                ui.painter().galley(pos2(x, rect.center().y - shown.size().y / 2.0), shown, colour);
            }
            paint_dropdown_arrow(ui.painter(), pos2(arrow_centre_x, rect.center().y), colour);
        }
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// `label` laid out in one line, ending in "…" when it does not fit `room`.
fn truncated(ui: &Ui, label: &str, size: f32, colour: Color32, room: f32) -> std::sync::Arc<egui::Galley> {
    let font = super::ui_font(ui.style(), size);
    let mut text = RichText::new(label).size(size).color(colour);
    text = text.font(font);
    egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), room, egui::TextStyle::Button)
}

/// Adds `button` and opens `menu` under it when it is clicked: the one way a drop-down button
/// opens (the same as `egui::Popup::menu` on its response). Returns the button's response.
pub fn dropdown_menu(ui: &mut Ui, button: Dropdown, menu: impl FnOnce(&mut Ui)) -> Response {
    let r = ui.add(button);
    egui::Popup::menu(&r).show(menu);
    r
}

/// The outlined drop-down button of the toolbars (Docs' Editing / Suggesting / Viewing, Photos'
/// Sort): an optional icon, the current choice and the arrow, even space inside, as wide as its
/// content. Open the menu from the response with `egui::Popup::menu(&r)`. `enabled` false = grey
/// it with `ui.add_enabled`.
pub fn dropdown_button(look: &Look, icon: Option<Image<'static>>, label: &str) -> Dropdown {
    Dropdown::outlined(look, label).icon(icon)
}

/// The space measured by the tests: (left of the icon or word, word to triangle, triangle to the
/// right edge), for a button of `width` whose word is `word_w` wide and which has an icon or not.
#[cfg(test)]
pub(crate) fn layout_for_test(has_icon: bool, word_w: f32) -> (f32, f32, f32, f32) {
    let w = Dropdown::new("x", Color32::BLACK).width_with(has_icon, word_w);
    let icon = if has_icon { super::ICON_SIZE + GAP } else { 0.0 };
    let word_end = PAD + icon + word_w;
    let centre = w - arrow_inset();
    let tri_left = centre - TRI_W / 2.0;
    let tri_right = centre + TRI_W / 2.0;
    (PAD, tri_left - word_end, w - tri_right, w)
}

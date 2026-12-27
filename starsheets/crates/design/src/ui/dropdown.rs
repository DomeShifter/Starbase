//! The ONE drop-down arrow and the drop-down button (card 589).
//!
//! Everything that opens a menu shows the same small triangle: Material's `arrow_drop_down`,
//! painted (so no font or icon file is needed), in the caller's colour. Do not type a "▾", draw a
//! triangle or load `arrow_drop_down` anywhere else: `blocks_check.rs` refuses it. Variations are
//! decided case by case, and are listed in that check with a reason.
//!
//! [`Dropdown`] is the button: `[icon] word arrow` with the same space left and right and the
//! usual [`GAP`] between icon, word and triangle. It is as wide as its content; only a form field
//! gives a [`Dropdown::width`], and then a long word is cut short and the arrow is at the right.

use super::{BorderLine, ICON_SIZE, LineKind, Look, paint_border_line};
use crate::current::{radius, size, space, text};
use egui::{Color32, CornerRadius, Image, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Widget, pos2, vec2};

/// The triangle: Material's `arrow_drop_down` (400 × 200 of a 960 grid) at the toolbar's 20 px.
pub const ARROW_W: f32 = 20.0 * 400.0 / 960.0;
const ARROW_H: f32 = ARROW_W / 2.0;
/// Space between an outlined button's edge and the first or last thing in it.
const PAD: f32 = space::M;
/// The same without an outline, as in Docs' zoom and style boxes: nothing shows where it ends.
const QUIET_PAD: f32 = 6.0;
/// The empty edge inside a Material icon's square (2 of 24), left out so that what the eye sees is
/// evenly spaced.
const ICON_EDGE: f32 = ICON_SIZE * 2.0 / 24.0;
/// Space between the icon, the word and the triangle.
pub const GAP: f32 = space::S;
/// Diameter of [`Dropdown::dot`].
const DOT: f32 = 14.0;
/// The width of a button that is only the arrow, beside the part it belongs to.
const ARROW_ONLY_W: f32 = 20.0;

/// Paints the drop-down arrow in the middle of `centre`.
pub fn paint_dropdown_arrow(painter: &Painter, centre: Pos2, colour: Color32) {
    let (w, h) = (ARROW_W / 2.0, ARROW_H / 2.0);
    let pts = vec![centre + vec2(-w, -h), centre + vec2(w, -h), centre + vec2(0.0, h)];
    painter.add(Shape::convex_polygon(pts, colour, Stroke::NONE));
}

/// A button that opens a menu: `ui.add` it and open the menu with `egui::Popup::menu(&r)`, or use
/// [`dropdown_menu`].
#[must_use = "add it with ui.add(…) and open its menu from the response"]
pub struct Dropdown {
    icon: Option<Image<'static>>,
    /// A colour before the word, as a round dot (and the edge round it).
    dot: Option<(Color32, Color32)>,
    /// A line drawn in place of the word (card 624); the word stays its name.
    line: Option<LineKind>,
    label: String,
    /// More about the choice, after its word (card 630), and its colour.
    note: Option<(String, Color32)>,
    name: Option<String>,
    colour: Color32,
    text_size: f32,
    frame: Option<(Color32, Color32)>,
    hover: Color32,
    pad: f32,
    width: Option<f32>,
    height: f32,
    corner: u8,
}

impl Dropdown {
    /// No outline, lit under the pointer (toolbars). An empty `label` is an arrow alone: give it a
    /// [`Dropdown::name`].
    pub fn quiet(look: &Look, label: impl Into<String>) -> Self {
        Self {
            icon: None,
            dot: None,
            line: None,
            label: label.into(),
            note: None,
            name: None,
            colour: look.text,
            text_size: text::BODY,
            frame: None,
            hover: look.hover,
            pad: QUIET_PAD,
            width: None,
            height: size::ROW_HEIGHT,
            corner: radius::BUTTON,
        }
    }
    /// Card fill and an edge line.
    pub fn outlined(look: &Look, label: impl Into<String>) -> Self {
        Self { frame: Some((look.card, look.edge)), pad: PAD, ..Self::quiet(look, label) }
    }
    /// A form field: outlined, `width` wide, square like the text fields beside it.
    pub fn field(look: &Look, label: impl Into<String>, width: f32) -> Self {
        Self { width: Some(width), height: size::FIELD_HEIGHT, corner: radius::FIELD, ..Self::outlined(look, label) }
    }
    /// A fill of its own (a filter chip that is on, a button on the dark preview bar).
    pub fn fill(mut self, fill: Color32) -> Self {
        self.frame = Some((fill, self.frame.map_or(Color32::TRANSPARENT, |(_, edge)| edge)));
        self
    }
    /// What the tests and screen readers call it when that is not its word.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
    /// More about the choice, dim after its word ("Standard  2 cm on all sides"): for a field.
    pub fn note(mut self, look: &Look, note: impl Into<String>) -> Self {
        self.note = Some((note.into(), look.dim));
        self
    }
    /// The colour of the word and the arrow.
    pub fn colour(mut self, colour: Color32) -> Self {
        self.colour = colour;
        self
    }
    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }
    /// Corners less round than a button's.
    pub fn corner(mut self, corner: u8) -> Self {
        self.corner = corner;
        self
    }
    /// Always this wide (a toolbar's box, which must not move the buttons beside it): a long word is cut short.
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }
    /// A round sample of `colour` before the word (a field that holds a colour).
    pub fn dot(mut self, look: &Look, colour: Color32) -> Self {
        self.dot = Some((colour, look.edge));
        self
    }
    /// Draws a line of this kind in place of the word, which stays what the button is called.
    pub fn line(mut self, kind: LineKind) -> Self {
        self.line = Some(kind);
        self
    }
    /// Room before the word: the icon's or the dot's.
    fn lead(&self) -> f32 {
        if self.icon.is_some() {
            ICON_SIZE - 2.0 * ICON_EDGE + GAP
        } else if self.dot.is_some() {
            DOT + GAP
        } else {
            0.0
        }
    }
    /// The width this button would have with `label` in place of its own word (same icon, size and
    /// padding). A toolbar uses it to decide what fits as if the longest word stood there, so
    /// nothing comes or goes when the word changes.
    pub fn width_with(&self, ui: &Ui, label: &str) -> f32 {
        let icon_w = self.lead();
        let around = 2.0 * self.pad + icon_w + GAP + ARROW_W;
        let word = RichText::new(label).font(super::ui_font(ui.style(), self.text_size));
        let word = egui::WidgetText::from(word).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
        around + word.size().x
    }
}

impl Widget for Dropdown {
    fn ui(self, ui: &mut Ui) -> Response {
        let icon_w = self.lead();
        let around = 2.0 * self.pad + icon_w + GAP + ARROW_W;
        let (wrap, room) = match self.width {
            Some(w) => (egui::TextWrapMode::Truncate, (w - around).max(0.0)),
            None => (egui::TextWrapMode::Extend, f32::INFINITY),
        };
        let word = RichText::new(self.label.as_str()).font(super::ui_font(ui.style(), self.text_size)).color(self.colour);
        let word = egui::WidgetText::from(word).into_galley(ui, Some(wrap), room, egui::TextStyle::Button);
        let arrow_only = self.label.is_empty() && self.icon.is_none();
        let w = self.width.unwrap_or(if arrow_only { ARROW_ONLY_W } else { around + word.size().x });
        let (rect, r) = ui.allocate_exact_size(vec2(w, self.height), Sense::click());
        let (enabled, name) = (ui.is_enabled(), self.name.unwrap_or(self.label));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
        if ui.is_rect_visible(rect) {
            let (p, corner, mid) = (ui.painter(), CornerRadius::same(self.corner), rect.center().y);
            if (r.hovered() || r.has_focus()) && enabled {
                p.rect_filled(rect, corner, self.hover);
            } else if let Some((fill, _)) = self.frame {
                p.rect_filled(rect, corner, fill);
            }
            if let Some((_, edge)) = self.frame {
                p.rect_stroke(rect, corner, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
            }
            let x = rect.left() + self.pad;
            if let Some(img) = self.icon {
                img.paint_at(ui, Rect::from_center_size(pos2(x + ICON_SIZE / 2.0 - ICON_EDGE, mid), vec2(ICON_SIZE, ICON_SIZE)));
            }
            if let Some((c, edge)) = self.dot {
                p.circle(pos2(x + DOT / 2.0, mid), DOT / 2.0, c, Stroke::new(1.0, edge));
            }
            if let Some(kind) = self.line {
                let end = rect.right() - self.pad - ARROW_W - GAP;
                paint_border_line(p, pos2(x, mid), pos2(end, mid), BorderLine { kind, width: 2.0, colour: self.colour });
            } else if !arrow_only {
                let after = x + icon_w + word.size().x + GAP;
                p.galley(pos2(x + icon_w, mid - word.size().y / 2.0), word, self.colour);
                if let Some((note, colour)) = self.note {
                    let room = (rect.right() - self.pad - ARROW_W - GAP - after).max(0.0);
                    let font = super::ui_font(ui.style(), text::NOTE);
                    let g = egui::WidgetText::from(RichText::new(note).font(font).color(colour));
                    let g = g.into_galley(ui, Some(egui::TextWrapMode::Truncate), room, egui::TextStyle::Button);
                    p.galley(pos2(after, mid - g.size().y / 2.0), g, colour);
                }
            }
            let arrow_x = if arrow_only { rect.center().x } else { rect.right() - self.pad - ARROW_W / 2.0 };
            paint_dropdown_arrow(p, pos2(arrow_x, mid), self.colour);
        }
        r
    }
}

/// Opens `menu` from the button `r`: under it, or, when `r` itself sits in a menu (a toolbar's "..."
/// menu), as a submenu of that one. egui keeps ONE popup open per window, so a second popup opened
/// from inside a menu would close the first and itself with it (card 589). `style` is the menu's own
/// look, if it has one (it replaces the usual menu style, as `Popup::style` does).
pub fn menu_below<R>(
    ui: &Ui,
    r: &Response,
    style: Option<egui::style::StyleModifier>,
    menu: impl FnOnce(&mut Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    if egui::containers::menu::is_in_menu(ui) {
        let sub = egui::containers::menu::SubMenu::new();
        let sub = match style {
            Some(s) => sub.config(egui::containers::menu::MenuConfig::new().style(s)),
            None => sub,
        };
        sub.show(ui, r, menu)
    } else {
        let popup = egui::Popup::menu(r);
        match style {
            Some(s) => popup.style(s).show(menu),
            None => popup.show(menu),
        }
    }
}

/// The list of a form field: under it and exactly as wide, or wider when a row needs it. ([`menu_below`]
/// alone gives a list all the width there is.)
pub fn list_below<R>(ui: &Ui, r: &Response, menu: impl FnOnce(&mut Ui) -> R) -> Option<egui::InnerResponse<R>> {
    let edges = egui::Frame::menu(ui.style()).total_margin().sum().x;
    menu_below(ui, r, None, |ui| {
        ui.set_max_width(r.rect.width() - edges);
        menu(ui)
    })
}

/// Adds `button`, which opens `menu` under it ([`menu_below`]). Returns the button's response.
pub fn dropdown_menu(ui: &mut Ui, button: Dropdown, menu: impl FnOnce(&mut Ui)) -> Response {
    let r = ui.add(button);
    menu_below(ui, &r, None, menu);
    r
}

/// The outlined button with an icon (Docs' Editing / Suggesting / Viewing, Photos' sort).
pub fn dropdown_button(look: &Look, icon: Option<Image<'static>>, label: &str) -> Dropdown {
    Dropdown { icon, ..Dropdown::outlined(look, label) }
}

#[cfg(test)]
#[path = "dropdown_tests.rs"]
mod dropdown_tests;

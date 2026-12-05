//! Selecting several things inside a page (Photos People, a person's faces): the tick circle on
//! each item ([`tick_mark`]) and the pill that replaces a page's count line while something is
//! ticked ([`selection_bar`]: "3 selected · Merge into one · Hide · Cancel").

use super::{Look, primary_button, secondary_button, text_button};
use crate::current::text;
use egui::{Color32, CornerRadius, Frame, Margin, Painter, Pos2, Response, RichText, Stroke, Ui, vec2};

/// The height of a [`selection_bar`].
pub const SELECTION_BAR_H: f32 = 44.0;
/// The corner of a [`selection_bar`]: a pill, like the buttons in it.
pub const SELECTION_BAR_RADIUS: u8 = 16;

/// One button in a [`selection_bar`]: its label, whether it is the filled main action, and
/// whether it can be pressed now (Merge into one needs two ticked).
#[derive(Clone, Copy, Debug)]
pub struct SelectionAction<'a> {
    pub label: &'a str,
    pub main: bool,
    pub enabled: bool,
}

impl<'a> SelectionAction<'a> {
    /// The filled main action.
    pub fn main(label: &'a str, enabled: bool) -> Self {
        Self { label, main: true, enabled }
    }

    /// An outlined action (Hide, Cancel).
    pub fn plain(label: &'a str, enabled: bool) -> Self {
        Self { label, main: false, enabled }
    }
}

/// The in-page selection pill: the full width, [`Look::selected`] fill, the count in medium
/// weight on the left ("3 selected"), the buttons in order on the right. Returns one response
/// per action, in the order given.
pub fn selection_bar(ui: &mut Ui, look: &Look, count: &str, actions: &[SelectionAction<'_>]) -> (Response, Vec<Response>) {
    let mut out = Vec::with_capacity(actions.len());
    let frame = Frame::new().fill(look.selected).corner_radius(CornerRadius::same(SELECTION_BAR_RADIUS)).inner_margin(Margin {
        left: 16,
        right: 8,
        top: 4,
        bottom: 4,
    });
    let r = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // A fixed-height row: `horizontal_centered` and a centred right-to-left layout take
            // all the height left in the page, so the bar used to swallow the cards below it.
            let inner = SELECTION_BAR_H - 8.0;
            ui.set_min_height(inner);
            ui.set_max_height(inner);
            let row = vec2(ui.available_width(), inner);
            ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_max_height(inner);
                ui.label(RichText::new(count).font(crate::header::bold(ui.ctx(), text::BODY)).color(look.text));
                let rest = vec2(ui.available_width(), inner);
                ui.allocate_ui_with_layout(rest, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let mut rev: Vec<Response> = actions
                        .iter()
                        .rev()
                        .map(|a| {
                            let pill = if a.main { primary_button(look, a.label) } else { secondary_button(look, a.label) };
                            ui.add_enabled(a.enabled, pill)
                        })
                        .collect();
                    rev.reverse();
                    out = rev;
                });
            });
        })
        .response;
    (r, out)
}

/// One quiet action in a [`selection_row`]: its icon, label and whether it can be pressed now
/// (with the reason on hover when it cannot).
pub struct RowAction {
    pub icon: Option<egui::Image<'static>>,
    pub label: String,
    pub enabled: bool,
    pub tip: Option<String>,
}

/// The selection bar that takes a page head's row 2 while things are ticked (card 250):
/// ✕ · "3 selected" · the actions as quiet accent buttons with icons, left to right, on the
/// [`Look::selected`] pill. `height` is the row it replaces, so the page never jumps. Returns
/// (✕, one response per action in order).
pub fn selection_row(
    ui: &mut Ui,
    look: &Look,
    height: f32,
    clear: Option<egui::Image<'static>>,
    count: &str,
    actions: &[RowAction],
) -> (Response, Vec<Response>) {
    let rect = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
    ui.painter().rect_filled(rect, CornerRadius::same(SELECTION_BAR_RADIUS), look.selected);
    let mut out = Vec::with_capacity(actions.len());
    let inner = rect.shrink2(vec2(8.0, 0.0));
    let mut clear_r = None;
    {
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
        ui.spacing_mut().item_spacing.x = 4.0;
        let b = match clear {
            Some(i) => egui::Button::image(i.fit_to_exact_size(vec2(20.0, 20.0)).tint(look.accent)),
            None => egui::Button::new(RichText::new("✕").color(look.accent)),
        };
        let r = ui.add(b.frame(false).min_size(vec2(height - 4.0, height - 4.0)).corner_radius(18)).on_hover_text("Clear the selection (Esc)");
        clear_r = Some(r);
        ui.label(RichText::new(count).font(crate::header::bold(ui.ctx(), text::BODY)).color(look.accent));
        ui.add_space(8.0);
        for a in actions {
            let pill = text_button(look, &a.label).icon(a.icon.clone());
            let mut r = ui.add_enabled(a.enabled, pill);
            if let Some(t) = &a.tip {
                r = r.on_disabled_hover_text(t);
            }
            out.push(r);
        }
    }
    ui.allocate_rect(rect, egui::Sense::hover());
    (clear_r.expect("drawn above"), out)
}

/// The round tick on a selectable item, drawn (no glyph, so no font can lack it): ticked = an
/// accent disc with a check in the card colour; not ticked = a see-through dark disc with a
/// light ring (shown while choosing, so every item says it can be ticked).
pub fn tick_mark(p: &Painter, look: &Look, centre: Pos2, radius: f32, on: bool) {
    if on {
        p.circle_filled(centre, radius, look.accent);
        let s = radius / 10.0;
        let pts = vec![centre + vec2(-4.5 * s, 0.2 * s), centre + vec2(-1.3 * s, 3.4 * s), centre + vec2(4.8 * s, -3.4 * s)];
        p.add(egui::Shape::line(pts, Stroke::new(2.0, look.card)));
    } else {
        p.circle(centre, radius - 1.0, Color32::from_black_alpha(90), Stroke::new(2.0, look.text));
    }
}

/// The keyboard focus ring on a tile or item: a 2 px light outline inside its rect, so it never
/// looks like the blue "ticked" ring. Draw it only while the item has the keyboard focus.
pub fn focus_ring(p: &Painter, look: &Look, rect: egui::Rect, corner: CornerRadius) {
    p.rect_stroke(rect, corner, Stroke::new(2.0, look.text), egui::StrokeKind::Inside);
}

/// What a click or key did to a tickable tile (see [`tile_input`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileInput {
    None,
    /// A mouse click, or Space while the tile has the keyboard focus: tick / untick it.
    Toggle,
    /// Enter while the tile has the keyboard focus: the caller's main action (e.g. Merge).
    Enter,
}

/// The shared keyboard rules for a grid of tickable tiles (allocated with `Sense::click()`, so Tab /
/// Shift+Tab already reach them): Space ticks, Enter is the dialog's main action (never a tick),
/// a mouse click ticks and gives the focus back (no ring left behind), and a tile reached by Tab
/// scrolls into view.
pub fn tile_input(ui: &Ui, r: &Response) -> TileInput {
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    if !r.clicked() {
        return TileInput::None;
    }
    let (space, enter) = ui.input(|i| (i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::Enter)));
    if !(r.has_focus() && (space || enter)) {
        r.surrender_focus();
        TileInput::Toggle
    } else if enter && !space {
        TileInput::Enter
    } else {
        TileInput::Toggle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar answers each button in the order given, and a disabled one never clicks.
    #[test]
    fn bar_returns_one_response_per_action_in_order() {
        let mut h = egui_kittest::Harness::new_ui_state(
            |ui, got: &mut Vec<(bool, f32)>| {
                let acts =
                    [SelectionAction::main("Merge into one", false), SelectionAction::plain("Hide", true), SelectionAction::plain("Cancel", true)];
                let (_, r) = selection_bar(ui, &Look::DARK, "1 selected", &acts);
                *got = r.iter().map(|r| (r.enabled(), r.rect.left())).collect();
            },
            Vec::new(),
        );
        // Fonts before the first real frame (a font added inside a frame panics in kittest).
        h.ctx.set_fonts(egui::FontDefinitions::default());
        h.run();
        let got = h.state().clone();
        assert_eq!(got.len(), 3);
        assert!(!got[0].0 && got[1].0 && got[2].0, "Merge into one off, the others on");
        assert!(got[0].1 < got[1].1 && got[1].1 < got[2].1, "left to right in the order given");
    }

    /// In a tall page the bar stays one pill high (it used to fill all the height left, pushing
    /// the cards below it off screen), and what comes after it starts right under it.
    #[test]
    fn bar_stays_one_row_high_in_a_tall_area() {
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1000.0, 900.0)).build_ui_state(
            |ui, got: &mut (f32, f32, f32)| {
                let acts = [SelectionAction::main("Merge into one", true), SelectionAction::plain("Cancel", true)];
                let (bar, _) = selection_bar(ui, &Look::DARK, "2 selected", &acts);
                let below = ui.label("card");
                *got = (bar.rect.height(), bar.rect.bottom(), below.rect.top());
            },
            (0.0, 0.0, 0.0),
        );
        h.ctx.set_fonts(egui::FontDefinitions::default());
        h.run();
        let (height, bottom, below) = *h.state();
        assert!(height <= 48.0, "bar is {height} px high, want one row (<= 48)");
        assert!(height >= SELECTION_BAR_H - 1.0, "bar is {height} px high, want about {SELECTION_BAR_H}");
        assert!(below - bottom < 20.0, "the next item starts right under the bar ({bottom} -> {below})");
    }
}

//! The tool rail (card 98, design "B"): a narrow column of tools down the right edge of an editor,
//! each an icon with its name under it (12 px). One tool is open at a time (lit, rounded fill); a
//! small dot in an item's corner says "this tool has changes", and hovering the item lists them
//! ("Colour: changed / Vibrance +12, Colour mix Blue"). The photo editor is the first user.

use egui::{Color32, Rect, Sense, Stroke, Ui, pos2, vec2};

use super::Look;
use crate::current::space;

/// The rail's width at a normal window, and at a small one (under [`TOOL_RAIL_NARROW_BELOW`]).
pub const TOOL_RAIL_WIDTH: f32 = 76.0;
pub const TOOL_RAIL_WIDTH_NARROW: f32 = 64.0;
pub const TOOL_RAIL_NARROW_BELOW: f32 = 1100.0;
/// One item's height.
pub const TOOL_RAIL_ITEM: f32 = 64.0;
/// The words under each icon.
pub const TOOL_RAIL_TEXT: f32 = 12.0;
const ICON: f32 = 20.0;

/// The rail's width for a window (or editor) this wide.
pub fn tool_rail_width(window_width: f32) -> f32 {
    if window_width < TOOL_RAIL_NARROW_BELOW { TOOL_RAIL_WIDTH_NARROW } else { TOOL_RAIL_WIDTH }
}

/// One tool on the rail.
pub struct RailItem {
    pub label: String,
    /// The icon in a given colour (the app's icon set): called with the item's ink.
    pub icon: Option<Box<dyn Fn(Color32) -> Option<egui::Image<'static>>>>,
    /// What this tool has changed, one entry each ("Vibrance +12"); empty = no dot.
    pub changes: Vec<String>,
    /// The key that opens it, shown in the tooltip when there are no changes ("Light (L)").
    pub key: String,
}

/// What [`tool_rail`] drew: each item's rect (in order) and the item clicked this frame.
#[derive(Default)]
pub struct RailOut {
    pub rects: Vec<Rect>,
    pub clicked: Option<usize>,
}

/// Draws the rail filling `rect` (its own background and a divider on its left edge), the item at
/// `current` lit. Never moves or scrolls; items are stacked from the top.
pub fn tool_rail(ui: &mut Ui, look: &Look, rect: Rect, items: &[RailItem], current: usize) -> RailOut {
    let mut out = RailOut::default();
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, look.card);
    p.vline(rect.left(), rect.y_range(), Stroke::new(1.0, look.edge));
    let pad = if rect.width() < TOOL_RAIL_WIDTH { space::XS } else { space::XS + 2.0 };
    let mut y = rect.top() + space::S;
    for (i, item) in items.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + pad, y), vec2(rect.width() - 2.0 * pad, TOOL_RAIL_ITEM));
        y += TOOL_RAIL_ITEM + space::XS + 2.0;
        let id = ui.scope_id().with(("tool_rail", i));
        let resp = ui.interact(r, id, Sense::click());
        let on = i == current;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, &item.label));
        if on {
            p.rect_filled(r, 10.0, look.selected);
        } else if resp.hovered() {
            p.rect_filled(r, 10.0, look.hover);
        }
        let ink = if on { look.accent } else { look.text };
        if let Some(img) = item.icon.as_ref().and_then(|f| f(ink)) {
            let at = Rect::from_center_size(pos2(r.center().x, r.top() + 22.0), vec2(ICON, ICON));
            img.fit_to_exact_size(vec2(ICON, ICON)).paint_at(ui, at);
        }
        p.text(pos2(r.center().x, r.top() + 47.0), egui::Align2::CENTER_CENTER, &item.label, egui::FontId::proportional(TOOL_RAIL_TEXT), ink);
        if !item.changes.is_empty() {
            p.circle_filled(pos2(r.right() - 8.0, r.top() + 9.0), 3.5, look.accent);
        }
        let resp = if item.changes.is_empty() {
            resp.on_hover_text(format!("{} ({})", item.label, item.key))
        } else {
            let (label, list) = (item.label.clone(), item.changes.join(", "));
            resp.on_hover_ui(move |ui| {
                ui.label(egui::RichText::new(format!("{label}: changed")).strong());
                ui.label(list);
            })
        };
        if resp.clicked() {
            out.clicked = Some(i);
        }
        out.rects.push(r);
    }
    out
}

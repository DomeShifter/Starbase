//! A menu of choices that explain themselves (James, 24 Dec 2026): each choice and its grey line are
//! ONE row (one click area, one highlight round both), all on one left edge, little space inside a
//! row and clearly more between rows. The chosen one is filled and ticked, also under the pointer.
//! A `danger` choice ("Remove access") stands apart below a line. Used by the Share window's
//! menus and Docs' Editing / Suggesting / Viewing box.

use super::{ICON_SIZE, Look, menu_divider, menu_line, ui_font};
use crate::current::{space, text};
use egui::{Color32, CornerRadius, Key, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

/// Space inside a row above and below its words, and between the two lines.
const PAD_Y: f32 = 8.0;
const LINES: f32 = 2.0;
/// Space between two rows' highlights.
const BETWEEN: f32 = 2.0;
/// Room for the tick at the right.
const TICK: f32 = 14.0;

/// One choice.
#[derive(Clone, Default)]
pub struct MenuChoice {
    pub icon: Option<egui::Image<'static>>,
    pub label: String,
    /// The grey line under it (empty: none).
    pub note: String,
    /// The current choice.
    pub on: bool,
    /// Takes something away: red, below a dividing line.
    pub danger: bool,
}

impl MenuChoice {
    pub fn new(label: &str, note: &str, on: bool) -> Self {
        MenuChoice { label: label.into(), note: note.into(), on, ..Default::default() }
    }
}

/// The tick at the right of the present choice, its middle at `m`.
pub(super) fn paint_tick(painter: &egui::Painter, m: egui::Pos2, colour: Color32) {
    let pts = vec![m + vec2(-5.0, 0.0), m + vec2(-1.5, 3.5), m + vec2(5.0, -4.0)];
    painter.add(egui::Shape::line(pts, Stroke::new(1.8, colour)));
}

/// Draws the choices inside an open menu; returns each row's response, in order. A click (or
/// Enter) on a row closes the menu. The arrow keys start at the chosen row.
pub fn menu_choices(ui: &mut Ui, look: &Look, choices: Vec<MenuChoice>) -> Vec<Response> {
    let (body, small) = (ui_font(ui.style(), text::BODY), ui_font(ui.style(), text::NOTE));
    let words: Vec<_> = choices
        .iter()
        .map(|c| {
            let ink = match (c.danger, c.on) {
                (true, _) => look.danger,
                (_, true) => look.accent,
                _ => look.text,
            };
            let main = ui.painter().layout_no_wrap(c.label.clone(), body.clone(), ink);
            let note = (!c.note.is_empty()).then(|| ui.painter().layout_no_wrap(c.note.clone(), small.clone(), look.dim));
            (main, note)
        })
        .collect();
    let lead = if choices.iter().any(|c| c.icon.is_some()) { ICON_SIZE + space::M } else { 0.0 };
    let widest = words.iter().map(|(m, n)| m.size().x.max(n.as_ref().map_or(0.0, |n| n.size().x))).fold(0.0, f32::max);
    let width = ui.available_width().max(lead + widest + TICK + 3.0 * space::M);
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut rows: Vec<Response> = Vec::new();
    for (i, (c, (main, note))) in choices.iter().zip(words).enumerate() {
        if c.danger && i > 0 {
            menu_divider(ui, menu_line(look.card.r() < 128), width);
        } else if i > 0 {
            ui.add_space(BETWEEN);
        }
        let block = main.size().y + note.as_ref().map_or(0.0, |n| LINES + n.size().y);
        let (rect, r) = ui.allocate_exact_size(vec2(width, block + 2.0 * PAD_Y), Sense::click());
        let named = if c.note.is_empty() { c.label.clone() } else { format!("{}\n{}", c.label, c.note) };
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, c.on, &named));
        let p = ui.painter();
        let fill = match (c.on, r.hovered() || r.has_focus()) {
            (true, _) => look.selected,
            (_, true) => look.text.gamma_multiply(0.1),
            _ => Color32::TRANSPARENT,
        };
        let edge = if r.has_focus() || (c.on && r.hovered()) { Stroke::new(1.0, look.accent) } else { Stroke::NONE };
        p.rect(rect, CornerRadius::same(6), fill, edge, egui::StrokeKind::Inside);
        let x = rect.left() + space::M;
        if let Some(icon) = &c.icon {
            let at = Rect::from_center_size(pos2(x + ICON_SIZE / 2.0, rect.center().y), vec2(ICON_SIZE, ICON_SIZE));
            icon.clone().fit_to_exact_size(at.size()).paint_at(ui, at);
        }
        let mut y = rect.top() + PAD_Y;
        let h = main.size().y;
        ui.painter().galley(pos2(x + lead, y), main, look.text);
        if let Some(n) = note {
            y += h + LINES;
            ui.painter().galley(pos2(x + lead, y), n, look.dim);
        }
        if c.on {
            paint_tick(ui.painter(), pos2(rect.right() - space::M - TICK / 2.0, rect.center().y), look.accent);
        }
        if r.clicked() {
            ui.close();
        }
        rows.push(r);
    }
    // The first arrow key goes to the chosen row; from there egui moves the focus itself.
    if !rows.iter().any(Response::has_focus)
        && ui.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp))
        && let Some(r) = choices.iter().position(|c| c.on).or(Some(0)).and_then(|i| rows.get(i))
    {
        r.request_focus();
    }
    rows
}

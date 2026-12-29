//! A number field with minus and plus beside it (card 619): Docs' own line spacing, and any other value
//! that is tried in small steps. Enter, minus and plus hand the value over at once and the field keeps
//! the keyboard, so several values can be tried in a row. A text that isn't a number within the limits
//! changes nothing: it stays in the field and the note under it turns red. Numbers have at most two
//! decimals, written with a point or a comma.

use super::size_box::{NumberField, number_field};
use super::{Look, ui_font};
use crate::current::{space, text};
use egui::{Id, Key, KeyboardShortcut, Modifiers, Rect, Response, Sense, Stroke, Ui, vec2};

/// What the field works with.
pub struct StepBox<'a> {
    /// The field's accessible name.
    pub name: &'a str,
    /// The accessible names (and tips) of minus and plus.
    pub steps: [&'a str; 2],
    /// The present value; none leaves the field empty, and minus and plus off until a number is typed.
    pub value: Option<f64>,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// The line under the field: the limits, or what stands in the way of a number.
    pub note: &'a str,
    /// The line under the field after a text that can't be used.
    pub refused: &'a str,
}

/// What it did this frame.
#[derive(Default)]
pub struct StepBoxOut {
    /// A value to apply. The present value entered again is not handed over.
    pub chosen: Option<f64>,
    /// Ctrl+Z (`Some(false)`) or Ctrl+Y (`Some(true)`) with nothing typed in the field: the app's own undo or redo.
    pub undo: Option<bool>,
    /// Where minus, the field and plus were drawn (for the test hook).
    pub rects: Option<[Rect; 3]>,
}

/// What was typed and not applied yet, kept while the field is on screen.
#[derive(Clone)]
struct Draft {
    text: String,
    /// The value shown when the typing began: another one since (an undo) drops the draft.
    over: String,
    refused: bool,
    pass: u64,
}

/// A number as the field writes it: at most two decimals, no trailing zeros.
pub fn step_text(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The number a person typed, to two decimals, or none when it isn't one from `min` to `max`.
pub fn step_parse(typed: &str, min: f64, max: f64) -> Option<f64> {
    let t = typed.trim().replace(',', ".");
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let v = t.parse::<f64>().ok()?;
    (min..=max).contains(&v).then(|| (v * 100.0).round() / 100.0)
}

/// `v` one `step` up or down, to two decimals and within the limits; none when there is no room that way.
fn stepped(v: f64, b: &StepBox<'_>, up: bool) -> Option<f64> {
    let next = if up { v + b.step } else { v - b.step };
    let next = ((next * 100.0).round() / 100.0).clamp(b.min, b.max);
    (if up { next > v } else { next < v }).then_some(next)
}

/// Draws minus, the field and plus in a row, and the note under them. `id` keeps what is being typed.
pub fn step_box(ui: &mut Ui, look: &Look, id: Id, b: &StepBox<'_>) -> StepBoxOut {
    let (pass, shown) = (ui.ctx().cumulative_pass_nr(), b.value.map(step_text).unwrap_or_default());
    let draft_id = id.with("draft");
    // A draft of an earlier opening (the menu was closed since), or over another value, is gone.
    let mut draft = ui.data(|d| d.get_temp::<Draft>(draft_id)).filter(|d| d.pass + 1 >= pass && d.over == shown);
    let mut out = StepBoxOut::default();
    if draft.is_none() && ui.memory(|m| m.has_focus(id)) {
        let key = |m, k| KeyboardShortcut::new(m, k);
        ui.input_mut(|i| {
            if i.consume_shortcut(&key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)) || i.consume_shortcut(&key(Modifiers::COMMAND, Key::Y)) {
                out.undo = Some(true);
            } else if i.consume_shortcut(&key(Modifiers::COMMAND, Key::Z)) {
                out.undo = Some(false);
            }
        });
    }
    // Minus and plus go on from a number being typed, or else from the present value.
    let from = draft.as_ref().and_then(|d| step_parse(&d.text, b.min, b.max)).or(b.value);
    let next = |up| from.and_then(|v| stepped(v, b, up));
    let mut refused = draft.as_ref().is_some_and(|d| d.refused);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let minus = sign_button(ui, look, b.steps[0], false, next(false).is_some());
        let mut typed = draft.as_ref().map_or_else(|| shown.clone(), |d| d.text.clone());
        let r = number_field(ui, look, id, &mut typed, NumberField { name: b.name, width: 44.0, chars: 6, ink: look.text, right: 0.0, hint: "" });
        let plus = sign_button(ui, look, b.steps[1], true, next(true).is_some());
        if r.changed() {
            refused = false;
            draft = Some(Draft { text: typed.clone(), over: shown.clone(), refused: false, pass });
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            r.request_focus();
            if let Some(d) = &mut draft {
                match step_parse(&typed, b.min, b.max) {
                    Some(v) => out.chosen = Some(v),
                    None => (d.refused, refused) = (true, true),
                }
            }
        }
        for (button, up) in [(&minus, false), (&plus, true)] {
            if button.clicked() {
                out.chosen = next(up);
            }
        }
        out.rects = Some([minus.rect, r.rect, plus.rect]);
    });
    if out.chosen.is_some() {
        draft = None;
        refused = false;
        out.chosen = out.chosen.filter(|v| step_text(*v) != shown);
    }
    let (words, ink) = if refused { (b.refused, look.danger) } else { (b.note, look.dim) };
    ui.label(egui::RichText::new(words).font(ui_font(ui.style(), text::NOTE)).color(ink));
    ui.data_mut(|d| match draft {
        Some(draft) => {
            d.insert_temp(draft_id, Draft { pass, ..draft });
        }
        None => {
            d.remove::<Draft>(draft_id);
        }
    });
    out
}

/// Minus or plus: flat, like the toolbar's own.
pub(super) fn sign_button(ui: &mut Ui, look: &Look, name: &str, plus: bool, enabled: bool) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
        let on = ui.is_enabled();
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, name));
        let p = ui.painter();
        if on && (r.hovered() || r.has_focus()) {
            p.rect_filled(rect, 4.0, look.hover);
        }
        if r.has_focus() {
            p.rect_stroke(rect, 4.0, Stroke::new(1.0, look.accent), egui::StrokeKind::Inside);
        }
        let (c, line) = (rect.center(), Stroke::new(1.6, look.text));
        p.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], line);
        if plus {
            p.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], line);
        }
        r.on_hover_text(name)
    })
    .inner
}

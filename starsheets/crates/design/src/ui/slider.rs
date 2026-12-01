//! The shared slider (card #97 prep, spec E5): one slider for every app instead of a styled
//! `egui::Slider` per screen. A thin rail, a fill and a round handle, in two variants:
//! - [`Fill::Centre`]: the fill runs from 0 to the handle, with a small mark at 0 (the photo
//!   editor's -100..+100 sliders). When 0 is not inside the range it fills from the left.
//! - [`Fill::Left`]: the fill runs from the left end to the handle (volume, seek, zoom).
//!
//! Behaviour that comes with it: a click focuses it so the arrow keys nudge it (Shift = ten steps),
//! a double click puts it back to its reset value (if it has one), and screen readers get its name
//! and value. [`slider_row`] adds the label and the value text above it (the photo editor's rows).

use egui::{Color32, Rect, Response, RichText, Stroke, Ui, pos2};

/// The rail on a dark background (the default).
pub const DARK_RAIL: Color32 = Color32::from_white_alpha(46);

/// Where the fill starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// From 0 (with a mark there), or from the left end when 0 is outside the range.
    Centre,
    /// From the left end.
    Left,
}

/// One slider's settings. Build with [`Slider::new`] and the setters, draw with [`Slider::show`].
#[derive(Clone, Copy, Debug)]
pub struct Slider<'a> {
    name: &'a str,
    min: f32,
    max: f32,
    step: Option<f64>,
    reset: Option<f32>,
    fill: Fill,
    width: Option<f32>,
    rail: Color32,
    ink: Color32,
}

impl<'a> Slider<'a> {
    /// A slider called `name` (what a screen reader says) over `min..=max`. Defaults: no step,
    /// no reset, centre fill, the whole available width, a dim white rail and white ink.
    pub fn new(name: &'a str, min: f32, max: f32) -> Self {
        Slider {
            name,
            min,
            max,
            step: None,
            reset: None,
            fill: Fill::Centre,
            width: None,
            rail: DARK_RAIL,
            ink: Color32::WHITE,
        }
    }
    /// One arrow press moves one `step`; values snap to it.
    pub fn step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }
    /// A double click puts the value back to `value` (and the hover tip says so).
    pub fn reset(mut self, value: f32) -> Self {
        self.reset = Some(value);
        self
    }
    pub fn fill(mut self, fill: Fill) -> Self {
        self.fill = fill;
        self
    }
    /// A fixed width in points (default: all the width there is).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    /// The rail colour and the fill + handle colour.
    pub fn colours(mut self, rail: Color32, ink: Color32) -> Self {
        self.rail = rail;
        self.ink = ink;
        self
    }

    /// Where the fill starts, as a value.
    pub fn fill_from(&self) -> f32 {
        match self.fill {
            Fill::Centre if self.min < 0.0 && self.max > 0.0 => 0.0,
            _ => self.min,
        }
    }

    /// Draws the slider; `response.changed()` is true when `v` changed this frame.
    pub fn show(&self, ui: &mut Ui, v: &mut f32) -> Response {
        let (min, max) = (self.min, self.max);
        let before = *v;
        let w = self.width.unwrap_or_else(|| ui.available_width());
        let mut r = ui
            .scope(|ui| {
                ui.spacing_mut().slider_width = w;
                // egui paints only the rail; the fill and the handle are painted below.
                let vis = &mut ui.visuals_mut().widgets;
                for s in [&mut vis.inactive, &mut vis.hovered, &mut vis.active] {
                    s.bg_fill = self.rail;
                    s.weak_bg_fill = self.rail;
                    s.fg_stroke = Stroke::new(1.0, self.ink);
                }
                let mut s = egui::Slider::new(v, min..=max).show_value(false).trailing_fill(false).text("");
                if let Some(step) = self.step {
                    s = s.step_by(step);
                }
                ui.add(s)
            })
            .inner;
        if self.reset.is_some() {
            r = r.on_hover_text("Double-click to reset");
        }
        let name = self.name;
        r.widget_info(|| egui::WidgetInfo::slider(true, *v as f64, name));
        if let Some(reset) = self.reset
            && r.double_clicked()
        {
            *v = reset;
        }
        // A press focuses it, so a click and then the arrow keys nudge it (a bare egui slider only
        // takes focus from Tab).
        if r.is_pointer_button_down_on() || r.clicked() {
            r.request_focus();
        }
        if r.has_focus() {
            let (dir, shift) = r.ctx.input(|i| {
                let n = i.key_pressed(egui::Key::ArrowRight) as i32 + i.key_pressed(egui::Key::ArrowUp) as i32
                    - i.key_pressed(egui::Key::ArrowLeft) as i32
                    - i.key_pressed(egui::Key::ArrowDown) as i32;
                (n, i.modifiers.shift)
            });
            // egui already moved it one step; Shift adds nine more.
            if dir != 0 && shift {
                let step = self.step.unwrap_or(((max - min) / 100.0) as f64) as f32;
                *v = (*v + dir as f32 * 9.0 * step).clamp(min, max);
            }
        }
        let radius = r.rect.height() / 2.5;
        let geo = Geometry { x0: r.rect.left() + radius, x1: r.rect.right() - radius, min, max };
        let (from, now) = (geo.x(self.fill_from()), geo.x(*v));
        let y = r.rect.center().y;
        let p = ui.painter_at(r.rect.expand(2.0));
        p.rect_filled(Rect::from_min_max(pos2(from.min(now), y - 2.0), pos2(from.max(now), y + 2.0)), 0.0, self.ink);
        if self.fill == Fill::Centre && min < 0.0 && max > 0.0 {
            p.line_segment([pos2(from, y - 5.0), pos2(from, y + 5.0)], Stroke::new(1.0, Color32::from_white_alpha(110)));
        }
        p.circle_filled(pos2(now, y), radius + if r.hovered() || r.dragged() { 1.0 } else { 0.0 }, self.ink);
        if *v != before {
            r.mark_changed();
        }
        r
    }
}

/// Value → x along the rail (handle centre at each end).
struct Geometry {
    x0: f32,
    x1: f32,
    min: f32,
    max: f32,
}

impl Geometry {
    fn x(&self, val: f32) -> f32 {
        self.x0 + (self.x1 - self.x0) * ((val - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }
}

/// A slider row: `label` at the left and `value` (already formatted) at the right, the slider
/// under them across the full width. Returns the slider's response.
pub fn slider_row(ui: &mut Ui, (text, dim): (Color32, Color32), label: &str, value: &str, slider: Slider, v: &mut f32) -> Response {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(crate::current::text::BODY).color(text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).size(crate::current::text::NOTE).color(dim));
        });
    });
    slider.show(ui, v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centre_fill_starts_at_zero_only_when_zero_is_inside() {
        assert_eq!(Slider::new("a", -100.0, 100.0).fill_from(), 0.0);
        assert_eq!(Slider::new("a", 0.0, 100.0).fill_from(), 0.0);
        assert_eq!(Slider::new("a", 10.0, 100.0).fill_from(), 10.0);
        assert_eq!(Slider::new("a", -5.0, 5.0).fill(Fill::Left).fill_from(), -5.0);
    }

    #[test]
    fn geometry_clamps_to_the_rail() {
        let g = Geometry { x0: 10.0, x1: 110.0, min: -100.0, max: 100.0 };
        assert_eq!(g.x(0.0), 60.0);
        assert_eq!(g.x(-500.0), 10.0);
        assert_eq!(g.x(500.0), 110.0);
    }

    fn run(v: &mut f32, slider: Slider<'static>, events: Vec<egui::Event>) -> bool {
        let ctx = egui::Context::default();
        let mut changed = false;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(400.0, 200.0)));
        input.events = events;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                changed = slider.show(ui, v).changed();
            });
        });
        changed
    }

    #[test]
    fn a_frame_with_no_input_changes_nothing() {
        let mut v = 25.0;
        assert!(!run(&mut v, Slider::new("x", -100.0, 100.0).step(1.0).reset(0.0), vec![]));
        assert_eq!(v, 25.0);
    }
}

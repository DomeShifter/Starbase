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
pub const DARK_RAIL: Color32 = Color32::from_rgba_premultiplied(46, 46, 46, 46); // = from_white_alpha(46), as a const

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
        Slider { name, min, max, step: None, reset: None, fill: Fill::Centre, width: None, rail: DARK_RAIL, ink: Color32::WHITE }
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
        // Read the arrow keys BEFORE egui's slider runs: when it has focus it consumes the arrow
        // presses (Shift included), so reading them afterwards sees nothing in a real browser.
        let (dir, shift) = arrow_keys(ui);
        let w = self.width.unwrap_or_else(|| ui.available_width());
        let mut r = ui
            .scope(|ui| {
                ui.spacing_mut().slider_width = w;
                // egui paints nothing (its rail is thick and its handle a big ringed disc): the thin
                // rail, the fill and the small round handle are all painted below.
                let vis = &mut ui.visuals_mut().widgets;
                for s in [&mut vis.inactive, &mut vis.hovered, &mut vis.active, &mut vis.noninteractive, &mut vis.open] {
                    s.bg_fill = Color32::TRANSPARENT;
                    s.weak_bg_fill = Color32::TRANSPARENT;
                    s.fg_stroke = Stroke::NONE;
                    s.bg_stroke = Stroke::NONE;
                    s.expansion = 0.0;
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
        // A press focuses it, so a click and then the arrow keys nudge it (a bare egui slider only
        // takes focus from Tab).
        if r.is_pointer_button_down_on() || r.clicked() {
            r.request_focus();
        }
        // Shift + arrow = ten steps from where it was, whether or not egui moved it one step
        // itself (it does in some browsers and not in others).
        if r.has_focus() && dir != 0 && shift {
            let step = self.step.unwrap_or(((max - min) / 100.0) as f64) as f32;
            *v = (before + dir as f32 * 10.0 * step).clamp(min, max);
        }
        // Double click: read from the pointer itself, not `Response::double_clicked` (egui's slider
        // senses drags, so its response does not always report clicks: the reset was lost).
        // Last, so the press that set the value under the pointer is undone.
        if let Some(reset) = self.reset
            && r.contains_pointer()
            && ui.input(|i| {
                // A quick click just before the double click makes egui count a triple click:
                // still a reset.
                let b = egui::PointerButton::Primary;
                i.pointer.button_double_clicked(b) || i.pointer.button_triple_clicked(b)
            })
        {
            *v = reset;
        }
        let radius = r.rect.height() / 2.5;
        let geo = Geometry { x0: r.rect.left() + radius, x1: r.rect.right() - radius, min, max };
        let (from, now) = (geo.x(self.fill_from()), geo.x(*v));
        let y = r.rect.center().y;
        let p = ui.painter_at(r.rect.expand(2.0));
        p.rect_filled(Rect::from_min_max(pos2(geo.x0, y - RAIL / 2.0), pos2(geo.x1, y + RAIL / 2.0)), RAIL / 2.0, self.rail);
        p.rect_filled(Rect::from_min_max(pos2(from.min(now), y - RAIL / 2.0), pos2(from.max(now), y + RAIL / 2.0)), 0.0, self.ink);
        if self.fill == Fill::Centre && min < 0.0 && max > 0.0 {
            p.line_segment([pos2(from, y - 5.0), pos2(from, y + 5.0)], Stroke::new(1.0, Color32::from_white_alpha(110)));
        }
        p.circle_filled(pos2(now, y), HANDLE + if r.hovered() || r.dragged() { 1.0 } else { 0.0 }, self.ink);
        if *v != before {
            r.mark_changed();
        }
        r
    }
}

/// Height of the painted rail and its fill, in points.
const RAIL: f32 = 4.0;
/// Radius of the painted round handle (one point more while hovered or dragged).
const HANDLE: f32 = 6.5;

/// Arrow presses this frame (right/up = +1, left/down = -1) and whether Shift came with them.
/// Shift is read from each key event's own modifiers, not `i.modifiers`: in a browser a quick
/// Shift+arrow (Shift down, arrow, Shift up) often lands in one frame, and by then the frame's
/// modifier state already says Shift is up, so Shift+arrow moved one step instead of ten.
fn arrow_keys(ui: &Ui) -> (i32, bool) {
    use egui::Key;
    ui.input(|i| {
        let (mut n, mut shift) = (0, false);
        for e in &i.events {
            if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                let d = match key {
                    Key::ArrowRight | Key::ArrowUp => 1,
                    Key::ArrowLeft | Key::ArrowDown => -1,
                    _ => continue,
                };
                n += d;
                shift |= modifiers.shift;
            }
        }
        (n, shift || (n != 0 && i.modifiers.shift))
    })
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
    use egui_kittest::kittest::Queryable;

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

    /// A real window with one -100..100 slider (step 1, reset 0), 400 wide.
    fn harness() -> egui_kittest::Harness<'static, f32> {
        // 1/60 s a frame: the default step is long enough (0.5 s a click) that two clicks are never
        // a double click (egui's window is 0.3 s).
        egui_kittest::Harness::builder().with_size(egui::vec2(440.0, 120.0)).with_step_dt(1.0 / 60.0).build_ui_state(
            |ui, v: &mut f32| {
                Slider::new("Contrast", -100.0, 100.0).step(1.0).reset(0.0).width(400.0).show(ui, v);
            },
            0.0,
        )
    }

    fn press(h: &mut egui_kittest::Harness<'static, f32>, at: egui::Pos2, down: bool) {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::NONE });
        // One frame, not `run()`: run() keeps stepping while the hover tip repaints, and a
        // double click must fit in egui's 0.3 s window.
        h.step();
    }

    #[test]
    fn shift_arrows_move_ten_steps_and_a_double_click_resets() {
        use egui::{Key, Modifiers};
        let mut h = harness();
        h.run();
        let at = h.get_by_role_and_label(egui::accesskit::Role::Slider, "Contrast").rect().center();
        press(&mut h, at, true);
        press(&mut h, at, false);
        let v0 = *h.state();
        h.key_press(Key::ArrowRight);
        h.run();
        assert_eq!(*h.state() - v0, 1.0, "one arrow = one step");
        h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
        h.run();
        assert_eq!(v0 + 1.0 - *h.state(), 10.0, "Shift = ten steps");
        // The browser case: Shift is up again before the frame runs, so only the key event
        // itself says Shift was held (the frame's modifier state is NONE).
        let v1 = *h.state();
        for pressed in [true, false] {
            h.event(egui::Event::Key { key: Key::ArrowRight, physical_key: None, pressed, repeat: false, modifiers: Modifiers::SHIFT });
        }
        h.run();
        assert_eq!(*h.state() - v1, 10.0, "Shift from the key event's own modifiers = ten steps");
        // Double click off the middle: the first press moves it under the pointer, the double
        // click puts it back to the reset value.
        let off = at + egui::vec2(80.0, 0.0);
        for _ in 0..2 {
            press(&mut h, off, true);
            press(&mut h, off, false);
        }
        assert_eq!(*h.state(), 0.0, "double click resets");
    }
}

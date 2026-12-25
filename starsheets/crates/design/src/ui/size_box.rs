//! The font size box (card 129): one box for Docs and Slides (and any app that sizes text): type a
//! size (1 to 400) and press Enter, or pick one from the list that opens under it. It shows the
//! selection's size in the text colour, the default size for new text in grey when nothing is
//! selected, and stays blank with a "Mixed sizes" tip when the selection mixes sizes. Escape
//! leaves it as it was.

use super::{Look, menu_row, menu_style, ui_font};
use crate::current::text;
use egui::{Color32, Response, Stroke, Ui, vec2};

/// What the box shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SizeShown {
    /// The selection's (or the caret's) size.
    Size(f64),
    /// Nothing is selected: the size new text gets, in grey.
    Default(f64),
    /// The selection mixes sizes: blank, with a tip.
    Mixed,
}

/// What the box did this frame.
#[derive(Default)]
pub struct SizeBoxOut {
    /// A size to apply (typed and confirmed, or picked from the list).
    pub chosen: Option<f64>,
    /// Enter or Escape ended the typing: the app should give the keyboard back to its page.
    pub done: bool,
    /// The box itself (for the test hook).
    pub response: Option<Response>,
}

/// The accessible name of the box (tests and scripts find it by this).
pub const SIZE_BOX_LABEL: &str = "Font size";

/// How a [`number_field`] looks.
pub(super) struct NumberField<'a> {
    /// The accessible name.
    pub name: &'a str,
    pub width: f32,
    /// The most characters it takes.
    pub chars: usize,
    pub ink: Color32,
}

/// The little outlined field for a number, shared by the font size box and [`super::step_box`]. Taking the
/// keyboard selects the number, so typing replaces it.
pub(super) fn number_field(ui: &mut Ui, look: &Look, id: egui::Id, typed: &mut String, f: NumberField<'_>) -> Response {
    let edit = egui::TextEdit::singleline(typed)
        .id(id)
        .desired_width(f.width)
        .char_limit(f.chars)
        .align(egui::Align2::CENTER_CENTER)
        .font(ui_font(ui.style(), text::BODY))
        .text_color(f.ink)
        .margin(vec2(4.0, 5.0))
        .background_color(Color32::TRANSPARENT);
    let r = ui
        .scope(|ui| {
            let w = &mut ui.visuals_mut().widgets;
            for s in [&mut w.inactive, &mut w.hovered] {
                s.bg_stroke = Stroke::new(1.0, look.edge);
            }
            ui.add(edit)
        })
        .inner;
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, enabled, f.name));
    if r.gained_focus()
        && let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id)
    {
        st.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(typed)));
        st.store(ui.ctx(), id);
    }
    r
}

/// The size box; `sizes` is the list under it. Call it once per app toolbar.
pub fn size_box(ui: &mut Ui, look: &Look, shown: SizeShown, sizes: &[f64]) -> SizeBoxOut {
    let id = ui.scope_id().with("starbase_size_box");
    let list = id.with("list");
    let (value, ink) = match shown {
        SizeShown::Size(v) if v > 0.0 => (format!("{v}"), look.text),
        SizeShown::Default(v) if v > 0.0 => (format!("{v}"), look.dim),
        _ => (String::new(), look.text),
    };
    let current = if let SizeShown::Size(v) = shown { v } else { 0.0 };
    let focused = ui.memory(|m| m.has_focus(id));
    let mut typed = if focused { ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| value.clone()) } else { value.clone() };
    let r = number_field(ui, look, id, &mut typed, NumberField { name: SIZE_BOX_LABEL, width: 30.0, chars: 5, ink });
    let r = if shown == SizeShown::Mixed { r.on_hover_text("Mixed sizes") } else { r };
    let mut out = SizeBoxOut::default();
    if r.gained_focus() {
        // A click selects the number (number_field) and opens the list.
        egui::Popup::open_id(ui.ctx(), list);
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, typed.clone()));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        let (enter, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if enter || escape {
            egui::Popup::close_id(ui.ctx(), list);
            out.done = true;
        }
        let parsed = typed.trim().parse::<f64>().ok().filter(|v| (1.0..=400.0).contains(v));
        if let Some(v) = parsed.filter(|v| !escape && *v != current) {
            out.chosen = Some(v);
        }
    }
    egui::Popup::from_response(&r)
        .id(list)
        .open_memory(None)
        .style(egui::style::StyleModifier::new(|s: &mut egui::Style| {
            egui::containers::menu::menu_style(s);
            s.visuals.menu_corner_radius = egui::CornerRadius::same(8);
        }))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            menu_style(ui, look, 80.0);
            for s in sizes {
                if menu_row(ui, look, None, &format!("{s}"), "", true).clicked() {
                    out.chosen = Some(*s);
                    ui.close();
                }
            }
        });
    out.response = Some(r);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    const SIZES: [f64; 4] = [10.0, 12.0, 18.0, 24.0];

    /// The box in a window of its own; the state collects what it asked for.
    fn window(shown: SizeShown) -> Harness<'static, Option<f64>> {
        Harness::new_ui_state(
            move |ui, chosen: &mut Option<f64>| {
                let out = size_box(ui, &Look::LIGHT, shown, &SIZES);
                if out.chosen.is_some() {
                    *chosen = out.chosen;
                }
            },
            None,
        )
    }

    #[test]
    fn shows_the_size_and_picks_from_the_list() {
        let mut h = window(SizeShown::Size(12.0));
        h.run();
        assert!(h.query_by_label(SIZE_BOX_LABEL).is_some(), "the box is named");
        h.get_by_label(SIZE_BOX_LABEL).focus();
        h.run();
        h.run();
        h.get_by_label("24").click();
        h.run();
        assert_eq!(*h.state(), Some(24.0));
    }

    #[test]
    fn default_and_mixed_are_told_apart() {
        for (shown, text) in [(SizeShown::Default(18.0), "18"), (SizeShown::Size(24.0), "24")] {
            let mut h = window(shown);
            h.run();
            assert_eq!(h.get_by_label(SIZE_BOX_LABEL).value().as_deref(), Some(text));
        }
        let mut h = window(SizeShown::Mixed);
        h.run();
        assert_eq!(h.get_by_label(SIZE_BOX_LABEL).value().as_deref().unwrap_or(""), "", "mixed sizes: blank");
    }
}

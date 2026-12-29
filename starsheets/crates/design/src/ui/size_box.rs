//! The font size box (card 129): one box for Docs and Slides (and any app that sizes text): type a
//! size (1 to 400) and press Enter, or pick one from the list that opens under it ([`SIZES`]). It shows
//! the selection's size in the text colour, the default size for new text in grey when nothing is
//! selected, and stays blank with a "Mixed sizes" tip when the selection mixes sizes.
//!
//! Only Enter applies what was typed; Escape, Tab and a click elsewhere drop it (card 646). The page moves
//! the caret when the mouse goes down and the box loses the keyboard when it comes up, so a size applied
//! then went to the text that was clicked.

use super::{Look, paint_dropdown_arrow, tick_list, ui_font};
use crate::current::text;
use egui::{Color32, CursorIcon, Margin, Response, Stroke, Ui, pos2};

/// The sizes of the list, the same in every app.
pub const SIZES: [f64; 19] = [6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 48.0, 60.0, 72.0, 96.0];
/// The room its arrow takes in the box.
const ARROW: f32 = 12.0;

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
    /// Room kept at the right, for an arrow.
    pub right: f32,
    /// What an empty field says, in grey.
    pub hint: &'a str,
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
        .hint_text(egui::RichText::new(f.hint).color(look.dim))
        .margin(Margin { left: 4, right: 4 + f.right as i8, top: 5, bottom: 5 })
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

/// The size box. Call it once per app toolbar.
pub fn size_box(ui: &mut Ui, look: &Look, shown: SizeShown) -> SizeBoxOut {
    let id = ui.scope_id().with("starbase_size_box");
    let list = id.with("list");
    let (value, ink) = match shown {
        SizeShown::Size(v) if v > 0.0 => (format!("{v}"), look.text),
        SizeShown::Default(v) if v > 0.0 => (format!("{v}"), look.dim),
        _ => (String::new(), look.text),
    };
    let current = if let SizeShown::Size(v) = shown { v } else { 0.0 };
    let focused = ui.memory(|m| m.has_focus(id));
    let was_open = egui::Popup::is_id_open(ui.ctx(), list);
    let mut typed = if focused { ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| value.clone()) } else { value.clone() };
    let r = number_field(ui, look, id, &mut typed, NumberField { name: SIZE_BOX_LABEL, width: 30.0 + ARROW, chars: 5, ink, right: ARROW, hint: "" });
    let arrow = r.rect.with_min_x(r.rect.right() - ARROW - 4.0);
    paint_dropdown_arrow(ui.painter(), pos2(arrow.center().x, r.rect.center().y), if ui.is_enabled() { look.text } else { look.dim });
    if r.hovered() && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| arrow.contains(p)) {
        ui.ctx().set_cursor_icon(CursorIcon::Default);
    }
    let r = if shown == SizeShown::Mixed { r.on_hover_text("Mixed sizes") } else { r };
    let mut out = SizeBoxOut::default();
    // The first click selects the number (number_field) and opens the list; the next one closes it, and so on.
    if r.gained_focus() || (r.clicked() && !was_open) {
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
        out.chosen = parsed.filter(|v| enter && *v != current);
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
            if let Some(v) = size_list(ui, look, shown) {
                out.chosen = Some(v);
            }
        });
    out.response = Some(r);
    out
}

/// The list of the size box, with a tick at the present size; the chosen one. (Also for a row of the "..."
/// menu.)
pub fn size_list(ui: &mut Ui, look: &Look, shown: SizeShown) -> Option<f64> {
    let now = if let SizeShown::Size(v) = shown { v } else { 0.0 };
    tick_list(ui, look, 90.0, SIZES.into_iter().map(|s| (s, format!("{s}"), s == now)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    /// The box in a window of its own; the state collects what it asked for.
    fn window(shown: SizeShown) -> Harness<'static, Option<f64>> {
        Harness::new_ui_state(
            move |ui, chosen: &mut Option<f64>| {
                let out = size_box(ui, &Look::LIGHT, shown);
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

    /// The arrow has room of its own: it takes nothing from the number's.
    #[test]
    fn the_arrow_does_not_cover_the_number() {
        let mut h = window(SizeShown::Size(88.0));
        h.run();
        let r = h.get_by_label(SIZE_BOX_LABEL).rect();
        let number = ui_font(&h.ctx.global_style(), text::BODY);
        let wide = h.ctx.fonts_mut(|f| f.layout_no_wrap("88".into(), number, Color32::BLACK).size().x);
        assert!(r.width() - 8.0 - ARROW >= wide, "{} px box, {wide} px number", r.width());
    }

    /// Only Enter applies what was typed (Tab moves on, as a click elsewhere does).
    #[test]
    fn only_enter_applies_a_typed_size() {
        for (key, want) in [(egui::Key::Enter, Some(33.0)), (egui::Key::Escape, None), (egui::Key::Tab, None)] {
            let mut h = window(SizeShown::Size(12.0));
            h.get_by_label(SIZE_BOX_LABEL).focus();
            h.run();
            h.event(egui::Event::Text("33".into()));
            h.run();
            h.key_press(key);
            h.run();
            assert_eq!(*h.state(), want, "{key:?}");
        }
    }

    /// The number and Enter in one frame, as a fast typist or a script sends them.
    #[test]
    fn a_size_and_enter_in_one_frame_are_both_used() {
        let mut h = window(SizeShown::Size(12.0));
        h.get_by_label(SIZE_BOX_LABEL).focus();
        h.run();
        h.event(egui::Event::Text("33".into()));
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(*h.state(), Some(33.0));
    }

    /// The list says which size is there now, and a second click on the box closes it.
    #[test]
    fn the_list_ticks_the_present_size_and_a_click_closes_and_opens_it() {
        use egui_kittest::kittest::NodeT;
        let mut h = window(SizeShown::Size(72.0));
        for open in [true, false, true] {
            h.get_by_label(SIZE_BOX_LABEL).click();
            h.run();
            assert_eq!(h.query_by_label("60").is_some(), open);
        }
        let ticked = |l: &str| h.get_by_label(l).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True);
        assert!(ticked("72") && !ticked("60"));
    }
}

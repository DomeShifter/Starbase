//! The fields of a form that is saved as a whole (card 631): a name in grey over each, what is typed kept by the
//! caller until it is saved, "Mixed" where the places differ and a red frame round what can't be read. What a
//! text means (a length in the person's own unit) is the app's: these only draw and report.

use super::size_box::{NumberField, number_field};
use super::step_box::sign_button;
use super::{Dropdown, Look, MenuChoice, framed_area, list_below, menu_choices, shared_style, switch, text_field, text_field_id};
use crate::current::{radius, size, space, text};
use crate::half_written::{WindowField, edit_lines};
use egui::{CornerRadius, Id, Rect, Response, RichText, Stroke, StrokeKind, Ui};

/// What a field says where the places it stands for differ.
pub const MIXED: &str = "Mixed";
/// Minus and plus, and the space beside them.
const SIGN: f32 = 28.0;
const SWITCH_HEIGHT: f32 = 28.0;

/// The grey name over a field.
pub fn field_name(ui: &mut Ui, look: &Look, words: &str) {
    ui.label(RichText::new(words).size(text::NOTE).color(look.dim));
    ui.add_space(space::XS);
}

/// A field `width` wide with its name over it; `draw` gets the width.
pub fn named_field(ui: &mut Ui, look: &Look, name: &str, width: f32, enabled: bool, draw: impl FnOnce(&mut Ui, f32)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        field_name(ui, look, name);
        ui.add_enabled_ui(enabled, |ui| draw(ui, width));
    });
}

/// What a [`length_field`] did in this frame.
pub struct LengthOut {
    /// What stands in it now, when the person changed it.
    pub typed: Option<String>,
    /// The person went on to something else.
    pub left: bool,
    pub rect: Rect,
}

/// A field for a length: `words` is what is typed, else the present value with its unit; empty says "Mixed".
/// Going into it selects all, so a new number goes over the old one. `wrong` frames it in red.
pub fn length_field(ui: &mut Ui, look: &Look, id: &str, name: &str, words: &str, wrong: bool) -> LengthOut {
    typed_field(ui, look, &TypedField { id, name, words, hint: MIXED, wrong, focus: false })
}

/// What a [`typed_field`] or a [`words_field`] shows.
pub struct TypedField<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub words: &'a str,
    /// What an empty one says.
    pub hint: &'a str,
    /// Frames it in red.
    pub wrong: bool,
    /// It takes the keyboard in this frame.
    pub focus: bool,
}

/// [`length_field`] for any value that is typed.
pub fn typed_field(ui: &mut Ui, look: &Look, f: &TypedField<'_>) -> LengthOut {
    let TypedField { id, name, words, hint, wrong, focus } = *f;
    let mut words = words.to_string();
    let on = ui.is_enabled();
    let shown = ui.scope(|ui| {
        if focus {
            let id = text_field_id(ui, id);
            ui.memory_mut(|m| m.request_focus(id));
        }
        text_field(ui, look, id, &mut WindowField(&mut words), hint)
    });
    let r = shown.inner;
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, on, name));
    if r.gained_focus() {
        let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
        state.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(&words)));
        state.store(ui.ctx(), r.id);
    }
    if wrong {
        red_frame(ui, look, shown.response.rect);
    }
    LengthOut { typed: r.changed().then_some(words), left: r.lost_focus(), rect: r.rect }
}

/// A box of `rows` lines for one line of words, such as a description: it wraps, Enter leaves it as it leaves any
/// other field, so the form can be saved from it, and pasted line breaks become spaces.
pub fn words_field(ui: &mut Ui, look: &Look, f: &TypedField<'_>, rows: usize) -> LengthOut {
    let mut words = f.words.to_string();
    let on = ui.is_enabled();
    let shown = ui.scope(|ui| {
        let id = ui.scope_id().with(("starbase_words", f.id));
        if f.focus {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let mut kept = WindowField(&mut words);
        let edit = edit_lines(&mut kept).desired_rows(rows).return_key(None::<egui::KeyboardShortcut>);
        framed_area(ui, look, edit, id, f.hint)
    });
    let r = shown.inner;
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, on, f.name));
    if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        r.surrender_focus();
    }
    if f.wrong {
        red_frame(ui, look, shown.response.rect);
    }
    let typed = r.changed().then(|| words.replace("\r\n", " ").replace(['\n', '\r'], " "));
    LengthOut { typed, left: r.lost_focus(), rect: r.rect }
}

fn red_frame(ui: &Ui, look: &Look, rect: Rect) {
    ui.painter().rect_stroke(rect, CornerRadius::same(radius::FIELD), Stroke::new(1.5, look.danger), StrokeKind::Inside);
}

/// A switch at the right end of a line that starts with its name; `on` is none where the places differ, and
/// pressing it then turns it on for all. Gives what it was turned to, and where the switch is.
pub fn switch_field(ui: &mut Ui, look: &Look, name: &str, on: Option<bool>) -> (Option<bool>, Rect) {
    let width = ui.available_width();
    let line = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(width, SWITCH_HEIGHT), line, |ui| {
        ui.set_min_size(egui::vec2(width, SWITCH_HEIGHT));
        ui.label(RichText::new(name).size(text::BODY).color(look.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let mut to = on == Some(true);
            let r = switch(ui, look, &mut to, name);
            if on.is_none() {
                ui.label(RichText::new(MIXED).size(text::BODY).color(look.dim));
            }
            (r.changed().then_some(to), r.rect)
        })
        .inner
    })
    .inner
}

/// What a [`choice_field`] did in this frame.
pub struct ChoiceOut {
    pub picked: Option<usize>,
    pub rect: Rect,
    /// The rows of the open list.
    pub rows: Vec<Rect>,
}

/// A field that is a choice from a list. It says `word`: the present choice, "Mixed", or one the list doesn't
/// have. `rows` are the choices, with which of them it is.
pub fn choice_field(ui: &mut Ui, look: &Look, name: &str, width: f32, word: &str, rows: &[(&str, bool)]) -> ChoiceOut {
    let r = ui.add(Dropdown::field(look, word, width).name(format!("{name}: {word}")));
    let mut out = ChoiceOut { picked: None, rect: r.rect, rows: Vec::new() };
    list_below(ui, &r, |ui| {
        shared_style(ui);
        let choices = rows.iter().map(|(label, on)| MenuChoice::new(label, "", *on)).collect();
        for (i, r) in menu_choices(ui, look, choices).into_iter().enumerate() {
            out.rows.push(r.rect);
            if r.clicked() {
                out.picked = Some(i);
            }
        }
    });
    out
}

/// A [`count_field`]'s number and limits.
pub struct CountField<'a> {
    /// The accessible name.
    pub name: &'a str,
    /// The accessible names (and tips) of minus and plus.
    pub steps: [&'a str; 2],
    /// What is typed, else the present number; empty says "Mixed".
    pub words: &'a str,
    /// The number that minus and plus go on from. One outside the limits (a file's own) is left by minus.
    pub now: Option<u32>,
    pub least: u32,
    pub most: u32,
    pub wrong: bool,
}

/// What a [`count_field`] did in this frame.
#[derive(Default)]
pub struct CountOut {
    pub typed: Option<String>,
    /// Minus or plus was pressed: the number to have now.
    pub stepped: Option<u32>,
    pub left: bool,
    /// Where minus, the field and plus are.
    pub rects: Option<[Rect; 3]>,
}

/// The number after `now`, one down or up, within the limits; none where there is no room that way.
fn next(now: u32, up: bool, least: u32, most: u32) -> Option<u32> {
    let to = if up { now.saturating_add(1) } else { now.saturating_sub(1) }.clamp(least, most);
    (if up { to > now } else { to < now }).then_some(to)
}

/// A whole number between minus and plus, `width` wide. Unlike [`super::step_box`] it changes nothing by itself.
pub fn count_field(ui: &mut Ui, look: &Look, id: &str, width: f32, f: &CountField<'_>) -> CountOut {
    let mut out = CountOut::default();
    let id = Id::unique(("starbase_count", id));
    ui.horizontal(|ui| {
        ui.set_min_height(size::FIELD_HEIGHT);
        ui.spacing_mut().item_spacing.x = space::XS;
        let step = |up| f.now.and_then(|n| next(n, up, f.least, f.most));
        let minus = sign_button(ui, look, f.steps[0], false, step(false).is_some());
        let mut words = f.words.to_string();
        let room = (width - 2.0 * (SIGN + space::XS)).max(SIGN);
        let field = NumberField { name: f.name, width: room, chars: 4, ink: look.text, right: 0.0, hint: MIXED };
        let r: Response = number_field(ui, look, id, &mut words, field);
        if f.wrong {
            red_frame(ui, look, r.rect);
        }
        let plus = sign_button(ui, look, f.steps[1], true, step(true).is_some());
        for (button, up) in [(&minus, false), (&plus, true)] {
            if button.clicked() {
                out.stepped = step(up);
            }
        }
        out.typed = r.changed().then_some(words);
        out.left = r.lost_focus();
        out.rects = Some([minus.rect, r.rect, plus.rect]);
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    #[derive(Default)]
    struct State {
        now: Option<u32>,
        typed: Vec<String>,
        stepped: Vec<u32>,
    }

    fn columns(now: Option<u32>) -> Harness<'static, State> {
        Harness::new_ui_state(
            |ui, s: &mut State| {
                let words = s.typed.last().cloned().unwrap_or_else(|| s.now.map_or(String::new(), |n| n.to_string()));
                let f = CountField { name: "Columns", steps: ["Fewer", "More"], words: &words, now: s.now, least: 1, most: 12, wrong: false };
                let out = count_field(ui, &Look::LIGHT, "columns", 138.0, &f);
                s.typed.extend(out.typed);
                s.stepped.extend(out.stepped);
            },
            State { now, ..State::default() },
        )
    }

    #[test]
    fn a_number_is_read_while_it_is_typed_and_enter_adds_nothing() {
        let mut h = columns(Some(2));
        h.get_by_label("Columns").focus();
        h.run();
        h.event(egui::Event::Text("3".into()));
        h.run();
        assert_eq!(h.state().typed, ["3"], "over the old number");
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!((h.state().typed.len(), h.state().stepped.len()), (1, 0));
    }

    /// Going into a field selects all, also when the form does it; Enter in the box is no line break.
    #[test]
    fn typed_field_and_words_field_keep_to_one_line() {
        let mut h = Harness::new_ui_state(
            |ui, s: &mut (bool, String, String)| {
                let f = TypedField { id: "a", name: "Width", words: &s.1, hint: "", wrong: false, focus: std::mem::take(&mut s.0) };
                let width = typed_field(ui, &Look::LIGHT, &f).typed;
                let f = TypedField { id: "b", name: "Alt text", words: &s.2, hint: "Describe", wrong: false, focus: false };
                let alt = words_field(ui, &Look::LIGHT, &f, 2).typed;
                s.1 = width.unwrap_or_else(|| s.1.clone());
                s.2 = alt.unwrap_or_else(|| s.2.clone());
            },
            (true, "12 cm".to_string(), String::new()),
        );
        h.run();
        h.event(egui::Event::Text("3".into()));
        h.run();
        assert_eq!(h.state().1, "3", "over the old number");
        h.get_by_label("Alt text").focus();
        h.run();
        h.event(egui::Event::Paste("A cup\r\nof\ntea".into()));
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().2, "A cup of tea");
        assert!(h.ctx.memory(|m| m.focused()).is_none(), "Enter leaves the box");
    }

    #[test]
    fn minus_and_plus_stay_within_the_limits_and_leave_a_files_twenty() {
        for (now, fewer, more) in [(2, Some(1), Some(3)), (1, None, Some(2)), (12, Some(11), None), (20, Some(12), None)] {
            assert_eq!((next(now, false, 1, 12), next(now, true, 1, 12)), (fewer, more), "{now}");
        }
        let mut h = columns(Some(20));
        assert_eq!(h.get_by_label("Columns").value().as_deref(), Some("20"));
        h.get_by_label("Fewer").click();
        h.run();
        assert_eq!(h.state().stepped, [12]);
        // Numbers that differ: there is nothing to go on from.
        let mut h = columns(None);
        h.get_by_label("More").click();
        h.run();
        assert!(h.state().stepped.is_empty());
    }
}

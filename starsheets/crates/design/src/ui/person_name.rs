//! A person's name in a list of people (James, 24 Dec 2026): the display name once, "(username)"
//! quietly behind it only when the list needs it ([`crate::people::SameNames`]), and always
//! "user: name" when the pointer rests on it. The Share windows, the people picker, Drive's
//! Sharing panel and Settings > People all draw this, so the rule lives in one place.

use super::Look;
use crate::current::{space, text};
use egui::{Align, Label, Layout, Response, RichText, TextStyle, TextWrapMode, Ui, WidgetText, vec2};

/// Whose name, and how it is shown.
#[derive(Clone, Copy, Debug, Default)]
pub struct PersonName<'a> {
    /// The display name; empty: the username stands in.
    pub name: &'a str,
    pub username: &'a str,
    /// The signed-in person: "(you)" after the name.
    pub you: bool,
    /// "(username)" behind the name ([`crate::people::SameNames::username_shown`]).
    pub tag: bool,
    /// Struck through and quiet: about to be removed.
    pub gone: bool,
}

/// Draws the name on one line, at most `room` wide: a long name is cut with "\u{2026}" (the whole
/// name then shows on hover too), the username behind it keeps its place.
pub fn person_name(ui: &mut Ui, look: &Look, p: PersonName<'_>, room: f32) -> Response {
    let shown = if p.name.trim().is_empty() { p.username } else { p.name.trim() };
    let words = if p.you { format!("{shown} (you)") } else { shown.to_string() };
    let style = |t: &str, ink| RichText::new(t).size(text::BODY).color(ink);
    let mut name = style(&words, if p.gone { look.dim } else { look.text });
    if p.gone {
        name = name.strikethrough();
    }
    let cut = |ui: &Ui, t: RichText, w: f32| WidgetText::from(t).into_galley(ui, Some(TextWrapMode::Truncate), w.max(0.0), TextStyle::Body);
    let tag = (p.tag && shown != p.username).then(|| cut(ui, style(&format!("({})", p.username), look.dim), room * 0.45));
    let tag_w = tag.as_ref().map_or(0.0, |g| g.size().x + space::XS);
    let name = cut(ui, name, room - tag_w);
    let elided = name.elided;
    let size = vec2(name.size().x + tag_w, name.size().y);
    let r = ui
        .allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            let label = |g| Label::new(g).selectable(false).show_tooltip_when_elided(false);
            let r = ui.add(label(name));
            match tag {
                Some(t) => r | ui.add(label(t)),
                None => r,
            }
        })
        .inner;
    let hint = crate::people::user_hint(p.username);
    r.on_hover_text(if elided { format!("{words}\n{hint}") } else { hint })
}

/// One person's line in a plain list (Settings > People): `picture`, the name, and what `right`
/// adds from the right edge inwards, all on one centre line; the name is cut where that begins.
pub fn person_line(ui: &mut Ui, look: &Look, who: PersonName<'_>, picture: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), super::LIST_ROW_HEIGHT), Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = space::M;
        picture(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right(ui);
            let room = ui.available_width();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| person_name(ui, look, who, room));
        });
    });
}

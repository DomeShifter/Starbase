//! A person's name in a list of people (James, 24 Dec 2026): the display name once, "(username)"
//! quietly behind it only when the list needs it ([`crate::people::SameNames`]), and always
//! "user: name" when the pointer rests on it. The Share windows, the people picker, Drive's
//! Sharing panel and Settings > People all draw this, so the rule lives in one place.

use super::Look;
use crate::current::{space, text};
use egui::{Align, Layout, Response, RichText, TextStyle, TextWrapMode, Ui, WidgetText, vec2};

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

impl<'a> PersonName<'a> {
    /// A line of Settings > People: the username always stands behind the name, because that list
    /// is where a sign-in name is looked up (James, 24 Dec 2026).
    pub fn listed(name: &'a str, username: &'a str) -> Self {
        PersonName { name, username, tag: true, ..Default::default() }
    }
}

/// How the room of one line is shared: `(name, tag)` widths from the full width of the name and of
/// the "(username)" and the gap between. Both whole when they fit; otherwise the username gets the
/// room a short name leaves, but at least two fifths, so a long name does not squeeze it to nothing
/// and two long usernames are not cut at the same place.
pub(crate) fn share_room(name_w: f32, tag_w: f32, gap: f32, room: f32) -> (f32, f32) {
    let avail = (room - gap).max(0.0);
    if name_w + tag_w <= avail {
        return (name_w, tag_w);
    }
    let tag = tag_w.min((avail - name_w).max(avail * 0.4));
    (avail - tag, tag)
}

/// Draws the name on one line, at most `room` wide: a long name is cut with "\u{2026}" (the whole
/// name then shows on hover too) and then the username stands behind it, so two long names that
/// differ only after the cut are still told apart. Name and username can both be copied (card 578); the
/// response says a click on them too, for a row that is clicked as a whole.
pub fn person_name(ui: &mut Ui, look: &Look, p: PersonName<'_>, room: f32) -> Response {
    let shown = if p.name.trim().is_empty() { p.username } else { p.name.trim() };
    let words = if p.you { format!("{shown} (you)") } else { shown.to_string() };
    let style = |t: &str, ink| RichText::new(t).size(text::BODY).color(ink);
    let mut name = style(&words, if p.gone { look.dim } else { look.text });
    if p.gone {
        name = name.strikethrough();
    }
    let galley = |ui: &Ui, t: RichText, mode, w: f32| WidgetText::from(t).into_galley(ui, Some(mode), w.max(0.0), TextStyle::Body);
    let whole = galley(ui, name.clone(), TextWrapMode::Extend, f32::INFINITY).size().x;
    let tag_text = style(&format!("({})", p.username), look.dim);
    let (name, tag) = if shown != p.username && (p.tag || whole > room) {
        let tag_whole = galley(ui, tag_text.clone(), TextWrapMode::Extend, f32::INFINITY).size().x;
        let (nw, tw) = share_room(whole, tag_whole, space::XS, room);
        (galley(ui, name, TextWrapMode::Truncate, nw + 0.01), Some(galley(ui, tag_text, TextWrapMode::Truncate, tw + 0.01)))
    } else {
        (galley(ui, name, TextWrapMode::Truncate, room), None)
    };
    let tag_w = tag.as_ref().map_or(0.0, |g| g.size().x + space::XS);
    let elided = name.elided;
    let size = vec2(name.size().x + tag_w, name.size().y);
    let r = ui
        .allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            let label = |g| super::copyable(g).show_tooltip_when_elided(false);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_username_gets_the_room_a_short_name_leaves() {
        let (n, t) = share_room(30.0, 400.0, 4.0, 300.0);
        assert!((n - 30.0).abs() < 0.5 && (t - 266.0).abs() < 0.5, "a short name keeps its width: {n} {t}");
        let (n, t) = share_room(400.0, 400.0, 4.0, 300.0);
        assert!(n >= 150.0 && t >= 100.0 && n + t + 4.0 <= 300.5, "two long ones both get room: {n} {t}");
        let (n, t) = share_room(100.0, 50.0, 4.0, 300.0);
        assert_eq!((n, t), (100.0, 50.0), "both fit: neither is cut");
    }
}

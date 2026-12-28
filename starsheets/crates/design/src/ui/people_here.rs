//! Who else has this file open (card 661): a circle for each person and "+N" for the rest, with the
//! name and what they may do when the pointer rests on it. Sheets draws it in the header's Extras
//! part; made to be shared by every app that shows who is here.

use super::Look;
use crate::current::text;
use crate::people::SameNames;
use egui::{Response, RichText, Ui};

/// The size of a circle, and the most that are drawn before "+N".
const CIRCLE: f32 = 30.0;
pub const CIRCLES: usize = 5;

/// Somebody with the file open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Here {
    /// Empty: a guest, with sign-in off.
    pub username: String,
    pub name: String,
    pub colour: String,
    /// What they may do, as the server says it: "edit", "comment" or "view". Another word (a server
    /// newer or older than this page) says nothing about it.
    pub can: String,
}

/// The other people, one entry each however many tabs they have: `tabs` is every tab with its
/// connection, `you` this tab's, `me` the username of this page. Guests can't be told apart, so
/// each of their tabs counts.
pub fn others_here(tabs: impl IntoIterator<Item = (String, Here)>, you: &str, me: &str) -> Vec<Here> {
    let mut out: Vec<Here> = Vec::new();
    for (tab, p) in tabs {
        if tab == you || (!p.username.is_empty() && p.username == me) {
            continue;
        }
        if p.username.is_empty() || !out.iter().any(|o| o.username == p.username) {
            out.push(p);
        }
    }
    out
}

/// What the pointer shows for one of them.
fn hint(p: &Here, _same: &SameNames) -> String {
    format!("{} is here", p.name)
}

/// Draws them, in the order given from left to right in either direction of `ui`; `picture` is the
/// app's way to a person's own picture. Says where each stands: "here:<username or name>" and "here:more".
pub fn people_here(
    ui: &mut Ui,
    look: &Look,
    people: &[Here],
    mut picture: impl FnMut(&egui::Context, &str) -> Option<egui::TextureHandle>,
) -> Vec<(String, egui::Rect)> {
    let same = SameNames::of_people(people.iter().map(|p| (p.name.as_str(), p.username.as_str())));
    let mut at = Vec::new();
    let mut note = |r: Response, key: &str, words: String| {
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &words));
        at.push((format!("here:{key}"), r.rect));
        r.on_hover_text(words);
    };
    for p in people.iter().rev().take(CIRCLES) {
        let pic = picture(ui.ctx(), &p.username);
        let r = crate::account::avatar(ui, &p.name, &p.colour, pic.as_ref(), CIRCLE);
        note(r, if p.username.is_empty() { &p.name } else { &p.username }, hint(p, &same));
        ui.add_space(2.0);
    }
    if people.len() > CIRCLES {
        let words = people[CIRCLES..].iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join("\n");
        let r = ui.label(RichText::new(format!("+{}", people.len() - CIRCLES)).size(text::NOTE).color(look.dim));
        note(r, "more", words);
    }
    at
}

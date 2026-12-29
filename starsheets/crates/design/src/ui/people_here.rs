//! Who else has this file open (card 661): a circle for each person and "+N" for the rest, with the
//! name and what they may do when the pointer rests on it. Sheets draws it in the header's Extras
//! part, Docs and Slides through `here_line`.

use super::Look;
use crate::current::text;
use crate::people::SameNames;
use egui::{RichText, Ui};

/// The size of a circle, and the most that are drawn before "+N".
const CIRCLE: f32 = 30.0;
pub const CIRCLES: usize = 5;

/// [`Here::can`] of somebody who is changing the file now: the server knows of changes of theirs that aren't saved.
pub const EDITING: &str = "editing";

/// Somebody with the file open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Here {
    /// Empty: a guest, with sign-in off.
    pub username: String,
    pub name: String,
    pub colour: String,
    /// What they may do, as the server says it: "edit", "comment" or "view", or [`EDITING`]. Another
    /// word (a server newer or older than this page) says nothing about it.
    pub can: String,
}

/// The other people, one entry each however many tabs they have: `tabs` is every tab with its
/// connection, `you` this tab's, `me` the username of this page. Somebody whose tabs may do
/// different things is shown with the most. Guests can't be told apart, so each of their tabs counts.
pub fn others_here(tabs: impl IntoIterator<Item = (String, Here)>, you: &str, me: &str) -> Vec<Here> {
    let much = |p: &Here| ["view", "comment", "edit"].iter().position(|c| *c == p.can);
    let mut out: Vec<Here> = Vec::new();
    for (tab, p) in tabs {
        if tab == you || (!p.username.is_empty() && p.username == me) {
            continue;
        }
        match out.iter_mut().find(|o| !p.username.is_empty() && o.username == p.username) {
            Some(had) if much(&p) > much(had) => *had = p,
            Some(_) => {}
            None => out.push(p),
        }
    }
    out
}

/// Their name, with the username when somebody else here has the same name.
pub fn shown_name(p: &Here, same: &SameNames) -> String {
    let name = if p.name.trim().is_empty() { &p.username } else { p.name.trim() };
    if same.username_shown(&p.name, &p.username, "") { format!("{name} ({})", p.username) } else { name.to_string() }
}

/// What the pointer shows for one of them. "Can edit" and not "editing" while having the file open is all that is
/// known.
fn hint(p: &Here, same: &SameNames) -> String {
    let who = shown_name(p, same);
    match p.can.as_str() {
        EDITING => format!("{who}: editing"),
        "edit" => format!("{who}: can edit"),
        "comment" => format!("{who}: can comment"),
        "view" => format!("{who}: viewing"),
        _ => format!("{who} is here"),
    }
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
    let (circles, rest) = people.split_at(people.len().min(CIRCLES));
    let mut parts: Vec<Option<&Here>> = circles.iter().map(Some).collect();
    if !rest.is_empty() {
        parts.push(None);
    }
    if ui.layout().prefer_right_to_left() {
        parts.reverse();
    }
    let mut at = Vec::new();
    for (i, part) in parts.into_iter().enumerate() {
        if i > 0 {
            ui.add_space(2.0);
        }
        let (r, key, words) = match part {
            Some(p) => {
                let pic = picture(ui.ctx(), &p.username);
                let r = crate::account::avatar(ui, &p.name, &p.colour, pic.as_ref(), CIRCLE);
                (r, if p.username.is_empty() { p.name.as_str() } else { p.username.as_str() }, hint(p, &same))
            }
            None => {
                let r = ui.label(RichText::new(format!("+{}", rest.len())).size(text::NOTE).color(look.dim));
                (r, "more", rest.iter().map(|p| hint(p, &same)).collect::<Vec<_>>().join("\n"))
            }
        };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &words));
        at.push((format!("here:{key}"), r.rect));
        r.on_hover_text(words);
    }
    at
}

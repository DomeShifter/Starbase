//! The question before something moves INTO a shared drive (card 303 slice 6, decision D8).
//!
//! Like the owner question it only draws: the host fetches who the items are shared with and who
//! the drive's members are, builds a [`DriveMoveAsk`] and sends the move only on [`Confirm::Yes`].
//! A yellow box names the people (and links) that lose access for good, and appears only when
//! someone does; the quiet box names who gains access.

use super::access::warn_colours;
use super::{Confirm, Look, dialog_footer, radius, space, text};
use egui::{Frame, Margin, RichText, Ui};

/// Why a move out of a drive is greyed for an Editor or Viewer.
pub const MOVE_OUT_MANAGER_ONLY: &str = "Only a Manager can move files out of this drive";

/// What the dialog says, already worded by the host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DriveMoveAsk {
    /// "Move \u{201c}Quote.xlsx\u{201d} into Team plans?"
    pub title: String,
    /// "It will belong to the drive, not to you. Its earlier versions go with it."
    pub intro: String,
    /// Heading and line of the yellow box; None = nobody loses access.
    pub loses: Option<(String, String)>,
    /// Heading and line of the quiet box ("The 4 members of Team plans will have access").
    pub gains: (String, String),
}

/// Who loses access, as a heading: "Carol Diaz and anyone with the link will lose access".
/// `names` are the people who are not members of the drive; `links` says a link is on.
pub fn loses_heading(names: &[String], links: bool) -> Option<String> {
    let mut who = match names {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, rest @ ..] => format!("{a} and {} others", rest.len()),
    };
    if links {
        who = if who.is_empty() { "Anyone with the link".into() } else { format!("{who} and anyone with the link") };
    }
    (!who.is_empty()).then(|| format!("{who} will lose access"))
}

fn boxed(ui: &mut Ui, fill: egui::Color32, ink: egui::Color32, head: &str, line: &str, warn: bool) {
    Frame::NONE.fill(fill).corner_radius(radius::BUTTON).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.vertical(|ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(if warn { format!("\u{26a0} {head}") } else { head.to_string() }).size(text::BODY).strong().color(ink),
                )
                .wrap(),
            );
            ui.add(egui::Label::new(RichText::new(line).size(text::BODY).color(ink)).wrap());
        });
    });
    ui.add_space(space::S);
}

/// Draws the question; Cancel (also Escape or a click outside) is the default. Targets
/// "<prefix>:cancel" and "<prefix>:move" for the real-input scripts.
pub fn drive_move_dialog(ctx: &egui::Context, look: &Look, prefix: &str, ask: &DriveMoveAsk) -> (Confirm, Vec<(String, egui::Rect)>) {
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(egui::CornerRadius::same(super::DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(60) });
    let shown = egui::Modal::new(egui::Id::unique(("starbase_drive_move", prefix))).frame(frame).show(ctx, |ui| {
        ui.set_width(512.0);
        ui.label(RichText::new(&ask.title).size(text::TITLE).color(look.text));
        ui.add_space(space::M);
        ui.add(egui::Label::new(RichText::new(&ask.intro).size(text::BODY).color(look.dim)).wrap());
        ui.add_space(space::M);
        if let Some((head, line)) = &ask.loses {
            let (fill, ink) = warn_colours(look);
            boxed(ui, fill, ink, head, line, true);
        }
        boxed(ui, look.hover, look.text, &ask.gains.0, &ask.gains.1, false);
        dialog_footer(ui, look, &["Cancel", "Move"], true)
    });
    let rects: Vec<egui::Rect> = shown.inner.iter().map(|r| r.rect).collect();
    let answer = if shown.inner.get(1).is_some_and(egui::Response::clicked) {
        Confirm::Yes
    } else if shown.inner.first().is_some_and(egui::Response::clicked) || shown.should_close() {
        Confirm::Cancel
    } else {
        Confirm::Open
    };
    let targets = ["cancel", "move"].iter().zip(rects).map(|(n, r)| (format!("{prefix}:{n}"), r)).collect();
    (answer, targets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_names_people_then_the_link() {
        assert_eq!(loses_heading(&["Bob".into()], true).as_deref(), Some("Bob and anyone with the link will lose access"));
        assert_eq!(loses_heading(&[], true).as_deref(), Some("Anyone with the link will lose access"));
        assert_eq!(loses_heading(&["A".into(), "B".into(), "C".into()], false).as_deref(), Some("A and 2 others will lose access"));
        assert_eq!(loses_heading(&[], false), None);
    }
}

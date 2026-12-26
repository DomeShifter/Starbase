//! What can be done with faces on a person's page (card 651): one place for the words, their
//! order and the menu row. The bar over ticked faces, its three dots (people_select.rs) and a
//! face's right-click menu (people_faces.rs) all take them from here. A row explains itself beside its
//! label (a touch screen has no tooltip); the tooltip says in a sentence what will happen.

use egui::{Rect, Ui, pos2};

use super::who_label;
use crate::house;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FaceAct {
    Open,
    Cover,
    Confirm,
    Not,
    Else,
    NotFace,
    Hide,
    OnScreen,
}

/// The faces nobody has to be named for, in the order both menus show them.
pub(super) const MARKS: [FaceAct; 2] = [FaceAct::NotFace, FaceAct::Hide];

/// The three dots' name and tooltip.
pub(super) const MORE: &str = "More choices";
pub(super) const MORE_TIP: &str = "More choices: not a face, hide, select all on screen.";

pub(super) struct Words {
    pub icon: &'static str,
    pub label: String,
    /// The small explanation beside the label in a menu.
    pub note: &'static str,
    pub tip: String,
}

/// The words of `act` for `n` faces on the page of `name` (empty: a group nobody has named).
pub(super) fn words(act: FaceAct, name: &str, n: usize) -> Words {
    let (who, named, one) = (who_label(name), !name.trim().is_empty(), n <= 1);
    let faces = if one { "this face" } else { "these faces" };
    let them = if one { "it" } else { "them" };
    let off = if named { format!("off {who}") } else { "out of this group".to_string() };
    let take_off = || match (named, one) {
        (true, true) => format!("Takes this face {off}. You can say who it is."),
        (true, false) => format!("Takes these faces {off}. You can say who they are."),
        // The question that follows has no box for a name here.
        (false, _) => format!("Takes {faces} {off}."),
    };
    let (icon, label, note, tip) = match act {
        FaceAct::Open => ("open_in_new", "Open picture".into(), "", "Opens the picture this face is in.".into()),
        FaceAct::Cover => ("image", "Use as profile picture".into(), "", format!("Shows this face for {who} in People.")),
        FaceAct::Confirm => (
            "check",
            format!("Yes, this is {who}"),
            "Stop flagging this face.",
            match (named, one) {
                (true, true) => format!("Confirms that this is {who}. Starbase stops asking about this face."),
                (true, false) => format!("Confirms that these are all {who}. Starbase stops asking about these faces."),
                (false, _) => {
                    format!("Confirms that {faces} belong{} in this group. Starbase stops asking about {them}.", if one { "s" } else { "" })
                }
            },
        ),
        FaceAct::Not => ("close", format!("Not {who}…"), if named { "It is someone else. Choose who." } else { "It is someone else." }, take_off()),
        FaceAct::Else => {
            ("person_add", "This is someone else…".into(), if named { "Say who it is." } else { "Take it out of this group." }, take_off())
        }
        FaceAct::NotFace => (
            "remove",
            "Not a face".into(),
            "A pattern, an object or a bad crop.",
            if one {
                format!("For a pattern, an object or a bad crop. Takes it {off}, and Starbase won't treat it as a face again.")
            } else {
                format!("For patterns, objects or bad crops. Takes them {off}, and Starbase won't treat them as faces again.")
            },
        ),
        FaceAct::Hide => (
            "visibility_off",
            "Hide this person (a stranger)".into(),
            "Goes to Hidden people.",
            format!(
                "Takes {faces} {off} and puts {them} in Hidden people, at the bottom of People. Starbase won't suggest who {}. The photo{}.",
                if one { "it is" } else { "they are" },
                if one { " stays" } else { "s stay" }
            ),
        ),
        FaceAct::OnScreen => (
            "checklist",
            "Select all on screen".into(),
            "Only what you can see now.",
            if n == 0 { "Selects all the faces you can see now.".into() } else { "Also selects the other faces you can see now.".into() },
        ),
    };
    let tip = if n == 0 && act != FaceAct::OnScreen { "Select one or more faces first.".into() } else { tip };
    Words { icon, label, note, tip }
}

/// Cancel's tooltip with `n` faces ticked.
pub(super) fn cancel_tip(n: usize) -> &'static str {
    if n == 0 { "Stops selecting. Nothing changes." } else { "Clears the selection. Nothing changes." }
}

/// The width a menu of `acts` needs for each label with its explanation beside it.
pub(super) fn width(ui: &Ui, acts: &[FaceAct], name: &str, n: usize) -> f32 {
    let lines: Vec<String> = acts.iter().map(|a| words(*a, name, n)).map(|w| format!("{}    {}", w.label, w.note)).collect();
    house::fit_width(ui, lines.iter().map(String::as_str), true)
}

/// One menu row, with house target `target` over all of it. True when chosen.
pub(super) fn row(ui: &mut Ui, act: FaceAct, name: &str, n: usize, target: &str) -> bool {
    let w = words(act, name, n);
    let y = ui.cursor().min.y;
    let hit = house::menu_row_tip(ui, Some(w.icon), &w.label, w.note, &w.tip, n > 0 || act == FaceAct::OnScreen);
    let all = Rect::from_min_max(pos2(ui.max_rect().min.x, y), pos2(ui.max_rect().max.x, ui.cursor().min.y.max(y + 32.0)));
    house::target(ui.ctx(), target, all);
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_without_a_name_is_never_promised_a_name_box() {
        assert_eq!(words(FaceAct::Not, "", 1).tip, "Takes this face out of this group.");
        assert_eq!(words(FaceAct::Else, "", 1).note, "Take it out of this group.");
        assert_eq!(words(FaceAct::Not, "", 2).tip, "Takes these faces out of this group.");
        assert_eq!(words(FaceAct::Confirm, "", 1).tip, "Confirms that this face belongs in this group. Starbase stops asking about it.");
        assert_eq!(words(FaceAct::Confirm, "", 3).tip, "Confirms that these faces belong in this group. Starbase stops asking about them.");
        assert_eq!(words(FaceAct::Not, "Sam", 1).note, "It is someone else. Choose who.");
    }

    #[test]
    fn every_row_has_its_icon() {
        use FaceAct::*;
        for a in [Open, Cover, Confirm, Not, Else, NotFace, Hide, OnScreen] {
            assert!(crate::icons::has(words(a, "Sam", 1).icon), "{a:?}");
        }
    }
}

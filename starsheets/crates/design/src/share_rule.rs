//! One Share rule for every app (James 2026-11-30): Share is never hidden from people who can
//! open a file, folder or album. Editors and owners get it enabled; viewers, commenters and items
//! that failed to open get it GREYED, with [`NOTE`] on hover and, because touch has no hover, for
//! a few seconds after a click or tap. Sheets, Docs, Slides, Drive and Photos albums all use this.
//!
//! Photos albums are the one exception: only an album's Managers may share it, because the
//! server refuses `members` changes from anyone else (server photos/shared_albums.rs, `change`).
//!
//! TODO(#384): when the shared role rules (`role.rs`) land, make [`can_share`] call
//! `Role::can_share` and make that editor-or-owner (James 2026-11-30).

use egui::{Align2, Area, Frame, Id, Order, Rect, Response, Sense, Ui};

/// The note on a greyed Share control.
pub const NOTE: &str = "Only people who can change this folder can share it";

/// How long the note stays after a click or tap, in seconds.
pub const TAP_SECS: f64 = 3.0;

/// Who may share, from a role word as the server sends it ("view", "comment", "edit", "owner"
/// and the long spellings). An unknown or missing word means view only: greyed.
pub fn can_share(role: &str) -> bool {
    matches!(role, "edit" | "editor" | "owner" | "manager")
}

/// Shows the note on a greyed Share control drawn at `rect`: on hover, and for [`TAP_SECS`]
/// after a click or tap. Returns whether the note is showing (the apps put it in their test
/// hook as the `share:note` target).
pub fn note(ui: &Ui, rect: Rect, id: Id) -> bool {
    let r = ui.interact(rect, id, Sense::click());
    note_on(ui, &r, id)
}

/// [`note`] for a control the app already interacted with (its response must sense clicks).
pub fn note_on(ui: &Ui, r: &Response, id: Id) -> bool {
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let key = id.with("share_note_tap");
    if r.clicked() {
        ctx.data_mut(|d| d.insert_temp(key, now));
    }
    let tapped = ctx.data(|d| d.get_temp::<f64>(key)).is_some_and(|t| now - t < TAP_SECS);
    if tapped {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
    let on = tapped || r.hovered();
    if on {
        Area::new(id.with("share_note"))
            .order(Order::Tooltip)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(egui::pos2(r.rect.max.x, r.rect.max.y + 6.0))
            .interactable(false)
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(NOTE);
                });
            });
    }
    on
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editors_and_owners_share_everyone_else_is_greyed() {
        for (word, ok) in [
            ("owner", true),
            ("manager", true),
            ("edit", true),
            ("editor", true),
            ("comment", false),
            ("commenter", false),
            ("view", false),
            ("viewer", false),
            ("", false),
            ("bogus", false),
        ] {
            assert_eq!(can_share(word), ok, "{word}");
        }
    }
}

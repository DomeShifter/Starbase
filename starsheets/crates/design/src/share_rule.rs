//! One Share rule for every app (James 2026-11-30): Share is never hidden from people who can
//! open a file, folder or album. Editors and owners get it enabled; viewers, commenters and items
//! that failed to open get it GREYED, with [`NOTE`] on hover and, because touch has no hover, for
//! a few seconds after a click or tap. Sheets, Docs, Slides, Drive and Photos albums all use this.
//!
//! Photos albums are the one exception: only an album's Managers may share it, because the
//! server refuses `members` changes from anyone else (server photos/shared_albums.rs, `change`).
//!
//! Who may change WHAT in sharing (card 159 step A0, with card 164, James 2026-12-01) is decided
//! here too, with no egui, so the server enforces the same rule the apps show: [`may_share`],
//! [`may_set_person`], [`may_set_general`] and [`OwnerOnly`]. The server (sharing.rs,
//! photos/shared_albums.rs) calls these for every sharing request.
//!
//! Every app's greying goes through [`can_share`], [`may_share`], [`enabled`] or [`button`] (card
//! 159 step E): no app keeps its own copy. `Role::can_share` is NOT this rule: it means "is the
//! owner" (an album's Manager counts as one), used for owner-only settings, so it stays.

#[cfg(feature = "egui")]
use egui::{Id, Rect, Response, Sense, Ui};

use crate::Role;

/// The note on a greyed Share control.
pub const NOTE: &str = "Only people who can change this folder can share it";

/// How long the note stays after a click or tap, in seconds.
#[cfg(feature = "egui")]
pub const TAP_SECS: f64 = crate::ui::TAP_SECS;

/// Who may share, from a role word as the server sends it ("view", "comment", "edit", "owner"
/// and the long spellings). An unknown or missing word means view only: greyed.
pub fn can_share(role: &str) -> bool {
    Role::parse(role).is_some_and(may_share)
}

/// Your role from an app's two flags (view only / comment only); otherwise you can change it.
/// (The owner-only parts are checked by the server and the Share window, not the button.)
pub fn role_from(view_only: bool, comment_only: bool) -> Role {
    if view_only {
        Role::Viewer
    } else if comment_only {
        Role::Commenter
    } else {
        Role::Editor
    }
}

/// Is the header Share enabled? From an app's two flags (view only / comment only) and whether the
/// item can be shared right now (`available`: opened, on a server). Greyed, never hidden, when not.
pub fn enabled(view_only: bool, comment_only: bool, available: bool) -> bool {
    may_share(role_from(view_only, comment_only)) && available
}

/// The header Share button for Sheets, Docs and Slides: greyed (never hidden) unless `you` may
/// share ([`can_share`]) and the item can be shared right now (`available`: opened, on a server).
#[cfg(feature = "egui")]
pub fn button(you: Role, available: bool) -> crate::header::Share {
    crate::header::Share { enabled: can_share(you.word()) && available, shared_with: None }
}

/// Anyone who can change an item may share it (files and folders: "Can change"; albums:
/// "Can add photos" and "Can manage"). Viewers and commenters may not.
pub fn may_share(you: Role) -> bool {
    you >= Role::Editor
}

/// Why a sharing request was refused (the server sends this text with a 403).
pub const NOT_YOURS: &str = "Only people who can change this can share it.";
/// A person or setting above the sender's own access.
pub const ABOVE_YOU: &str = "You can only give people up to your own access.";
/// A person who has more access than the sender.
pub const MORE_THAN_YOU: &str = "Only someone with at least their access can change or remove them.";

/// What only the owner of a file, folder or album may change. Co-editors see these settings
/// but can't change them; a request that would change one is refused with [`OwnerOnly::refusal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerOnly {
    /// The owner themselves: never removed or changed by anyone.
    Owner,
    /// The public internet link: on/off, password, expiry, downloads.
    PublicLink,
    /// "Remove location when sharing".
    KeepLocation,
    /// Deleting the item (albums: delete the album for everyone).
    Delete,
}

impl OwnerOnly {
    pub fn refusal(self) -> &'static str {
        match self {
            OwnerOnly::Owner => "Nobody can change or remove the owner.",
            OwnerOnly::PublicLink => "Only the owner can change the public link.",
            OwnerOnly::KeepLocation => "Only the owner can change whether photo locations are shared.",
            OwnerOnly::Delete => "Only the owner can delete this.",
        }
    }
}

/// May someone with access `you` (the owner passes [`Role::Owner`]; an album "Can manage"
/// member is an owner here) set a person who has `from` (`None`: no access yet) to `to`
/// (`None`: remove them)? Up to their own role, and never someone above them. The item's own
/// owner is checked separately ([`OwnerOnly::Owner`]). Leaving a person as they are is always fine.
pub fn may_set_person(you: Role, from: Option<Role>, to: Option<Role>) -> Result<(), &'static str> {
    if from == to {
        return Ok(());
    }
    if !may_share(you) {
        return Err(NOT_YOURS);
    }
    if from.is_some_and(|r| r > you) {
        return Err(MORE_THAN_YOU);
    }
    if to.is_some_and(|r| r > you) {
        return Err(ABOVE_YOU);
    }
    Ok(())
}

/// May `you` change General access ("anyone with an account here") from `from` to `to`
/// (`None`: restricted)? Same rule as for a person: up to your own role.
pub fn may_set_general(you: Role, from: Option<Role>, to: Option<Role>) -> Result<(), &'static str> {
    may_set_person(you, from, to).map_err(|e| if e == MORE_THAN_YOU { ABOVE_YOU } else { e })
}

/// Shows the note on a greyed Share control drawn at `rect`: on hover, and for [`TAP_SECS`]
/// after a click or tap. Returns whether the note is showing (the apps put it in their test
/// hook as the `share:note` target).
#[cfg(feature = "egui")]
pub fn note(ui: &Ui, rect: Rect, id: Id) -> bool {
    let r = ui.interact(rect, id, Sense::click());
    note_on(ui, &r, id)
}

/// [`note`] for a control the app already interacted with (its response must sense clicks).
/// Inside a menu, a click keeps the menu open so the note can be read ([`crate::ui::reason_note`]).
#[cfg(feature = "egui")]
pub fn note_on(ui: &Ui, r: &Response, id: Id) -> bool {
    crate::ui::reason_note(ui, r, id, NOTE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Card 159 E: `enabled` is exactly "may_share of the flags' role, and available".
    #[test]
    fn enabled_follows_the_flags_and_availability() {
        for (v, c, avail, want) in [
            (true, false, true, false),
            (false, true, true, false),
            (false, false, true, true),
            (false, false, false, false),
            (true, true, true, false),
        ] {
            assert_eq!(enabled(v, c, avail), want, "view={v} comment={c} available={avail}");
        }
    }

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

    #[test]
    fn co_editors_share_up_to_their_own_role_viewers_never() {
        use Role::*;
        // Viewers and commenters may not share at all, but leaving things as they are is fine.
        for you in [Viewer, Commenter] {
            assert_eq!(may_set_person(you, None, Some(Viewer)), Err(NOT_YOURS));
            assert_eq!(may_set_person(you, Some(Viewer), None), Err(NOT_YOURS));
            assert_eq!(may_set_person(you, Some(Viewer), Some(Viewer)), Ok(()));
        }
        // A co-editor adds, changes and removes people up to Editor.
        assert_eq!(may_set_person(Editor, None, Some(Editor)), Ok(()));
        assert_eq!(may_set_person(Editor, Some(Editor), Some(Viewer)), Ok(()));
        assert_eq!(may_set_person(Editor, Some(Commenter), None), Ok(()));
        // ...never above it (album "Can add photos" can't give "Can manage"), never someone above them.
        assert_eq!(may_set_person(Editor, None, Some(Owner)), Err(ABOVE_YOU));
        assert_eq!(may_set_person(Editor, Some(Owner), None), Err(MORE_THAN_YOU));
        assert_eq!(may_set_person(Editor, Some(Owner), Some(Viewer)), Err(MORE_THAN_YOU));
        // The owner (or an album "Can manage") does anything.
        assert_eq!(may_set_person(Owner, Some(Owner), None), Ok(()));
        assert_eq!(may_set_person(Owner, None, Some(Owner)), Ok(()));
        // General access: co-editors up to "anyone here can change".
        assert_eq!(may_set_general(Editor, None, Some(Editor)), Ok(()));
        assert_eq!(may_set_general(Viewer, None, Some(Viewer)), Err(NOT_YOURS));
        assert!(may_share(Editor) && may_share(Owner) && !may_share(Commenter));
    }
}

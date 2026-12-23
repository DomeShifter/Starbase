//! Who may do what with comments (card 113): THE one rule for Sheets, Docs and Slides, with no
//! egui, so the server can refuse the same things the apps hide (same pattern as `share_rule`).
//!
//! Owner decisions (20 Dec): "Can comment" may add, reply and resolve ANY thread, but edit and
//! delete only their own. Lead defaults, one line each in [`TABLE`]: "Can change" may delete but
//! not edit another person's comment (P1); a commenter may delete an own thread only while nobody
//! else has replied (P2). [`whose`] mirrors [`signature`]: "Name (username)", or the bare username
//! when the display name is empty. Any other author with no "(username)" (Excel, an older or
//! desktop file) is LEGACY: "Can change" may edit it, as before card 113.
//!
//! LIMIT (until slice 5, when the server writes a verified author): an Excel author named exactly
//! like a username ("maya") cannot be told apart from that person's own bare-username signature.

use crate::Role;

/// Card 495: where a comment goes in changed text. Declared here and not in lib.rs only while card
/// 349's open branch changes lib.rs; its line moves there with slice 1a3.
#[path = "comment_place.rs"]
#[allow(dead_code, reason = "card 495 slice 1b2 uses it")]
pub mod comment_place;
#[cfg(test)]
#[path = "comment_place_tests.rs"]
mod comment_place_tests;

/// Something a person may try with a comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// See threads, the panel and its filter.
    See,
    /// Start a new thread.
    Add,
    Reply,
    /// Resolve any thread.
    Resolve,
    /// Re-open a resolved thread.
    Reopen,
    /// Change the words of an own entry.
    EditOwn,
    /// Change the words of someone else's entry.
    EditOther,
    /// Change the words of an entry with no Starbase author ([`Whose::Legacy`]).
    EditLegacy,
    /// Delete an own thread nobody else has replied to.
    DeleteOwn,
    /// Delete an own thread that someone else has replied to (their replies go too).
    DeleteOwnReplied,
    /// Delete someone else's thread.
    DeleteOther,
    /// Use the @ list (and the server's mentions route).
    Mention,
}

/// The truth table: for each act, may a Viewer, Commenter, Editor, Owner do it? The rule AND the
/// tests read this one table, so the test data is never a copy.
pub const TABLE: [(Act, [bool; 4]); 12] = [
    (Act::See, [true, true, true, true]),
    (Act::Add, [false, true, true, true]),
    (Act::Reply, [false, true, true, true]),
    (Act::Resolve, [false, true, true, true]),
    (Act::Reopen, [false, true, true, true]),
    (Act::EditOwn, [false, true, true, true]),
    // P1 (lead default): nobody edits another person's words.
    (Act::EditOther, [false, false, false, false]),
    // LEGACY (lead 20 Dec): no Starbase author (Excel, older or desktop files): as before card 113.
    (Act::EditLegacy, [false, false, true, true]),
    (Act::DeleteOwn, [false, true, true, true]),
    // P2 (lead default): a commenter's own thread is theirs to delete only until someone else replies.
    (Act::DeleteOwnReplied, [false, false, true, true]),
    (Act::DeleteOther, [false, false, true, true]),
    (Act::Mention, [false, true, true, true]),
];

/// Refusal words.
pub const VIEW_ONLY: &str = "You can only view this file.";
pub const NOT_YOURS: &str = "Only the person who wrote a comment can change its words.";
pub const OTHERS_DELETE: &str = "Only people who can change this file can delete other people's comments.";
pub const REPLIED: &str = "Someone has replied, so only people who can change this file can delete this thread.";

fn column(role: Role) -> usize {
    match role {
        Role::Viewer => 0,
        Role::Commenter => 1,
        Role::Editor => 2,
        Role::Owner => 3,
    }
}

/// May `role` do `act`? `Err` carries the words to show (or the server's refusal).
pub fn may(role: Role, act: Act) -> Result<(), &'static str> {
    // TABLE lists every act in declaration order (who_may_do_what checks it), so this is total.
    let allowed = TABLE[act as usize].1[column(role)];
    if allowed {
        return Ok(());
    }
    Err(match act {
        _ if role == Role::Viewer => VIEW_ONLY,
        Act::EditOther | Act::EditLegacy => NOT_YOURS,
        Act::DeleteOwnReplied => REPLIED,
        _ => OTHERS_DELETE,
    })
}

/// How Starbase signs a comment (the apps call this, so [`whose`] is its exact mirror):
/// "Name (username)", or the bare username when the display name is empty.
pub fn signature(name: &str, username: &str) -> String {
    if name.trim().is_empty() { username.to_string() } else { format!("{} ({username})", name.trim()) }
}

/// Whose an entry is, for the signed-in `username`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Whose {
    /// Signed by this person.
    Own,
    /// Signed by another Starbase person.
    #[default]
    Other,
    /// No Starbase author: an Excel name, an older or desktop file, or none at all.
    Legacy,
}

/// Whose the entry signed `author` is for the signed-in `username` (empty: nobody signed in).
/// See the module LIMIT: a bare author equal to `username` counts as theirs.
pub fn whose(author: &str, username: &str) -> Whose {
    match crate::people::author_parts(author) {
        (_, Some(u)) if !username.is_empty() && u == username => Whose::Own,
        (_, Some(_)) => Whose::Other,
        (bare, None) if !username.is_empty() && bare == username => Whose::Own,
        (_, None) => Whose::Legacy,
    }
}

/// Is `author` the signed-in `username`'s own ([`whose`])?
pub fn is_own(author: &str, username: &str) -> bool {
    whose(author, username) == Whose::Own
}

/// Editing or deleting a thread's entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Edit,
    Delete,
}

/// Which act a change of a thread's entry is: own or not, and for a delete whether someone else
/// has replied (`others_replied`).
pub fn act_for(change: Change, whose: Whose, others_replied: bool) -> Act {
    match (change, whose) {
        (Change::Edit, Whose::Own) => Act::EditOwn,
        (Change::Edit, Whose::Other) => Act::EditOther,
        (Change::Edit, Whose::Legacy) => Act::EditLegacy,
        (Change::Delete, Whose::Other | Whose::Legacy) => Act::DeleteOther,
        (Change::Delete, Whose::Own) if others_replied => Act::DeleteOwnReplied,
        (Change::Delete, Whose::Own) => Act::DeleteOwn,
    }
}

/// Has anyone other than `username` replied (any reply author not their own)?
pub fn others_replied<'a>(replies: impl IntoIterator<Item = &'a str>, username: &str) -> bool {
    replies.into_iter().any(|a| !is_own(a, username))
}

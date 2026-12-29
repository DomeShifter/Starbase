//! What Docs and Slides decide around a save, written once (card 349): what is on the page, the way
//! back to the file after Version history, and what becomes of a save that was refused. Pure (no egui,
//! no browser, no clock), so every rule is a table in `save_rules_tests.rs`; each app does the work.
//!
//! The rule behind them all (cards 417 and 418): content is saved over the version it was made on
//! ([`Save::base`]). That version moves only with the page's own saves, or when all that is in the newer
//! file is on the page too (somebody's comments, Docs, card 495), never because the file was read again:
//! a kept save then gets the server's 409, and becomes a conflicted copy instead of replacing someone's
//! newer work.

/// The server's word (`{"error": …}`) for a save made on an older version of the file. Its other 409s
/// (the folder is being moved, no free name) are not conflicts: nobody changed anything then.
pub const CHANGED: &str = "changed elsewhere";

/// Content to save, and the file version it was made on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub bytes: Vec<u8>,
    pub base: String,
    /// When its bytes were made (card 546; Slides keeps no copies and leaves it out).
    pub made: crate::unsent::Made,
}

/// What is on the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// The file (or this person's own newer content of it): it can be edited and saved.
    #[default]
    Live,
    /// An older version, from Version history. `restored` as in [`Page::Returning`], when they
    /// looked at another one before the restored file was back.
    Older { restored: bool },
    /// On the way to the file as it is now (`restored`: a version was just restored). What is on the
    /// page is not the file, so nothing is edited or saved.
    Returning { restored: bool },
    /// The file could not be opened: the page is blank, and is never saved over it. (Docs only.)
    NotOpened,
}

impl Page {
    /// A version was restored, and the restored file is not on the page yet.
    pub fn restored(self) -> bool {
        matches!(self, Page::Older { restored: true } | Page::Returning { restored: true })
    }

    /// An older version is picked.
    pub fn look(self) -> Page {
        Page::Older { restored: self.restored() }
    }

    /// Back from it, to the file.
    pub fn back(self) -> Page {
        Page::Returning { restored: self.restored() }
    }
}

/// Whose save was answered, and when ([`next`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Who {
    /// A file that is only read (Docs' `.doc`/`.rtf`) is saved for the first time: that makes a new one.
    pub first_save: bool,
    /// They may only comment.
    pub commenter: bool,
    /// This page's own Restore was asked for, and the file is not on its way back yet.
    pub restoring: bool,
}

/// What the server's answer to a save means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// On the server.
    Saved,
    /// Someone else saved first: this version is kept as a "(conflicted copy)".
    KeepCopy,
    /// The page's own Restore, not someone else, may be what changed the file: kept until that is
    /// known, and then put aside or tried again.
    AwaitRestore,
    /// Someone else saved first and this person may only comment: what they wrote stays on their page, unsaved.
    KeepHere,
    /// Kept and tried again by itself; the words say why.
    TryAgain(String),
    /// Signed out: kept and tried again.
    SignedOut,
    /// Not allowed: trying again can't help.
    NotAllowed,
    /// The server can't be reached: kept and tried again.
    Offline(String),
}

/// `answer`: the HTTP status, or a network error. `why`: the server's words for a refusal. Whether the
/// page may save at all ([`crate::own_doc`]) is decided before anything is sent; a save sent under
/// somebody else's sign-in ([`crate::page_person::STATUS`]) is an ordinary failed one.
pub fn next(answer: Result<u16, String>, why: &str, who: Who) -> Next {
    use crate::save::{Reply, classify};
    match answer {
        Ok(200 | 201) => Next::Saved,
        // Only the server's own "changed elsewhere" is a conflict, and never for a first save: that
        // makes a new file, so there is nothing to conflict with.
        Ok(409) if !who.first_save && why == CHANGED => {
            if who.commenter {
                Next::KeepHere
            } else if who.restoring {
                Next::AwaitRestore
            } else {
                Next::KeepCopy
            }
        }
        // Its folder is being moved, or no name is free: an ordinary failed save.
        Ok(409) => Next::TryAgain(format!("Not saved: {}", why.trim_end_matches('.'))),
        Ok(401) => Next::SignedOut,
        // The new file can go somewhere else, so the text is kept for another folder.
        Ok(403 | 404) if who.first_save => Next::TryAgain(format!("Not saved ({why}). Another folder can be picked with the folder icon")),
        Ok(403) => Next::NotAllowed,
        other => match classify(other, why) {
            Reply::Offline(why) => Next::Offline(why),
            _ => Next::TryAgain(format!("Not saved ({why})")),
        },
    }
}

impl Next {
    /// The answer says where the file is now, and a copy made from this save goes there.
    pub fn says_place(&self) -> bool {
        matches!(self, Next::KeepCopy | Next::AwaitRestore)
    }
}

/// What happens to a save that became a copy because the file had changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copied {
    /// Its content is on the page, which goes on with the copy.
    Open,
    /// The page stays with the file. `restored`: it was this page's own Restore that changed it.
    Beside { restored: bool },
}

/// `restoring`: a Restore was asked for and the file is not on its way back yet.
pub fn copied(page: Page, restoring: bool) -> Copied {
    match page {
        Page::Live if !restoring => Copied::Open,
        _ => Copied::Beside { restored: restoring || page.restored() },
    }
}

/// What to do next on the way to the file ([`next_step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// A save is on its way: its answer decides.
    Wait,
    /// The person's own unsaved content comes back on the page, on its own version.
    ShowKept,
    /// The kept save is older than the Restore: it becomes a copy, never a save.
    PutAside,
    Read,
}

/// `busy`: a save is on its way. `kept`: one failed and is kept.
pub fn next_step(page: Page, busy: bool, kept: bool) -> Step {
    match page {
        Page::Live | Page::Older { .. } | Page::NotOpened => Step::Nothing,
        Page::Returning { .. } if busy => Step::Wait,
        Page::Returning { restored: true } if kept => Step::PutAside,
        Page::Returning { restored: false } if kept => Step::ShowKept,
        Page::Returning { .. } => Step::Read,
    }
}

/// Whether letters typed now were meant for a page that is on its way, so they go nowhere and that is
/// said. `not_coming`: the page is not simply on its way (Docs: the file's password is asked for;
/// Slides: the file was taken away). `in_a_box`: a text box has the keyboard.
pub fn typed_too_early(page: Page, not_coming: bool, in_a_box: bool) -> bool {
    matches!(page, Page::Returning { .. }) && !not_coming && !in_a_box
}

/// Splits a file's name for its copy: the last dot starts the ending, unless the name starts with it.
/// A name without an ending gets `ending`. (Docs and Slides; Sheets' places split their own way.)
pub fn split_or(name: &str, ending: &str) -> (String, String) {
    match name.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() => (stem.to_string(), format!(".{e}")),
        _ => (name.to_string(), ending.to_string()),
    }
}

/// What a copy is called that keeps this person's version when someone else changed the file: the one
/// spelling of it. How a name is split, and what stands for a missing ending, is each caller's own;
/// whoever makes the file finds a free name (" (2)").
pub fn conflicted_copy(stem: &str, ending: &str) -> String {
    format!("{stem} (conflicted copy){ending}")
}

/// Whether a copy the server did not make in `folder` (the answer's `code`) goes in the person's own
/// files instead: they may change the file but not add one beside it, or that folder is gone.
pub fn copy_in_own_files(code: u16, folder: &str) -> bool {
    matches!(code, 403 | 404) && !folder.is_empty()
}

/// What to call a copy that was made as `copy`: where it is too, when that is the person's own files.
/// `refused`: the file's folder did not take it ([`copy_in_own_files`]). `asked`: the folder it was
/// meant for; `answered`: the one the server says it is in.
pub fn copy_words(copy: &str, refused: bool, asked: &str, answered: Option<&str>) -> String {
    // Without a folder to ask for, the server took their own files.
    let own = refused || (asked.is_empty() && answered.is_some_and(|f| !f.is_empty()));
    format!("\"{copy}\"{}", if own { " in your own files" } else { "" })
}

/// Takes what a save's answer says about the file: `folder`, where it is now, and `id`. True when the
/// page is on another file from now on (a copy, a new file).
pub fn take_place(answered_id: Option<&str>, answered_folder: Option<&str>, id: &mut Option<String>, folder: &mut String) -> bool {
    // Every answer names it, also without a new id: someone may have moved the file meanwhile.
    if let Some(now) = answered_folder {
        *folder = now.to_string();
    }
    let Some(new) = answered_id.filter(|new| id.as_deref() != Some(new)) else { return false };
    *id = Some(new.to_string());
    true
}

/// A Restore of `file` was done, and its answer says that file is in `answered` now: a copy of what was
/// not saved goes there. False when the page has moved on to another file, which it did not change.
pub fn restored_place(file: &str, answered: Option<&str>, id: Option<&str>, folder: &mut String) -> bool {
    let ours = id == Some(file);
    if let Some(now) = answered.filter(|_| ours) {
        *folder = now.to_string();
    }
    ours
}

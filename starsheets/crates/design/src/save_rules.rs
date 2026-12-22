//! What Docs and Slides decide around a save, written once (card 349): what is on the page, the way
//! back to the file after Version history, and what becomes of a save that was refused. Pure (no egui,
//! no browser, no clock), so every rule is a table in `save_rules_tests.rs`; each app does the work.
//!
//! The rule behind them all (cards 417 and 418): content is saved over the version it was made on
//! ([`Save::base`]). That version moves only with the page's own saves, never because the file was
//! read again: a kept save then gets the server's 409, and becomes a conflicted copy instead of
//! replacing someone's newer work.

/// The server's word (`{"error": …}`) for a save made on an older version of the file. Its other 409s
/// (the folder is being moved, no free name) are not conflicts: nobody changed anything then.
pub const CHANGED: &str = "changed elsewhere";

/// Content to save, and the file version it was made on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub bytes: Vec<u8>,
    pub base: String,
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

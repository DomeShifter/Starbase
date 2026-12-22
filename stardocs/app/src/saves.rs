//! One document's saves and what is on the page, without the browser, so the rules are tested on
//! the desktop (card 418; the same rules and names as Slides' `savequeue.rs`, card 417). The
//! sending, waiting and trying again is the house loop ([`SaveLoop`]).
//!
//! Every save carries the version its content was made on ([`Save::base`]). That version moves only
//! with this page's own saves, never because the file was read again: a kept save then gets the
//! server's 409, and becomes a conflicted copy instead of replacing someone's newer work.

use starbase_design::save::{After, Reply, SaveLoop};

/// How long after a copy could not be made it is tried again (seconds).
const COPY_RETRY: f64 = 15.0;

/// Content to save, and the file version it was made on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub bytes: Vec<u8>,
    pub base: String,
}

/// What became of a save that was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It is what this page goes on with, at this version (the file, or a copy now open).
    Stored(String),
    /// Settled without this page going on with it (kept as a copy beside the file).
    Copied,
    /// Not saved; tried again.
    TryAgain(Reply),
    /// Not saved, and trying again can't help. Still kept, and still unsaved.
    Refused,
}

/// What is on the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// The file (or this person's own newer content of it): it can be edited and saved.
    #[default]
    Live,
    /// An older version, from Version history. `restored` as in [`Page::Returning`], when she
    /// looked at another one before the restored file was back.
    Older { restored: bool },
    /// On the way to the file as it is now (`restored`: a version was just restored). What is on
    /// the page is not the file, so nothing is edited or saved.
    Returning { restored: bool },
    /// The file could not be opened: the page is blank, and is never saved over it.
    NotOpened,
}

impl Page {
    fn restored(self) -> bool {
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

pub fn next_step(page: Page, busy: bool, kept: bool) -> Step {
    match page {
        Page::Live | Page::Older { .. } | Page::NotOpened => Step::Nothing,
        Page::Returning { .. } if busy => Step::Wait,
        Page::Returning { restored: true } if kept => Step::PutAside,
        Page::Returning { restored: false } if kept => Step::ShowKept,
        Page::Returning { .. } => Step::Read,
    }
}

/// Whether the unsent changes of an earlier visit may take the page now, after Send: they go over
/// their own version, so nothing else may be unsaved or on its way.
pub fn may_send_unsent(page: Page, typing: bool, unsaved: bool) -> bool {
    page == Page::Live && !typing && !unsaved
}

/// What becomes of Send ([`send_step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendStep {
    Now,
    Wait,
    /// Waiting can't help: the unsent changes are offered again.
    OfferAgain,
}

/// Send was pressed: see [`may_send_unsent`].
pub fn send_step(page: Page, typing: bool, saves: &Saves) -> SendStep {
    if may_send_unsent(page, typing, saves.unsaved()) {
        return SendStep::Now;
    }
    let refused = page == Page::Live && !typing && saves.refused.is_some();
    if refused || page == Page::NotOpened { SendStep::OfferAgain } else { SendStep::Wait }
}

/// Whether letters typed now were meant for a page that is on its way. `asking`: a question (the
/// file's password) is open; `in_a_box`: a text box has the keyboard.
pub fn typed_too_early(page: Page, asking: bool, in_a_box: bool) -> bool {
    matches!(page, Page::Returning { .. }) && !asking && !in_a_box
}

/// Why nothing can be downloaded now: a download is what is on the page, and there is nothing real
/// on it. `version_shown`: the older version that was picked has arrived and opened.
pub fn no_download(page: Page, version_shown: bool) -> Option<&'static str> {
    match page {
        Page::Live => None,
        Page::Older { .. } if version_shown => None,
        _ => Some("This document isn't open, so it can't be downloaded from here"),
    }
}

/// Content to become a copy beside the file.
struct Aside {
    bytes: Vec<u8>,
    restored: bool,
    /// Not before this time (seconds).
    next: f64,
}

/// One document's saves.
#[derive(Default)]
pub struct Saves {
    run: SaveLoop<Save>,
    refused: Option<Save>,
    aside: Vec<Aside>,
    copying: bool,
}

impl Saves {
    /// Something is not on the server yet: on its way, waiting, kept, or to become a copy.
    pub fn unsaved(&self) -> bool {
        self.run.unsaved() || self.refused.is_some() || !self.aside.is_empty()
    }

    pub fn busy(&self) -> bool {
        self.run.busy()
    }

    /// The save that failed and is kept.
    pub fn kept(&self) -> Option<&Save> {
        self.run.kept().or(self.refused.as_ref())
    }

    /// A new save: `Some` = send it now; `None` = it waits for the one on its way.
    pub fn queue(&mut self, save: Save) -> Option<Save> {
        self.refused = None;
        self.run.queue(save)
    }

    /// `save` has its `answer` at `now` (seconds). `Some` = the save that waited, to send next: it
    /// was typed on top of `save`, so it goes over the version that one made.
    pub fn answered(&mut self, save: Save, answer: Answer, now: f64) -> Option<Save> {
        let (result, version, refused) = match answer {
            Answer::Stored(version) => (Ok(()), Some(version), None),
            Answer::Copied => (Ok(()), None, None),
            Answer::TryAgain(why) => (Err((save, why)), None, None),
            Answer::Refused => (Ok(()), None, Some(save)),
        };
        match self.run.answered(result, now) {
            After::Send(mut next) => {
                if let Some(version) = version {
                    next.base = version;
                }
                Some(next)
            }
            After::Idle => {
                self.refused = refused;
                None
            }
        }
    }

    /// The failed save to try again now, unless the page cannot save (`blocked`).
    pub fn due(&mut self, now: f64, blocked: bool) -> Option<Save> {
        if blocked { None } else { self.run.due(now) }
    }

    /// Something waits for its time to be tried again.
    pub fn retrying(&self) -> bool {
        self.run.retry_at().is_some() || !self.aside.is_empty()
    }

    /// Drops what waits or failed (a commenter's document is read again, so it is out of date).
    pub fn drop_pending(&mut self) {
        self.run.drop_pending();
        self.refused = None;
    }

    /// The kept save becomes a copy ([`Saves::take_aside`]).
    pub fn put_aside(&mut self, restored: bool) {
        if let Some(save) = self.kept().cloned() {
            self.drop_pending();
            self.aside.push(Aside { bytes: save.bytes, restored, next: 0.0 });
        }
    }

    /// Content to make a copy of now, and whether a Restore put it aside; it stays unsaved until
    /// [`Saves::aside_done`].
    pub fn take_aside(&mut self, now: f64) -> Option<(Vec<u8>, bool)> {
        let first = self.aside.first().filter(|a| !self.copying && now >= a.next)?;
        self.copying = true;
        Some((first.bytes.clone(), first.restored))
    }

    pub fn aside_done(&mut self, made: bool, now: f64) {
        self.copying = false;
        if made {
            self.aside.remove(0);
        } else if let Some(first) = self.aside.first_mut() {
            first.next = now + COPY_RETRY;
        }
    }
}

#[cfg(test)]
#[path = "saves_tests.rs"]
mod tests;

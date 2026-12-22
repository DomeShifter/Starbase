//! The server save queue, without the browser: one save on its way, the newest one waiting, and
//! one kept to try again. Plain data so it is tested on the desktop (cards 329 and 417).
//!
//! Every save carries the version its content was made on ([`Save::base`]). That version moves only
//! with this page's own saves, never because the file was read again: a kept save then gets the
//! server's 409, and becomes a conflicted copy instead of replacing someone's newer work.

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
    /// Kept as a copy beside the file; the page stays with the file.
    Copied,
    /// Not saved; worth trying again.
    TryAgain,
    /// Not saved and trying again can't help (403). Still kept, and still unsaved.
    Refused,
}

/// What is on the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// The file (or this person's own newer content of it): it can be edited and saved.
    #[default]
    Live,
    /// An older version, from Version history.
    Older,
    /// On the way back to the file (`restored`: a version was just restored). What is on the page is
    /// not the file, so nothing is edited or saved.
    Returning { restored: bool },
}

/// What to do next on the way back to the file ([`next_step`]).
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
        Page::Live | Page::Older => Step::Nothing,
        Page::Returning { .. } if busy => Step::Wait,
        Page::Returning { restored: true } if kept => Step::PutAside,
        Page::Returning { restored: false } if kept => Step::ShowKept,
        Page::Returning { .. } => Step::Read,
    }
}

/// Whether a file that was just read may go on the page. `first`: nothing was opened yet;
/// `same_base`: the page's version is still the one it had when the read began.
pub fn may_show(page: Page, first: bool, same_base: bool, unsaved: bool) -> bool {
    match page {
        _ if first => true,
        Page::Live => same_base && !unsaved,
        Page::Older => false,
        Page::Returning { .. } => true,
    }
}

/// One presentation's saves.
#[derive(Default)]
pub struct SaveQueue {
    busy: bool,
    waiting: Option<Save>,
    /// The save kept to try again, and the time (ms) it failed.
    retry: Option<(Save, f64)>,
    /// Content put aside at a Restore, each to become a copy, and the time (ms) that last failed.
    aside: Vec<(Vec<u8>, f64)>,
    copying: bool,
}

impl SaveQueue {
    /// Something is not on the server yet: on its way, waiting, kept, or to become a copy.
    pub fn unsaved(&self) -> bool {
        self.busy || self.waiting.is_some() || self.retry.is_some() || !self.aside.is_empty()
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    /// The save kept to try again.
    pub fn kept(&self) -> Option<&Save> {
        self.retry.as_ref().map(|(s, _)| s)
    }

    /// A new save: `Some` = send it now (the queue is then busy); `None` = it waits for the one on
    /// its way, replacing any older waiting one.
    pub fn queue(&mut self, save: Save) -> Option<Save> {
        self.retry = None;
        if self.busy {
            self.waiting = Some(save);
            return None;
        }
        self.busy = true;
        Some(save)
    }

    /// `save` has its `answer` at `now` (ms). `Some` = the save that waited, to send next (the queue
    /// stays busy); it was typed on top of `save`, so it goes over the version that one made.
    pub fn answered(&mut self, save: Save, answer: Answer, now: f64) -> Option<Save> {
        if let Some(mut next) = self.waiting.take() {
            // Newer content goes now: a failed older save must never be sent after it.
            if let Answer::Stored(version) = answer {
                next.base = version;
            }
            return Some(next);
        }
        self.busy = false;
        self.retry = match answer {
            Answer::Stored(_) | Answer::Copied => None,
            Answer::TryAgain => Some((save, now)),
            Answer::Refused => Some((save, f64::INFINITY)),
        };
        None
    }

    /// The kept save, to send now (the queue is then busy): once `wait` ms have passed, and not
    /// while the page cannot save (`blocked`: a folder move, or the way back to the file).
    pub fn take_due_unless(&mut self, now: f64, wait: f64, blocked: bool) -> Option<Save> {
        if blocked || self.busy || self.retry.as_ref().is_none_or(|(_, at)| now - at < wait) {
            return None;
        }
        self.busy = true;
        self.retry.take().map(|(s, _)| s)
    }

    /// The kept save becomes a copy ([`SaveQueue::take_aside`]).
    pub fn put_aside(&mut self) {
        self.aside.extend(self.retry.take().map(|(s, _)| (s.bytes, f64::NEG_INFINITY)));
    }

    /// Content to make a copy of now; it stays unsaved until [`SaveQueue::aside_done`].
    pub fn take_aside(&mut self, now: f64, wait: f64) -> Option<Vec<u8>> {
        let (bytes, _) = self.aside.first().filter(|(_, at)| !self.copying && now - at >= wait)?;
        self.copying = true;
        Some(bytes.clone())
    }

    pub fn aside_done(&mut self, made: bool, now: f64) {
        self.copying = false;
        if made {
            self.aside.remove(0);
        } else if let Some(first) = self.aside.first_mut() {
            first.1 = now;
        }
    }

    /// Something waits for its time to be tried again.
    pub fn retrying(&self) -> bool {
        self.retry.is_some() || !self.aside.is_empty()
    }
}

// Today's rules, for the tests written before the fix (card 417).
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "the rules that use them follow")]
pub enum Next {
    Saved,
    KeepCopy,
    SignedOut,
    NotAllowed,
    TryAgain(String),
}

#[cfg(test)]
pub fn next(answer: Result<u16, String>, why: &str) -> Next {
    match answer {
        Ok(200 | 201) => Next::Saved,
        Ok(409) => Next::KeepCopy,
        Ok(401) => Next::SignedOut,
        Ok(403) => Next::NotAllowed,
        Ok(_) => Next::TryAgain(format!("Not saved ({why})")),
        Err(e) => Next::TryAgain(format!("Not saved: couldn't reach the server ({e})")),
    }
}

#[cfg(test)]
pub fn copy_in_own_files(_code: u16, _folder: &str) -> bool {
    false
}

#[cfg(test)]
pub fn may_save(page: Page, view_only: bool, _moving: bool) -> bool {
    page == Page::Live && !view_only
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "the rules that use them follow")]
pub enum Go {
    Nothing,
    ReadQuietly,
    Back(Page),
}

#[cfg(test)]
pub fn back_to_file(page: Page, _unsaved: bool) -> Go {
    if page == Page::Live { Go::ReadQuietly } else { Go::Back(Page::Returning { restored: false }) }
}

#[cfg(test)]
impl Page {
    pub fn look(self) -> Page {
        Page::Older
    }
}

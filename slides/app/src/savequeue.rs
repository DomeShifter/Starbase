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
    /// An older version, from Version history. `restored` as in [`Page::Returning`], when they
    /// looked at another one before the restored file was back.
    Older { restored: bool },
    /// On the way back to the file (`restored`: a version was just restored). What is on the page is
    /// not the file, so nothing is edited or saved.
    Returning { restored: bool },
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
}

/// What happens to a save that became a copy because the file had changed.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copied {
    /// Its content is on the page, which goes on with the copy.
    Open,
    /// The page stays with the file. `restored`: it was this page's own Restore that changed it.
    Beside { restored: bool },
}

/// `restoring`: a Restore was asked for and the file is not on its way back yet.
#[cfg(test)]
pub fn copied(page: Page, _restoring: bool) -> Copied {
    match page {
        Page::Live => Copied::Open,
        _ => Copied::Beside { restored: page.restored() },
    }
}

/// Whether to ask for the file (again) at `now`, on the way back to it. `next`: not before then;
/// `out`: when the read under way began, and whether its answer is arriving, which is never cut off.
#[cfg(test)]
pub fn may_read(now: f64, next: f64, out: Option<(f64, bool)>, wait: f64) -> bool {
    now >= next && out.is_none_or(|(began, _)| now - began >= wait)
}

/// What closing or opening Version history asks of the page ([`back_to_file`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Nothing,
    /// The file is on the page: someone's newer version of it may be shown.
    ReadQuietly,
    Back(Page),
}

pub fn back_to_file(page: Page, unsaved: bool) -> Go {
    match page {
        Page::Live if unsaved => Go::Nothing,
        Page::Live => Go::ReadQuietly,
        Page::Older { restored } => Go::Back(Page::Returning { restored }),
        Page::Returning { .. } => Go::Nothing,
    }
}

/// The server's word for a save made on an older version of the file. Its other 409s (the folder is
/// being moved, no free name) are not conflicts: nobody changed anything.
const CHANGED: &str = "changed elsewhere";

/// What the server's answer to a save means (the same rules as Docs' `save_answer.rs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Saved,
    /// Someone else saved first: this version is kept as a "(conflicted copy)".
    KeepCopy,
    /// Our own Restore, not someone else, may be what changed the file: kept until that is known,
    /// and then put aside or tried again.
    #[cfg(test)]
    #[allow(dead_code, reason = "the rule that uses it follows")]
    AwaitRestore,
    SignedOut,
    NotAllowed,
    /// Kept and tried again by itself; the words say why.
    TryAgain(String),
}

/// `answer`: the HTTP status, or a network error. `why`: the server's words for a refusal.
/// `restoring` as in [`copied`].
pub fn next(answer: Result<u16, String>, why: &str, _restoring: bool) -> Next {
    match answer {
        Ok(200 | 201) => Next::Saved,
        Ok(409) if why == CHANGED => Next::KeepCopy,
        Ok(409) => Next::TryAgain(format!("Not saved: {}", why.trim_end_matches('.'))),
        Ok(401) => Next::SignedOut,
        Ok(403) => Next::NotAllowed,
        Ok(_) => Next::TryAgain(format!("Not saved ({why})")),
        Err(e) => Next::TryAgain(format!("Not saved: couldn't reach the server ({e})")),
    }
}

/// Whether a copy the server did not make in `folder` (the answer's `code`) goes in the person's own
/// files instead: they may change the file but not add one beside it, or that folder is gone.
pub fn copy_in_own_files(code: u16, folder: &str) -> bool {
    matches!(code, 403 | 404) && !folder.is_empty()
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
        Page::Live | Page::Older { .. } => Step::Nothing,
        Page::Returning { .. } if busy => Step::Wait,
        Page::Returning { restored: true } if kept => Step::PutAside,
        Page::Returning { restored: false } if kept => Step::ShowKept,
        Page::Returning { .. } => Step::Read,
    }
}

/// Whether the page's content may be handed over to save now. If not, it stays unsaved on the page:
/// during a folder move (`moving`) it is saved when the move ends.
pub fn may_save(page: Page, view_only: bool, moving: bool) -> bool {
    page == Page::Live && !view_only && !moving
}

/// Whether what is typed now was meant for a page that is on its way back, so it goes nowhere.
/// `in_a_box`: a text box (a rename, a search) has the keyboard, not the slide.
pub fn typed_too_early(page: Page, view_only: bool, in_a_box: bool) -> bool {
    matches!(page, Page::Returning { .. }) && !view_only && !in_a_box
}

/// Whether a file that was just read may go on the page. `first`: nothing was opened yet;
/// `same_base`: the page's version is still the one it had when the read began.
pub fn may_show(page: Page, first: bool, same_base: bool, unsaved: bool) -> bool {
    match page {
        _ if first => true,
        Page::Live => same_base && !unsaved,
        Page::Older { .. } => false,
        Page::Returning { .. } => true,
    }
}

/// Content that is to become a copy of its own.
struct Aside {
    bytes: Vec<u8>,
    /// It is older than a Restore (else it could not go on the page again).
    restored: bool,
    /// When making the copy last failed (ms).
    failed: f64,
}

/// One presentation's saves.
#[derive(Default)]
pub struct SaveQueue {
    busy: bool,
    waiting: Option<Save>,
    /// The save kept to try again, and the time (ms) it failed.
    retry: Option<(Save, f64)>,
    aside: Vec<Aside>,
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
    pub fn put_aside(&mut self, restored: bool) {
        self.aside.extend(self.retry.take().map(|(s, _)| Aside { bytes: s.bytes, restored, failed: f64::NEG_INFINITY }));
    }

    /// Content to make a copy of now, and whether a Restore put it aside; it stays unsaved until
    /// [`SaveQueue::aside_done`].
    pub fn take_aside(&mut self, now: f64, wait: f64) -> Option<(Vec<u8>, bool)> {
        let first = self.aside.first().filter(|a| !self.copying && now - a.failed >= wait)?;
        self.copying = true;
        Some((first.bytes.clone(), first.restored))
    }

    pub fn aside_done(&mut self, made: bool, now: f64) {
        self.copying = false;
        if made {
            self.aside.remove(0);
        } else if let Some(first) = self.aside.first_mut() {
            first.failed = now;
        }
    }

    /// Something waits for its time to be tried again.
    pub fn retrying(&self) -> bool {
        self.retry.is_some() || !self.aside.is_empty()
    }
}

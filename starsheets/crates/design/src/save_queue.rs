//! One open file's saves in the browser, for Docs and Slides (card 349): one on its way, the newest one
//! waiting, one that failed and is kept, and content that is to become a copy. The sending, waiting and
//! trying again is the house loop ([`SaveLoop`]); what an answer means is in [`crate::save_rules`]. No
//! egui, no browser and no clock here: each app passes the time, in seconds.
//!
//! Every save carries the version its content was made on ([`Save::base`]). That version moves only
//! with this page's own saves, or when all that is in the newer file is on the page too
//! ([`Answer::Joined`], Docs only), never because the file was read again: a kept save then gets the
//! server's 409, and becomes a conflicted copy instead of replacing someone's newer work.

use crate::save::{After, Reply, SaveLoop};
use crate::save_rules::Save;
use crate::unsent::Made;

/// How long after a copy could not be made it is tried again (seconds).
const COPY_RETRY: f64 = 15.0;

/// What became of a save that was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It is what this page goes on with, at this version (the file, or a copy now open).
    Stored(String),
    /// Settled without this page going on with it (kept as a copy beside the file).
    Copied,
    /// Not saved, but what was in its way is on the page now, with all of this save and of the one that
    /// waits. The app queues the page as it is at once: until then nothing counts as unsaved.
    Joined,
    /// Not saved; tried again.
    TryAgain(Reply),
    /// Not saved, and trying again can't help. Still kept, and still unsaved.
    Refused,
}

/// Content to become a copy beside the file.
struct Aside {
    bytes: Vec<u8>,
    made: Made,
    restored: bool,
    /// Not before this time (seconds).
    next: f64,
}

/// One file's saves.
#[derive(Default)]
pub struct Saves {
    run: SaveLoop<Save>,
    refused: Option<Save>,
    aside: Vec<Aside>,
    copying: bool,
}

impl Saves {
    /// With an app's own waits between tries ([`SaveLoop::with_waits`]); the default is the house's.
    pub fn with_waits(waits: &'static [f64]) -> Self {
        Saves { run: SaveLoop::with_waits(waits), ..Default::default() }
    }

    /// Something is not on the server yet: on its way, waiting, kept, or to become a copy.
    pub fn unsaved(&self) -> bool {
        self.run.unsaved() || self.refused.is_some() || !self.aside.is_empty()
    }

    /// What the others with the file open are told as "editing" (card 661). `dirty`: something isn't queued yet.
    /// Not a save that was refused for good: that one stays unsaved without anybody typing.
    pub fn editing(&self, dirty: bool) -> bool {
        !self.refused() && (dirty || self.unsaved())
    }

    pub fn busy(&self) -> bool {
        self.run.busy()
    }

    /// The save that waits for the one on its way: it has all of that one, and what was typed since.
    pub fn waiting(&self) -> Option<&Save> {
        self.run.waiting()
    }

    /// The save that failed and is kept.
    pub fn kept(&self) -> Option<&Save> {
        self.run.kept().or(self.refused.as_ref())
    }

    /// The kept save was refused for good ([`Answer::Refused`]): it is not tried again by itself.
    pub fn refused(&self) -> bool {
        self.refused.is_some()
    }

    /// A new save: `Some` = send it now; `None` = it waits for the one on its way.
    pub fn queue(&mut self, save: Save) -> Option<Save> {
        self.refused = None;
        self.run.queue(save)
    }

    /// `save` has its `answer` at `now` (seconds). `Some` = the save that waited, to send next: it
    /// was typed on top of `save`, so it goes over the version that one made.
    pub fn answered(&mut self, save: Save, answer: Answer, now: f64) -> Option<Save> {
        if answer == Answer::Joined {
            self.run.drop_pending();
        }
        let (result, version, refused) = match answer {
            Answer::Stored(version) => (Ok(()), Some(version), None),
            Answer::Copied | Answer::Joined => (Ok(()), None, None),
            // The loop keeps nothing of a save that is not allowed, so that is a refusal here too.
            Answer::Refused | Answer::TryAgain(Reply::NotAllowed(_)) => (Ok(()), None, Some(save)),
            Answer::TryAgain(why) => (Err((save, why)), None, None),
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
            self.aside.push(Aside { bytes: save.bytes, made: save.made, restored, next: 0.0 });
        }
    }

    /// Content to make a copy of now, and whether a Restore put it aside; it stays unsaved until
    /// [`Saves::aside_done`].
    pub fn take_aside(&mut self, now: f64) -> Option<(Vec<u8>, bool)> {
        let first = self.aside.first().filter(|a| !self.copying && now >= a.next)?;
        self.copying = true;
        Some((first.bytes.clone(), first.restored))
    }

    /// When the content that becomes a copy next was made, while there is some.
    pub fn aside_made(&self) -> Option<Made> {
        self.aside.first().map(|a| a.made)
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

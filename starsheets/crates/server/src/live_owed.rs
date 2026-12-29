//! Card 682: whose typing went into a copy hears where it is. Who isn't there just then is told on coming back, also when
//! the file was closed meanwhile (not after the server started again).

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use starsheets_sync::ToClient;

use super::away::Kept;
use super::{Room, text};

/// More than this wait for nobody: the oldest is forgotten.
const MOST: usize = 500;
/// A tab that sends something this long after it was told has heard it. Sooner, it may have been on its way.
const HEARD: Duration = Duration::from_secs(2);

/// What is still to be said: the file, the tab (`Client::mark`) and the words.
#[derive(Default)]
pub struct Owed(Mutex<VecDeque<(String, String, String)>>);

impl Owed {
    fn all(&self) -> std::sync::MutexGuard<'_, VecDeque<(String, String, String)>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn put(&self, file: &str, tab: &str, words: String) {
        self.take(file, tab);
        let mut all = self.all();
        if all.len() >= MOST {
            all.pop_front();
        }
        all.push_back((file.into(), tab.into(), words));
    }

    fn take(&self, file: &str, tab: &str) -> Option<String> {
        let mut all = self.all();
        let at = all.iter().position(|(f, t, _)| f == file && t == tab)?;
        all.remove(at).map(|(.., words)| words)
    }
}

/// The tabs whose changes are not in the file yet, and those that were just told where theirs are.
#[derive(Default)]
pub(super) struct Typists {
    /// Who it is, and the revision of the last change.
    unsaved: HashMap<String, (Option<crate::auth::User>, u64)>,
    told: Vec<(String, Instant)>,
}

impl Typists {
    /// Everything up to `seq` is in the file.
    pub fn saved(&mut self, seq: u64) {
        self.unsaved.retain(|_, (_, last)| *last > seq);
    }
}

impl Room {
    /// `client` changed something: revision `seq`.
    pub(super) fn has_typed(&mut self, client: &str) {
        if let Some(c) = self.clients.get(client)
            && let Some(mark) = &c.mark
        {
            self.typists.unsaved.insert(mark.clone(), (c.user.clone(), self.seq));
        }
    }

    /// What wasn't saved went into `kept`, because of `what`. Everybody who is there is told by the caller; whether that
    /// arrived shows when the tab says something again.
    pub(super) fn owe(&mut self, what: &str, kept: &Kept) {
        for (tab, (user, _)) in std::mem::take(&mut self.typists.unsaved) {
            let words = format!("{what}. The changes you made here that weren't saved yet are {}.", kept.said_to(user.as_ref()));
            self.app.rooms.owed.put(&self.file, &tab, crate::hidepath::shown_text(&self.app.store, user.as_ref(), &words));
            self.typists.told.retain(|(t, _)| *t != tab);
            if self.clients.values().any(|c| c.mark.as_ref() == Some(&tab)) {
                self.typists.told.push((tab, Instant::now()));
            }
        }
    }

    /// Something came from `client`, so its connection works.
    pub(super) fn heard_from(&mut self, client: &str) {
        if self.typists.told.is_empty() {
            return;
        }
        let Some(mark) = self.clients.get(client).filter(|c| !c.out.is_over()).and_then(|c| c.mark.as_ref()) else { return };
        if let Some(i) = self.typists.told.iter().position(|(t, at)| t == mark && at.elapsed() >= HEARD) {
            self.app.rooms.owed.take(&self.file, mark);
            self.typists.told.swap_remove(i);
        }
    }

    /// `client` joined.
    pub(super) fn tell_owed(&mut self, client: &str) {
        let Some(c) = self.clients.get(client) else { return };
        let Some(mark) = &c.mark else { return };
        self.typists.told.retain(|(t, _)| t != mark);
        if let Some(words) = self.app.rooms.owed.take(&self.file, mark) {
            c.out.send(text(&ToClient::Message { text: words }));
        }
    }
}

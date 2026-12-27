//! Card 640: an open spreadsheet whose file is not where it was, and not in the Bin: moved or deleted
//! outside Starbase, or on a network folder that dropped out. What was typed waits in its room.

use std::time::{Duration, Instant};

use super::{Room, Why};
use crate::sharing::{Access, Role, server_owner};
use crate::store::{failed_reads, parent_of, space_of};

/// Told instead of "no access" when nobody can tell where the file is.
pub(super) const GONE: &str = "This file can't be found where it was. Your latest changes may not be in it.";

/// An account as it was once: a removed one's name can be given to somebody else, its id can't.
#[derive(Clone, PartialEq)]
pub(super) struct Account {
    pub name: String,
    id: String,
}

impl Account {
    /// The one called `name` now; without an id (so nobody's) when there is none.
    pub fn now(store: &crate::store::Store, name: &str) -> Account {
        Account { name: name.to_string(), id: crate::auth::account_id(store, name) }
    }

    /// The name still is that account's.
    pub fn still_there(&self, store: &crate::store::Store) -> bool {
        !self.id.is_empty() && crate::auth::account_id(store, &self.name) == self.id
    }
}

/// A copy with the changes that could not go into the file.
pub(super) struct Kept {
    pub name: String,
    pub folder: String,
    pub place: Where,
    /// As it was written.
    pub version: Option<String>,
    pub own: Option<Own>,
}

/// Beside a copy in the file's folder: the one for `who`, who typed last and may not open that folder.
pub(super) struct Own {
    pub who: Account,
    /// Its name at the top of their own files, and its version. None: it could not be made.
    pub copy: Option<(String, Option<String>)>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Where {
    /// In the file's own folder.
    Beside,
    Above,
    /// In this account's own top folder.
    Own(String),
}

impl Kept {
    /// "kept in …" as `user` may read it: somebody else's own files are nobody's business.
    pub fn said_to(&self, user: Option<&crate::auth::User>) -> String {
        let name = &self.name;
        let own = self.own.as_ref().filter(|own| user.is_some_and(|u| u.username == own.who.name));
        if let Some(own) = own {
            return match &own.copy {
                Some((name, _)) => format!("kept in \u{201c}{name}\u{201d} at the top of your own files"),
                None => format!("kept in \u{201c}{name}\u{201d} beside the file, in a folder you can't open: ask whose file it is"),
            };
        }
        match &self.place {
            Where::Beside => format!("kept in \u{201c}{name}\u{201d} in the same folder"),
            Where::Above => format!("kept in \u{201c}{name}\u{201d} in a folder above it"),
            Where::Own(who) if user.is_some_and(|u| &u.username == who) => format!("kept in \u{201c}{name}\u{201d} at the top of your own files"),
            Where::Own(_) => "kept in the own files of the person who typed last, or of the owner".into(),
        }
    }
}

/// When a file that is not there is looked for again: each look may list the whole folder tree.
#[derive(Default)]
pub(super) struct Looks {
    missed: usize,
    at: Option<Instant>,
    /// It had come back to its old place at the last look that succeeded.
    back: bool,
}

impl Looks {
    fn wait(&self) -> Duration {
        const SECS: [u64; 5] = [10, 30, 60, 120, 300];
        let secs = SECS[self.missed.clamp(1, SECS.len()) - 1];
        // Tests wait a tenth of it.
        if cfg!(test) { Duration::from_millis(secs * 100) } else { Duration::from_secs(secs) }
    }

    fn due(&self, now: Instant) -> bool {
        self.at.is_none_or(|at| now.saturating_duration_since(at) >= self.wait())
    }

    fn missed(&mut self, now: Instant) {
        self.missed += 1;
        self.at = Some(now);
    }

    /// Somebody typed: back to the shortest wait, so mostly at once.
    pub fn typed(&mut self) {
        self.missed = self.missed.min(1);
    }
}

/// Test counter per file id: how often a missing file was really looked for.
#[cfg(test)]
pub(crate) static LOOKED: std::sync::Mutex<std::collections::BTreeMap<String, usize>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

impl Room {
    /// Where the file is now, under the store lock. While it is missing the folders are listed ever less often,
    /// but at once when a file is back at its old place.
    pub(super) fn look(&mut self) -> Option<String> {
        let store = &self.app.store;
        let mut now = store.known_place(&self.file);
        if now.is_none() {
            let back = self.last_place.as_ref().is_some_and(|p| store.safe_file(p).is_some());
            let news = back && !self.looks.back;
            if self.path.is_none() && !news && !self.looks.due(Instant::now()) {
                return None;
            }
            if news {
                // An emptied folder's ids stay held until the folders are listed again.
                let _ = store.synced_index();
            }
            #[cfg(test)]
            {
                *LOOKED.lock().unwrap_or_else(|e| e.into_inner()).entry(self.file.clone()).or_default() += 1;
            }
            let found = store.path_of(&self.file);
            // A look that failed, or left the id held, doesn't count: the next check looks again.
            self.looks.back = back && found.is_ok() && !store.held('f', &self.file);
            now = found.ok().flatten();
        }
        if now.is_some() {
            self.looks = Looks::default();
        } else {
            self.looks.missed(Instant::now());
        }
        now
    }

    /// How long after a failed save the next one starts.
    pub(super) fn save_wait(&self) -> Duration {
        if self.path.is_none() { self.looks.wait() } else { Duration::from_secs(10) }
    }

    /// The file is at `path`, so in that account's space. An account that got its name later is not the one it was with.
    pub(super) fn seen_at(&mut self, path: &str) {
        let name = space_of(path);
        if self.space.as_ref().is_none_or(|a| a.name != name) {
            self.space = Some(Account::now(&self.app.store, name));
        }
        self.last_place = Some(path.to_string());
    }

    /// Whether `account` is still the same one and may change the file last seen at `last`. None: that could not
    /// be read, twice.
    fn may_have_it(&self, account: &Account, last: &str) -> Option<bool> {
        let store = &self.app.store;
        if account.id.is_empty() {
            return Some(false);
        }
        for _ in 0..2 {
            // As in `live_role`: no live file is in Locked.
            let failed = failed_reads::count_here_but_locks();
            let user = crate::auth::users(store).into_iter().find(|u| u.username == account.name);
            let (mut may, mut unsure) = (false, false);
            if user.is_some() && crate::auth::account_id(store, &account.name) == account.id {
                let view = Access::new(store, true, user.as_ref());
                may = view.role_where_it_was(&self.file, last) >= Role::Edit;
                // The view leaves out a drive whose record it could not read, and counts no failure for it. A drive
                // without a record (its whole folder is gone) had one while the file was in it: nobody can tell
                // now who was in it, so that is not "not in it" either.
                unsure = view.unseen_drive(last).is_some_and(|drive| {
                    crate::drives::name_of(store, &drive.trim_start_matches('+').to_ascii_lowercase()).is_none()
                        || !matches!(crate::drives::has_member(store, drive, &account.name), Ok(false))
                });
            }
            unsure |= failed != failed_reads::count_here_but_locks();
            // A list that can't be read gives less, so a yes stands without it, or an account would lose the copy of
            // its own file; but for a server folder, where one of them says who may only look.
            if !unsure || (may && !crate::mounts::private_path(last)) {
                return Some(may);
            }
        }
        None
    }

    /// The folder for a copy of a file last seen at `last`. With accounts never that place, which others may
    /// read while the file was moved away from them: the top of the own files of who typed last, while that
    /// is the same account and may still change the file; else of the account it was with; else of Starbase's owner. When that
    /// one can't be used there is no copy: no other place is guessed.
    pub(super) fn folder_for_copy(&self, last: &str) -> Result<(String, Where), Why> {
        let store = &self.app.store;
        if !(self.app.auth && store.spaces) {
            let folder = store.folder_left(last).ok_or("the file is gone")?;
            let place = if folder == parent_of(last) { Where::Beside } else { Where::Above };
            return Ok((folder, place));
        }
        // A drive's text is not for Starbase's owner because a read failed: who typed last is the better guess.
        // Also by name alone while the accounts can't be read: a disk that drops out is just when a copy is needed.
        let editor = self.last_editor.as_ref().filter(|a| self.may_have_it(a, last).unwrap_or(true));
        let who = editor.or_else(|| self.space.as_ref().filter(|a| self.may_have_it(a, last).unwrap_or(false)));
        // There always is an owner: none means that the accounts could not be read, so once more.
        let owner = || Some(server_owner(store)).filter(|name| !name.is_empty());
        let who = who.map(|a| a.name.clone()).or_else(owner).or_else(owner).unwrap_or_default();
        match store.own_top(&who) {
            Some(folder) => Ok((folder, Where::Own(who))),
            None => Err(Why { said: "the file is gone".into(), detail: format!("no copy: the own files of \u{201c}{who}\u{201d} can't be used") }),
        }
    }
}

#[cfg(test)]
#[path = "live_away_tests.rs"]
mod tests;

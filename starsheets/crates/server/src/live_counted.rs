//! Card 364: what an open spreadsheet counts as a change of the files. The kept lists of Drive (listcache.rs) go at
//! every change, and a room looks at its file every 3 s: a look counts only for what it changed or found changed.

use super::Room;
use crate::Shared;

/// Made right after the store lock was taken, so that it goes just before the lock does. A change is counted then,
/// after the write: a list is made without the lock, and one begun between a count and its write would be kept
/// without the change.
#[must_use]
pub(super) struct Hold {
    app: Shared,
    ids: u64,
    changed: bool,
}

impl Hold {
    pub fn new(app: &Shared) -> Hold {
        Hold { app: app.clone(), ids: app.store.ids_gen(), changed: false }
    }

    /// Something that lists show changes in this hold, or was found changed.
    pub fn changed(&mut self) {
        self.changed = true;
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        // Looking for a file can find others new, moved or gone: their ids are saved then.
        if self.changed || self.app.store.ids_gen() != self.ids {
            crate::listcache::changed();
        }
    }
}

impl Room {
    /// The file on the disk is `version` (None: it can't be read). Another one than at the last look: news for the lists.
    pub(super) fn on_disk(&mut self, version: Option<&str>, hold: &mut Hold) {
        if self.listed.as_deref() != version {
            self.listed = version.map(str::to_string);
            hold.changed();
        }
    }
}

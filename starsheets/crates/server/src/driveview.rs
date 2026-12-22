//! Card 407 slice 2: records the server keeps FOR one person (their mass jobs, transfers and
//! unfinished uploads) or shows its owner (Photos status, backups, a failed storage move) can name
//! a shared drive's folder after that person left the drive, or when they never were in it (D7,
//! card 303: the server's owner too sees only the drives they are in). The last step of every reply
//! (hidepath.rs) blanks PATHS; what is here is for the bare names, which no path gives away, and
//! is applied where the record is read.
//!
//! Fails closed: a drive whose record can't be read, or is gone, has no members, so it is hidden.

use std::cell::OnceCell;
use std::sync::Arc;

use serde_json::Value;

use crate::sharing::Access;
use crate::store::Store;

/// Instead of a name, in a sentence of the server's.
pub const UNSEEN: &str = "something in a shared drive you are not in";
/// Instead of the reason an item or a job failed, when that names something in such a drive.
pub const UNSEEN_WHY: &str = "It couldn't be done. It may be in a shared drive you are not in.";

/// Which shared drives `who` may read names of. Their rights are read once, and only when
/// something really lies in a drive, so on a server without drives this costs nothing.
pub struct DriveView<'a> {
    store: &'a Store,
    who: String,
    access: OnceCell<Arc<Access>>,
    /// [`Self::any_hidden`], worked out once.
    any: OnceCell<bool>,
}

impl<'a> DriveView<'a> {
    /// `who`: the account's name (an unknown or empty one is in no drive).
    pub fn of(store: &'a Store, who: &str) -> DriveView<'a> {
        DriveView { store, who: who.to_string(), access: OnceCell::new(), any: OnceCell::new() }
    }

    /// `path` lies in (or is) a shared drive this person is not in, by the access rule itself
    /// ([`Access::unseen_drive`]): in a second copy of the files too, never in someone's own space.
    pub fn hides(&self, path: &str) -> bool {
        #[cfg(test)]
        if crate::hidepath::shown_whole::sources_off(&self.store.root) {
            return false;
        }
        crate::sharing::may_be_in_a_drive(self.store, path) && self.access().unseen_drive(path).is_some()
    }

    /// Some piece of `path`, at any depth, is a drive this person is not in: a path from outside the
    /// files in use, say a second copy of them (`Elsewhere/+<id>/Plans`).
    pub fn hides_inside(&self, path: &str) -> bool {
        path.split('/').any(|piece| crate::drives::looks_like_a_drive(piece) && self.hides(&piece.to_ascii_lowercase()))
    }

    fn access(&self) -> &Access {
        self.access.get_or_init(|| {
            let user = crate::auth::users(self.store).into_iter().find(|u| u.username == self.who);
            Access::cached(self.store, true, user.as_ref(), false)
        })
    }

    /// Free text (an error of the disk, say) holds the top folder of such a drive, wherever.
    pub fn named_in(&self, text: &str) -> bool {
        text.match_indices('+').any(|(k, _)| {
            let id = &text[k + 1..];
            let piece = &text[k..=k + id.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(id.len())];
            crate::drives::looks_like_a_drive(piece) && self.hides(&piece.to_ascii_lowercase())
        })
    }

    /// The server holds a drive this person is not in, or what is left of one in a second copy of
    /// the files (a folder list that can't be read: it may).
    fn any_hidden(&self) -> bool {
        let look = || {
            std::fs::read_dir(&self.store.root).map_or(true, |mut dir| dir.any(|e| e.map_or(true, |e| self.hides(&e.file_name().to_string_lossy()))))
                || self.store.folder_index().values().any(|p| self.hides(p))
        };
        self.store.spaces && *self.any.get_or_init(look)
    }

    /// Why an item failed, for the person whose job it was. `places`: where it was and where it
    /// was to go, as far as known; `all_known` = nothing is missing there. A reason that names
    /// something is kept only when none of its places is hidden; with a place unknown, only when
    /// no drive is hidden from this person at all.
    pub fn why(&self, why: &Value, places: &[&str], all_known: bool) -> Value {
        // A reason that names something quotes it or gives its path; the fixed ones do neither.
        let names = why.as_str().is_none_or(|w| w.contains(['\u{201c}', '"', '/']));
        let hidden = names && (places.iter().any(|p| self.hides(p)) || (!all_known && self.any_hidden()));
        if hidden { Value::from(UNSEEN_WHY) } else { why.clone() }
    }

    /// One finished item of a mass job: when any place in it is hidden, only its ids are left.
    pub fn job_row(&self, row: &mut Value) {
        if self.names_hidden(row) {
            blank(row);
        }
    }

    fn names_hidden(&self, v: &Value) -> bool {
        match v {
            Value::String(s) => self.hides(s),
            Value::Array(a) => a.iter().any(|x| self.names_hidden(x)),
            Value::Object(o) => o.values().any(|x| self.names_hidden(x)),
            _ => false,
        }
    }
}

/// The names of everyone's own space: the accounts here, and the ones removed (their folder may
/// still lie where it was). Names that can't be read are left out: nothing more is shown for it.
pub fn homes(store: &Store) -> std::collections::HashSet<String> {
    #[cfg(test)]
    if crate::hidepath::shown_whole::sources_off(&store.root) {
        // No top folder is judged a second copy.
        return store.folder_index().values().map(|p| crate::store::space_of(p).to_string()).collect();
    }
    let gone = crate::drives::retired(store).unwrap_or_default();
    crate::auth::users(store).into_iter().map(|u| u.username).chain(gone.into_keys()).collect()
}

/// Every text in `v` emptied, but for the ids (a file's, a transfer job's).
fn blank(v: &mut Value) {
    match v {
        Value::String(s) => s.clear(),
        Value::Array(a) => a.iter_mut().for_each(blank),
        Value::Object(o) => o.iter_mut().filter(|(k, _)| *k != "id" && *k != "transfer").for_each(|(_, x)| blank(x)),
        _ => {}
    }
}

#[cfg(test)]
#[path = "driveview_tests.rs"]
mod tests;

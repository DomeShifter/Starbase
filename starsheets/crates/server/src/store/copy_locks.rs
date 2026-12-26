//! What a copy leaves out: pictures in someone's Locked (photos/locked.rs) and the edits beside
//! them (`photo.jpg.xmp`), for everybody, the owner too, as every list of files does. A move takes
//! everything along with its id, so nothing here has to do with moves.
//!
//! Whether a file is locked is asked right before it is copied, not once at the start: a big copy
//! goes on for minutes. What was locked after it was copied goes out of the copy again under the
//! store lock, before the copy gets its name ([`CopyLocks::take_out`]).
//!
//! While the list of locked pictures or the file ids can't be read, no picture, video or edits are
//! copied, and those left out for that reason alone are remembered. The records are read again at
//! the end: when they still can't be read, or one of those isn't locked, the whole copy is refused
//! with the reason. It is never handed over with pictures missing and nobody told.
//!
//! Only names inside the copy are ever removed, never anything at the source.

use super::*;
use std::cell::RefCell;
use std::collections::HashSet;

/// A folder as it is made or taken away by Starbase itself (a move on its way, what is being
/// deleted): never a part of the folder it lies in.
fn half_way(name: &str) -> bool {
    [".starbase-moving-", ".starbase-restoring-", ".purging-"].iter().any(|p| name.starts_with(p))
}

/// What a records file was read at: `Some(None)` = it wasn't there, `None` = not known, so what was
/// read then is used once.
type At = Option<Option<snap::Stamp>>;

fn at(file: &Path) -> At {
    match (snap::stamp(file), fs::symlink_metadata(file)) {
        (Some(s), _) => Some(Some(s)),
        (None, Err(e)) if e.kind() == io::ErrorKind::NotFound => Some(None),
        _ => None,
    }
}

/// The records as they are now. `None` in either: it couldn't be read.
#[derive(Default)]
struct Now {
    /// The files inside the source: path -> its ids. Held ids too: a picture that was away for a
    /// moment is locked all the same.
    ids: Option<HashMap<String, Vec<String>>>,
    ids_at: At,
    /// Every locked id, with whether it is the copier's own.
    locked: Option<HashMap<String, bool>>,
    locked_at: At,
}

impl Now {
    fn known(&self) -> bool {
        self.ids.is_some() && self.locked.is_some()
    }

    /// Whether one of `ids` is locked, and then whether it is the copier's own.
    fn one_of(&self, ids: &[String]) -> Option<bool> {
        ids.iter().find_map(|id| self.locked.as_ref()?.get(id).copied())
    }
}

/// The locked files of one copy.
pub(crate) struct CopyLocks {
    /// What is copied.
    top: String,
    /// Who copies.
    who: String,
    now: RefCell<Now>,
    /// Pictures and videos copied so far, with the ids they had then.
    copied: RefCell<HashMap<String, Vec<String>>>,
    /// Pictures left out, with whether each is the copier's own.
    left: RefCell<HashMap<String, bool>>,
    /// Pictures, videos and edits left out because nobody could tell whether they are locked.
    unsure: RefCell<HashSet<String>>,
}

/// The locks of a copy on their way through the copying (None there: everything is copied).
pub(crate) type Without<'a> = Option<(&'a Store, &'a CopyLocks)>;

impl CopyLocks {
    pub(crate) fn new(top: &str, who: &str) -> CopyLocks {
        CopyLocks {
            top: top.into(),
            who: who.into(),
            now: Default::default(),
            copied: Default::default(),
            left: Default::default(),
            unsure: Default::default(),
        }
    }

    /// Whether the file (or folder: `dir`) `full` stays out of the copy, asked now.
    pub(super) fn leaves(&self, store: &Store, full: &Path, dir: bool) -> bool {
        if full.file_name().is_some_and(|n| half_way(&n.to_string_lossy())) {
            return true;
        }
        let Some(path) = rel_of(store, full).filter(|_| !dir) else { return false };
        self.look(store);
        if !self.now.borrow().known() {
            let picture = crate::photolink::lockable(&path) || crate::sharing::picture_of_edits(&path).is_some();
            if picture {
                self.left.borrow_mut().remove(&path);
                self.unsure.borrow_mut().insert(path);
            }
            return picture;
        }
        self.unsure.borrow_mut().remove(&path);
        if self.edits_of_locked(&path) {
            return true;
        }
        let locked = self.locked(&path);
        let mut left = self.left.borrow_mut();
        match locked {
            Some(own) => left.insert(path, own),
            None => left.remove(&path),
        };
        locked.is_some()
    }

    /// Whether `path` is locked, and then whether it is the copier's own.
    fn locked(&self, path: &str) -> Option<bool> {
        let now = self.now.borrow();
        now.one_of(now.ids.as_ref()?.get(path)?)
    }

    /// Whether `path` is the edits of a locked picture: they go where the picture goes.
    fn edits_of_locked(&self, path: &str) -> bool {
        crate::sharing::picture_of_edits(path).is_some_and(|p| self.locked(p).is_some() || self.but_for_case(p))
    }

    /// No file is named exactly `picture`, and a locked one is but for upper and lower case.
    fn but_for_case(&self, picture: &str) -> bool {
        let now = self.now.borrow();
        let Some(ids) = now.ids.as_ref().filter(|ids| !ids.contains_key(picture)) else { return false };
        let lower = picture.to_lowercase();
        ids.iter().any(|(path, ids)| now.one_of(ids).is_some() && path.to_lowercase() == lower)
    }

    /// `full` is copied now.
    pub(super) fn note(&self, store: &Store, full: &Path) {
        if let Some(path) = rel_of(store, full).filter(|p| crate::photolink::lockable(p)) {
            let ids = self.now.borrow().ids.as_ref().and_then(|ids| ids.get(&path).cloned()).unwrap_or_default();
            self.copied.borrow_mut().insert(path, ids);
        }
    }

    /// The source is listed again: what was left out is found out again.
    pub(super) fn again(&self) {
        self.left.borrow_mut().clear();
        self.unsure.borrow_mut().clear();
    }

    /// Something was left out only because nobody could tell whether it is locked.
    pub(super) fn unsure(&self) -> bool {
        !self.unsure.borrow().is_empty()
    }

    /// Reads the records again, each only if it changed.
    fn look(&self, store: &Store) {
        let mut now = self.now.borrow_mut();
        let file = crate::photolink::locked_file(store);
        let locked_at = at(&file);
        if now.locked.is_none() || locked_at.is_none() || now.locked_at != locked_at {
            let own = |owner: &str| !self.who.is_empty() && owner == self.who;
            now.locked = crate::photolink::locked_owners(store).ok().map(|m| m.into_iter().map(|(id, o)| (id, own(&o))).collect());
            now.locked_at = locked_at;
        }
        let file = store.index_path();
        let ids_at = at(&file);
        if now.ids.is_none() || ids_at.is_none() || now.ids_at != ids_at {
            // Not `raw_index`: a failed look here is no reason to refuse what is saved at the end.
            let mut whole = true;
            let index = snap::get_if(&file, || {
                let read = store.try_load_json(&file);
                whole = read.is_ok();
                (read.unwrap_or_default().into_iter().filter_map(|(id, p)| Some((id, p.as_str()?.to_string()))).collect(), whole)
            });
            let mut ids: HashMap<String, Vec<String>> = HashMap::new();
            for (id, path) in index.iter().filter(|(_, p)| transfer::inside(p, &self.top)) {
                ids.entry(path.clone()).or_default().push(id.clone());
            }
            // No ids at all may be a damaged file.
            whole = whole && (!index.is_empty() || no_ids(store, &file));
            now.ids = whole.then_some(ids);
            now.ids_at = ids_at;
        }
    }

    /// Under the store lock, once everything is copied to `made`: takes out of the copy what is
    /// locked now. The size and number of the files taken out; an error when one is still there, or
    /// ([`failed_reads::is_not_saved`], with words for the person) when nobody can tell what is
    /// locked, or a picture that isn't would be missing from the copy.
    pub(crate) fn take_out(&self, store: &Store, made: &Path) -> io::Result<(u64, u64)> {
        // Read afresh, whatever is remembered.
        self.now.take();
        self.look(store);
        if !self.now.borrow().known() && (self.unsure() || !self.copied.borrow().is_empty()) {
            return Err(failed_reads::locked_unknown());
        }
        for path in self.unsure.take() {
            match self.locked(&path) {
                Some(own) => _ = self.left.borrow_mut().insert(path, own),
                None if self.edits_of_locked(&path) => {}
                None => return Err(failed_reads::locked_unknown()),
            }
        }
        let mut out: HashMap<String, bool> = HashMap::new();
        for path in self.now.borrow().ids.iter().flat_map(|ids| ids.keys()) {
            if let Some(own) = self.locked(path) {
                out.insert(path.clone(), own);
            }
        }
        for (path, ids) in self.copied.borrow().iter() {
            // By its id too: it may have another name at the source since it was copied.
            if let Some(own) = self.locked(path).or_else(|| self.now.borrow().one_of(ids)) {
                out.insert(path.clone(), own);
            }
        }
        let (mut bytes, mut files) = (0, 0);
        for (path, own) in out {
            let before = files;
            let copy = match path.strip_prefix(&format!("{}/", self.top)) {
                Some(inside) => made.join(inside),
                None => made.to_path_buf(),
            };
            for f in [sidecar_of(&copy), copy] {
                match fs::symlink_metadata(&f) {
                    Ok(m) if m.is_file() => {
                        fs::remove_file(&f)?;
                        bytes += m.len();
                        files += 1;
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
            if files > before {
                self.left.borrow_mut().insert(path, own);
            }
        }
        Ok((bytes, files))
    }

    /// How many of the copier's own pictures were left out. Nobody is told of another's.
    pub(crate) fn own_left(&self) -> usize {
        self.left.borrow().values().filter(|own| **own).count()
    }
}

/// The file ids at `file` read well and there are none. A damaged file is read as an empty one.
fn no_ids(store: &Store, file: &Path) -> bool {
    store.try_load_json_with_bytes(file).is_ok_and(|(ids, bytes)| ids.is_empty() && serde_json::from_slice::<Map<String, Value>>(&bytes).is_ok())
}

fn rel_of(store: &Store, full: &Path) -> Option<String> {
    full.strip_prefix(&store.root).ok().map(|r| r.to_string_lossy().into_owned())
}

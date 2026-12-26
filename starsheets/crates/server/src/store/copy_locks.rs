//! What a copy leaves out: pictures in someone's Locked (photos/locked.rs) and the edits beside
//! them (`photo.jpg.xmp`), for everybody, the owner too, as every list of files does. A move takes
//! everything along with its id, so nothing here has to do with moves.
//!
//! Whether a file is locked is asked right before it is copied, not once at the start: a big copy
//! goes on for minutes. What was locked after it was copied goes out of the copy again under the
//! store lock, before the copy gets its name ([`CopyLocks::take_out`]). While the list of locked
//! pictures or the file ids can't be read, every picture and video counts as locked.
//!
//! Only names inside the copy are ever removed, never anything at the source.

use super::*;
use std::cell::RefCell;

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
}

/// The locks of a copy on their way through the copying (None there: everything is copied).
pub(crate) type Without<'a> = Option<(&'a Store, &'a CopyLocks)>;

impl CopyLocks {
    pub(crate) fn new(top: &str, who: &str) -> CopyLocks {
        CopyLocks { top: top.into(), who: who.into(), now: Default::default(), copied: Default::default(), left: Default::default() }
    }

    /// Whether the file (or folder: `dir`) `full` stays out of the copy, asked now.
    pub(super) fn leaves(&self, store: &Store, full: &Path, dir: bool) -> bool {
        if full.file_name().is_some_and(|n| half_way(&n.to_string_lossy())) {
            return true;
        }
        let Some(path) = rel_of(store, full).filter(|_| !dir) else { return false };
        self.look(store);
        // Its edits go where the picture goes.
        if crate::sharing::picture_of_edits(&path).is_some_and(|p| self.locked(store, p).is_some() || self.but_for_case(p)) {
            return true;
        }
        let locked = self.locked(store, &path);
        let mut left = self.left.borrow_mut();
        match locked {
            Some(own) => left.insert(path, own),
            None => left.remove(&path),
        };
        locked.is_some()
    }

    /// Whether `path` is locked, and then whether it is the copier's own.
    fn locked(&self, store: &Store, path: &str) -> Option<bool> {
        let now = self.now.borrow();
        match &now.ids {
            Some(ids) if now.locked.is_some() => now.one_of(ids.get(path)?),
            // Not known whose: the person's own when it is in their own files.
            _ => crate::photolink::lockable(path).then(|| store.spaces && space_of(path) == self.who),
        }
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
            let failed = failed_reads::count_here();
            let index = store.raw_index();
            let mut ids: HashMap<String, Vec<String>> = HashMap::new();
            for (id, path) in index.iter().filter(|(_, p)| transfer::inside(p, &self.top)) {
                ids.entry(path.clone()).or_default().push(id.clone());
            }
            now.ids = (failed_reads::count_here() == failed && !read_failed(&file)).then_some(ids);
            now.ids_at = ids_at;
        }
    }

    /// Under the store lock, once everything is copied to `made`: takes out of the copy what is
    /// locked now. The size and number of the files taken out; an error when one is still there.
    pub(crate) fn take_out(&self, store: &Store, made: &Path) -> io::Result<(u64, u64)> {
        // Read afresh, whatever is remembered.
        self.now.take();
        self.look(store);
        let mut out: HashMap<String, bool> = HashMap::new();
        for path in self.now.borrow().ids.iter().flat_map(|ids| ids.keys()) {
            if let Some(own) = self.locked(store, path) {
                out.insert(path.clone(), own);
            }
        }
        for (path, ids) in self.copied.borrow().iter() {
            // By its id too: it may have another name at the source since it was copied.
            if let Some(own) = self.locked(store, path).or_else(|| self.now.borrow().one_of(ids)) {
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

fn rel_of(store: &Store, full: &Path) -> Option<String> {
    full.strip_prefix(&store.root).ok().map(|r| r.to_string_lossy().into_owned())
}

//! Card 364: the id of one folder for an action on it (Rename, Move, Copy, Delete, a copy job into
//! it), without reading the whole tree: that happened under the store lock, and with many files
//! everybody else's saves waited for it.

use super::*;

impl Store {
    /// The id of the folder at `path`, which the caller has just seen on the disk (`need_folder`).
    /// From the saved record; a folder put in by hand since the last list gets its id here. `None`:
    /// a folder no list gives an id either.
    ///
    /// While an id is held (its storage is away for a moment), or it can't be read whether one is,
    /// the whole tree is read as before: only that tells whether the folder at `path` is the one an
    /// id and its shares belong to.
    pub(super) fn folder_id_at(&self, path: &str) -> io::Result<Option<String>> {
        // The last one, as the lists give it, where an id was left behind at this path (card 535).
        let at = |ids: &Index| ids.iter().rev().find(|(_, p)| *p == path).map(|(id, _)| id.clone());
        let (held, readable) = self.load_missing();
        if !held.is_empty() || !readable {
            return Ok(at(&self.synced_folders()?));
        }
        let ids = self.raw_folders();
        // A record that could not be read is not an empty one.
        self.records_read()?;
        if let Some(id) = at(&ids) {
            return Ok(Some(id));
        }
        // Server folders are never walked, so no list gives one there an id this way.
        if crate::mounts::private_path(path) || !self.lstat(path)?.is_dir() {
            return Ok(None);
        }
        let mut ids = (*ids).clone();
        let id = random_hex(8);
        ids.insert(id.clone(), path.to_string());
        self.save_folders(&ids)?;
        Ok(Some(id))
    }
}

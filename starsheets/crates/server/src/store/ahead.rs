//! Card 693: an upload's bytes are written and flushed BEFORE the store lock is taken, so nobody's
//! save waits for that disk. Under the lock everything is judged as ever (uploads.rs, `new_file`);
//! only the writing is left out, and only when the bytes are there exactly as written here. Any doubt,
//! here or there: they are written under the lock, as before this card.
//!
//! - A piece goes into its part file, after the bytes its record counts. Until the record says so (under
//!   the lock) nobody counts them, and the next request cuts them off.
//! - A whole new file goes into a hidden `.<32 hex>.part.tmp` in its folder, the name a part file has: in
//!   no list, search or backup. It goes with [`Ahead`]; what a stopped server leaves, a day later with
//!   [`Store::sweep_orphan_parts`].

use super::*;
use std::io::Write as _;
use std::os::unix::fs::MetadataExt as _;

/// Bytes `from..to` of the file at `at`, on the disk.
pub(crate) struct Ahead {
    pub(super) at: PathBuf,
    /// Kept open: its inode can't become another file's meanwhile.
    pub(super) file: fs::File,
    pub(super) from: u64,
    pub(super) to: u64,
    /// A file of its own, removed unless it became the new one.
    temp: bool,
}

impl Drop for Ahead {
    fn drop(&mut self) {
        if self.temp {
            let _ = fs::remove_file(&self.at);
        }
    }
}

impl Ahead {
    pub(super) fn piece(at: PathBuf, file: fs::File, from: u64, to: u64) -> Ahead {
        Ahead { at, file, from, to, temp: false }
    }

    /// Whether `at` is that file, under this one name, and ends right after these bytes.
    pub(super) fn holds(&self, at: &Path, from: u64, to: u64) -> bool {
        if self.at != at || (self.from, self.to) != (from, to) {
            return false;
        }
        match (self.file.metadata(), fs::symlink_metadata(at)) {
            (Ok(a), Ok(b)) => b.is_file() && (a.dev(), a.ino()) == (b.dev(), b.ino()) && b.nlink() == 1 && b.len() == to,
            _ => false,
        }
    }

    /// The whole file of `len` bytes becomes `path` (a name just claimed), as [`Store::write_file`] does it.
    pub(super) fn becomes(&self, path: &Path, len: u64) -> bool {
        if !self.temp || self.at.parent() != path.parent() || !self.holds(&self.at, 0, len) {
            return false;
        }
        #[cfg(test)]
        crate::nothing_lost_tests::about_to_replace(path);
        fs::rename(&self.at, path).is_ok()
    }
}

impl Store {
    /// Writes the bytes this upload request of `who` brings, WITHOUT the store lock, after the gate let
    /// it through. The caller has the person's turn (`bodies::Places::turn`) for a piece. `None`: nothing
    /// was prepared, [`Store::route`] does it all.
    pub(crate) fn ahead(&self, m: &str, p: &[String], q: &HashMap<String, String>, who: &str, body: &[u8]) -> Option<Ahead> {
        let made = match (m, p) {
            _ if body.is_empty() => None,
            ("POST", [_]) => self.whole_ahead(q, body),
            ("PUT", [_, _, id]) => self.piece_ahead(id, who, q, body),
            _ => None,
        };
        #[cfg(test)]
        if let Some(a) = &made {
            crate::bodies_tests::written(&a.at);
        }
        made
    }

    fn whole_ahead(&self, q: &HashMap<String, String>, body: &[u8]) -> Option<Ahead> {
        let folder = rel(qs(q, "folder")).ok()?;
        self.need_folder(&folder).ok()?;
        self.not_busy_into(&folder).ok()?;
        let at = self.full(&folder).join(format!(".{}.part.tmp", random_hex(16)));
        let file = fs::File::options().write(true).create_new(true).open(&at).ok()?;
        let mut made = Ahead { at, file, from: 0, to: body.len() as u64, temp: true };
        made.file.write_all(body).and_then(|()| made.file.sync_all()).ok()?;
        Some(made)
    }
}

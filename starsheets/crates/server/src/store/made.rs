//! Card 547: what a copy made itself. When the copy fails only that is taken away again, never
//! something somebody else put there meanwhile.

use super::*;
use std::os::unix::fs::MetadataExt;

/// A file or folder this copy made.
pub(crate) struct Made {
    path: PathBuf,
    /// Its device and inode: something put in its place has another.
    file: (u64, u64),
    /// Its length and times when it was ready: a later write shows. `None` while it is written.
    ready: Option<(u64, Value)>,
}

impl Made {
    /// `path` was just made and is open (or a folder), with `m` read from it.
    pub(super) fn new(path: &Path, m: &fs::Metadata) -> Made {
        Made { path: path.to_path_buf(), file: (m.dev(), m.ino()), ready: None }
    }

    /// It is written: from now on a change to it is somebody else's.
    pub(super) fn ready(&mut self) {
        self.ready = fs::symlink_metadata(&self.path).ok().map(|m| (m.len(), claims::proof(&m)));
    }

    /// Removes it if it is still what this copy made: a folder only when it is empty.
    pub(super) fn take_back(&self) {
        #[cfg(test)]
        if reserve_tests::STAYS.get() {
            return;
        }
        let Ok(m) = fs::symlink_metadata(&self.path) else { return };
        if (m.dev(), m.ino()) != self.file {
            return;
        }
        if m.is_dir() {
            let _ = fs::remove_dir(&self.path);
        } else if self.ready.as_ref().is_none_or(|was| *was == (m.len(), claims::proof(&m))) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Takes back everything in `made`, the last first (what is in a folder before the folder).
pub(super) fn take_back(made: &[Made]) {
    made.iter().rev().for_each(Made::take_back);
}

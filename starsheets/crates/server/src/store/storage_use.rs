//! GET /api/usage: what a person's own files and their bin take. It looks at every file, so main.rs
//! asks for it without the store lock (card 693), one measuring at a time
//! ([`crate::listcache::storage_turn`]). It is only shown: nothing is allowed or refused by it, and
//! there is no quota. A change made meanwhile may be half in the number; the answer then is not kept
//! (listcache.rs), so the next one has it.

use super::*;

/// How deep the bin is looked into, as in [`dir_bytes`].
const BIN_DEPTH: u32 = 64;

impl Store {
    /// Bytes and number of the person's own files (their space; hidden folders, the bin and the
    /// extra folders left out), what their bin holds, and the size and free space of the disk.
    /// A part that could not be read is null ("not known"), never 0 or only some of it.
    pub(crate) fn storage(&self, by: &Caller) -> R<Reply> {
        let space = if self.spaces { rel(Some(&by.space))? } else { String::new() };
        if self.spaces && (space.is_empty() || space.contains('/')) {
            return Err(Bad::new(400, "whose storage?"));
        }
        #[cfg(test)]
        let _watched = storage_tests::measuring(&self.root);
        let known = |what: &str, top: &Path, bin| {
            // A person without a folder has nothing yet; a store that is away says nothing about anybody.
            let sum = fs::read_dir(&self.root).and_then(|_| self.bytes_in(top, bin));
            sum.map_err(|e| eprintln!("storage: {what} not measured: {}", e.kind())).ok()
        };
        let own = known("own files", &self.full(&space), None);
        let bin = known("bin", &self.bin(&space), Some(0));
        // Unfinished uploads (card 193 Q6, not decided): left out unless the flag says otherwise.
        let parts = if uploads::PARTS_COUNT_IN_STORAGE { self.open_upload_bytes(&space) } else { 0 };
        ok(json!({
            "used": own.map(|(bytes, _)| bytes + parts), "files": own.map(|(_, files)| files), "bin": bin.map(|(bytes, _)| bytes),
            "free": free_bytes(&self.root), "total": total_bytes(&self.root),
        }))
    }

    /// Bytes and number of the regular files under `dir`. `bin` = how deep in a bin (everything
    /// counts, as in [`dir_bytes`]), None in the person's own files (what [`Self::walk_dir`] lists).
    /// Links are never followed. What is gone since it was listed is nothing; any other trouble
    /// ends it, so half a sum is never given.
    fn bytes_in(&self, dir: &Path, bin: Option<u32>) -> io::Result<(u64, u64)> {
        let here = dir.strip_prefix(&self.root).unwrap_or(dir).to_string_lossy();
        #[cfg(test)]
        if tests::READ_DIR_FAILS.with(|f| f.borrow().iter().any(|d| *d == here)) {
            return Err(io::Error::other("injected: folder unreadable (NAS hiccup)"));
        }
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if gone(&e) => return Ok((0, 0)),
            Err(e) => return Err(e),
        };
        let (mut bytes, mut files, mut dirs) = (0, 0, Vec::new());
        for e in entries {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            if bin.is_none() && name.starts_with('.') {
                continue;
            }
            let look = if bin.is_none() { self.lstat(&join(&here, &name)) } else { fs::symlink_metadata(e.path()) };
            match look {
                Ok(m) if m.is_file() => {
                    bytes += m.len();
                    files += 1;
                }
                Ok(m) if m.is_dir() && bin.is_none_or(|d| d < BIN_DEPTH) && !(bin.is_none() && is_mounts_dir(&here, &name)) => {
                    dirs.push(e.path());
                }
                Ok(_) => {}
                Err(e) if gone(&e) => {}
                Err(e) => return Err(e),
            }
        }
        for d in dirs {
            let (b, n) = self.bytes_in(&d, bin.map(|d| d + 1))?;
            bytes += b;
            files += n;
        }
        Ok((bytes, files))
    }
}

/// Not there (any more), as [`probe`] tells it.
fn gone(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

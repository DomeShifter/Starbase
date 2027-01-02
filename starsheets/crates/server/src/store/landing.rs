//! Card 704: a folder that is filled under a hidden name beside the place it is for, and gets its
//! own name when everything is in it. Until then it is in no list, search, sync or backup. It has a
//! record like a Move (transfer.rs), so an account or drive it goes into isn't removed meanwhile,
//! and what a stopped server leaves goes at the next start ([`Store::recover_transfers`]), or at a
//! later one when its disk isn't there then.

use super::transfer::Step;
use super::*;
use std::os::unix::fs::MetadataExt;

/// Dropped before [`Landing::land`], it goes with everything in it.
pub(crate) struct Landing<'a> {
    store: &'a Store,
    id: String,
    /// The hidden folder, still to be made.
    pub(crate) dir: PathBuf,
    settled: bool,
}

impl Store {
    /// A landing for `target` (a free name now). Under the store lock.
    pub(crate) fn landing(&self, target: &str, who: &str) -> io::Result<Landing<'_>> {
        let id = random_hex(6);
        let folder = parent_of(target);
        let stage = join(&folder, &format!(".starbase-restoring-{id}"));
        let within = fs::metadata(self.full(&folder)).map(|m| m.ino()).ok();
        self.save_transfer(
            &id,
            &json!({
                "kind": "backup", "src": "", "target": target, "stage": stage, "claimed": "", "within": within,
                "who": who, "started": now() as i64, "state": "copying", "dir": true,
            }),
        )?;
        Ok(Landing { store: self, id, dir: self.full(&stage), settled: false })
    }
}

impl Landing<'_> {
    /// One rename gives the folder its name, or the next free one; its path. After an error it is gone.
    pub(crate) fn land(mut self) -> io::Result<String> {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.settled = true;
        let why = loop {
            match self.store.transfer_step(&self.id) {
                Ok(Step::More) => {}
                Ok(Step::Done(_)) => break None,
                Err(e) => break Some(e),
            }
        };
        let rec = self.store.load_transfers().remove(&self.id).unwrap_or_default();
        let target = rec["target"].as_str().unwrap_or_default().to_string();
        let Some(e) = why else { return Ok(target) };
        eprintln!("restore {}: {e}", self.id);
        self.store.recover_transfer(&self.id, &format!("Something went wrong: {e}."), false);
        // An error after the rename: it has landed all the same.
        let there = |p: &Path| fs::symlink_metadata(p).is_ok();
        if !target.is_empty() && !there(&self.dir) && there(&self.store.full(&target)) { Ok(target) } else { Err(e) }
    }
}

impl Drop for Landing<'_> {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        // Without the store lock: it can be a lot.
        remove_any(&self.dir);
        if fs::symlink_metadata(&self.dir).is_ok() {
            eprintln!("restore {}: {} couldn't be removed", self.id, self.dir.display());
        }
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store.recover_transfer(&self.id, "The restore stopped.", false);
    }
}

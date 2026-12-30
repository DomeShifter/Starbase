//! Card 277: name reservations a stop cut off.
//!
//! To stop two moves, copies or uploads taking the same name, [`Store::claim_name`],
//! [`Store::reserve_name`] and [`Store::reserve_exact`] first make an empty file under the name;
//! the real file then replaces it (a rename or link: a new inode). Only those are journaled: a
//! placeholder that itself becomes the person's file ([`Store::claim_name`], [`Store::new_folder`])
//! never is, so no sweep can ever remove it. A server stop between the two steps used to leave
//! that empty file behind. Now each placeholder is written to a journal (`.meta/claims/`) BEFORE it
//! is made, with what proves it is still the same untouched placeholder (device, inode, change
//! times) right after. The entry goes again when the request (or job step) that made it ends.
//! At startup ([`Store::sweep_claims`]) an entry left by an earlier run removes its placeholder
//! only when that is still empty and still exactly the one recorded: a file the real content
//! was renamed onto, anything written into it, and anything a person made themselves (never in
//! the journal) are left alone. An entry without proof (a stop between the two journal writes)
//! never removes anything.

use super::*;
use std::cell::{Cell, RefCell};
use std::os::unix::fs::MetadataExt;

thread_local! {
    /// The journal entries this thread made and hasn't settled: (entry file, placeholder path).
    static MINE: RefCell<Vec<(PathBuf, String)>> = const { RefCell::new(Vec::new()) };
    /// How many [`Scope`]s are open on this thread (a request inside a request settles once).
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    /// Test only: a simulated stop happened, so nothing runs after it (no settling either).
    #[cfg(test)]
    static STOPPED: Cell<bool> = const { Cell::new(false) };
}

/// Test only: the stores whose next claim "stops the server" right after making its
/// placeholder (by root: a request may run on another thread than the test).
#[cfg(test)]
static STOP_AFTER_CLAIM: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);

/// Test only: stores (by root) whose journal entries are never removed when their request ends,
/// as if that unlink failed or was lost in a power cut before it reached the disk.
#[cfg(test)]
static LOSE_SETTLES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);

#[cfg(test)]
pub(crate) fn lose_entry_removals(store: &Store) {
    LOSE_SETTLES.lock().unwrap_or_else(|e| e.into_inner()).insert(store.root.clone());
}

#[cfg(test)]
pub(crate) fn stop_after_next_claim(store: &Store) {
    STOP_AFTER_CLAIM.lock().unwrap_or_else(|e| e.into_inner()).insert(store.root.clone());
}

/// Open for one request or job step: when it ends (also by an error or a panic) the
/// placeholders it made have been filled or handed to a job's own record, so their journal
/// entries go.
pub(crate) struct Scope;

impl Scope {
    pub(crate) fn enter() -> Scope {
        DEPTH.with(|d| d.set(d.get() + 1));
        Scope
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        let left = DEPTH.with(|d| {
            d.set(d.get().saturating_sub(1));
            d.get()
        });
        #[cfg(test)]
        if STOPPED.with(Cell::get) {
            // A stopped server runs nothing more: the entries stay for the next start.
            if left == 0 {
                STOPPED.with(|s| s.set(false));
                MINE.with(|m| m.borrow_mut().clear());
            }
            return;
        }
        if left == 0 {
            settle_all();
        }
    }
}

/// The journal entries this thread made go (their placeholders are someone's business now).
fn settle_all() {
    MINE.with(|m| {
        for (entry, _) in m.borrow_mut().drain(..) {
            #[cfg(test)]
            if LOSE_SETTLES.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|r| entry.starts_with(r)) {
                continue;
            }
            let _ = fs::remove_file(entry);
        }
    });
}

fn drop_entry(entry: &Path) {
    let _ = fs::remove_file(entry);
    MINE.with(|m| m.borrow_mut().retain(|(e, _)| e != entry));
}

/// What tells a placeholder from anything else later put under its name: the same device and
/// inode (a rename onto it brings a new inode), the same change and modify times (any write or
/// truncate moves them), and the birth time where the disk keeps one.
pub(super) fn proof(m: &fs::Metadata) -> Value {
    let born = m.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos().to_string());
    json!({
        "dev": m.dev(), "ino": m.ino(),
        "mtime": [m.mtime(), m.mtime_nsec()], "ctime": [m.ctime(), m.ctime_nsec()],
        "born": born, "dir": m.is_dir(),
    })
}

fn write_entry(entry: &Path, v: &Value) -> io::Result<()> {
    // Written aside and renamed in: an entry is either whole or not there.
    let tmp = entry.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(v)?)?;
    fs::rename(tmp, entry)
}

/// What a startup does with one journal entry.
#[derive(Debug, PartialEq)]
enum Verdict {
    /// Still the empty placeholder that was recorded: remove it, then the entry.
    Remove,
    /// Not (or no longer, or never proven to be) a placeholder: only the entry goes.
    Forget,
    /// Can't be told now (an unreadable or missing folder above it): the entry waits.
    Keep,
}

impl Store {
    fn claims_dir(&self) -> PathBuf {
        self.meta().join("claims")
    }

    /// Makes the placeholder at `relpath` with `make` (a create-new file or a new folder),
    /// journaled: the entry is written before it, and the proof of what was made right after.
    /// `make`'s error (AlreadyExists for a taken name) comes back as it was, with no entry left.
    pub(super) fn claim_journaled(&self, relpath: &str, make: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
        let dir = self.claims_dir();
        fs::create_dir_all(&dir)?;
        let entry = dir.join(format!("{}-{}.json", BOOT.as_str(), random_hex(8)));
        write_entry(&entry, &json!({"path": relpath}))?;
        MINE.with(|m| m.borrow_mut().push((entry.clone(), relpath.to_string())));
        let full = self.full(relpath);
        if let Err(e) = make(&full) {
            drop_entry(&entry);
            return Err(e);
        }
        match fs::symlink_metadata(&full) {
            Ok(m) => {
                if write_entry(&entry, &json!({"path": relpath, "proof": proof(&m)})).is_err() {
                    // No proof on record: the entry could never remove it anyway.
                    drop_entry(&entry);
                }
            }
            Err(_) => drop_entry(&entry),
        }
        #[cfg(test)]
        if STOP_AFTER_CLAIM.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.root) {
            STOPPED.with(|s| s.set(true));
            return Err(io::Error::other("server stopped (test)"));
        }
        Ok(())
    }

    /// The placeholder at `relpath` now belongs to a job's own record (a transfer or a restore
    /// copy), which finishes or undoes it after a restart itself: its journal entry goes.
    pub(super) fn claim_handed(&self, relpath: &str) {
        let entries: Vec<PathBuf> = MINE.with(|m| m.borrow().iter().filter(|(_, p)| p == relpath).map(|(e, _)| e.clone()).collect());
        entries.iter().for_each(|e| drop_entry(e));
    }

    fn verdict(&self, v: &Value) -> Verdict {
        let Some(path) = v["path"].as_str() else { return Verdict::Forget };
        let Some(want) = v.get("proof") else { return Verdict::Forget };
        // Only a plain path inside the store, with no link or hidden part on the way.
        if path.is_empty() || rel(Some(path)).ok().as_deref() != Some(path) {
            return Verdict::Forget;
        }
        let parent = parent_of(path);
        match fs::symlink_metadata(self.full(&parent)) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Verdict::Forget,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !parent.is_empty() && fs::symlink_metadata(self.root.clone()).is_ok() => {
                // The folder is gone, so is the placeholder: unless a folder above it is a
                // mount that is down (unavailable is not empty).
                return if self.full(&parent_of(&parent)).is_dir() { Verdict::Forget } else { Verdict::Keep };
            }
            Err(_) => return Verdict::Keep,
        }
        if !self.no_links(&parent) {
            return Verdict::Forget;
        }
        let m = match fs::symlink_metadata(self.full(path)) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Verdict::Forget,
            Err(_) => return Verdict::Keep,
        };
        let empty = if m.is_dir() { fs::read_dir(self.full(path)).is_ok_and(|mut d| d.next().is_none()) } else { m.is_file() && m.len() == 0 };
        if empty && &proof(&m) == want { Verdict::Remove } else { Verdict::Forget }
    }

    /// At startup, before any request: placeholders an earlier run made and never filled go,
    /// only when still empty and exactly as made. Returns how many went.
    pub fn sweep_claims(&self) -> usize {
        let Ok(rd) = fs::read_dir(self.claims_dir()) else { return 0 };
        let mine = format!("{}-", BOOT.as_str());
        let mut n = 0;
        for e in rd.flatten() {
            let entry = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(&mine) {
                continue; // this run's own: still in use
            }
            if !name.ends_with(".json") {
                let _ = fs::remove_file(&entry); // a half-written entry
                continue;
            }
            let v = fs::read(&entry).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or(Value::Null);
            match self.verdict(&v) {
                Verdict::Keep => continue,
                Verdict::Forget => {}
                Verdict::Remove => {
                    let full = self.full(v["path"].as_str().unwrap_or_default());
                    // remove_dir refuses a folder that is no longer empty.
                    let gone = if v["proof"]["dir"] == true { fs::remove_dir(&full) } else { fs::remove_file(&full) };
                    if gone.is_ok() {
                        n += 1;
                    }
                }
            }
            let _ = fs::remove_file(&entry);
        }
        n
    }

    /// Test only: this run's journal entries are made to look like an earlier run's.
    #[cfg(test)]
    pub(crate) fn claims_as_if_restarted(&self) {
        for e in fs::read_dir(self.claims_dir()).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(rest) = name.strip_prefix(&format!("{}-", BOOT.as_str())) {
                let _ = fs::rename(e.path(), self.claims_dir().join(format!("earlier-{rest}")));
            }
        }
    }

    /// Test only: how many journal entries are waiting.
    #[cfg(test)]
    pub(crate) fn claims_waiting(&self) -> usize {
        fs::read_dir(self.claims_dir()).map(|d| d.count()).unwrap_or(0)
    }
}

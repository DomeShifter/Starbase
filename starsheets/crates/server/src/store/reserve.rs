//! Card 547: with a full disk it must stay possible to make room. Everything that deletes first
//! writes down what it is going to do (bin.json, batches.json), each record whole to a new file
//! that is then put in place, and with a full disk that can't be done.
//!
//! So a file of [`SIZE`] bytes lies beside the records and is given back when a write meets the
//! full disk, but only while something is being deleted ([`Store::making_room`]) or somebody signs in
//! ([`Store::signing_in`]): an ordinary save never uses it up. What is deleted and in what order stays as it was. Afterwards the file is
//! made again, from what is free by then.
//!
//! It holds random bytes: a disk that compresses, or that keeps no room for zeros, would give
//! nothing back for anything else.

use super::*;
use std::cell::{Cell, RefCell};

/// Enough for the largest record written whole (index.json, about 80 bytes a file) of 400,000 files.
#[cfg(not(test))]
pub(super) const SIZE: u64 = 32 << 20;
#[cfg(test)]
pub(super) const SIZE: u64 = 64 << 10;
/// Its name in `.starsheets` (left out of backups: backup.rs).
pub(super) const NAME: &str = "room-to-delete";
/// What stays free beside it when it is made again on a disk that is still nearly full.
const BESIDE: u64 = 1 << 20;

/// Held while the file is made or given back.
static MAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// That no room is kept was said in the log.
static NONE_SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    /// The `.starsheets` folder this thread is making room for.
    static FOR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// The file was given back in this [`Scope`].
    static GIVEN: Cell<bool> = const { Cell::new(false) };
}

/// Whether an error says that the disk, or somebody's share of it, is full.
pub(super) fn is_full(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded)
}

/// While it lives, this thread's writes may use the kept room.
pub(crate) struct Scope<'a> {
    /// None: inside another one.
    store: Option<&'a Store>,
    /// The seconds until the room is made again.
    wait: u64,
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        let Some(store) = self.store else { return };
        FOR.with(|f| f.borrow_mut().take());
        if GIVEN.replace(false) {
            store.keep_room_soon(self.wait);
        }
    }
}

/// Runs `write`; when the disk is full and this thread makes room, once more with the kept room.
/// `write` must have done nothing when it fails.
pub(super) fn with_room<T>(mut write: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut done = write();
    if !done.as_ref().is_err_and(is_full) {
        return done;
    }
    let waits: &[u64] = match give_back() {
        // Some disks have the room of a deleted file only a moment later.
        Kept::Given => &[0, 100, 400],
        // Another thread may have given it back since this write was refused.
        Kept::Gone => &[100],
        Kept::NotForThis => return done,
    };
    for &wait in waits {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        done = write();
        if !done.as_ref().is_err_and(is_full) {
            break;
        }
    }
    done
}

/// What became of the kept room when a write asked for it.
enum Kept {
    Given,
    /// It isn't there (now).
    Gone,
    /// This thread isn't making room.
    NotForThis,
}

/// Gives the kept room back.
fn give_back() -> Kept {
    let Some(meta) = FOR.with(|f| f.borrow().clone()) else { return Kept::NotForThis };
    let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    if fs::remove_file(meta.join(NAME)).is_err() {
        return Kept::Gone;
    }
    eprintln!("The disk is full: the room kept for deleting is used.");
    GIVEN.set(true);
    Kept::Given
}

fn fill(path: &Path, size: u64) -> io::Result<()> {
    use std::io::Write;
    let mut f = fs::File::create(path)?;
    let mut buf = vec![0u8; 64 << 10];
    let mut left = size as usize;
    while left > 0 {
        let n = left.min(buf.len());
        rand::fill(&mut buf[..n]);
        f.write_all(&buf[..n])?;
        left -= n;
    }
    f.sync_all()
}

impl Store {
    /// From here until the answer is dropped this thread makes room.
    pub(crate) fn making_room(&self) -> Scope<'_> {
        self.may_use_room(5)
    }

    /// The same for the end of a sign-in, when all that was asked for is right: whoever runs the
    /// server has to get in to make room. Nothing follows, so the room is made again at once.
    pub(crate) fn signing_in(&self) -> Scope<'_> {
        self.may_use_room(0)
    }

    fn may_use_room(&self, wait: u64) -> Scope<'_> {
        let inside = FOR.with(|f| f.borrow().is_some());
        if !inside {
            FOR.with(|f| *f.borrow_mut() = Some(self.meta()));
        }
        Scope { store: (!inside).then_some(self), wait }
    }

    /// Makes the kept room when it isn't there or is too small. Without the store lock: it writes
    /// [`SIZE`] bytes. `used`: it was just given back, so what is left of it is taken again;
    /// otherwise only on a disk with room to spare.
    pub(crate) fn keep_room(&self, used: bool) {
        let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
        let path = self.meta().join(NAME);
        let tmp = beside(&path, ".tmp");
        // One a stop cut off.
        let _ = fs::remove_file(&tmp);
        let has = fs::symlink_metadata(&path).map_or(0, |m| m.len());
        let free = free_bytes(&self.meta()).unwrap_or(0);
        if has >= SIZE {
            return;
        }
        if !used && free < 4 * SIZE {
            if has == 0 && !NONE_SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                eprintln!("No room is kept for deleting on a full disk: that needs {} MB free. It is tried again every hour.", (4 * SIZE) >> 20);
            }
            return;
        }
        let most = SIZE.min(free.saturating_sub(BESIDE));
        // Less where the disk says it has more than this server may use.
        for size in [most, most / 4] {
            if size <= has || size < SIZE / 16 {
                return;
            }
            if fill(&tmp, size).and_then(|()| fs::rename(&tmp, &path)).is_ok() {
                sync_dir(&self.meta());
                return;
            }
            let _ = fs::remove_file(&tmp);
        }
    }

    /// [`Self::keep_room`] after `wait` seconds on its own thread: the next part of a job, which may need
    /// the same room, and the deleting itself come first.
    #[cfg(not(test))]
    fn keep_room_soon(&self, wait: u64) {
        static WAITING: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());
        if !WAITING.lock().unwrap_or_else(|e| e.into_inner()).insert(self.root.clone()) {
            return;
        }
        let store = Store { root: self.root.clone(), keep: self.keep, spaces: self.spaces };
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(wait));
            WAITING.lock().unwrap_or_else(|e| e.into_inner()).remove(&store.root);
            store.keep_room(true);
        });
    }

    #[cfg(test)]
    fn keep_room_soon(&self, _wait: u64) {
        self.keep_room(true);
    }
}

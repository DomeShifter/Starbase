//! Card 693: the line in version history that says what a save changed ("Edited 14 cells", summary.rs)
//! is worked out after the save. Comparing two versions of a 10 MB spreadsheet takes seconds, and a save
//! holds the store lock, so everybody else's save waited for it.
//!
//! A save only notes which two versions to compare ([`later`]). One thread ([`start`]) reads and compares
//! them without the lock, then takes it for a moment to add the line, if that version is still there.
//! What waits is kept in memory only: a restart loses those lines, never a version.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

use serde_json::{Value, json};

use super::{Store, VERSIONS_META};
use crate::lockstat::TimedMutex;

/// Most bytes of thinned-out versions held in memory for their comparison; past this, no line.
const MOST_HELD: usize = 64 * 1024 * 1024;

/// The version a new one is compared with.
pub(super) enum Before {
    /// Still in the versions folder, by its name.
    Kept(String),
    /// Thinned out by the same save: what was in it.
    Gone(Vec<u8>),
}

struct Job {
    /// The file's versions folder.
    folder: PathBuf,
    before: Before,
    /// The new version's name.
    version: String,
    ext: String,
}

impl Job {
    fn held(&self) -> usize {
        match &self.before {
            Before::Gone(bytes) => bytes.len(),
            Before::Kept(_) => 0,
        }
    }
}

static WAITING: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
static BELL: Condvar = Condvar::new();

/// Notes that `version` in `folder` is to be compared with the one before it.
pub(super) fn later(folder: &Path, before: Before, version: &str, ext: &str) {
    let job = Job { folder: folder.into(), before, version: version.into(), ext: ext.into() };
    let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    if job.held() > 0 && waiting.iter().map(Job::held).sum::<usize>() + job.held() > MOST_HELD {
        return;
    }
    waiting.push_back(job);
    BELL.notify_one();
}

/// Starts the one thread that works the lines out, for as long as the server runs.
pub(crate) fn start(app: crate::Shared) {
    let started = std::thread::Builder::new().name("change-line".into()).spawn(move || {
        loop {
            let waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
            let job = BELL.wait_while(waiting, |w| w.is_empty()).unwrap_or_else(|e| e.into_inner()).pop_front();
            if let Some(job) = job {
                work_out(&app.store, app.lock, &job);
            }
        }
    });
    if let Err(e) = started {
        eprintln!("Version history won't say what each save changed ({e})");
    }
}

/// What going from `old` to `new` changed ([`crate::summary::summarize`]).
fn compare(old: &[u8], new: &[u8], ext: &str) -> Option<String> {
    #[cfg(test)]
    super::change_line_tests::comparing(new);
    crate::summary::summarize(old, new, ext)
}

/// Compares the two versions (no lock held) and adds the line. A version that can't be read, or a
/// comparison that goes wrong, has no line.
fn work_out(store: &Store, lock: &TimedMutex, job: &Job) {
    let line = std::panic::catch_unwind(|| {
        let new = fs::read(job.folder.join(&job.version)).ok()?;
        match &job.before {
            Before::Kept(name) => compare(&fs::read(job.folder.join(name)).ok()?, &new, &job.ext),
            Before::Gone(old) => compare(old, &new, &job.ext),
        }
    });
    if let Ok(Some(line)) = line {
        let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
        store.add_line(&job.folder, &job.version, &line);
    }
}

impl Store {
    /// Adds what a save changed to `version`, as the names are now. Under the store lock. Nothing is
    /// written when the version was thinned out or deleted meanwhile, or the names can't be read.
    fn add_line(&self, folder: &Path, version: &str, line: &str) {
        let at = folder.join(VERSIONS_META);
        if !folder.join(version).is_file() {
            return;
        }
        let Ok(mut meta) = self.try_load_json(&at) else { return };
        let Some(entry) = meta.get_mut(version).and_then(Value::as_object_mut) else { return };
        entry.insert("summary".into(), json!(line));
        if let Err(e) = self.save_json_unrelated(&at, &Value::Object(meta)) {
            eprintln!("Could not note what a save changed: {e}");
        }
    }
}

/// Tests: works out what waits for this store, on this thread (no test server starts [`start`]).
#[cfg(test)]
pub(super) fn work_off(store: &Store) {
    while let Some(job) = take(store) {
        work_out(store, &super::LOCK, &job);
    }
}

/// Tests: a restart, for this store.
#[cfg(test)]
pub(super) fn forget(store: &Store) {
    while take(store).is_some() {}
}

#[cfg(test)]
fn take(store: &Store) -> Option<Job> {
    let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    let at = waiting.iter().position(|j| j.folder.starts_with(&store.root))?;
    waiting.remove(at)
}

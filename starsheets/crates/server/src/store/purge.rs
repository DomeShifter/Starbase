//! The hourly Bin clean-up (card 148 step 0): things in a Bin for more than [`BIN_DAYS`] days
//! are deleted for good, by the server on its own, without anyone opening the Bin.
//!
//! Safety rules (each has a test in `purge_tests.rs`):
//! - Dates come only from the Bin record the server wrote when the item was binned. An item with
//!   no record is dated "first seen" by the job (a full 30 days from then), never by its file's
//!   modified time (a rename keeps an old file's time).
//! - Clock guard: the job remembers when it last ran. If the server's clock moved more than
//!   [`CLOCK_JUMP`] (forward or backward) since then, it deletes nothing, logs a warning and stays
//!   paused until the owner resumes it ([`Store::resume_purge`]). Its first run ever only notes the
//!   time. A record dated before [`EARLIEST`] (a clock that booted at 1970) is re-dated "first seen".
//! - Server folders: only bins that are there are read; an unmounted share lists nothing, so
//!   nothing in it is deleted, and its records are kept.
//! - One item at a time, in batches of [`BATCH`] with the store lock released between batches;
//!   every item is checked again under the lock (put back meanwhile, being put back, or
//!   re-dated: skipped). An item is first renamed to a hidden `.purging-…` tombstone and its record
//!   dropped (so it can't be put back half-deleted); the deleting runs without the store lock at
//!   idle disk priority. A tombstone that can't be deleted stays, is logged, and is retried by the
//!   next run; one failing item never stops the others or the Bin page.
use super::*;

/// How often the job runs (main.rs `bin_purge_schedule`).
pub const PURGE_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);
/// A clock move larger than this since the last run pauses the clean-up.
pub const CLOCK_JUMP: i64 = 2 * 86400;
/// Items deleted per store-lock hold.
pub const BATCH: usize = 100;
/// 2024-01-01: no Bin record can honestly be older than this.
pub const EARLIEST: i64 = 1_704_067_200;

/// Stores (by root) whose purge job waits after listing until the test removes them, for tests.
#[cfg(test)]
pub(crate) static PURGE_HELD: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());
/// Stores (by root) whose purge job has listed and reached the hold above, for tests.
#[cfg(test)]
pub(crate) static PURGE_REACHED: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

/// Tombstones being deleted right now (by the job or a Delete forever thread).
static REMOVING: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

/// Tests: forgets the "being deleted" notes under `root`, as a restart does.
#[cfg(test)]
pub(crate) fn unmark_under(root: &Path) {
    REMOVING.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| !p.starts_with(root));
}

/// Notes a tombstone as being deleted (so nothing else starts on it).
pub(crate) fn mark(p: &Path) {
    REMOVING.lock().unwrap_or_else(|e| e.into_inner()).insert(p.to_path_buf());
}

/// Whether a tombstone is being deleted right now.
pub(crate) fn removing(p: &Path) -> bool {
    REMOVING.lock().unwrap_or_else(|e| e.into_inner()).contains(p)
}

/// Deletes a tombstone (never following a link) and says whether it is gone.
pub(crate) fn remove_aside(p: PathBuf) -> bool {
    mark(&p);
    remove_any(&p);
    let gone = fs::symlink_metadata(&p).is_err();
    REMOVING.lock().unwrap_or_else(|e| e.into_inner()).remove(&p);
    gone
}

/// Lowers the calling thread's disk priority to "idle" (Linux; elsewhere nothing).
fn idle_io() {
    #[cfg(target_os = "linux")]
    // SAFETY: ioprio_set(IOPRIO_WHO_PROCESS, 0 = this thread, IOPRIO_CLASS_IDLE << 13) only
    // changes this thread's own disk priority.
    unsafe {
        libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
    }
}

/// What one run did.
#[derive(Debug, Default)]
pub struct PurgeRun {
    /// `<space>/<name>` deleted for good.
    pub purged: Vec<String>,
    /// Items or tombstones that could not be deleted, with why.
    pub failed: Vec<(String, String)>,
    /// The clock guard stopped this run (or it is still paused).
    pub paused: bool,
    /// First run ever: only the time was noted.
    pub first: bool,
}

impl PurgeRun {
    /// One line for the server log.
    pub fn summary(&self) -> String {
        if self.first {
            return "bin clean-up: first run, clock noted, nothing deleted".into();
        }
        if self.paused {
            return "bin clean-up: PAUSED (the server clock jumped); nothing deleted until the owner resumes it".into();
        }
        let mut s = format!("bin clean-up: {} deleted for good", self.purged.len());
        if !self.purged.is_empty() {
            s.push_str(&format!(" ({})", self.purged.join(", ")));
        }
        for (what, why) in &self.failed {
            s.push_str(&format!("; couldn't delete {what}: {why}"));
        }
        s
    }
}

impl Store {
    fn purge_state_path(&self) -> PathBuf {
        self.meta().join("bin-purge.json")
    }

    /// The clean-up's state: `last_run`, and `paused` / `jump` when the clock guard stopped it.
    pub fn purge_status(&self) -> Map<String, Value> {
        self.load_json(&self.purge_state_path())
    }

    /// The owner resumes a clean-up the clock guard paused: the next run deletes normally.
    /// The caller holds the store lock (like every store call; the route's `blocking()` does).
    pub fn resume_purge(&self) -> io::Result<()> {
        let mut st = self.purge_status();
        st.remove("paused");
        st.remove("jump");
        st.insert("last_run".into(), json!(now() as i64));
        self.save_json(&self.purge_state_path(), &Value::Object(st))
    }

    /// Every space with a Bin: one "" without spaces, else each account folder and each space
    /// named in the Bin records.
    fn purge_spaces(&self) -> BTreeSet<String> {
        if !self.spaces {
            return BTreeSet::from([String::new()]);
        }
        let mut out: BTreeSet<String> = fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        out.extend(self.load_json(&self.bin_index_path()).keys().filter_map(|k| k.split_once('/')).map(|(s, _)| s.to_string()));
        // Never a hidden, empty, `..` or linked name (a bad bin.json key): only plain account folders.
        out.retain(|s| self.plain_space(s));
        out
    }

    /// One run of the hourly clean-up at server time `now_s` (tests pass a fake time).
    pub fn purge_bins(&self, now_s: i64) -> PurgeRun {
        self.purge_bins_with(now_s, &LOCK)
    }

    /// [`Self::purge_bins`] with `lock` as the store lock (tests pass their own).
    pub(crate) fn purge_bins_with(&self, now_s: i64, lock: &crate::lockstat::TimedMutex) -> PurgeRun {
        let mut run = PurgeRun::default();
        {
            let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut st = self.purge_status();
            let last = st.get("last_run").and_then(Value::as_i64);
            st.insert("last_run".into(), json!(now_s));
            match last {
                None => run.first = true,
                Some(last) if (now_s - last).abs() > CLOCK_JUMP => {
                    eprintln!("bin clean-up: the server clock moved {}s since the last run; paused", now_s - last);
                    st.insert("paused".into(), json!(true));
                    st.insert("jump".into(), json!(now_s - last));
                }
                Some(_) => {}
            }
            run.paused = st.get("paused").and_then(Value::as_bool) == Some(true);
            if let Err(e) = self.save_json(&self.purge_state_path(), &Value::Object(st)) {
                // Without a saved time the guard can't work next run: delete nothing.
                run.failed.push(("bin-purge.json".into(), e.to_string()));
                run.paused = true;
            }
            if run.first || run.paused {
                return run;
            }
        }
        // Card 303 S3: deleted shared drives, past the same clock guard. Their Bin records first
        // (a delete a crash cut short), then the tombstones over 30 days old by their own date.
        {
            let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::drives::finish_deletes(self);
        }
        run.failed.extend(crate::drives::purge_deleted(self, now_s));
        let too_old = now_s - BIN_DAYS * 86400;
        for space in self.purge_spaces() {
            let mut skip: BTreeSet<String> = BTreeSet::new();
            loop {
                let mut asides: Vec<(String, PathBuf)> = Vec::new();
                // The slow part, reading the bin folders (server folders may be network shares),
                // runs WITHOUT the store lock, with a time limit per share: a hung share is skipped
                // as unavailable (nothing in it deleted, none of its records dropped).
                let listing = self.list_space_bins(&space);
                // Tests hold the job here (listed, lock not yet taken) until they release it.
                #[cfg(test)]
                {
                    PURGE_REACHED.lock().unwrap_or_else(|e| e.into_inner()).insert(self.root.clone());
                    while PURGE_HELD.lock().unwrap_or_else(|e| e.into_inner()).contains(&self.root) {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                }
                for (d, why) in &listing.unavailable {
                    run.failed.push((format!("bin {}", d.display()), format!("unavailable ({why}); skipped this run")));
                }
                #[cfg(test)]
                if super::purge_unlocked_tests::point("planned") {
                    return run;
                }
                let more = {
                    let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
                    let mut bins = self.load_json(&self.bin_index_path());
                    let (where_, mut changed) = self.bin_tidy(&space, &mut bins, now_s, &listing);
                    let mut todo = Vec::new();
                    let mut wrong = Vec::new();
                    for name in where_.keys().filter(|n| !skip.contains(*n)) {
                        let Some(info) = bins.get_mut(&self.bin_key(&space, name)) else { continue };
                        if info.get("restoring").is_some() {
                            continue;
                        }
                        let Some(deleted) = info.get("deleted").and_then(Value::as_i64) else { continue };
                        if deleted < EARLIEST {
                            // A date from a clock that was wrong: counted from now instead.
                            info["deleted"] = json!(now_s);
                            info["first_seen"] = json!(true);
                            changed = true;
                        } else if deleted < too_old {
                            if where_[name] != self.record_bin(&space, info) {
                                // A different item with this name sits in another of the space's
                                // bins: never deleted on this record's date.
                                wrong.push(name.clone());
                                run.failed.push((
                                    self.bin_key(&space, name),
                                    format!("skipped: the item named so is in {}, not in the bin its record names", where_[name].display()),
                                ));
                                continue;
                            }
                            todo.push(name.clone());
                        }
                    }
                    skip.extend(wrong);
                    let more = todo.len() > BATCH;
                    todo.truncate(BATCH);
                    for name in &todo {
                        skip.insert(name.clone());
                        // Re-checked under the lock: still the same item (same inode) in the same
                        // bin as when listed; its record was just read under the lock above.
                        let listed_ino = listing.where_.get(name).map(|(_, i)| *i);
                        if fs::symlink_metadata(where_[name].join(name)).is_err() || Some(super::item_ino(&where_[name].join(name))) != listed_ino {
                            continue;
                        }
                        match self.forget_aside(&where_[name], &space, name, &mut bins) {
                            Ok(aside) => {
                                changed = true;
                                asides.push((self.bin_key(&space, name), aside));
                            }
                            Err(e) => run.failed.push((self.bin_key(&space, name), e.to_string())),
                        }
                    }
                    // Tombstones an earlier run (or a Delete forever) couldn't delete: tried again.
                    if !more {
                        for t in &listing.tombs {
                            let n = t.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            if fs::symlink_metadata(t).is_ok() && !removing(t) && !asides.iter().any(|(_, a)| a == t) {
                                mark(t);
                                asides.push((format!("tombstone {n}"), t.clone()));
                            }
                        }
                    }
                    #[cfg(test)]
                    if super::purge_unlocked_tests::point("renamed") {
                        return run;
                    }
                    if changed && let Err(e) = self.save_json(&self.bin_index_path(), &Value::Object(bins)) {
                        run.failed.push(("bin.json".into(), e.to_string()));
                    }
                    more
                };
                #[cfg(test)]
                if super::purge_unlocked_tests::point("written") {
                    return run;
                }
                // The deleting itself: without the store lock, at idle disk priority.
                let done = std::thread::spawn(move || {
                    idle_io();
                    asides.into_iter().map(|(what, p)| (what, p.clone(), remove_aside(p))).collect::<Vec<_>>()
                })
                .join()
                .unwrap_or_default();
                for (what, p, gone) in done {
                    if !what.starts_with("tombstone ") {
                        run.purged.push(what.clone());
                    }
                    if !gone {
                        run.failed.push((what, format!("{} is still there; retried next run", p.display())));
                    }
                }
                if !more {
                    break;
                }
            }
        }
        run
    }
}

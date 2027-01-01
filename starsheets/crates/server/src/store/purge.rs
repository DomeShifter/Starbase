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
//! - Card 381 A: the state file (bin-purge.json) is read and written under its own lock, never
//!   the store lock; unreadable or unsaved = paused. Deleted shared drives are listed and checked
//!   without the store lock; it is taken only to tidy a drive that is gone, checked again under it.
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

/// Card 344 S3: per store folder, the clean-up writing its temp (`bin.json.purge`) right now:
/// one at a time, so a run never renames another run's half-written bytes. Taken before the
/// store lock, never while holding it.
type OneAtATime = std::sync::Arc<std::sync::Mutex<()>>;
static PURGE_TEMP: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, OneAtATime>>> = std::sync::LazyLock::new(Default::default);
/// Card 381 A: per store folder, whoever reads and writes the clean-up's state (bin-purge.json)
/// right now: the hourly run or the owner's Resume. The run holds it WITHOUT the store lock (on a
/// slow NAS that write held the store lock 6.7 s on 18 Dec); never take the store lock while
/// holding it (Resume comes under the store lock and then takes this).
static PURGE_STATE: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, OneAtATime>>> = std::sync::LazyLock::new(Default::default);
/// Clean-up batches dropped because bin.json was written to during both tries (logged).
static PURGE_DROPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Tombstones being deleted right now (by the job or a Delete forever thread).
static REMOVING: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

/// Tests: forgets the "being deleted" notes under `root`, as a restart does.
#[cfg(test)]
pub(crate) fn unmark_under(root: &Path) {
    REMOVING.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| !p.starts_with(root));
}

/// The name of a tombstone: deleted for good already, no longer shown, put back or counted.
pub(crate) fn is_tombstone(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().starts_with(".purging-")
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

    /// This store folder's [`PURGE_STATE`] lock.
    fn purge_state_lock(&self) -> OneAtATime {
        PURGE_STATE.lock().unwrap_or_else(|e| e.into_inner()).entry(self.root.clone()).or_default().clone()
    }

    /// The clean-up's state: `last_run`, and `paused` / `jump` when the clock guard stopped it.
    pub fn purge_status(&self) -> Map<String, Value> {
        self.load_json(&self.purge_state_path())
    }

    /// The owner resumes a clean-up the clock guard paused: the next run deletes normally.
    /// The caller holds the store lock (like every store call; the route's `blocking()` does);
    /// the state file's own lock is taken after it. An unreadable state file is never written over.
    pub fn resume_purge(&self) -> io::Result<()> {
        let one = self.purge_state_lock();
        let _one = one.lock().unwrap_or_else(|e| e.into_inner());
        let mut st = self.try_load_json(&self.purge_state_path())?;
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
        // Only looks (card 514): a failed read here must not refuse the clean-up's own write.
        let bins = self.try_load_json(&self.bin_index_path()).unwrap_or_default();
        out.extend(bins.keys().filter_map(|k| k.split_once('/')).map(|(s, _)| s.to_string()));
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
        // Card 547: a full disk doesn't stop what makes room.
        let _room = self.making_room();
        let mut run = PurgeRun::default();
        {
            // Card 381 A: the state file's own lock, not the store lock (nothing else reads or
            // writes it for a decision; the Bin page only shows it).
            let one = self.purge_state_lock();
            let _one = one.lock().unwrap_or_else(|e| e.into_inner());
            let mut st = match self.try_load_json(&self.purge_state_path()) {
                Ok(st) => st,
                Err(e) => {
                    // Unreadable is not "first run": the clock guard can't work, so nothing is
                    // deleted and the file is not written over.
                    run.failed.push(("bin-purge.json".into(), e.to_string()));
                    run.paused = true;
                    return run;
                }
            };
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
        // Card 381 A: listed and checked without the store lock; it is taken only when a drive is
        // really gone, and each one is checked again under it.
        crate::drives::finish_deletes_with(self, lock);
        run.failed.extend(crate::drives::purge_deleted(self, now_s));
        let too_old = now_s - BIN_DAYS * 86400;
        let path = self.bin_index_path();
        let tmp = beside(&path, ".purge");
        // Card 381 B: the records after the renames (the journalled ones dropped).
        let tmp2 = beside(&path, ".purge2");
        // Card 344 S3: one clean-up per store folder at a time writes its temp (taken before the
        // store lock, never while holding it).
        let one = PURGE_TEMP.lock().unwrap_or_else(|e| e.into_inner()).entry(self.root.clone()).or_default().clone();
        let _one = one.lock().unwrap_or_else(|e| e.into_inner());
        'spaces: for space in self.purge_spaces() {
            let mut skip: BTreeSet<String> = BTreeSet::new();
            loop {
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
                let mut committed = None;
                for _ in 0..2 {
                    // 1. Under the store lock, a moment: bin.json's write count (every whole
                    //    write moves it, [`Store::id_map_write`]).
                    let before = {
                        let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
                        map_writes(&path)
                    };
                    // 2. No lock: bin.json read (unreadable = this space is skipped: planned from
                    //    nothing, every item would be re-dated and every record dropped), tidied,
                    //    the expired items picked, the records as they will be written to the
                    //    temp and flushed.
                    let bins = match self.try_load_json(&path) {
                        Ok(b) => b,
                        Err(e) => {
                            run.failed.push(("bin.json".into(), format!("{e}; nothing deleted from this space this run")));
                            continue 'spaces;
                        }
                    };
                    let plan = self.plan_batch(&space, bins, now_s, too_old, &listing, &skip);
                    // Card 381 B: the records as saved BEFORE the renames (picked ones marked).
                    let after = plan.bins.clone();
                    let pre = (plan.changed || !plan.todo.is_empty()).then(|| self.prepare_bins(after, &tmp, 0)).flatten();
                    let pre2 = (!plan.todo.is_empty())
                        .then(|| {
                            let mut done = plan.bins.clone();
                            for name in &plan.todo {
                                done.remove(&self.bin_key(&space, name));
                            }
                            self.prepare_bins(done, &tmp2, 1)
                        })
                        .flatten();
                    #[cfg(test)]
                    if super::purge_unlocked_tests::point("planned") {
                        return run;
                    }
                    // 3. Under the store lock: only if nothing wrote bin.json since the read.
                    let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if map_writes(&path) != before {
                        // Never renamed over a newer bin.json: the temp goes with this plan.
                        remove_any(&tmp);
                        remove_any(&tmp2);
                        continue;
                    }
                    committed = Some(self.commit_batch(&space, plan, &listing, [pre, pre2], &mut skip, &mut run));
                    // Renamed in (gone already) or not used (an error, other bytes): never left.
                    remove_any(&tmp);
                    remove_any(&tmp2);
                    break;
                }
                let Some((asides, versions, more)) = committed else {
                    let n = PURGE_DROPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    eprintln!("bin clean-up: bin.json was written to during both tries; space '{space}' is left for the next run ({n} so far)");
                    run.failed.push(("bin.json".into(), format!("written to during both tries; space '{space}' is tried again next run")));
                    continue 'spaces;
                };
                #[cfg(test)]
                if super::purge_unlocked_tests::point("written") {
                    return run;
                }
                // 4. The deleting itself (the items and their old versions): without the store
                //    lock, at idle disk priority.
                let done = std::thread::spawn(move || {
                    idle_io();
                    versions.into_iter().for_each(|v| {
                        remove_aside(v);
                    });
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
        // Version tombstones a crash, restart or failed delete left behind (their records are
        // gone, so only their hidden names find them): deleted again, off the lock, idle.
        let left: Vec<PathBuf> = fs::read_dir(self.versions())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(".purging-")) && !removing(p))
            .collect();
        let done = std::thread::spawn(move || {
            idle_io();
            left.into_iter().map(|p| (p.clone(), remove_aside(p))).collect::<Vec<_>>()
        })
        .join()
        .unwrap_or_default();
        for (p, gone) in done {
            if !gone {
                run.failed.push(("old versions".into(), format!("{} is still there; retried next run", p.display())));
            }
        }
        run
    }

    /// Card 344 S3: one batch of the clean-up worked out on `bins` (read WITHOUT the store lock):
    /// the Bin records tidied ([`Self::bin_tidy`]), the expired items picked (at most [`BATCH`]),
    /// the ones whose record names another bin set aside. Nothing is deleted or saved here.
    fn plan_batch(
        &self,
        space: &str,
        mut bins: Map<String, Value>,
        now_s: i64,
        too_old: i64,
        listing: &BinListing,
        skip: &BTreeSet<String>,
    ) -> BatchPlan {
        let (where_, mut changed) = self.bin_tidy(space, &mut bins, now_s, listing);
        let mut todo = Vec::new();
        let mut wrong = Vec::new();
        for name in where_.keys().filter(|n| !skip.contains(*n)) {
            let Some(info) = bins.get_mut(&self.bin_key(space, name)) else { continue };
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
                if where_[name] != self.record_bin(space, info) {
                    // A different item with this name sits in another of the space's bins: never
                    // deleted on this record's date.
                    wrong.push(name.clone());
                    continue;
                }
                todo.push(name.clone());
            }
        }
        let more = todo.len() > BATCH;
        todo.truncate(BATCH);
        // Card 381 B: the picked items' records are journalled ("forgetting"): this bin.json is
        // saved BEFORE any of them is renamed; [`Self::bin_tidy`] drops each with its versions.
        for name in &todo {
            if let Some(Value::Object(o)) = bins.get_mut(&self.bin_key(space, name)) {
                o.insert("forgetting".into(), json!(super::BOOT.as_str()));
            }
        }
        BatchPlan { bins, where_, changed, todo, wrong, more }
    }

    /// Card 344 S3: writes bin.json as `after` to the clean-up's temp `tmp` and flushes it
    /// WITHOUT the store lock. [`Self::write_json_with`] renames it in only if it holds exactly
    /// the bytes worked out under the lock; a failed write just means none (saved there instead).
    /// `ahead`: whole writes of bin.json before this one renames in (card 381 B: the journal's).
    fn prepare_bins(&self, after: Map<String, Value>, tmp: &Path, ahead: u64) -> Option<Prepared> {
        let data = Value::Object(after);
        let bytes = map_bytes(journal_gen(&self.bin_index_path(), &data).map(|g| g + ahead), &data);
        match write_synced(tmp, &bytes) {
            Ok(()) => Some(Prepared { tmp: tmp.to_path_buf(), bytes }),
            Err(e) => {
                eprintln!("bin clean-up: could not write {} ({e}); saving under the lock instead", tmp.display());
                None
            }
        }
    }

    /// Card 344 S3: a batch's locked step, called under the store lock and only when bin.json is
    /// unchanged since `plan` read it. Each picked item is re-checked (still the same item, same
    /// inode, in the same bin as listed: something renamed by hand writes no record), renamed to
    /// its tombstone and its record dropped; then bin.json is saved (the flushed `pre` if its
    /// bytes are exactly these). Returns the tombstones, the version folders to delete, and
    /// whether more items wait.
    fn commit_batch(
        &self,
        space: &str,
        plan: BatchPlan,
        listing: &BinListing,
        [pre, pre2]: [Option<Prepared>; 2],
        skip: &mut BTreeSet<String>,
        run: &mut PurgeRun,
    ) -> Committed {
        let BatchPlan { mut bins, where_, changed, todo, wrong, more } = plan;
        // Card 381 B: the journal (picked records marked "forgetting") saved BEFORE any rename;
        // not saved = nothing renamed.
        if changed || !todo.is_empty() {
            if let Err(e) = self.save_json_with(&self.bin_index_path(), &Value::Object(bins.clone()), pre) {
                run.failed.push(("bin.json".into(), format!("{e}; nothing deleted from this space this run")));
                return (Vec::new(), Vec::new(), false);
            }
        } else if let Some(p) = pre {
            remove_any(&p.tmp);
        }
        #[cfg(test)]
        super::crash_point();
        // Card 381 B (data review MUST 1): forgets a crash cut off are finished HERE, under the
        // lock, on this bin.json (unchanged since read) and the item and live ids as they are now.
        let swept = self.sweep_journalled(space, &mut bins, listing, &todo);
        let mut forgot = false;
        for name in wrong {
            run.failed.push((
                self.bin_key(space, &name),
                format!("skipped: the item named so is in {}, not in the bin its record names", where_[&name].display()),
            ));
            skip.insert(name);
        }
        let mut asides: Vec<(String, PathBuf)> = Vec::new();
        let mut versions = Vec::new();
        for name in &todo {
            skip.insert(name.clone());
            let listed_ino = listing.where_.get(name).map(|(_, i)| *i);
            if fs::symlink_metadata(where_[name].join(name)).is_err() || Some(super::item_ino(&where_[name].join(name))) != listed_ino {
                self.unjournal_forget(space, std::slice::from_ref(name), &mut bins);
                continue;
            }
            match self.forget_aside(&where_[name], space, name, &mut bins) {
                Ok((aside, old)) => {
                    forgot = true;
                    asides.push((self.bin_key(space, name), aside));
                    versions.extend(old);
                }
                Err(e) => {
                    self.unjournal_forget(space, std::slice::from_ref(name), &mut bins);
                    run.failed.push((self.bin_key(space, name), e.to_string()));
                }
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
            return (Vec::new(), Vec::new(), false);
        }
        // The journalled records dropped (the flushed `pre2` when every picked item went). A failed
        // save leaves them marked: the next run's tidy finishes them ([`Store::bin_tidy`]).
        if forgot || swept {
            if let Err(e) = self.save_json_with(&self.bin_index_path(), &Value::Object(bins), pre2) {
                run.failed.push(("bin.json".into(), e.to_string()));
            }
        } else if let Some(p) = pre2 {
            remove_any(&p.tmp);
        }
        (asides, versions, more)
    }
}

/// A clean-up batch worked out without the store lock ([`Store::plan_batch`]).
struct BatchPlan {
    bins: Map<String, Value>,
    where_: BTreeMap<String, PathBuf>,
    changed: bool,
    todo: Vec<String>,
    wrong: Vec<String>,
    more: bool,
}

/// What a batch's locked step left to delete: tombstones (with what each was), version folders,
/// and whether more items wait ([`Store::commit_batch`]).
type Committed = (Vec<(String, PathBuf)>, Vec<PathBuf>, bool);

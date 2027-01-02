//! Long copies off the store lock (cards 177/179): a Move or Copy that can't be one rename (it
//! crosses disks, e.g. between two server folders) and a Bin put-back that has to copy all run as
//! a **transfer job** in three steps ([`Job`]): Prepare (count, check the room) and Copy run on the
//! job's own thread WITHOUT the store lock; only Finish takes it. At most [`MAX_RUNNING`] jobs per library
//! copy at a time; the others wait ("waiting").
//!
//! A Move/Copy keeps a record in `.starsheets/transfers.json` whose `state` is written BEFORE the
//! step it names, so a restart finishes or rolls back each job from its state
//! ([`Store::recover_transfers`]): after it the item is in exactly one place (Move) or the original
//! is untouched (Copy), never two copies claiming the same ids.
//!
//! | state       | then (under the lock)                         | recovery                                   |
//! |-------------|-----------------------------------------------|--------------------------------------------|
//! | `copying`   | nothing yet (the copy runs unlocked)          | staging deleted, source kept, closed        |
//! | `finishing` | staging renamed to the real name              | staging there: roll back; else go forward   |
//! | `swapped`   | ids follow; source renamed aside (Move only)  | redo (both steps are idempotent)            |
//! | `aside`     | closed; the aside is deleted after the lock   | aside deleted, closed                       |

use super::copy_locks::{CopyLocks, Without};
use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// Most jobs copying at once; the rest wait.
pub(crate) const MAX_RUNNING: usize = 2;
/// Room left free on the destination disk on top of what a job needs.
const MARGIN: u64 = 1 << 30;
/// Final-pass rounds before a folder that keeps changing fails.
const ROUNDS: u32 = 3;
/// How long a finished job's record is kept, for a page reloaded later to read its result.
const KEEP_CLOSED: i64 = 86_400;
const CANCELLED: &str = "Cancelled. Nothing was changed.";
/// A copy waits for the disk after this much: unwritten copy data can't be freed, so a fast
/// read and a slow disk filled the server's memory with it until the kernel killed the server
/// (verify 2026-12-02: 1.2 GB "under writeback" in a 1.5 GB container, requests stalled 60 s first).
const FLUSH_EVERY: u64 = 32 << 20;

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn quoted(s: &str) -> String {
    format!("\u{201c}{s}\u{201d}")
}

/// "5.2 GB" (decimal, like Explorer's "GB" on a NAS).
pub(crate) fn gb(bytes: u64) -> String {
    if bytes >= 100_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} KB", bytes.div_ceil(1000))
    }
}

/// A running job's progress, shared between its thread and the status/cancel calls.
#[derive(Default)]
pub(crate) struct Run {
    pub total: AtomicU64,
    pub done: AtomicU64,
    pub files: AtomicU64,
    pub files_done: AtomicU64,
    cancel: AtomicBool,
    phase: Mutex<&'static str>,
    /// When it held one of the [`MAX_RUNNING`] copy places (ms since 1970; 0 = not yet), so a
    /// check can prove from the server's own clock that no three jobs overlapped.
    pub slot_from: AtomicU64,
    pub slot_to: AtomicU64,
    /// The library (store root) whose copy places it uses.
    root: PathBuf,
    /// What the copy made, for one that takes it back when it fails ([`Run::noting`]).
    made: Option<Mutex<Vec<made::Made>>>,
    /// Its place in the queue: a waiting job never takes a place before an earlier one (card 177 B3).
    ticket: u64,
    /// The disk (st_dev) copied onto: other jobs to it count in the free-space check.
    dev: Mutex<Option<u64>>,
    /// Tests: how often a copy waited for the disk mid-file.
    #[cfg(test)]
    pub(crate) flushes: AtomicU64,
    #[cfg(test)]
    knobs: Mutex<tests::Knobs>,
}

impl Run {
    /// For a small copy into the folder `top`, just made: it notes what it makes.
    pub(super) fn noting(top: &Path) -> Run {
        let run = Run { made: Some(Mutex::default()), ..Run::default() };
        run.note_folder(top);
        run
    }

    fn note_folder(&self, path: &Path) {
        if let (Some(made), Ok(m)) = (&self.made, fs::symlink_metadata(path)) {
            lock(made).push(made::Made::new(path, &m));
        }
    }

    /// The copy failed: what it made goes again, and nothing else.
    pub(super) fn take_back(&self) {
        if let Some(made) = &self.made {
            made::take_back(&lock(made));
        }
    }

    pub fn phase(&self) -> &'static str {
        let p = *lock(&self.phase);
        if p.is_empty() { "waiting" } else { p }
    }
    fn set(&self, p: &'static str) {
        *lock(&self.phase) = p;
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
    }
    fn left(&self) -> u64 {
        self.total.load(Relaxed).saturating_sub(self.done.load(Relaxed))
    }
}

/// Jobs of this process, by id (gone once the job has ended).
static RUNS: std::sync::LazyLock<Mutex<HashMap<String, Arc<Run>>>> = std::sync::LazyLock::new(Default::default);
/// Copy places in use, per library. The server has one library, so this is the same limit; per
/// library keeps the tests (many libraries in one process, run at once) from waiting on each
/// other's places while one of them holds the store lock: that cycle hung them (card 233).
static RUNNING: std::sync::LazyLock<Mutex<HashMap<PathBuf, usize>>> = std::sync::LazyLock::new(Default::default);
static FREED: Condvar = Condvar::new();
/// The next queue ticket ([`Run::ticket`]).
static TICKETS: AtomicU64 = AtomicU64::new(0);

/// One of the library's [`MAX_RUNNING`] copy places, given back when dropped.
struct Slot(PathBuf);
impl Slot {
    fn take(run: &Run) -> Result<Slot, String> {
        let mut n = lock(&RUNNING);
        // Full, or an earlier job of this library still waits (first come, first served).
        let earlier = || lock(&RUNS).values().any(|r| r.root == run.root && r.ticket < run.ticket && r.phase() == "waiting" && !r.cancelled());
        while n.get(&run.root).copied().unwrap_or(0) >= MAX_RUNNING || earlier() {
            if run.cancelled() {
                return Err(CANCELLED.into());
            }
            n = FREED.wait_timeout(n, std::time::Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
        }
        #[cfg(test)]
        {
            // Never a third job counting or copying while two hold a place.
            let busy = lock(&RUNS).values().filter(|r| r.root == run.root && matches!(r.phase(), "counting" | "copying")).count();
            assert!(busy < MAX_RUNNING, "a slot was free while {busy} jobs were still copying");
        }
        *n.entry(run.root.clone()).or_default() += 1;
        run.slot_from.store(now_ms(), Relaxed);
        Ok(Slot(run.root.clone()))
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        let mut n = lock(&RUNNING);
        if let Some(c) = n.get_mut(&self.0) {
            *c -= 1;
            if *c == 0 {
                n.remove(&self.0);
            }
        }
        drop(n);
        FREED.notify_all();
    }
}

/// A long copy in three steps. Prepare and Copy run WITHOUT the store lock, Finish and Abort
/// under it.
pub(crate) trait Job: Send + 'static {
    /// Counts what is to be copied (the pre-walk) and checks there is room. Err = a plain reason.
    fn prepare(&mut self, store: &Store, run: &Run) -> Result<(), String>;
    /// Copies into the hidden staging name. Err = a plain reason (cancel included).
    fn copy(&mut self, store: &Store, run: &Run) -> Result<(), String>;
    /// Puts the copy in place. Returns something to delete once the lock is let go.
    fn finish(&mut self, store: &Store) -> io::Result<Option<PathBuf>>;
    /// Undoes what was done (staging deleted, source untouched) and records why.
    fn abort(&mut self, store: &Store, why: &str, cancelled: bool);
}

/// Starts `job` on its own thread; answers at once.
pub(crate) fn start(store: &Store, id: &str, mut job: impl Job) -> Arc<Run> {
    let run = Arc::new(Run { root: store.root.clone(), ticket: TICKETS.fetch_add(1, Relaxed), ..Run::default() });
    #[cfg(test)]
    {
        *lock(&run.knobs) = tests::knobs_for(&store.root);
    }
    lock(&RUNS).insert(id.to_string(), run.clone());
    let store = Store { root: store.root.clone(), keep: store.keep, spaces: store.spaces };
    let (id, r) = (id.to_string(), run.clone());
    std::thread::spawn(move || {
        let copied = (|| {
            let slot = Slot::take(&r)?;
            // No store lock here: copying never waits for it (card 233). Until its staging copy
            // exists nothing was copied, so a restart may start it again; `ran` is recorded under
            // the lock below, before anything is put in place or undone (see recover_transfers).
            r.set("counting");
            let copied = job.prepare(&store, &r).and_then(|()| {
                r.set("copying");
                job.copy(&store, &r)
            });
            // The phase leaves counting/copying BEFORE the slot is given back, so no one ever
            // sees three jobs counting or copying at once (verify run 2 saw a third).
            r.set("finishing");
            r.slot_to.store(now_ms(), Relaxed);
            drop(slot);
            copied
        })();
        #[cfg(test)]
        if lock(&r.knobs).killed {
            // A test's "kill -9": the thread just stops, as the process would.
            lock(&RUNS).remove(&id);
            return;
        }
        r.set("finishing");
        let aside = {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mut rec) = store.load_transfers().remove(&id) {
                rec["slot_from"] = json!(r.slot_from.load(Relaxed));
                rec["slot_to"] = json!(r.slot_to.load(Relaxed));
                // It has left the queue: a restart from here on rolls it back (card 177 B3).
                rec["ran"] = json!(true);
                let _ = store.save_transfer(&id, &rec);
            }
            match copied {
                Ok(()) => match job.finish(&store) {
                    Ok(aside) => aside,
                    Err(e) => {
                        eprintln!("transfer {id}: finishing failed: {e}");
                        job.abort(&store, &format!("Something went wrong: {e}."), false);
                        None
                    }
                },
                Err(why) => {
                    job.abort(&store, &why, r.cancelled());
                    None
                }
            }
        };
        if let Some(a) = aside {
            remove_any(&a);
            remove_any(&sidecar_of(&a));
        }
        lock(&RUNS).remove(&id);
    });
    run
}

// ------------------------------------------------------------ copying with progress

/// Waits until what was written is on the disk, then lets the kernel drop both files' cached
/// pages (they won't be read again by this copy), so a big copy never piles up in memory.
fn flush(r: &fs::File, w: &fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    w.sync_data()?;
    for f in [r, w] {
        // SAFETY: a valid open descriptor; advice only, no memory is touched.
        unsafe { libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
    }
    Ok(())
}

/// One file, in pieces, counting bytes; stops on Cancel. Keeps the modified time and mode.
fn copy_file(src: &Path, dst: &Path, run: &Run) -> io::Result<()> {
    let meta = fs::metadata(src)?;
    copy_open(&mut fs::File::open(src)?, &meta, dst, run).map_err(|(_, e)| e)
}

/// [`copy_file`] for a file already open. An error says whether it came from reading it (true).
fn copy_open(r: &mut fs::File, meta: &fs::Metadata, dst: &Path, run: &Run) -> Result<(), (bool, io::Error)> {
    use std::io::{Read, Write};
    let write = |e| (false, e);
    // A copy that takes back what it made never writes over a file that came there meanwhile.
    let mut w = if run.made.is_some() { fs::File::create_new(dst) } else { fs::File::create(dst) }.map_err(write)?;
    if let Some(made) = &run.made {
        let m = w.metadata().map_err(write)?;
        lock(made).push(made::Made::new(dst, &m));
    }
    let mut buf = vec![0u8; 1 << 20];
    let mut unflushed = 0u64;
    loop {
        if run.cancelled() {
            return Err(write(io::Error::other(CANCELLED)));
        }
        let n = r.read(&mut buf).map_err(|e| (true, e))?;
        if n == 0 {
            break;
        }
        #[cfg(test)]
        tests::fault(run, n as u64).map_err(write)?;
        w.write_all(&buf[..n]).map_err(write)?;
        #[cfg(test)]
        reserve_tests::no_room_for_copy().map_err(write)?;
        run.done.fetch_add(n as u64, Relaxed);
        unflushed += n as u64;
        if unflushed >= FLUSH_EVERY {
            flush(r, &w).map_err(write)?;
            unflushed = 0;
            #[cfg(test)]
            run.flushes.fetch_add(1, Relaxed);
        }
    }
    flush(r, &w).map_err(write)?;
    drop(w);
    let _ = fs::set_permissions(dst, meta.permissions());
    if let Ok(t) = meta.modified() {
        let _ = fs::File::options().write(true).open(dst).and_then(|f| f.set_modified(t));
    }
    if let Some(file) = run.made.as_ref().map(lock).as_mut().and_then(|made| made.last_mut()) {
        file.ready();
    }
    run.files_done.fetch_add(1, Relaxed);
    #[cfg(test)]
    tests::after_file(run).map_err(write)?;
    Ok(())
}

/// A copy place for one chunk of a job that has its own record (store/batch_copy.rs). Known by the
/// job's id from the start, so that Cancel reaches it ([`cancel_run`]); given back when dropped.
pub(super) struct Place {
    id: String,
    run: Arc<Run>,
    slot: Option<Slot>,
}

impl Place {
    pub(super) fn new(store: &Store, id: &str) -> Place {
        let run = Arc::new(Run { root: store.root.clone(), ticket: TICKETS.fetch_add(1, Relaxed), ..Run::default() });
        #[cfg(test)]
        {
            *lock(&run.knobs) = tests::knobs_for(&store.root);
        }
        lock(&RUNS).insert(id.to_string(), run.clone());
        Place { id: id.to_string(), run, slot: None }
    }
    /// Waits for a place among the [`MAX_RUNNING`]; false = cancelled meanwhile.
    pub(super) fn wait(&mut self) -> bool {
        self.slot = Slot::take(&self.run).ok();
        if self.slot.is_some() {
            self.run.set("copying");
        }
        self.slot.is_some()
    }
    /// Whether `total` bytes fit on the disk of `dir`. Err = what is free for them there.
    pub(super) fn room(&self, dir: &Path, total: u64) -> Result<(), u64> {
        room(&self.run, dir, total).map_err(|(free, kept)| free.saturating_sub(kept))
    }
    pub(super) fn copy(&self, from: &mut fs::File, meta: &fs::Metadata, to: &Path) -> Result<(), (bool, io::Error)> {
        copy_open(from, meta, to, &self.run)
    }
    pub(super) fn cancelled(&self) -> bool {
        self.run.cancelled()
    }
    /// Tests: the job's thread is to stop here, as a killed server would.
    #[cfg(test)]
    pub(super) fn killed(&self) -> bool {
        lock(&self.run.knobs).killed
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // The phase first, as in [`start`]: never a third one copying.
        self.run.set("finishing");
        self.slot = None;
        lock(&RUNS).remove(&self.id);
    }
}

/// Transfer `id` has its thread (waiting for its turn, copying or finishing).
pub(super) fn runs(id: &str) -> bool {
    lock(&RUNS).contains_key(id)
}

/// Whether the run `id` waits for one of the [`MAX_RUNNING`] copy places.
pub(super) fn queued(id: &str) -> bool {
    lock(&RUNS).get(id).is_some_and(|run| run.phase() == "waiting")
}

/// Cancel: the run `id`, if one copies now, stops in the middle of its file.
pub(super) fn cancel_run(id: &str) {
    if let Some(run) = lock(&RUNS).get(id) {
        run.cancel.store(true, Relaxed);
    }
}

/// A file or folder (links never followed or copied), counting progress. A copy leaves out what
/// is locked right now (`without`).
pub(crate) fn copy_run(src: &Path, dst: &Path, run: &Run, without: Without) -> io::Result<()> {
    let m = fs::symlink_metadata(src)?;
    if m.file_type().is_symlink() {
        return Ok(());
    }
    if let Some((store, locks)) = without {
        if locks.leaves(store, src, m.is_dir()) {
            return Ok(());
        }
        locks.note(store, src);
    }
    if m.is_dir() {
        fs::create_dir(dst)?;
        run.note_folder(dst);
        copy_into(src, dst, run, without)
    } else {
        copy_file(src, dst, run)
    }
}

/// What is in the folder `src`, into the folder `dst`.
pub(crate) fn copy_into(src: &Path, dst: &Path, run: &Run, without: Without) -> io::Result<()> {
    for e in fs::read_dir(src)? {
        let e = e?;
        copy_run(&e.path(), &dst.join(e.file_name()), run, without)?;
    }
    Ok(())
}

/// A folder small enough to copy at once on one disk (a bounded look: at most
/// [`SMALL_FILES`] entries, [`SMALL_BYTES`] bytes); bigger ones are a job.
pub(crate) fn small(top: &Path) -> bool {
    fn walk(dir: &Path, n: &mut u64, bytes: &mut u64, depth: u32) -> bool {
        let Ok(rd) = fs::read_dir(dir) else { return false };
        for e in rd.flatten() {
            *n += 1;
            let Ok(m) = fs::symlink_metadata(e.path()) else { continue };
            *bytes += if m.is_file() { m.len() } else { 0 };
            if *n > SMALL_FILES || *bytes > SMALL_BYTES || (m.is_dir() && (depth > 32 || !walk(&e.path(), n, bytes, depth + 1))) {
                return false;
            }
        }
        true
    }
    walk(top, &mut 0, &mut 0, 0)
}
const SMALL_FILES: u64 = 200;
const SMALL_BYTES: u64 = 16 << 20;

/// What a tree holds: relative path ("" = the top) -> (folder?, size, modified ns). Folders are
/// compared by being there only (their times change as things are put in them).
type Listing = BTreeMap<String, (bool, u64, i128)>;

fn at(base: &Path, rel: &str) -> PathBuf {
    if rel.is_empty() { base.to_path_buf() } else { base.join(rel) }
}

/// `without`: what a copy leaves out now is not listed.
pub(crate) fn listing(top: &Path, without: Without) -> io::Result<Listing> {
    fn walk(dir: &Path, rel: &str, out: &mut Listing, depth: u32, without: Without) -> io::Result<()> {
        for e in fs::read_dir(dir)? {
            let e = e?;
            let m = fs::symlink_metadata(e.path())?;
            if without.is_some_and(|(store, locks)| locks.leaves(store, &e.path(), m.is_dir())) {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if m.is_dir() && depth < 64 {
                out.insert(r.clone(), (true, 0, 0));
                walk(&e.path(), &r, out, depth + 1, without)?;
            } else if m.is_file() {
                out.insert(r, (false, m.len(), ns(&m)));
            }
        }
        Ok(())
    }
    fn ns(m: &fs::Metadata) -> i128 {
        m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i128)
    }
    let m = fs::symlink_metadata(top)?;
    let mut out = Listing::new();
    if m.is_dir() {
        out.insert(String::new(), (true, 0, 0));
        walk(top, "", &mut out, 0, without)?;
    } else if m.is_file() && !without.is_some_and(|(store, locks)| locks.leaves(store, top, false)) {
        out.insert(String::new(), (false, m.len(), ns(&m)));
    }
    Ok(out)
}

/// The final pass: makes `stage` match `src` again (changed and new files copied, deleted ones
/// removed). False = it already matched.
fn catch_up(src: &Path, stage: &Path, run: &Run, without: Without) -> io::Result<bool> {
    if let Some((_, locks)) = without {
        locks.again();
    }
    let (a, b) = (listing(src, without)?, listing(stage, None)?);
    let mut changed = false;
    for (k, v) in b.iter().rev() {
        if a.get(k).is_none_or(|x| x.0 != v.0) {
            remove_any(&at(stage, k));
            changed = true;
        }
    }
    for (k, v) in &a {
        if b.get(k) == Some(v) {
            continue;
        }
        changed = true;
        let (from, to) = (at(src, k), at(stage, k));
        if v.0 {
            fs::create_dir_all(&to)?;
        } else {
            if let Some((store, locks)) = without {
                // Locked since the listing: the next round takes it out.
                if locks.leaves(store, &from, false) {
                    continue;
                }
                locks.note(store, &from);
            }
            run.total.fetch_add(v.1, Relaxed);
            copy_file(&from, &to, run)?;
        }
    }
    if !changed && without.is_some() {
        // What the job says it copied is what is there, whatever was left out on the way.
        run.total.store(b.values().map(|v| v.1).sum(), Relaxed);
        run.files.store(b.values().filter(|v| !v.0).count() as u64, Relaxed);
    }
    Ok(changed)
}

fn plain(e: &io::Error, what: &str, name: &str) -> String {
    if e.to_string() == CANCELLED {
        return CANCELLED.into();
    }
    let why = match e.raw_os_error() {
        Some(28) => "the disk is full".to_string(),
        Some(5 | 110 | 112 | 113) => "the NAS stopped answering".to_string(),
        _ if e.kind() == io::ErrorKind::NotFound => "it isn't there any more".to_string(),
        _ => e.to_string(),
    };
    format!("Couldn't {what} {}: {why}. Nothing was changed.", quoted(name))
}

/// The pre-walk and free-space check every copy job shares: needs its size + [`MARGIN`] + what
/// other running jobs to the same disk still have to write.
fn count_and_check(run: &Run, src: &Path, dest_dir: &Path, name: &str, without: Without) -> Result<(), String> {
    let list = listing(src, without).map_err(|e| plain(&e, "copy", name))?;
    let total: u64 = list.values().filter(|v| !v.0).map(|v| v.1).sum();
    run.files.store(list.values().filter(|v| !v.0).count() as u64, Relaxed);
    room(run, dest_dir, total).map_err(|(free, _)| {
        let folder = dest_dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        format!("Not enough space in {} for {} ({} needed, {} free).", quoted(&folder), quoted(name), gb(total), gb(free))
    })
}

/// Notes what `run` is going to write (`total` bytes in `dest_dir`) and checks that there is room for
/// it. Err = what is free, and how much of that must stay free or is another job's.
fn room(run: &Run, dest_dir: &Path, total: u64) -> Result<(), (u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    run.total.store(total, Relaxed);
    let dev = fs::metadata(dest_dir).ok().map(|m| m.dev());
    *lock(&run.dev) = dev;
    let others: u64 =
        lock(&RUNS).values().filter(|r| !std::ptr::eq(r.as_ref(), run) && dev.is_some() && *lock(&r.dev) == dev).map(|r| r.left()).sum();
    #[cfg(test)]
    let free = lock(&run.knobs).free.or_else(|| free_bytes(dest_dir));
    #[cfg(not(test))]
    let free = free_bytes(dest_dir);
    let kept = MARGIN + others;
    free.filter(|free| *free < total + kept).map_or(Ok(()), |free| Err((free, kept)))
}

// ------------------------------------------------------------ Bin put-back (first user)

impl Job for RestoreCopy {
    fn prepare(&mut self, _: &Store, run: &Run) -> Result<(), String> {
        let dest = self.stage.parent().map(Path::to_path_buf).unwrap_or_default();
        let r = count_and_check(run, &self.src, &dest, &base_of(&self.target), None);
        self.sizes = (run.total.load(Relaxed), run.files.load(Relaxed));
        r
    }
    fn copy(&mut self, _: &Store, run: &Run) -> Result<(), String> {
        copy_run(&self.src, &self.stage, run, None)
            .and_then(|()| {
                if !self.is_dir && fs::symlink_metadata(&self.side).is_ok_and(|m| m.is_file()) {
                    copy_run(&self.side, &sidecar_of(&self.stage), run, None)
                } else {
                    Ok(())
                }
            })
            .map_err(|e| plain(&e, "put back", &base_of(&self.target)))
    }
    fn finish(&mut self, store: &Store) -> io::Result<Option<PathBuf>> {
        let aside = store.finish_restore_copy(self)?;
        self.close(store, "done", "");
        Ok(Some(aside))
    }
    fn abort(&mut self, store: &Store, why: &str, cancelled: bool) {
        eprintln!("bin: putting back {} failed: {why}", self.target);
        let mut bins = store.load_json(&store.bin_index_path());
        if let Some(entry) = bins.get_mut(&self.key) {
            store.undo_restoring(entry);
        }
        let _ = store.save_json(&store.bin_index_path(), &Value::Object(bins));
        self.close(store, if cancelled { "cancelled" } else { "failed" }, why);
    }
}

impl RestoreCopy {
    /// Closes its record in transfers.json, keeping what was counted.
    fn close(&self, store: &Store, result: &str, why: &str) {
        if let Some(mut rec) = store.load_transfers().remove(&self.id) {
            rec["bytes"] = json!(self.sizes.0);
            rec["files"] = json!(self.sizes.1);
            let _ = store.close(&self.id, rec, result, why);
        }
    }
}

// ------------------------------------------------------------ Move / Copy (second user)

/// A Move or Copy job; its record (in transfers.json) is the source of truth.
pub(crate) struct Transfer {
    id: String,
    copy: bool,
    name: String,
    src: PathBuf,
    stage: PathBuf,
    dest_dir: PathBuf,
    /// What a Copy leaves out. A Move takes everything.
    locks: Option<CopyLocks>,
    /// (bytes, files) counted, kept in the record when the job ends.
    sizes: (u64, u64),
    /// The text files in a Copy, by their place in it.
    texts: Vec<String>,
}

impl Transfer {
    /// Card 691, before it lands: every date stays what it is. A Move to another owner notes the region its text files
    /// have now; those in a Copy get the region of their sources, under the ids they will have.
    fn keep_dates(&self, store: &Store) -> io::Result<()> {
        let Some(mut rec) = store.load_transfers().remove(&self.id) else { return Ok(()) };
        let (src, index) = (s(&rec, "src").to_string(), store.load_index());
        if !self.copy {
            let crosses = store.spaces && space_of(&src) != space_of(s(&rec, "target"));
            return if crosses { crate::text_region::keep_inside(store, &index, &src) } else { Ok(()) };
        }
        // Without what was just taken out again (`take_out`).
        let there = |rel: &String| rel.is_empty() || fs::symlink_metadata(self.stage.join(rel)).is_ok();
        let texts: Vec<_> = self.texts.iter().filter(|rel| there(rel)).map(|rel| (random_hex(8), rel.clone())).collect();
        if texts.is_empty() {
            return Ok(());
        }
        crate::text_region::of_copy(store, &index, &src, &texts)?;
        rec["texts"] = json!(texts);
        store.save_transfer(&self.id, &rec).inspect_err(|_| crate::text_region::forget(store, texts.iter().map(|(id, _)| id.as_str())))
    }
    fn without<'a>(&'a self, store: &'a Store) -> Without<'a> {
        self.locks.as_ref().map(|l| (store, l))
    }
    fn keep_sizes(&self, store: &Store) {
        if let Some(mut rec) = store.load_transfers().remove(&self.id) {
            rec["bytes"] = json!(self.sizes.0);
            rec["files"] = json!(self.sizes.1);
            if let Some(n) = self.locks.as_ref().map(CopyLocks::own_left).filter(|n| *n > 0) {
                rec["locked_left"] = json!(n);
            }
            let _ = store.save_transfer(&self.id, &rec);
        }
    }
}

impl Job for Transfer {
    fn prepare(&mut self, store: &Store, run: &Run) -> Result<(), String> {
        let r = count_and_check(run, &self.src, &self.dest_dir, &self.name, self.without(store));
        self.sizes = (run.total.load(Relaxed), run.files.load(Relaxed));
        r
    }
    fn copy(&mut self, store: &Store, run: &Run) -> Result<(), String> {
        let without = self.without(store);
        let what = if self.copy { "copy" } else { "move" };
        let fail = |e: io::Error| plain(&e, what, &self.name);
        copy_run(&self.src, &self.stage, run, without).map_err(fail)?;
        if let Some((_, locks)) = without
            && locks.unsure()
            && fs::symlink_metadata(&self.stage).is_err()
        {
            // The one file it was about: asked once more.
            copy_run(&self.src, &self.stage, run, without).map_err(fail)?;
            if locks.unsure() {
                return Err(failed_reads::locked_unknown().to_string());
            }
        }
        let side = sidecar_of(&self.src);
        if fs::symlink_metadata(&self.src).is_ok_and(|m| m.is_file()) && fs::symlink_metadata(&side).is_ok_and(|m| m.is_file()) {
            copy_run(&side, &sidecar_of(&self.stage), run, without).map_err(fail)?;
        }
        // The final pass: what changed meanwhile is copied again, up to ROUNDS times.
        for round in 1..=ROUNDS + 1 {
            #[cfg(test)]
            tests::on_round(run, round);
            if !catch_up(&self.src, &self.stage, run, without).map_err(fail)? {
                self.sizes = (run.total.load(Relaxed), run.files.load(Relaxed));
                if self.copy {
                    self.texts = crate::text_region::texts_in(&self.stage, &self.name).map_err(fail)?;
                }
                return Ok(());
            }
            if round > ROUNDS {
                break;
            }
        }
        let verb = if self.copy { "copied" } else { "moved" };
        Err(format!("{} keeps changing, so it wasn't {verb}. Nothing was changed. Try again when nothing is using it.", quoted(&self.name)))
    }
    fn finish(&mut self, store: &Store) -> io::Result<Option<PathBuf>> {
        // Card 356: by the starter's rights now; copying may have taken hours.
        if let Some(Err(no)) = store.load_transfers().get(&self.id).map(|rec| store.may_land(rec)) {
            self.abort(store, &no.why, false);
            return Ok(None);
        }
        if let Some(locks) = &self.locks {
            let (bytes, files) = match locks.take_out(store, &self.stage) {
                Err(e) if failed_reads::is_not_saved(&e) => {
                    self.abort(store, &e.to_string(), false);
                    return Ok(None);
                }
                taken => taken?,
            };
            self.sizes = (self.sizes.0.saturating_sub(bytes), self.sizes.1.saturating_sub(files));
            if files > 0 && fs::symlink_metadata(&self.stage).is_err() {
                // The one file it was about.
                self.abort(store, &plain(&io::ErrorKind::NotFound.into(), "copy", &self.name), false);
                return Ok(None);
            }
        }
        self.keep_sizes(store);
        if let Err(e) = self.keep_dates(store) {
            self.abort(store, &e.to_string(), false);
            return Ok(None);
        }
        loop {
            match store.transfer_step(&self.id)? {
                Step::More => {}
                Step::Done(aside) => return Ok(aside),
            }
        }
    }
    fn abort(&mut self, store: &Store, why: &str, cancelled: bool) {
        self.keep_sizes(store);
        store.recover_transfer(&self.id, why, cancelled);
    }
}

pub(crate) enum Step {
    More,
    Done(Option<PathBuf>),
}

#[cfg(test)]
thread_local! {
    /// Tests: a transfer step stops after its file change, before it records the new state.
    pub(crate) static CRASH_BEFORE_SAVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Tests (card 275): the "swapped" step dies at point n ([`crash_at`]); 0 = never.
    pub(crate) static CRASH_AT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// The points inside a Move's "swapped" step a test can kill it at (card 275): 1 = the target's
/// stray ids cleared, 2 = the ids saved at the new place (in moved_prefix), 3 = Photos rows and
/// folder ids followed too, 4 = a file's Photos row followed, just before the source goes aside.
pub(crate) fn crash_at(_n: u8) -> io::Result<()> {
    #[cfg(test)]
    if CRASH_AT.with(std::cell::Cell::get) == _n {
        return Err(io::Error::other("killed (test)"));
    }
    Ok(())
}

fn crash_point() -> io::Result<()> {
    #[cfg(test)]
    if CRASH_BEFORE_SAVE.with(std::cell::Cell::get) {
        return Err(io::Error::other("killed (test)"));
    }
    Ok(())
}

fn s<'a>(rec: &'a Value, k: &str) -> &'a str {
    rec.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The text files of a Copy: (the id each gets, its place in the copy).
fn texts_of(rec: &Value) -> impl Iterator<Item = (&str, &str)> {
    rec["texts"].as_array().into_iter().flatten().filter_map(|t| Some((t[0].as_str()?, t[1].as_str()?)))
}

pub(super) fn inside(p: &str, top: &str) -> bool {
    !top.is_empty() && p.strip_prefix(top).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

impl Store {
    pub(super) fn transfers_path(&self) -> PathBuf {
        self.meta().join("transfers.json")
    }
    pub(crate) fn load_transfers(&self) -> Map<String, Value> {
        self.load_json(&self.transfers_path())
    }
    pub(crate) fn save_transfer(&self, id: &str, rec: &Value) -> io::Result<()> {
        let mut all = self.load_transfers();
        all.insert(id.to_string(), rec.clone());
        self.save_json(&self.transfers_path(), &Value::Object(all))
    }
    /// `who`'s account was removed: their finished jobs go (the list shows file names). One still
    /// going keeps its record, which says how to finish or undo it.
    pub(crate) fn forget_transfers(&self, who: &str) -> io::Result<()> {
        let mut all = self.try_load_json(&self.transfers_path())?;
        let before = all.len();
        all.retain(|_, r| s(r, "who") != who || s(r, "state") != "closed");
        if all.len() == before { Ok(()) } else { self.save_json(&self.transfers_path(), &Value::Object(all)) }
    }
    fn open_transfers(&self) -> impl Iterator<Item = Value> {
        self.load_transfers().into_values().filter(|r| s(r, "state") != "closed")
    }

    /// 409 if `path` can't change now: it (or something around or inside it) is being moved, or
    /// it is where a transfer is going. A copy's source may still be edited (the final pass
    /// catches it up), but not renamed, moved or deleted with its folder.
    pub(crate) fn not_busy(&self, path: &str) -> R<()> {
        for r in self.open_transfers() {
            let (src, target, claimed) = (s(&r, "src"), s(&r, "target"), s(&r, "claimed"));
            let hit = (s(&r, "kind") == "move" && (inside(path, src) || inside(src, path)))
                || inside(src, path)
                || inside(path, target)
                || inside(target, path)
                || inside(path, claimed);
            if hit {
                return Err(crate::place::busy(src));
            }
        }
        Ok(())
    }
    /// 409 if something can't be put into `folder` now (it is inside something being moved).
    pub(crate) fn not_busy_into(&self, folder: &str) -> R<()> {
        for r in self.open_transfers() {
            let src = s(&r, "src");
            if s(&r, "kind") == "move" && inside(folder, src) {
                return Err(crate::place::busy(src));
            }
        }
        Ok(())
    }
    /// Card 303 S3: an open transfer (move or copy) comes from or goes into `space`.
    pub(crate) fn transfers_touch(&self, space: &str) -> bool {
        self.open_transfers().any(|r| [s(&r, "src"), s(&r, "target")].iter().any(|p| space_of(p) == space))
    }
    /// Card 177 B2: every big move running now, as (what is moving, the folder it is going to).
    /// Drive lists carry these (main.rs `moving`), so the item shows greyed with "Moving to ...".
    pub fn moves_running(&self) -> Vec<(String, String)> {
        self.open_transfers().filter(|r| s(r, "kind") == "move").map(|r| (s(&r, "src").to_string(), parent_of(s(&r, "target")))).collect()
    }
    /// Card 177 B4: the folder `path` (a file or folder) is going to while it, or something above
    /// it, is being moved; `None` when it is not. The file's sharing reply carries this so an open
    /// editor can pause itself.
    pub fn moving_to(&self, path: &str) -> Option<String> {
        self.moves_running().into_iter().find(|(src, _)| inside(path, src)).map(|(_, to)| to)
    }
    /// The reason `path` is busy, if it is: the safe wording (no name, card 318).
    pub fn being_moved(&self, path: &str) -> Option<String> {
        self.not_busy(path).err().map(|b| b.msg)
    }

    /// Starts a Move/Copy job of `src` to `target` (a name already chosen; for a file, `claim` is
    /// the inode of the empty file reserving it). Under the store lock; answers at once.
    pub(crate) fn begin_transfer(&self, copy: bool, src: &str, target: &str, claim: Option<u64>, who: &str) -> R<Reply> {
        self.not_busy(src)?;
        let id = random_hex(6);
        let folder = parent_of(target);
        let stage = join(&folder, &format!(".starbase-moving-{id}"));
        let full = self.full(src);
        let is_dir = fs::symlink_metadata(&full)?.is_dir();
        let mut rec = json!({
            "kind": if copy { "copy" } else { "move" }, "src": src, "target": target, "stage": stage,
            "claimed": if claim.is_some() { target } else { "" }, "claim": claim,
            "who": who, "started": now() as i64, "state": "copying", "dir": is_dir,
        });
        self.note_account(&mut rec);
        self.save_transfer(&id, &rec)?;
        let job = Transfer {
            id: id.clone(),
            copy,
            name: base_of(src),
            src: full,
            stage: self.full(&stage),
            dest_dir: self.full(&folder),
            locks: copy.then(|| CopyLocks::new(src, who)),
            sizes: (0, 0),
            texts: Vec::new(),
        };
        start(self, &id, job);
        ok(json!({"path": target, "moving": true, "job": id}))
    }

    /// Whether the Move/Copy `rec` may land, by what its starter may do now (card 356).
    fn may_land(&self, rec: &Value) -> Result<(), crate::starter::No> {
        let dir = rec["dir"].as_bool() == Some(true);
        crate::starter::Starter::of(self, rec).may_land(s(rec, "kind") == "copy", dir, s(rec, "src"), s(rec, "target"))
    }

    /// Card 356: at start, why the waiting Move/Copy `rec` is not taken up again. None as long as
    /// that is not sure: a disk or a server folder may be there a little later than the server, and
    /// it is asked again before it lands.
    fn not_again(&self, rec: &Value) -> Option<String> {
        let (src, folder) = (s(rec, "src"), parent_of(s(rec, "target")));
        let there = |p: &str| !crate::mounts::private_path(p) && matches!(probe(self.lstat(p)), Probe::Present(_));
        if !there(src) || !there(&folder) {
            return None;
        }
        self.may_land(rec).err().filter(|no| no.sure).map(|no| no.why)
    }

    /// One finishing step of a Move/Copy (under the store lock), recorded before it is done.
    pub(crate) fn transfer_step(&self, id: &str) -> io::Result<Step> {
        // Card 277: a name this step claims is recorded in the job ("claimed") by its end.
        let _claims = super::claims::Scope::enter();
        use std::os::unix::fs::MetadataExt;
        let mut rec = self.load_transfers().remove(id).ok_or_else(|| io::Error::other("no such transfer"))?;
        let (copy, src, stage) = (s(&rec, "kind") == "copy", self.full(s(&rec, "src")), self.full(s(&rec, "stage")));
        match s(&rec, "state") {
            "copying" => {
                // The name reserved at the start, if still ours; else a free one now.
                let target = s(&rec, "target").to_string();
                let folder = parent_of(&target);
                let dst = self.full(&target);
                let ours = if rec["dir"].as_bool() == Some(true) {
                    fs::symlink_metadata(&dst).is_err()
                } else {
                    fs::symlink_metadata(&dst).is_ok_and(|m| m.is_file() && m.len() == 0 && Some(m.ino()) == rec["claim"].as_u64())
                };
                let mut left = None;
                if !ours {
                    let no_name = |_| io::Error::other("no free name");
                    let name = if rec["dir"].as_bool() == Some(true) {
                        self.free_folder_name(&folder, &base_of(&target)).map_err(no_name)?
                    } else {
                        let (stem, ext) = split_existing(&base_of(&target));
                        let n = self.reserve_name(&folder, &stem, &ext, None).map_err(no_name)?;
                        rec["claim"] = json!(fs::symlink_metadata(self.full(&join(&folder, &n)))?.ino());
                        rec["claimed"] = json!(join(&folder, &n));
                        // Card 535: a new place, claimed just now: none of an earlier file's ids.
                        let mut index = self.load_index();
                        left = self.forget_left(&mut index, &join(&folder, &n))?.map(|before| (before, index));
                        n
                    };
                    rec["target"] = json!(join(&folder, &name));
                }
                rec["state"] = json!("finishing");
                if let Err(e) = self.save_transfer(id, &rec) {
                    if let Some((before, mut index)) = left {
                        self.give_back(before, &mut index, s(&rec, "target"))?;
                    }
                    return Err(e);
                }
                Ok(Step::More)
            }
            "finishing" => {
                let target = s(&rec, "target").to_string();
                let dst = self.full(&target);
                let mut index = self.load_index();
                // Card 535: a folder has none of the access of an earlier one at that place.
                let left = match (rec["dir"].as_bool(), probe(self.lstat(&target))) {
                    (Some(true), Probe::Absent) => self.forget_left(&mut index, &target)?,
                    (Some(true), Probe::Unknown(e)) => return Err(e),
                    _ => None,
                };
                #[cfg(test)]
                super::tests::meanwhile();
                if let Err(e) = fs::rename(&stage, &dst) {
                    if let Some(before) = left
                        && !free_place::went(self.lstat(s(&rec, "stage")), self.lstat(&target))
                    {
                        self.give_back(before, &mut index, &target)?;
                    }
                    return Err(e);
                }
                let staged_side = sidecar_of(&stage);
                if fs::symlink_metadata(&staged_side).is_ok_and(|m| m.is_file()) {
                    let to = sidecar_of(&dst);
                    if fs::symlink_metadata(&to).is_err() { fs::rename(&staged_side, &to)? } else { fs::remove_file(&staged_side)? }
                }
                crash_point()?;
                self.forward(id, rec)
            }
            "swapped" => {
                let target = s(&rec, "target").to_string();
                if copy {
                    // The copy is a new file: its own new id (folders get theirs when listed).
                    let mut index = self.load_index();
                    let texts: Index = texts_of(&rec).map(|(id, rel)| (id.to_string(), crate::text_region::under(&target, rel))).collect();
                    if !texts.is_empty() {
                        // Ids a scan gave them since give way: how their dates are read is noted under these.
                        let places: BTreeSet<&String> = texts.values().collect();
                        index.retain(|_, p| !places.contains(p));
                        index.extend(texts);
                        self.save_index(&index)?;
                    } else if rec["dir"].as_bool() != Some(true) && !index.iter().any(|(id, p)| *p == target && !self.held('f', id)) {
                        index.insert(random_hex(8), target);
                        self.save_index(&index)?;
                    }
                    return self.close(id, rec, "done", "");
                }
                // Ids follow (moved_prefix is idempotent), then the source goes aside.
                let old = s(&rec, "src").to_string();
                let mut index = self.load_index();
                if src.symlink_metadata().is_ok() {
                    // Ids a scan gave the half-made target give way to the ones arriving. Only
                    // while the ids are still at `old`: on a redo after a crash (card 275) they
                    // may already have followed to `target`, and clearing it then dropped them
                    // (shares and links lost, People lost the picture). Each map is saved whole,
                    // so each one has moved or not.
                    if index.values().any(|p| inside(p, &old)) {
                        index.retain(|_, p| !inside(p, &target));
                    }
                    let mut folders = self.load_folders();
                    if folders.values().any(|p| inside(p, &old)) {
                        folders.retain(|_, p| !inside(p, &target));
                        self.save_folders(&folders)?;
                    }
                    crash_at(1)?;
                    self.moved_prefix(&mut index, &old, &target)?;
                    // A file's Photos row follows too (card 275; a folder's rows followed in
                    // moved_prefix), still under the store lock: it keeps its faces and People
                    // names, and a row a scan made for the claim gives way. Before the aside
                    // rename, so a crash redoes it (idempotent).
                    if rec["dir"].as_bool() != Some(true) {
                        crate::photolink::file_moved(self, &old, &target);
                    }
                    // Card 303 S2 (I2, M1): landed, so sharing ends now if it crossed into or out
                    // of a drive (a cancelled or failed transfer never gets here and keeps it).
                    // Idempotent on a redo after a crash.
                    crate::sharing::after_move_landed(self, &old, &target)?;
                    crate::spaces::away_moved(self, &old, &target)?;
                    crash_at(4)?;
                    let aside = self.full(s(&rec, "aside"));
                    let side = sidecar_of(&src);
                    let carry_side = fs::symlink_metadata(&side).is_ok_and(|m| m.is_file());
                    fs::rename(&src, &aside)?;
                    if carry_side {
                        let _ = fs::rename(&side, sidecar_of(&aside));
                    }
                }
                crash_point()?;
                rec["state"] = json!("aside");
                self.save_transfer(id, &rec)?;
                Ok(Step::More)
            }
            "aside" => {
                let aside = s(&rec, "aside").to_string();
                let moved =
                    (s(&rec, "kind") == "move").then(|| (s(&rec, "who").to_string(), s(&rec, "src").to_string(), s(&rec, "target").to_string()));
                self.close(id, rec, "done", "")?;
                // Card 303 slice 7b-B: a Move across disks is in or out of a drive once it closed.
                if let Some((who, from, to)) = moved {
                    crate::drive_activity::note_moves(self, &who, &[(from, to)]);
                }
                Ok(Step::Done((!aside.is_empty()).then(|| self.full(&aside))))
            }
            _ => Ok(Step::Done(None)),
        }
    }

    /// After the rename: recorded as `swapped` (with the aside name for a Move).
    fn forward(&self, id: &str, mut rec: Value) -> io::Result<Step> {
        if s(&rec, "kind") == "move" && s(&rec, "aside").is_empty() {
            rec["aside"] = json!(join(&parent_of(s(&rec, "src")), &format!(".purging-{}-{}", BOOT.as_str(), random_hex(6))));
        }
        rec["state"] = json!("swapped");
        self.save_transfer(id, &rec)?;
        Ok(Step::More)
    }

    fn close(&self, id: &str, mut rec: Value, result: &str, message: &str) -> io::Result<Step> {
        if let Some(rec) = rec.as_object_mut() {
            rec.remove("texts");
        }
        rec["state"] = json!("closed");
        rec["result"] = json!(result);
        rec["message"] = json!(message);
        rec["ended"] = json!(now() as i64);
        self.save_transfer(id, &rec)?;
        Ok(Step::Done(None))
    }

    /// Finishes or rolls back one interrupted (or failed) Move/Copy by its recorded state.
    pub(crate) fn recover_transfer(&self, id: &str, why: &str, cancelled: bool) {
        use std::os::unix::fs::MetadataExt;
        let Some(rec) = self.load_transfers().remove(id) else { return };
        let stage = self.full(s(&rec, "stage"));
        let roll_back = match s(&rec, "state") {
            "copying" => true,
            "finishing" => stage.symlink_metadata().is_ok() || self.full(s(&rec, "target")).symlink_metadata().is_err(),
            _ => false,
        };
        if roll_back {
            remove_any(&sidecar_of(&stage));
            remove_any(&stage);
            crate::text_region::forget(self, texts_of(&rec).map(|(id, _)| id));
            let claimed = self.full(s(&rec, "claimed"));
            if !s(&rec, "claimed").is_empty()
                && fs::symlink_metadata(&claimed).is_ok_and(|m| m.is_file() && m.len() == 0 && Some(m.ino()) == rec["claim"].as_u64())
            {
                let _ = fs::remove_file(&claimed);
            }
            let _ = self.close(id, rec, if cancelled { "cancelled" } else { "failed" }, why);
            return;
        }
        if s(&rec, "state") == "finishing" {
            let _ = self.forward(id, rec);
        }
        // Forward: the remaining steps are idempotent.
        for _ in 0..8 {
            match self.transfer_step(id) {
                Ok(Step::More) => {}
                Ok(Step::Done(aside)) => {
                    if let Some(a) = aside {
                        remove_any(&a);
                        remove_any(&sidecar_of(&a));
                    }
                    return;
                }
                Err(e) => {
                    eprintln!("transfer {id}: recovery stopped: {e}");
                    return;
                }
            }
        }
    }

    /// At start (under the store lock, before any request): every Move/Copy a restart cut off is
    /// finished or rolled back by its state; old closed records are dropped.
    pub fn recover_transfers(&self) {
        let all = self.load_transfers();
        let running = lock(&RUNS);
        let mut again = vec![];
        for (id, rec) in &all {
            let stage = self.full(s(rec, "stage"));
            let never_started = matches!(s(rec, "kind"), "move" | "copy")
                && s(rec, "state") == "copying"
                && rec.get("ran").is_none()
                && stage.symlink_metadata().is_err()
                && sidecar_of(&stage).symlink_metadata().is_err();
            if never_started && !running.contains_key(id) {
                // Still waiting for its turn when the server stopped: nothing was copied, so it
                // simply goes back in the queue (card 177 B3), in the order it was asked for.
                again.push((rec["started"].as_i64().unwrap_or(0), id.clone(), rec.clone()));
            } else if s(rec, "state") != "closed" && !running.contains_key(id) {
                let why = format!(
                    "The server restarted, so {} wasn't {}. Nothing was changed.",
                    quoted(&base_of(s(rec, "src"))),
                    if s(rec, "kind") == "copy" { "copied" } else { "moved" }
                );
                if s(rec, "kind") == "putback" {
                    // The Bin tidies its own half at its next call (undo_restoring).
                    let why = format!("The server restarted, so {} wasn't put back. It is still in the Bin.", quoted(&base_of(s(rec, "src"))));
                    let _ = self.close(id, rec.clone(), "failed", &why);
                } else {
                    self.recover_transfer(id, &why, false);
                }
            } else if s(rec, "state") == "closed" {
                // A deletion cut off after the record closed.
                let aside = s(rec, "aside");
                if !aside.is_empty() && s(rec, "result") == "done" {
                    remove_any(&self.full(aside));
                }
            }
        }
        drop(running);
        again.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        for (_, id, rec) in again {
            if let Some(why) = self.not_again(&rec) {
                self.recover_transfer(&id, &why, false);
                continue;
            }
            let target = s(&rec, "target");
            let job = Transfer {
                id: id.clone(),
                copy: s(&rec, "kind") == "copy",
                name: base_of(s(&rec, "src")),
                src: self.full(s(&rec, "src")),
                stage: self.full(s(&rec, "stage")),
                dest_dir: self.full(&parent_of(target)),
                locks: (s(&rec, "kind") == "copy").then(|| CopyLocks::new(s(&rec, "src"), s(&rec, "who"))),
                sizes: (0, 0),
                texts: Vec::new(),
            };
            start(self, &id, job);
        }
        let cutoff = now() as i64 - KEEP_CLOSED;
        let mut all = self.load_transfers();
        let before = all.len();
        all.retain(|_, r| s(r, "state") != "closed" || r["ended"].as_i64().unwrap_or(0) > cutoff);
        if all.len() != before {
            let _ = self.save_json(&self.transfers_path(), &Value::Object(all));
        }
    }

    fn transfer_status(&self, id: &str, rec: &Value) -> Value {
        let run = lock(&RUNS).get(id).cloned();
        let state = if s(rec, "state") == "closed" && run.is_none() {
            s(rec, "result").to_string()
        } else {
            // Closed but its thread still deleting what was set aside: not done yet.
            run.as_ref().map_or("finishing", |r| r.phase()).to_string()
        };
        let kept = |k: &str| rec.get(k).and_then(Value::as_u64).unwrap_or(0);
        let n = |f: fn(&Run) -> &AtomicU64, k: &str| run.as_ref().map_or(kept(k), |r| f(r).load(Relaxed));
        let mut v = json!({
            "job": id, "kind": rec["kind"], "name": base_of(s(rec, "src")), "from": parent_of(s(rec, "src")),
            "path": rec["target"], "to": parent_of(s(rec, "target")), "state": state,
            "bytes": n(|r| &r.total, "bytes"), "done": n(|r| &r.done, "bytes").min(n(|r| &r.total, "bytes")), "files": n(|r| &r.files, "files"),
            "message": rec.get("message").cloned().unwrap_or(json!("")), "started": rec["started"],
            "slot_from": n(|r| &r.slot_from, "slot_from"), "slot_to": n(|r| &r.slot_to, "slot_to"),
        });
        // How many of the person's own locked pictures a Copy left out.
        if let Some(left) = rec.get("locked_left") {
            v["locked_left"] = left.clone();
        }
        v
    }

    /// [`Self::transfer_status`] for the person whose job it is: when either end now lies in a
    /// shared drive they are not in (taken out since), neither the item nor the reason is named.
    fn transfer_shown(&self, view: &crate::driveview::DriveView, id: &str, rec: &Value) -> Value {
        let mut v = self.transfer_status(id, rec);
        let (src, target) = (s(rec, "src"), s(rec, "target"));
        if view.hides(src) || view.hides(target) {
            v["name"] = json!(crate::driveview::UNSEEN);
            if v["message"] != json!("") {
                v["message"] = json!(crate::driveview::UNSEEN_WHY);
            }
            for (k, real) in [("from", src), ("path", target), ("to", target)] {
                if view.hides(real) {
                    v[k] = json!("");
                }
            }
        }
        v
    }

    /// GET transfers (the caller's jobs), GET transfers/<id>, POST transfers/<id>/cancel.
    /// `by.who` comes from the sign-in ([`Caller`]).
    pub(crate) fn route_transfers(&self, method: &str, p: &[String], by: &Caller) -> R<Reply> {
        let who = by.who.as_str();
        let all = self.load_transfers();
        let mine = |r: &Value| s(r, "who") == who;
        let view = crate::driveview::DriveView::of(self, who);
        match (&p[1..], method) {
            ([], "GET") => ok(Value::Array(all.iter().filter(|(_, r)| mine(r)).map(|(id, r)| self.transfer_shown(&view, id, r)).collect())),
            ([id], "GET") => {
                let r = all.get(id.as_str()).filter(|r| mine(r)).ok_or_else(|| Bad::new(404, "no such job"))?;
                ok(self.transfer_shown(&view, id, r))
            }
            ([id, c], "POST") if c == "cancel" => {
                let r = all.get(id.as_str()).filter(|r| mine(r)).ok_or_else(|| Bad::new(404, "no such job"))?;
                let run = lock(&RUNS).get(id.as_str()).cloned();
                match run {
                    Some(run) if s(r, "state") == "copying" && run.phase() != "finishing" => {
                        run.cancel.store(true, Relaxed);
                        ok(json!({"ok": true}))
                    }
                    _ => Err(Bad::new(409, "It has already finished.")),
                }
            }
            _ => Err(Bad::new(404, "not found")),
        }
    }
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
pub(super) mod tests;

//! Photos (job 1 of the Photos plan): an index of the pictures in the folders Photos is turned on
//! for, and thumbnails of them, made in the background at low priority. The HTTP side is in
//! [`routes`]; the API is described in docs/photos-api.md.
//!
//! - **Opt-in per folder**: nothing is indexed until someone who may edit a folder turns on
//!   "View as photos" for it (`POST /api/photos/enable`); it then covers that folder and every
//!   folder inside it. The folder's owner can turn it off, which forgets its pictures and deletes
//!   their thumbnails.
//! - **Index** ([`index`]): SQLite, in the cache folder ([`Config::from_env`]), never inside
//!   anyone's folder: path, size, modified time, content hash, type, EXIF date, orientation,
//!   camera, place, width and height. A damaged index is moved aside and started again.
//! - **Thumbnails** ([`decode`]): 256 and 1024 pixels on the longest side, kept by content hash,
//!   so a renamed, moved or copied picture is never decoded again; at most
//!   STARBASE_PHOTOS_CACHE_MB, the least recently shown going first. Made by a few worker threads
//!   (STARBASE_PHOTOS_WORKERS, default 2) at low CPU and idle I/O priority. The server streams a
//!   picture once to hash it (never holding it whole), then hands the opened file to a child
//!   process that decodes it within limits of its own; workers × the child's memory limit is kept
//!   within half of the server's memory limit (its cgroup's memory.max).
//! - **Finding changes**: one scanner thread does every scan, from one queue. On a local disk
//!   inotify (not following symbolic links) watches the folders Photos is on for; on a network
//!   file system (a NAS share, where other computers' changes never reach inotify) there is no
//!   watcher, only rescans: a stat-only rescan every STARBASE_PHOTOS_RESCAN seconds (default 10
//!   minutes on a network file system, an hour on a local disk), and opening a folder in Photos
//!   rescans that folder. No scan holds the index's lock for more than one batch of 500 files,
//!   and no request waits for a picture to be decoded beyond a short wait for the one thumbnail
//!   it asked for.
//!
//! Symbolic links are never followed (as everywhere in the store), and hidden files and
//! folders (`.starsheets`, `.bin`) are skipped.

#[cfg(test)]
pub(crate) mod access_people_tests;
pub(crate) mod album_handover;
pub mod albums;
pub mod best_copy;
#[cfg(test)]
mod best_copy_taken_tests;
#[cfg(test)]
mod best_copy_tests;
mod choices;
pub mod copy_marks;
#[cfg(test)]
mod copy_marks_tests;
pub mod crs;
mod date_facts;
pub mod decisions;
pub mod decisions_apply;
pub mod decisions_ix;
#[cfg(test)]
mod decisions_ix_tests;
pub mod decisions_move;
pub mod decisions_sync;
#[cfg(test)]
mod decisions_tests;
pub mod decode;
pub mod describe;
#[cfg(test)]
mod describe_tests;
pub mod dups_keep;
mod dups_page;
pub mod edits;
mod events;
mod everything;
pub mod export;
mod face_sums;
pub mod faces;
#[cfg(test)]
mod faces_regroup_tests;
#[cfg(test)]
mod faces_tests;
mod file_facts;
pub mod forget;
mod have;
pub mod index;
pub mod index_copy;
mod index_start;
pub mod info;
pub mod jxl;
pub mod keep_merge;
pub mod library;
#[cfg(test)]
mod lock_guard_tests;
pub mod locked;
pub mod lookalike;
pub mod lookalike_ai;
#[cfg(test)]
mod lookalike_ai_tests;
pub mod lookalike_cache;
pub mod lookalike_keep;
pub mod lookalike_route;
#[cfg(test)]
mod lookalike_tests;
pub mod mapdraw;
pub mod mapfile;
pub mod mapget;
pub mod mappiece;
pub mod maproute;
pub mod ml;
pub mod model;
mod others;
mod owed;
#[cfg(test)]
mod owed_compare_tests;
#[cfg(test)]
mod owed_gain_tests;
pub mod people;
mod people_copies;
mod people_merge;
mod people_page;
pub(super) mod people_record;
pub mod progress;
pub mod raw;
mod real_taken;
#[cfg(test)]
mod regroup_reference;
#[cfg(test)]
mod regroup_same_tests;
pub mod removed;
pub mod routes;
pub(super) mod same_faces;
mod scan_now;
pub mod shared_albums;
mod shared_all;
mod shared_page;
mod side_facts;
pub mod sidecar;
pub mod sidecar_meta;
pub mod tag_worker;
#[cfg(test)]
mod tag_worker_tests;
pub mod tags;
pub mod tags_api;
#[cfg(test)]
mod tags_tests;
pub mod tilehash;
pub mod tiles;
pub mod video;
mod vis_cache;
mod visible;

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Seek};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::store::Store;
use index::{Index, State};

/// The biggest picture file read (bigger ones are listed, marked failed).
pub const MAX_FILE: u64 = 200 * 1024 * 1024;
/// Index changes made under one hold of its lock.
const BATCH: usize = 500;
/// Longest store-lock hold (µs) while a scan applied one batch of index changes, since start (card 275/273).
pub(crate) static LONGEST_SCAN_HOLD_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The server's own program, when pictures are to be read in child processes (set by main).
static WORKER_EXE: OnceLock<PathBuf> = OnceLock::new();

/// Read pictures in child processes of `exe` (`exe photo-worker`) from now on.
pub fn use_child_processes(exe: PathBuf) {
    let _ = WORKER_EXE.set(exe);
}

/// What a file is, by its name: its media type and whether thumbnails can be made of it.
pub fn media_of(name: &str) -> Option<(&'static str, bool)> {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
    Some(match ext.as_str() {
        "jpg" | "jpeg" | "jfif" | "jpe" => ("image/jpeg", true),
        "png" => ("image/png", true),
        "webp" => ("image/webp", true),
        "gif" => ("image/gif", true),
        "bmp" => ("image/bmp", true),
        "ico" => ("image/x-icon", true),
        "tif" | "tiff" => ("image/tiff", true),
        // Camera RAW: thumbnails from the embedded JPEG preview (raw.rs). CR3 (not TIFF), HEIC (needs libheif),
        // AVIF (decoding needs the native dav1d library): listed, no thumbnails yet.
        "heic" | "heif" => ("image/heic", false),
        "avif" => ("image/avif", false),
        "dng" | "cr2" | "nef" | "arw" | "orf" | "rw2" | "raf" | "pef" | "srw" => ("image/x-raw", true),
        "cr3" => ("image/x-raw", false),
        // Videos use on-demand posters and are played from the Drive's Range-aware raw route.
        "mp4" | "m4v" => ("video/mp4", false),
        "mov" => ("video/quicktime", false),
        "webm" => ("video/webm", false),
        "mkv" => ("video/x-matroska", false),
        "ogv" => ("video/ogg", false),
        "avi" => ("video/x-msvideo", false),
        "wmv" => ("video/x-ms-wmv", false),
        "mpg" | "mpeg" => ("video/mpeg", false),
        "m2ts" | "mts" => ("video/mp2t", false),
        "3gp" => ("video/3gpp", false),
        "flv" => ("video/x-flv", false),
        _ => return None,
    })
}

/// Settings (environment).
#[derive(Clone, Debug)]
pub struct Config {
    /// Thumbnail threads (each with one child process at a time).
    pub workers: usize,
    /// Each child's address-space limit, bytes.
    pub child_memory: u64,
    /// Seconds between rescans; None = by file system (network: 600, local: 3600).
    pub rescan: Option<u64>,
    /// Where the index and thumbnails go (STARBASE_PHOTOS_CACHE); None = chosen by [`pick_cache`].
    pub cache: Option<PathBuf>,
    /// The most the thumbnails may take, bytes.
    pub cache_cap: u64,
    /// Watch with inotify (local disks only).
    pub watch: bool,
}

/// The server's memory limit (its cgroup's, v2 or v1), if it has one.
fn memory_limit() -> Option<u64> {
    let read = |p: &str| std::fs::read_to_string(p).ok().and_then(|s| s.trim().parse::<u64>().ok());
    read("/sys/fs/cgroup/memory.max").or_else(|| read("/sys/fs/cgroup/memory/memory.limit_in_bytes")).filter(|&l| l < 1 << 60)
}

/// Workers and child memory that fit in half of `limit`: the child's memory goes down first
/// (to its minimum), then the number of workers (to one).
pub fn fit_memory(workers: usize, child: u64, limit: Option<u64>) -> (usize, u64) {
    let Some(limit) = limit else { return (workers, child) };
    let budget = limit / 2;
    let workers = workers.max(1);
    if workers as u64 * child <= budget {
        return (workers, child);
    }
    let child = (budget / workers as u64).max(decode::MIN_CHILD_MEMORY).min(child);
    let workers = ((budget / child) as usize).clamp(1, workers);
    (workers, child)
}

/// Whether `path` is its own mount (a volume mounted there), not just a folder.
fn is_mount(path: &Path) -> bool {
    let (Ok(a), Ok(b)) = (std::fs::metadata(path), std::fs::metadata(path.parent().unwrap_or(Path::new("/")))) else { return false };
    a.is_dir() && a.dev() != b.dev()
}

impl Config {
    pub fn from_env() -> Config {
        let get = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let num = |k: &str| get(k).and_then(|v| v.trim().parse::<u64>().ok());
        let cache = get("STARBASE_PHOTOS_CACHE").map(PathBuf::from);
        let (workers, child_memory) = fit_memory(
            num("STARBASE_PHOTOS_WORKERS").unwrap_or(2).clamp(1, 32) as usize,
            num("STARBASE_PHOTOS_CHILD_MB").map_or(decode::CHILD_MEMORY, |m| m * 1024 * 1024).max(decode::MIN_CHILD_MEMORY),
            memory_limit(),
        );
        Config {
            workers,
            child_memory,
            rescan: num("STARBASE_PHOTOS_RESCAN").map(|s| s.max(30)),
            cache,
            cache_cap: num("STARBASE_PHOTOS_CACHE_MB").unwrap_or(20 * 1024).max(64) * 1024 * 1024,
            watch: true,
        }
    }
}

/// FNV-1a: a short, stable name for a store's path.
fn short_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Where the index and thumbnails go, and why (in plain words, for the log). SQLite's locking
/// does not work on network shares (CIFS/SMB, NFS...), so: the setting, else a volume at /cache,
/// else (store on a network share) a local per-user folder, else inside the store.
pub fn pick_cache(
    setting: Option<PathBuf>,
    cache_mounted: bool,
    store_root: &Path,
    store_meta: &Path,
    is_network: impl Fn(&Path) -> bool,
    xdg_cache: Option<PathBuf>,
    home: Option<PathBuf>,
) -> (PathBuf, String) {
    if let Some(p) = setting {
        return (p, "set by STARBASE_PHOTOS_CACHE".into());
    }
    if cache_mounted {
        return (PathBuf::from("/cache/photos"), "a volume is mounted at /cache".into());
    }
    if is_network(store_root) {
        let base = xdg_cache
            .filter(|p| p.is_absolute())
            .or_else(|| home.filter(|p| p.is_absolute()).map(|h| h.join(".cache")))
            .unwrap_or_else(|| PathBuf::from("/var/cache"));
        let dir = base.join("starbase").join("photos").join(short_hash(&store_root.to_string_lossy()));
        return (dir, "the storage folder is on a network share, where the index cannot work, so a local folder is used".into());
    }
    (store_meta.join("photos-cache"), "the storage folder is on a local disk".into())
}

const NEEDS_LOCAL: &str = "Photos needs a local disk for its index; the store is on a network share. Set STARBASE_PHOTOS_CACHE or mount /cache.";
const NOT_SET_UP_MSG: &str = "Photos isn't set up on this server yet \u{2014} ask the person who runs it.";
/// Set while Photos can't start because its index is from a newer Starbase.
static INDEX_NEWER: AtomicBool = AtomicBool::new(false);
/// What to tell people when Photos isn't running.
pub(crate) fn not_set_up() -> &'static str {
    if INDEX_NEWER.load(Ordering::Relaxed) { index::NEWER_INDEX } else { NOT_SET_UP_MSG }
}
/// Photos' cache folder per store that could not be made or written (card 508): what the owner is
/// told. Cleared when Photos starts.
static CACHE_FAULT: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Default::default);
fn cache_fault(root: &Path, set: Option<String>) {
    let mut m = CACHE_FAULT.lock().unwrap_or_else(|e| e.into_inner());
    match set {
        Some(s) => m.insert(root.to_path_buf(), s),
        None => m.remove(root),
    };
}
/// Stores whose list of pictures isn't there yet (card 702, index_start.rs): a large one is being
/// got ready, or none of its copies could be used (tried again when the server starts).
#[derive(Clone, Copy, PartialEq)]
enum ListWait {
    Busy,
    Failed,
}
static LIST_WAIT: LazyLock<Mutex<HashMap<PathBuf, ListWait>>> = LazyLock::new(Default::default);
fn list_wait(root: &Path, set: Option<ListWait>) {
    let mut m = LIST_WAIT.lock().unwrap_or_else(|e| e.into_inner());
    match set {
        Some(w) => m.insert(root.to_path_buf(), w),
        None => m.remove(root),
    };
}
/// What everybody is told while a large list is being got ready.
pub(crate) fn getting_ready(store: &Store) -> Option<&'static str> {
    let busy = LIST_WAIT.lock().unwrap_or_else(|e| e.into_inner()).get(&store.root) == Some(&ListWait::Busy);
    busy.then_some("Photos is getting its list of pictures ready. This can take some minutes; your photos are safe.")
}
/// The owner's words when the cache folder can't be written: where, and what to do. `at`: what in it
/// was refused, or couldn't be made. `connect`: where a folder of the machine is connected for it.
fn cache_fault_words(cache: &Path, connect: &Path, at: &Path, e: &std::io::Error) -> String {
    // What there is of it: that is what has an owner. Above the cache folder it is the machine's, or
    // has everyone's files: never to be given away.
    let Some(at) = at.ancestors().find(|a| a.exists()).filter(|a| a.starts_with(cache) || a.starts_with(connect)) else {
        return format!(
            "Photos can't write its cache folder {}: it isn't there and can't be made ({e}).{}",
            cache.display(),
            crate::chown::connect(connect, cache)
        );
    };
    let whole = if cache.starts_with(at) { at } else { cache };
    let what = if at != cache && at.starts_with(cache) {
        format!("{} in its cache folder", at.display())
    } else {
        format!("its cache folder {}", cache.display())
    };
    format!("Photos can't write {what} ({e}).{}", crate::chown::mend(at, whole, e))
}
/// What of an existing cache folder may not be used: it was made as another user, or its rights are
/// closed. The previews come last: without new ones Photos still works.
fn cache_shut(cache: &Path) -> Option<(PathBuf, std::io::Error)> {
    let dir = libc::W_OK | libc::X_OK;
    [(cache.to_path_buf(), dir), (cache.join("index.sqlite"), libc::R_OK | libc::W_OK), (cache.join("thumbs"), dir)]
        .into_iter()
        .find_map(|(at, how)| crate::start_check::may(&at, how).err().map(|e| (at, e)))
}
/// The same when no folder was connected for it and the files are on a network share.
fn no_cache_words(cache: &Path, e: &std::io::Error, (user, group): (u32, u32)) -> String {
    format!(
        "Photos has no place for its list of pictures. Your files are on a network share or a folder of that kind (such as Unraid's /mnt/user), where that list can't be kept, and {} can't be made ({e}). Connect a folder on a disk of the machine itself: add -v /your/folder:/cache to your Docker command (Compose: a line under volumes, Unraid: a Path) and make the container again. The folder must belong to the user Starbase runs as, {user}:{group}.",
        cache.display()
    )
}
/// Whether the person is the owner: with accounts off, the one person is.
pub(crate) fn is_owner(accounts_on: bool, me: Option<&crate::auth::User>) -> bool {
    !accounts_on || me.is_some_and(|u| u.owner)
}
/// What a person is told when Photos isn't running: the owner (everyone, when accounts are off)
/// hears a cache folder that can't be written and who must own it; everyone else the short sentence.
/// Applied to every Photos route's answer in one place: `routes::route`.
pub(crate) fn not_set_up_told(store: &Store, owner: bool) -> String {
    let fault = owner.then(|| CACHE_FAULT.lock().unwrap_or_else(|e| e.into_inner()).get(&store.root).cloned()).flatten();
    fault.unwrap_or_else(|| not_set_up().to_string())
}
/// The owner-only status page's words: the cache folder fault when there is one, else the usual.
pub(crate) fn admin_unavailable_for(store: &Store) -> String {
    if let Some(s) = getting_ready(store) {
        return s.into();
    }
    let fault = CACHE_FAULT.lock().unwrap_or_else(|e| e.into_inner()).get(&store.root).cloned();
    fault.unwrap_or_else(|| admin_unavailable_message().to_string())
}
pub(crate) fn admin_unavailable_message() -> &'static str {
    if INDEX_NEWER.load(Ordering::Relaxed) { index::NEWER_INDEX } else { NEEDS_LOCAL }
}

/// File systems where other computers change files without inotify hearing of it.
fn on_network(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: statfs fills the struct we give it; the path is a valid C string.
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
        return false;
    }
    // CIFS, SMB2, SMB, NFS, FUSE (sshfs, rclone…), Ceph, AFS, 9p.
    const NET: [i64; 8] = [0xFF534D42u32 as i64, 0xFE534D42u32 as i64, 0x517B, 0x6969, 0x65735546, 0x00C36400, 0x5346414F, 0x01021997];
    NET.contains(&(s.f_type as i64))
}

/// Lower this thread's CPU priority (nice 10).
fn nice_thread() {
    // SAFETY: a system call that only changes this thread's own priority.
    unsafe {
        let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, 10);
    }
}

/// This thread at low CPU priority and idle I/O priority (Linux: both are per thread).
fn low_priority() {
    nice_thread();
    // SAFETY: a system call that only changes this thread's own IO priority.
    unsafe {
        // ioprio_set(IOPRIO_WHO_PROCESS, this thread (0), IOPRIO_CLASS_IDLE << 13)
        libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
    }
}

fn mtime_ns(m: &std::fs::Metadata) -> i64 {
    m.mtime().saturating_mul(1_000_000_000).saturating_add(m.mtime_nsec())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Whether `path` is `folder` or inside it ("" holds everything).
fn inside(path: &str, folder: &str) -> bool {
    folder.is_empty() || path == folder || path.starts_with(&format!("{folder}/"))
}

#[derive(Default)]
struct Queue {
    /// Waiting pictures with the sequence number of the request that queued them. A hurried
    /// picture is pushed to the front again under a new number; its older entry stays in place
    /// as a dead one (skipped when reached), so a hurry never rescans the whole queue (card 341).
    order: VecDeque<(u64, String)>,
    /// Every waiting picture and the number of its live entry in `order`.
    set: HashMap<String, u64>,
    seq: u64,
    working: usize,
    /// Screen copies to make (picture path, format), done when `order` is empty.
    screen: VecDeque<(String, jxl::Format)>,
}

impl Queue {
    /// Queues `p`: `urgent` ones go first (again, if already waiting), the rest at the back unless already waiting.
    fn push(&mut self, p: String, urgent: bool) {
        if urgent {
            self.seq += 1;
            self.order.push_front((self.seq, p.clone()));
            self.set.insert(p, self.seq);
            if self.order.len() > 2 * self.set.len() + 64 {
                let set = &self.set;
                self.order.retain(|(n, p)| set.get(p) == Some(n));
            }
        } else if !self.set.contains_key(&p) {
            self.seq += 1;
            self.order.push_back((self.seq, p.clone()));
            self.set.insert(p, self.seq);
        }
    }
    /// The next picture to read (dead entries skipped).
    fn pop(&mut self) -> Option<String> {
        while let Some((n, p)) = self.order.pop_front() {
            if self.set.get(&p) == Some(&n) {
                self.set.remove(&p);
                return Some(p);
            }
        }
        None
    }
    fn waiting(&self) -> usize {
        self.set.len()
    }
    fn retain(&mut self, keep: impl Fn(&String) -> bool) {
        self.order.retain(|(_, p)| keep(p));
        self.set.retain(|p, _| keep(p));
    }
}

/// The most the JPEG screen copies (made only when a browser can't show the best format) may
/// take on disk; the least recently shown go first.
const SCREEN_JPEG_CAP: u64 = 2 * 1024 * 1024 * 1024;

/// What [`Photos::list`] found: pictures (path → size, modified ns) and their sidecars'
/// stats (picture path → stat).
type Listed = (HashMap<String, (u64, i64)>, HashMap<String, String>);

/// A requested or watcher scan running (see `Photos::begin_scan`).
struct ScanRunning<'a>(&'a AtomicUsize);

impl Drop for ScanRunning<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Scans waiting for the scanner thread: (folder, deep, ticket).
#[derive(Default)]
struct Scans {
    order: VecDeque<(String, bool, u64)>,
    next: u64,
    /// The tickets finished lately (requests wait for theirs).
    done: VecDeque<u64>,
    /// Shared drives just switched on whose first scan has not ended (card 585).
    first: HashSet<String>,
}

/// The photo service of one store.
pub struct Photos {
    store: Store,
    cache: PathBuf,
    db: Mutex<Index>,
    /// The index's change journal, read without the index lock (library.rs, card 188).
    journal: Arc<library::Journal>,
    queue: Mutex<Queue>,
    wake: Condvar,
    pub cfg: Config,
    network: bool,
    /// The folders Photos is on for (as in the index).
    enabled: Mutex<Vec<String>>,
    /// The folders shared by name, with the sharing counter they were read at (card 292: read
    /// once per sharing change, not once per picture read).
    shared_dirs: Mutex<Option<(u64, Vec<String>)>>,
    /// One share change handled at a time (each reads the share as stored now).
    share_sync: Mutex<()>,
    scans: Mutex<Scans>,
    scans_wake: Condvar,
    /// "inotify", or why there's no watcher.
    watching: Mutex<String>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// Paths inotify reported, waiting to be looked at.
    dirty: Mutex<HashSet<PathBuf>>,
    /// When each folder was last rescanned for a request.
    looked: Mutex<HashMap<String, Instant>>,
    /// Each person's last "Scan now" (scan_now.rs).
    scan_now: Mutex<HashMap<String, scan_now::Run>>,
    /// Card 319: failed marks reads per thumb (lookalike::backfill_marks_batch).
    marks_tries: Mutex<HashMap<String, u32>>,
    /// Held during one step of look-alike work (`lookalike_step`).
    lookalike_steps: Mutex<()>,
    /// The last full rescan: (started, seconds it took, files found).
    last_scan: Mutex<Option<(u64, f64, usize)>>,
    /// People: each face's "how sure" value per person (people_page.rs).
    sure: Mutex<people_page::SureCache>,
    scanning: AtomicBool,
    /// Requested and watcher scans in progress (taken before the job leaves its queue, so there
    /// is no moment a running scan shows nowhere); `full_scan` has the `scanning` flag.
    scans_running: AtomicUsize,
    /// Scans finished (from 1, so the first list after start-up runs `give_mount_ids`), and the
    /// count `give_mount_ids` last ran at.
    scans_finished: AtomicU64,
    mount_ids_at: AtomicU64,
    made: AtomicU64,
    cache_bytes: AtomicU64,
    screen_jpeg_bytes: AtomicU64,
    stop: AtomicBool,
    /// The face worker's state (ml.rs).
    pub ml: ml::State,
    /// The store's settings folder, where one copy of the index is kept (index_copy.rs).
    meta: PathBuf,
    /// When the index was repaired from a copy at start-up, and how old that copy was.
    repaired: Option<(Instant, Duration)>,
}

static SERVICES: LazyLock<Mutex<HashMap<PathBuf, Arc<Photos>>>> = LazyLock::new(Default::default);

/// Card 364 slice 4a (tests only): index rows read for the pages by [`Photos::all_rows`] and
/// [`Photos::rows_of_paths`], per library, so a test counts what one request reads.
#[cfg(test)]
static ROWS_READ: LazyLock<Mutex<HashMap<PathBuf, usize>>> = LazyLock::new(Default::default);

#[cfg(test)]
fn rows_read_add(root: &Path, n: usize) {
    *ROWS_READ.lock().unwrap_or_else(|e| e.into_inner()).entry(root.to_path_buf()).or_default() += n;
}

/// How many rows [`ROWS_READ`] has counted for this library so far.
#[cfg(test)]
pub fn rows_read(root: &Path) -> usize {
    ROWS_READ.lock().unwrap_or_else(|e| e.into_inner()).get(root).copied().unwrap_or(0)
}

/// Pictures read only for a Drive tile: one at a time (each may use a child's memory budget).
static DRIVE_READING: Mutex<()> = Mutex::new(());

/// The 256-pixel thumbnail (JPEG or PNG, upright: EXIF orientation applied) of the picture at
/// `path`, for its Drive tile. Photos' own thumbnail when Photos is on for its folder and has
/// read it (edits shown); otherwise the picture is read now, the same way Photos reads one (a
/// child process when the server runs them), and the caller keeps the result.
pub fn drive_thumb(store: &Store, path: &str) -> Result<Vec<u8>, String> {
    drive_picture(store, path, decode::SIZES[0])
}

/// [`drive_thumb`] at `size` (one of [`decode::SIZES`]): the 1024-pixel one is what the Drive's
/// viewer shows of pictures the browser can't read itself (TIFF).
pub fn drive_picture(store: &Store, path: &str, size: u32) -> Result<Vec<u8>, String> {
    if !decode::SIZES.contains(&size) {
        return Err("no thumbnails of that size".into());
    }
    if !media_of(path).is_some_and(|(_, thumbs)| thumbs) {
        return Err("no thumbnails of this kind of picture".into());
    }
    let svc = service(store);
    if let Some(svc) = svc.as_ref().filter(|s| s.covers(path))
        && let Some(r) = svc.row(path).filter(|r| r.state == State::Ready && svc.fresh(r))
        && let Some(hash) = r.thumb_key()
        && let Some((file, _)) = svc.thumb_file(hash, size)
        && let Ok(bytes) = std::fs::read(&file)
    {
        svc.used(&file);
        return Ok(bytes);
    }
    let memory = svc.as_ref().map_or(decode::CHILD_MEMORY, |s| s.cfg.child_memory);
    let mut file = store.open_safe(path).ok_or("no such file")?;
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_FILE {
        return Err("too big".into());
    }
    let _one = DRIVE_READING.lock().unwrap_or_else(|e| e.into_inner());
    let (_, edits) = sidecar_edits_at(store, path, || edits::geo_of(Some(&file)));
    file.rewind().map_err(|e| e.to_string())?;
    let made = match WORKER_EXE.get() {
        Some(exe) => decode::run_isolated(exe, file, memory, edits.as_ref())?,
        None => {
            let mut bytes = Vec::new();
            file.take(MAX_FILE).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            decode::make_guarded(&bytes, &decode::Limits::for_memory(memory), edits.as_ref())?
        }
    };
    made.thumbs.into_iter().find(|t| t.size == size).map(|t| t.bytes).ok_or_else(|| "no thumbnail".into())
}

/// The Drive tile of the PDF in `file` (thumbs.rs), drawn as a photo's is: in a child process, with
/// the same limits, but never less memory than [`decode::MIN_PDF_MEMORY`]; none when the server
/// doesn't know its own program (unit tests draw it on their thread). The outer error: it was not
/// tried, which says nothing about the file.
pub(crate) fn pdf_tile(store: &Store, file: std::fs::File) -> Result<Result<Vec<u8>, String>, String> {
    let memory = service(store).as_ref().map_or(decode::CHILD_MEMORY, |s| s.cfg.child_memory);
    pdf_tile_by(WORKER_EXE.get().map(PathBuf::as_path), cfg!(test), file, memory.max(decode::MIN_PDF_MEMORY))
}

/// [`pdf_tile`] by the program `exe`; without one on this thread, if that may be (`here`).
fn pdf_tile_by(exe: Option<&Path>, here: bool, file: std::fs::File, memory: u64) -> Result<Result<Vec<u8>, String>, String> {
    match exe {
        Some(exe) => decode::run_pdf(exe, file, memory),
        None if !here => Err("the server doesn't know its own program".into()),
        None => {
            let mut bytes = Vec::new();
            file.take(MAX_FILE).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            Ok(std::panic::catch_unwind(move || crate::thumbs::draw_pdf(bytes)).unwrap_or_else(|_| Err("the PDF reader failed".into())))
        }
    }
}

fn sidecar_edits_at(store: &Store, path: &str, geo: impl FnOnce() -> Option<sidecar::Geo>) -> (index::Side, Option<model::Edits>) {
    let (folder, name) = index::split(path);
    let Some(dir) = sidecar::Folder::open(store, folder) else { return (index::Side::default(), None) };
    let Ok(Some(d)) = dir.read(&sidecar::name_for(name)) else { return (index::Side::default(), None) };
    let edits = sidecar::read_for(&d.bytes, geo().as_ref()).ok().map(|p| p.edits).filter(|e| !e.is_identity());
    (
        index::Side {
            edits: edits.as_ref().and_then(sidecar::edits_hash),
            stat: Some(d.stat),
            labels: sidecar::labels_of(&d.bytes),
            over: sidecar_meta::read(&d.bytes),
        },
        edits,
    )
}

/// Copies the index of `store`'s Photos, if it runs (Starbase's backup calls this first, so the
/// backup carries a fresh copy in the settings folder).
pub fn copy_index_of(store: &Store) {
    if let Some(p) = running(store) {
        let _ = p.copy_index();
    }
}

/// The note after a repair of `store`'s index, for the Photos lists.
pub fn repair_note(store: &Store) -> Option<String> {
    running(store)?.repair_note()
}

/// Whether a Photos service is registered for this store root (test hook, card 185).
#[cfg(test)]
pub(crate) fn is_running(root: &Path) -> bool {
    SERVICES.lock().unwrap_or_else(|e| e.into_inner()).contains_key(root)
}

/// Lets go of `store`'s Photos (card 185): forgets it, stops its threads and closes its file
/// watcher. Without this the registry kept every service, and its inotify instance, for the life
/// of the process. Called when the App that owned the store is dropped.
pub(crate) fn release(root: &Path) {
    let gone = {
        let mut all = SERVICES.lock().unwrap_or_else(|e| e.into_inner());
        list_wait(root, None);
        all.remove(root)
    };
    if let Some(p) = gone {
        p.stop();
    }
}

/// `store`'s Photos if it already runs (never starts it).
fn running(store: &Store) -> Option<Arc<Photos>> {
    SERVICES.lock().unwrap_or_else(|e| e.into_inner()).get(&store.root).cloned()
}

/// A file the Drive moved or renamed (card 275): its index row (and so its faces and names) goes
/// with it now. Left to the scanner, a picture moved out of the library was dropped as gone when
/// the scanner looked before it came back, and People missed it until it was read again. Only a
/// running Photos is told (one that starts later scans anyway). Called under the store lock.
/// Test hook (card 275): runs once, after a scan's walk and before its changes are applied, so a
/// test can put a Drive move exactly in that window. Only a scan of that store root, run on the
/// thread that set the hook, runs it: the store's own background scanner never takes it.
#[cfg(test)]
#[allow(clippy::type_complexity)]
pub(crate) static SCAN_BEFORE_APPLY: Mutex<Option<(PathBuf, std::thread::ThreadId, Box<dyn FnOnce() + Send>)>> = Mutex::new(None);

#[cfg(test)]
fn scan_before_apply(root: &Path) {
    tests::wait_while_paused(root);
    let me = std::thread::current().id();
    let mut h = SCAN_BEFORE_APPLY.lock().unwrap_or_else(|e| e.into_inner());
    let hook = if h.as_ref().is_some_and(|(r, t, _)| r == root && *t == me) { h.take() } else { None };
    drop(h);
    if let Some((_, _, hook)) = hook {
        hook();
    }
}

pub(crate) fn file_moved(store: &Store, from: &str, to: &str) {
    if from == to || media_of(from).is_none() && media_of(to).is_none() {
        return;
    }
    if let Some(p) = running(store)
        && let Err(e) = p.db().moved(from, to)
    {
        eprintln!("Photos: couldn't follow a move: {e}");
    }
}

/// Card 586: a new file at `path`, of a kind Photos lists: its row is made now, and it is read next when
/// this server can. Only a running Photos that looks there is told. Called under the store lock.
pub(crate) fn picture_came(store: &Store, path: &str) {
    if let Some(p) = running(store).filter(|p| p.covers(path))
        && let Some((media, supported)) = media_of(path)
        && let Some(m) = store.safe_file(path).and_then(|f| std::fs::symlink_metadata(f).ok())
    {
        if let Err(e) = p.db().found(path, m.len(), mtime_ns(&m), media, supported) {
            eprintln!("Photos: couldn't list a new picture: {e}");
        }
        if supported {
            p.enqueue(vec![path.to_string()], true);
        }
    }
}

/// A folder the Drive moved or renamed (card 275): the rows inside it follow, as [`file_moved`].
pub(crate) fn folder_moved(store: &Store, from: &str, to: &str) {
    if from == to {
        return;
    }
    if let Some(p) = running(store) {
        if let Err(e) = p.db().moved_folder(from, to) {
            eprintln!("Photos: couldn't follow a folder move: {e}");
        }
        p.folder_renamed(from, to);
    }
    // Everyone's Photos picks (Settings > Folders) pointing into it follow too.
    crate::mounts::folder_moved(store, from, to);
}

/// The folder Photos keeps its index and thumbnails in for `store` ([`pick_cache`]: a local disk,
/// normally the volume at /cache), worked out without starting Photos. Other copies the server can
/// make again (prepared videos) are kept beside it, never in anyone's Drive.
pub fn cache_root(store: &Store) -> PathBuf {
    if let Some(p) = SERVICES.lock().unwrap_or_else(|e| e.into_inner()).get(&store.root) {
        return p.cache.clone();
    }
    cache_for(std::env::var_os("STARBASE_PHOTOS_CACHE").filter(|v| !v.to_string_lossy().trim().is_empty()).map(PathBuf::from), store).0
}

/// [`pick_cache`] on this computer.
fn cache_for(setting: Option<PathBuf>, store: &Store) -> (PathBuf, String) {
    pick_cache(
        setting,
        is_mount(Path::new("/cache")),
        &store.root,
        &store.meta(),
        on_network,
        std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

/// [`Photos::give_mount_ids`] for the Photos lists (under the store lock, before `Access::new`).
pub(crate) fn give_mount_ids(store: &Store) {
    if let Some(p) = service(store) {
        p.give_mount_ids();
    }
}

/// Card 335, tests only: store roots whose Photos runs WITH the real file watcher. In a test
/// build every other store's Photos starts without one (a route test does no background work it
/// did not ask for; the watcher's scans raced wall-clock polls). The shipped server never reads
/// this: `service` sets `watch` from it only under `cfg(test)`, and `Config::from_env` stays on.
#[cfg(test)]
static WITH_WATCHER: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

/// Opt in (tests only): the Photos service of the store at `root` starts its file watcher.
#[cfg(test)]
pub(crate) fn watcher_for(root: &Path) {
    WITH_WATCHER.lock().unwrap_or_else(|e| e.into_inner()).insert(root.to_path_buf());
}

/// Card 552, tests only: store roots whose Photos runs without its face worker: the test takes the
/// worker's turns itself.
#[cfg(test)]
static WITHOUT_FACES: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

/// The photo service of `store`, started on first use.
pub fn service(store: &Store) -> Option<Arc<Photos>> {
    let mut all = SERVICES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = all.get(&store.root) {
        return Some(p.clone());
    }
    #[allow(unused_mut)]
    let mut cfg = Config::from_env();
    #[cfg(test)]
    if !WITH_WATCHER.lock().unwrap_or_else(|e| e.into_inner()).contains(&store.root) {
        cfg.watch = false;
    }
    if LIST_WAIT.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&store.root) {
        return None;
    }
    if index_start::large(&cache_for(cfg.cache.clone(), store).0.join("index.sqlite"), &store.meta()) {
        // Minutes for a list of several GB: the server starts and answers meanwhile.
        list_wait(&store.root, Some(ListWait::Busy));
        let store = Store { root: store.root.clone(), keep: store.keep, spaces: store.spaces };
        let root = store.root.clone();
        let run = move || {
            // One that breaks must not leave "getting ready" standing for ever.
            let start = std::panic::AssertUnwindSafe(|| Photos::start(&store, cfg));
            let got = std::panic::catch_unwind(start).unwrap_or_else(|_| {
                let e = "Photos stopped while it got its list of pictures ready. The server's log says where; start Starbase again.";
                cache_fault(&store.root, Some(e.into()));
                Err(e.into())
            });
            let mut all = SERVICES.lock().unwrap_or_else(|e| e.into_inner());
            // Let go of meanwhile ([`release`]).
            if !LIST_WAIT.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&store.root) {
                got.inspect(|p| p.stop()).ok();
                return;
            }
            let failed = started(&mut all, &store, got).is_none();
            list_wait(&store.root, failed.then_some(ListWait::Failed));
        };
        if let Err(e) = std::thread::Builder::new().name("photos-list".into()).spawn(run) {
            eprintln!("Photos: can't start: {e}");
            list_wait(&root, None);
        }
        return None;
    }
    let got = Photos::start(store, cfg);
    started(&mut all, store, got)
}

/// Keeps a Photos that started, or says why it didn't.
fn started(all: &mut HashMap<PathBuf, Arc<Photos>>, store: &Store, got: Result<Arc<Photos>, String>) -> Option<Arc<Photos>> {
    match got {
        Ok(p) => {
            INDEX_NEWER.store(false, Ordering::Relaxed);
            all.insert(store.root.clone(), p.clone());
            Some(p)
        }
        Err(e) if e == index::NEWER_INDEX => {
            INDEX_NEWER.store(true, Ordering::Relaxed);
            eprintln!("Photos: {e} The file is left as it is.");
            None
        }
        Err(e) => {
            eprintln!("Photos: can't start: {e}");
            None
        }
    }
}

impl Photos {
    /// Opens the index, then starts the workers, the watcher and the scanner.
    pub fn start(store: &Store, cfg: Config) -> Result<Arc<Photos>, String> {
        let (cache, why) = cache_for(cfg.cache.clone(), store);
        eprintln!("Photos: index and thumbnails in {} ({why})", cache.display());
        let thumbs = cache.join("thumbs");
        let made = std::fs::create_dir_all(&thumbs).map_err(|e| (thumbs.clone(), e));
        let connect = cfg.cache.as_deref().unwrap_or(Path::new("/cache"));
        let mut shut = made.err().or_else(|| cache_shut(&cache));
        if let Some((at, e)) = shut.take_if(|(at, _)| *at == thumbs && thumbs.is_dir()) {
            eprintln!("{} Until then there are no new previews.", cache_fault_words(&cache, connect, &at, &e));
        }
        if let Some((at, e)) = shut {
            let chosen = cfg.cache.is_some() || is_mount(Path::new("/cache"));
            let said = if chosen || !on_network(&store.root) {
                cache_fault_words(&cache, connect, &at, &e)
            } else {
                no_cache_words(&cache, &e, crate::chown::me())
            };
            cache_fault(&store.root, Some(said.clone()));
            return Err(said);
        }
        cache_fault(&store.root, None);
        let index = cache.join("index.sqlite");
        let meta = store.meta();
        let taken = index_start::ready(&index, &meta).inspect_err(|e| {
            if e != index::NEWER_INDEX {
                cache_fault(&store.root, Some(e.clone()));
                list_wait(&store.root, Some(ListWait::Failed));
            }
        })?;
        let mut fresh = index_start::nothing_at(&index);
        let copies = index_copy::copies(&index, Some(&meta));
        // A damaged list is repaired from a copy, unless what was deleted since can't be known.
        let may = choices::may_take(&index, &meta, &copies);
        let opened = match &may {
            Ok(()) => Index::open_or_rebuild(&index, &copies),
            Err(_) => Index::open(&index).map(|ix| (ix, index::Opened::default())),
        };
        let (db, opened) = opened.map_err(|e| {
            if index::is_newer(&e) {
                return e.to_string();
            }
            let said = match &may {
                Err(why) if index_copy::is_damage(&e) => why.clone(),
                _ => format!("Photos can't open its list of pictures {} ({e}). Nothing was thrown away.", index.display()),
            };
            cache_fault(&store.root, Some(said.clone()));
            said
        })?;
        fresh |= opened.aside.is_some() && opened.restored.is_none();
        let model = ml::MlConfig::from_env().embedder;
        choices::catch_up(&db, &cache, &meta, store.spaces, &model).inspect_err(|e| cache_fault(&store.root, Some(e.clone())))?;
        db.mark_used(fresh).map_err(|e| e.to_string())?;
        match (&opened.aside, &opened.restored) {
            (Some(a), Some((from, age))) => eprintln!(
                "Photos: the index was damaged; kept it as {} and repaired it from {} (made {} h ago). Pictures changed since are read again; names given since then are lost.",
                a.display(),
                from.display(),
                age.as_secs() / 3600
            ),
            (Some(a), None) => {
                eprintln!(
                    "Photos: the index was damaged and no good copy was found; kept it as {} and started a new one (pictures are read again).",
                    a.display()
                )
            }
            _ => {}
        }
        let repaired = taken.or(opened.restored).map(|(_, age)| (Instant::now(), age));
        db.renderer_changed(decode::RENDER).map_err(|e| e.to_string())?;
        db.retry_unreadable().map_err(|e| e.to_string())?;
        let enabled = db.enabled().map_err(|e| e.to_string())?;
        let p = Arc::new(Photos {
            store: Store { root: store.root.clone(), keep: store.keep, spaces: store.spaces },
            cache,
            journal: db.journal(),
            db: Mutex::new(db),
            queue: Mutex::default(),
            wake: Condvar::new(),
            network: on_network(&store.root),
            cfg,
            enabled: Mutex::new(enabled),
            shared_dirs: Mutex::default(),
            share_sync: Mutex::default(),
            scans: Mutex::default(),
            scans_wake: Condvar::new(),
            watching: Mutex::new("not started".into()),
            watcher: Mutex::new(None),
            dirty: Mutex::default(),
            looked: Mutex::default(),
            scan_now: Mutex::default(),
            marks_tries: Mutex::default(),
            lookalike_steps: Mutex::new(()),
            last_scan: Mutex::new(None),
            sure: Mutex::default(),
            scanning: AtomicBool::new(false),
            scans_running: AtomicUsize::new(0),
            scans_finished: AtomicU64::new(1),
            mount_ids_at: AtomicU64::new(0),
            made: AtomicU64::new(0),
            cache_bytes: AtomicU64::new(0),
            screen_jpeg_bytes: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            ml: ml::State::new(ml::MlConfig::from_env()),
            meta: store.meta(),
            repaired,
        });
        let waiting = p.db().pending().unwrap_or_default();
        p.enqueue(waiting, false);
        for i in 0..p.cfg.workers {
            let me = p.clone();
            std::thread::Builder::new().name(format!("photos-{i}")).spawn(move || me.work()).map_err(|e| e.to_string())?;
        }
        p.start_watching();
        let me = p.clone();
        std::thread::Builder::new().name("photos-scan".into()).spawn(move || me.scanner()).map_err(|e| e.to_string())?;
        #[cfg(test)]
        let faces = !WITHOUT_FACES.lock().unwrap_or_else(|e| e.into_inner()).contains(&p.store.root);
        #[cfg(not(test))]
        let faces = true;
        let me = p.clone();
        let run = move || {
            if faces {
                me.face_worker()
            }
        };
        std::thread::Builder::new().name("photos-faces".into()).spawn(run).map_err(|e| e.to_string())?;
        // Not in unit tests: they check "not read yet" and call the fill step themselves.
        if !cfg!(test) {
            let me = p.clone();
            std::thread::Builder::new().name("photos-videos".into()).spawn(move || me.video_filler()).map_err(|e| e.to_string())?;
            // Card 332: People and Keep decisions to their own file (tests run a round themselves).
            let me = p.clone();
            std::thread::Builder::new().name("photos-decisions".into()).spawn(move || me.decisions_syncer()).map_err(|e| e.to_string())?;
        }
        Ok(p)
    }

    /// Makes a checked copy of the index (index_copy.rs): `VACUUM INTO` under the index lock, the
    /// check and the renames after it. Logs and returns the size, the lock hold and the total time.
    pub fn copy_index(&self) -> Result<(u64, Duration, Duration), String> {
        let index = self.cache.join("index.sqlite");
        let tmp = index_copy::tmp_of(&index_copy::local_copies(&index)[0]);
        // Card 702: a list nothing was ever chosen in never takes the place of a copy.
        let copies = index_copy::copies(&index, Some(&self.meta));
        if copies.iter().any(|c| c.symlink_metadata().is_ok()) && !self.with_db(|ix| ix.may_replace_copies()).map_err(|e| e.to_string())? {
            return Err("nothing was chosen in Photos yet; the copies stay as they are".into());
        }
        let t0 = Instant::now();
        self.with_db(|ix| ix.mark_used(true).and_then(|()| ix.vacuum_into(&tmp))).map_err(|e| e.to_string())?;
        let lock = t0.elapsed();
        let r = index_copy::keep(&tmp, &index, Some(&self.meta));
        let total = t0.elapsed();
        match &r {
            Ok((bytes, meta_err)) => eprintln!(
                "Photos: index copy {:.1} MB in {} ms (lock {} ms){}",
                *bytes as f64 / 1e6,
                total.as_millis(),
                lock.as_millis(),
                meta_err.as_ref().map(|e| format!("; the copy in the settings folder failed: {e}")).unwrap_or_default()
            ),
            Err(e) => eprintln!("Photos: index copy not kept: {e}"),
        }
        r.map(|(bytes, _)| (bytes, lock, total))
    }

    /// The note shown above the grid for a day after a repair (None otherwise).
    pub fn repair_note(&self) -> Option<String> {
        let (at, age) = self.repaired?;
        if at.elapsed() > Duration::from_secs(24 * 3600) {
            return None;
        }
        let (queued, working) = self.queued();
        Some(index_copy::note(age, queued + working > 0 || self.scan_busy()))
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache
    }

    /// Runs `f` with the index lock held. `f` must not call a method that takes the lock itself
    /// (pass it the `&Index` instead): see [`Photos::db`].
    #[track_caller]
    fn with_db<T>(&self, f: impl FnOnce(&Index) -> T) -> T {
        f(&self.db())
    }

    fn db_lock(&self) -> &Mutex<Index> {
        &self.db
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// The index, locked. Taking it again on a thread that already holds it would hang that
    /// thread for good with every other lock it holds (the 2026-12-04 outage: the store lock),
    /// so that panics instead, naming both places (card 331 B6). The panic unwinds and frees the
    /// locks (they are all read poison-tolerant), so one request fails instead of the server
    /// freezing; release builds write the same message to the log first.
    #[track_caller]
    fn db(&self) -> DbGuard<'_> {
        let key = &self.db as *const Mutex<Index> as usize;
        let here = std::panic::Location::caller();
        if let Some(held) = lock_guard::holder(key) {
            let msg = format!(
                "Photos index lock taken again by {here} on a thread that already holds it (taken at {held}): \
                 this would hang the server; pass the &Index down instead of locking again"
            );
            if !cfg!(debug_assertions) {
                eprintln!("Photos: BUG: {msg}");
            }
            panic!("{msg}");
        }
        let g = self.db.lock().unwrap_or_else(|e| e.into_inner());
        lock_guard::taken(key, here);
        DbGuard { g, key }
    }

    /// Stops the threads and closes the file watcher (its inotify instance).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.wake.notify_all();
        self.scans_wake.notify_all();
        *self.watcher.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    // ------------------------------------------------------------ turning it on and off

    /// Whether Photos is on for `path` (a folder or a file): it, or a folder above it, is on.
    pub fn covers(&self, path: &str) -> bool {
        self.enabled.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|f| inside(path, f))
    }

    /// Whether a switch someone made themselves covers `path` (card 292): a switch made only
    /// for a share doesn't count, so an owner's own pick or "all of My files" still switches the
    /// folder on for her (taking the share's switch over) and her own view is as without the share.
    pub fn covers_own(&self, path: &str) -> bool {
        self.covers(path) && !self.share_only()(path)
    }

    /// A folder Photos is switched on for (or one above it) was renamed or moved (card 275):
    /// the switch follows it, so Photos stays on for it under the new name.
    fn folder_renamed(&self, from: &str, to: &str) {
        let followed = match self.db().moved_enabled(from, to) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("Photos: couldn't follow a switched-on folder: {e}");
                return;
            }
        };
        if followed.is_empty() {
            return;
        }
        let _ = self.with_db(|db| self.keep_enabled(db));
        for folder in &followed {
            self.watch_folder(folder);
        }
    }

    /// Turns Photos on for `folder` (by `who`) and starts indexing it.
    pub fn enable(&self, folder: &str, who: &str) -> Result<(), String> {
        let took_over = who != index::SHARE_ON && self.share_only()(folder);
        let kept = {
            let db = self.db();
            db.enable(folder, who).map_err(|e| e.to_string())?;
            self.keep_enabled(&db)
        };
        // Kept library lists hold only the pictures of folders that were on when they were built: built
        // again when one came on (card 687), or has the same rows and a new owner (card 292). Everyone's,
        // once for each folder switched on. After the list is kept: a library built in between would
        // count as current without the folder.
        if took_over || !matches!(kept, Ok(false)) {
            crate::sharing::bump_access_gen(&self.store.root);
        }
        kept.map_err(|e| e.to_string())?;
        self.watch_folder(folder);
        self.request_scan(folder, true, true);
        Ok(())
    }

    /// Keeps the folders that are on as `db` has them now; whether that changed them. Read and kept under
    /// the index lock, so that of two changes at once the older reading never stays. Order of the locks:
    /// the index, then `enabled`.
    fn keep_enabled(&self, db: &Index) -> rusqlite::Result<bool> {
        let list = db.enabled()?;
        let mut on = self.enabled.lock().unwrap_or_else(|e| e.into_inner());
        let changed = *on != list;
        *on = list;
        Ok(changed)
    }

    /// Card 585: a member opened the shared drive `top` (`+<id>`) and Photos isn't on for it yet:
    /// switched on as a whole, as a share's ([`index::SHARE_ON`]): nobody's settings change and
    /// its pictures stay out of every library.
    pub(super) fn open_drive(&self, top: &str) -> Result<(), String> {
        self.scans.lock().unwrap_or_else(|e| e.into_inner()).first.insert(top.to_string());
        self.enable(top, index::SHARE_ON).inspect_err(|_| {
            // No scan was asked for, so none would take the mark away.
            self.scans.lock().unwrap_or_else(|e| e.into_inner()).first.remove(top);
        })
    }

    /// Whether the drive `top` is still being looked through for the first time.
    pub(super) fn first_look(&self, top: &str) -> bool {
        self.scans.lock().unwrap_or_else(|e| e.into_inner()).first.contains(top)
    }

    /// Whether any scan waits or runs. The queue is asked first ([`Self::begin_scan`]).
    pub(super) fn scan_waits(&self) -> bool {
        !self.scans.lock().unwrap_or_else(|e| e.into_inner()).order.is_empty() || self.scan_busy()
    }

    /// Whether `path` lies in a shared drive (as [`crate::sharing::Access::in_drive`]).
    fn in_drive(&self, path: &str) -> bool {
        self.store.spaces && crate::drives::is_drive_space(crate::store::space_of(path))
    }

    /// A folder's sharing changed (card 292). Runs AFTER the sharing reply, on its own thread:
    /// the store lock is taken only to read the share as stored now, never for the switch, the
    /// recursive watch or the scan. When someone it is shared with by name has Photos on (an
    /// enabled folder in their space), Photos is switched on for it as [`index::SHARE_ON`], so
    /// its pictures are read for them at once (whatever its owner's own picks). The owner's
    /// library leaves those pictures out ([`Photos::share_only`]), and nobody's settings change.
    /// The share removed (nobody left it names): that switch is dropped and its pictures
    /// forgotten, unless another switch covers them. It only acts on the stored state, so any
    /// caller (even a viewer's sharing POST that changes nothing) can only redo the same.
    pub fn share_changed(&self, id: &str, folder: &str) {
        let _one = self.share_sync.lock().unwrap_or_else(|e| e.into_inner());
        let owner = crate::sharing::owner_of(&self.store, folder);
        let people: Vec<String> = {
            let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            crate::sharing::get(&self.store, crate::sharing::Item::Folder(id))
                .people
                .into_iter()
                .filter(|(u, r)| *u != owner && *r > crate::sharing::Role::None)
                .map(|(u, _)| u)
                .collect()
        };
        let on = self.enabled.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let wanted = people.iter().any(|u| on.iter().any(|f| crate::store::space_of(f) == u));
        if people.is_empty() {
            // The share ended: its switch goes. Still shared, but nobody with Photos on: a switch
            // a viewer's opening made stays (their previews), none is made here.
            self.drop_share_switch(folder);
        } else if wanted && self.covers(folder) {
            self.request_scan(folder, true, true);
        } else if wanted && let Err(e) = self.enable(folder, index::SHARE_ON) {
            eprintln!("Photos: couldn't switch on a folder shared with someone: {e}");
        }
    }

    /// Takes away a switch made only for a share (card 292) and forgets the pictures no other
    /// switch covers. Switches inside it that someone made themselves are kept.
    fn drop_share_switch(&self, folder: &str) {
        match self.db().drop_switch(folder, index::SHARE_ON) {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => {
                eprintln!("Photos: couldn't take back a share's switch: {e}");
                return;
            }
        }
        let _ = self.with_db(|db| self.keep_enabled(db));
        if !self.covers(folder)
            && let Some(w) = self.watcher.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
        {
            use notify::Watcher;
            let _ = w.unwatch(&self.store.full(folder));
        }
        let rows = self.db().in_folder(folder, true).unwrap_or_default();
        let mut thumbs = Vec::new();
        for r in rows.iter().filter(|r| !self.covers(&r.path)) {
            if let Some(k) = r.thumb_key() {
                thumbs.push(k.to_string());
            }
            let _ = self.db().remove(&r.path);
        }
        let on = self.enabled.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let keep = |p: &String| !inside(p, folder) || on.iter().any(|f| inside(p, f));
        {
            let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.retain(keep);
        }
        self.forget_thumbs(thumbs);
    }

    /// Whether a picture is in a folder switched on only for a share (card 292): it is read for
    /// the people it is shared with, but nobody's library (All photos, People, Places, Moments)
    /// lists it; only the folder itself shows it. Read once per listing.
    pub(crate) fn share_only(&self) -> impl Fn(&str) -> bool + use<> {
        let share = self.db().enabled_by(index::SHARE_ON).unwrap_or_default();
        let others: Vec<String> = self.enabled.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|f| !share.contains(f)).cloned().collect();
        move |p: &str| share.iter().any(|f| inside(p, f)) && !others.iter().any(|f| inside(p, f))
    }

    /// Turns Photos on for every folder an account listed for Photos in Settings > Folders, so
    /// a listed folder is scanned even when no folder above it was switched on (#146: a folder
    /// inside an assigned mount, listed as a second Photos folder, stayed empty because the
    /// scanner only walks switched-on folders). Returns the folders it switched on.
    pub fn follow_libraries(&self) -> Vec<String> {
        if !self.store.spaces {
            return Vec::new();
        }
        let mut added = Vec::new();
        for user in crate::auth::users(&self.store) {
            for folder in crate::mounts::listed_photo_folders(&self.store, &user) {
                if !self.covers_own(&folder)
                    && !added.iter().any(|a: &String| inside(&folder, a))
                    && self.db().enable(&folder, &user.username).is_ok()
                {
                    added.push(folder);
                }
            }
        }
        if !added.is_empty() {
            let _ = self.with_db(|db| self.keep_enabled(db));
            // Kept lists are built again, after the folders are kept, as in [`Self::enable`].
            crate::sharing::bump_access_gen(&self.store.root);
            for folder in &added {
                self.watch_folder(folder);
            }
        }
        added
    }

    /// Turns Photos off for `folder` and every folder inside it: their pictures leave the index
    /// and thumbnails no other picture uses are deleted now. True when a folder above it still
    /// has Photos on (then it stays indexed through that one).
    pub fn disable(&self, folder: &str) -> Result<bool, String> {
        let hashes = self.db().disable(folder).map_err(|e| e.to_string())?;
        self.with_db(|db| self.keep_enabled(db)).map_err(|e| e.to_string())?;
        if let Some(w) = self.watcher.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            use notify::Watcher;
            let _ = w.unwatch(&self.store.full(folder));
        }
        {
            let mut s = self.scans.lock().unwrap_or_else(|e| e.into_inner());
            s.order.retain(|(f, _, _)| !inside(f, folder));
            s.first.retain(|f| !inside(f, folder));
        }
        {
            let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.retain(|p| !inside(p, folder));
        }
        self.forget_thumbs(hashes);
        Ok(self.covers(folder))
    }

    // ------------------------------------------------------------ the queue and the workers

    fn enqueue(&self, paths: Vec<String>, urgent: bool) {
        if paths.is_empty() {
            return;
        }
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        for p in paths {
            q.push(p, urgent);
        }
        drop(q);
        self.wake.notify_all();
    }

    /// How many pictures wait, and how many are being read now.
    pub fn queued(&self) -> (usize, usize) {
        let q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        (q.waiting(), q.working)
    }

    fn work(self: Arc<Self>) {
        low_priority();
        loop {
            let path = {
                let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if self.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    if let Some(p) = q.pop() {
                        q.working += 1;
                        break (p, None);
                    }
                    if let Some((p, f)) = q.screen.pop_front() {
                        q.working += 1;
                        break (p, Some(f));
                    }
                    q = self.wake.wait(q).unwrap_or_else(|e| e.into_inner());
                }
            };
            match path {
                (path, None) if self.covers(&path) && self.in_current_library(&path) => self.process(&path),
                (path, Some(f)) if self.covers(&path) && self.in_current_library(&path) => self.make_screen_copy(&path, f),
                _ => {}
            }
            self.queue.lock().unwrap_or_else(|e| e.into_inner()).working -= 1;
        }
    }

    /// Where a thumbnail of content `hash` is kept (without the extension).
    fn thumb_base(&self, hash: &str, size: u32) -> PathBuf {
        self.cache.join("thumbs").join(&hash[..2]).join(format!("{hash}-{}-{size}", decode::RENDER))
    }

    /// The kept thumbnail of content `hash` at `size`: (file, "jpg"/"png").
    pub fn thumb_file(&self, hash: &str, size: u32) -> Option<(PathBuf, &'static str)> {
        if hash.len() < 2 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let base = self.thumb_base(hash, size);
        ["jpg", "png"].into_iter().map(|ext| (base.with_extension(ext), ext)).find(|(p, _)| p.is_file())
    }

    /// Face `f` as a square JPEG of `size` px, cut from the 1024 thumbnail (the one faces were
    /// found in; the 256 one when it isn't kept) so it stays sharp on HiDPI screens. Kept with the
    /// thumbnails (same name start, so clearing them clears it too).
    pub fn face_file(&self, f: &faces::Face, size: u32) -> Option<Vec<u8>> {
        let (src, _) = self.thumb_file(&f.thumb, 1024).or_else(|| self.thumb_file(&f.thumb, 256))?;
        let bx = f.bx.iter().fold(0u64, |h, v| h.rotate_left(17) ^ u64::from(v.to_bits()));
        let to = self.cache.join("thumbs").join(&f.thumb[..2]).join(format!("{}-{}-face{}-{bx:x}-{size}.jpg", f.thumb, decode::RENDER, f.id));
        if let Ok(bytes) = std::fs::read(&to) {
            self.used(&to);
            return Some(bytes);
        }
        let img = image::load_from_memory(&std::fs::read(src).ok()?).ok()?.to_rgb8();
        let crop = faces::face_crop(&img, f.bx, size);
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&crop).ok()?;
        let tmp = to.with_extension(format!("jpg.{}.tmp", crate::store::random_hex(4)));
        if std::fs::write(&tmp, &out).is_ok() && std::fs::rename(&tmp, &to).is_ok() {
            self.cache_bytes.fetch_add(out.len() as u64, Ordering::Relaxed);
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
        Some(out)
    }

    /// Asks for the screen copy of the picture at `path` in format `f`: made next, before
    /// thumbnails still waiting for the background (someone is looking at it).
    pub fn want_screen(&self, path: &str, f: jxl::Format) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        let item = (path.to_string(), f);
        q.screen.retain(|x| *x != item);
        q.screen.push_front(item);
        drop(q);
        self.wake.notify_all();
    }

    /// Where the screen copy of content `key` in format `f` is kept (without the extension).
    /// JPEG XL ones live with the thumbnails; JPEG ones (made only on request) have their own
    /// folder and size cap ([`SCREEN_JPEG_CAP`]).
    fn screen_base(&self, key: &str, f: jxl::Format) -> PathBuf {
        let dir = if f == jxl::Format::Jxl { "thumbs" } else { "screen" };
        self.cache.join(dir).join(&key[..2]).join(format!("{key}-{}-{}", decode::RENDER, decode::SCREEN))
    }

    /// The kept screen copy of content `key` in format `f`: (file, "jxl"/"jpg"/"png").
    pub fn screen_file(&self, key: &str, f: jxl::Format) -> Option<(PathBuf, &'static str)> {
        if key.len() < 2 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let base = self.screen_base(key, f);
        let exts: &[&'static str] = if f == jxl::Format::Jxl { &["jxl"] } else { &["jpg", "png"] };
        exts.iter().map(|ext| (base.with_extension(ext), *ext)).find(|(p, _)| p.is_file())
    }

    /// Makes the screen copy of the picture at `path` in format `f` (worker thread, low
    /// priority), unless it is there already.
    fn make_screen_copy(&self, path: &str, f: jxl::Format) {
        let Some(row) = self.db().get(path).ok().flatten().filter(|r| r.state == index::State::Ready) else { return };
        let Some(key) = row.thumb_key().map(str::to_string) else { return };
        if self.screen_file(&key, f).is_some() || (f == jxl::Format::Jxl && !jxl::available()) {
            return;
        }
        let (_, edits) = self.sidecar_edits(path);
        let Some(file) = self.store.open_safe(path) else { return };
        let form = if f == jxl::Format::Jxl { decode::ScreenForm::Raw } else { decode::ScreenForm::Jpeg };
        let made = match WORKER_EXE.get() {
            Some(exe) => decode::run_screen(exe, file, self.cfg.child_memory, edits.as_ref(), form),
            None => {
                let mut bytes = Vec::new();
                if file.take(MAX_FILE).read_to_end(&mut bytes).is_err() {
                    return;
                }
                let limits = decode::Limits::for_memory(self.cfg.child_memory);
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode::make_screen(&bytes, &limits, edits.as_ref(), form)))
                    .unwrap_or_else(|_| Err("the decoder failed (panic)".into()))
                    .map(|(b, e, _)| (b, e.to_string()))
            }
        };
        let (bytes, ext) = match made {
            Ok((b, e)) if f == jxl::Format::Jxl => match jxl::encode(&b, &e, &self.cache.join("tmp")) {
                Ok(j) => (j, "jxl".to_string()),
                Err(why) => return eprintln!("photos: screen copy of {key}: {why}"),
            },
            Ok(x) => x,
            Err(why) => return eprintln!("photos: screen copy of {key}: {why}"),
        };
        let to = self.screen_base(&key, f).with_extension(&ext);
        let ok = std::fs::create_dir_all(to.parent().unwrap_or(&self.cache)).and_then(|()| {
            let tmp = to.with_extension(format!("{ext}.{}.tmp", crate::store::random_hex(4)));
            std::fs::write(&tmp, &bytes)?;
            std::fs::rename(&tmp, &to)
        });
        if ok.is_ok() {
            let n = bytes.len() as u64;
            if f == jxl::Format::Jxl { &self.cache_bytes } else { &self.screen_jpeg_bytes }.fetch_add(n, Ordering::Relaxed);
        }
    }

    /// A thumbnail was shown: it counts as recently used (its modified time, at most daily).
    pub fn used(&self, file: &Path) {
        let old = std::fs::metadata(file).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().unwrap_or_default() > Duration::from_secs(86_400));
        if old && let Ok(f) = std::fs::File::options().write(true).open(file) {
            let _ = f.set_modified(SystemTime::now());
        }
    }

    fn keep_thumb(&self, hash: &str, t: &decode::Thumb) -> std::io::Result<()> {
        let to = self.thumb_base(hash, t.size).with_extension(t.ext);
        std::fs::create_dir_all(to.parent().unwrap_or(&self.cache))?;
        let tmp = to.with_extension(format!("{}.{}.tmp", t.ext, crate::store::random_hex(4)));
        std::fs::write(&tmp, &t.bytes)?;
        std::fs::rename(&tmp, &to)?;
        self.cache_bytes.fetch_add(t.bytes.len() as u64, Ordering::Relaxed);
        Ok(())
    }

    /// The edits in the sidecar of the picture at `path` (none when it has no usable sidecar):
    /// their hash for the index, and the edits themselves (what thumbnails are rendered with).
    fn sidecar_edits(&self, path: &str) -> (index::Side, Option<model::Edits>) {
        sidecar_edits_at(&self.store, path, || self.geo_at(path))
    }

    /// Adobe's crop is relative to the stored picture: known once it has been read.
    fn geo_at(&self, path: &str) -> Option<sidecar::Geo> {
        self.db().get(path).ok().flatten().filter(|r| r.meta.width > 0).map(|r| {
            let o = r.meta.orientation;
            let (w, h) = if (5..=8).contains(&o) { (r.meta.height, r.meta.width) } else { (r.meta.width, r.meta.height) };
            sidecar::Geo { width: w, height: h, orientation: o }
        })
    }

    /// Review r887c M3: these sidecar bytes of the picture at `path` hold edits, judged exactly as
    /// the index's reader does (`sidecar_edits_at`: unreadable XMP = no edits).
    pub(super) fn edited_in(&self, path: &str, bytes: &[u8]) -> bool {
        sidecar::read_for(bytes, self.geo_at(path).as_ref()).is_ok_and(|p| !p.edits.is_identity())
    }

    /// Edits were saved for the picture at `path` (the edits API): its thumbnails are made
    /// again with them, soon. Returns its new `v`, None when it hasn't been read yet.
    pub fn edits_saved(&self, path: &str, side: &index::Side) -> Option<String> {
        let key = self.db().edits_saved(path, side).ok().flatten()?;
        if !decode::SIZES.iter().all(|&s| self.thumb_file(&key, s).is_some()) {
            self.enqueue(vec![path.to_string()], true);
        }
        Some(routes::tag(&key).to_string())
    }

    /// Deletes the thumbnails of these contents, unless a picture still has them.
    fn forget_thumbs(&self, hashes: Vec<String>) {
        for h in hashes {
            if self.db().thumb_used(&h).unwrap_or(true) {
                continue;
            }
            for size in decode::SIZES {
                while let Some((f, _)) = self.thumb_file(&h, size) {
                    let n = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&f).is_err() {
                        break;
                    }
                    let mut now = self.cache_bytes.load(Ordering::Relaxed);
                    while let Err(was) = self.cache_bytes.compare_exchange_weak(now, now.saturating_sub(n), Ordering::Relaxed, Ordering::Relaxed) {
                        now = was;
                    }
                }
            }
        }
    }

    /// Reads one picture: its hash, EXIF and thumbnails, into the index. The file is streamed
    /// once to hash it; only the child that decodes it holds it whole.
    fn process(&self, path: &str) {
        let Some((media, true)) = media_of(path) else { return };
        // Opened without following links; the file opened is the one checked (store.rs).
        let Some(mut file) = self.store.open_safe(path) else {
            let _ = self.db().remove(path);
            return;
        };
        let render = decode::RENDER;
        // A picture that can't be read gets an error, never stays "not read yet" (card 221); read
        // errors are tried again at the next start (Index::retry_unreadable).
        let Ok(m) = file.metadata() else {
            let db = self.db();
            if let Ok(Some(r)) = db.get(path) {
                let _ = db.failed(path, r.size, r.mtime_ns, None, index::UNREADABLE, render);
            }
            return;
        };
        let (size, mtime) = (m.len(), mtime_ns(&m));
        if self.db().found(path, size, mtime, media, true).is_err() {
            return;
        }
        if size > MAX_FILE {
            let _ = self.db().failed(path, size, mtime, None, "the file is too big", render);
            return;
        }
        // Its edits (XMP sidecar): the thumbnails' key includes them.
        let (side, edits) = self.sidecar_edits(path);
        // Read before and unchanged since (only its sidecar changed): its hash stands.
        let known_hash = self.db().get(path).ok().flatten().filter(|r| r.size == size && r.mtime_ns == mtime).and_then(|r| r.hash);
        let hash = match known_hash {
            Some(h) => h,
            None => {
                let mut hasher = Sha256::new();
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    match file.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => hasher.update(&buf[..n]),
                        Err(_) => {
                            let _ = self.db().failed(path, size, mtime, None, index::UNREADABLE, render);
                            return;
                        }
                    }
                }
                hex::encode(hasher.finalize())
            }
        };
        let key = sidecar::thumb_key(&hash, side.edits.as_deref());
        // The same content (and edits) was read before (a copy, a move seen as delete + new, or
        // edits undone).
        let have_all = decode::SIZES.iter().all(|&s| self.thumb_file(&key, s).is_some());
        let known = if have_all { self.db().meta_of_hash(&hash).ok().flatten() } else { None };
        if let Some(meta) = known {
            let _ = self.db().done(path, size, mtime, &hash, &meta, render, &side);
            // Card 312 P3.2: a copy takes its twin's ThumbHash in `done`; else from the kept thumbnail.
            self.fill_thumbhash(&key, None);
            return;
        }
        // The same file again, from the start, for the decoder.
        let Some(file) = self.store.open_safe(path) else {
            let _ = self.db().remove(path);
            return;
        };
        if file.metadata().map(|m| (m.len(), mtime_ns(&m))).ok() != Some((size, mtime)) {
            return; // changed while it was hashed: the next scan queues it again
        }
        let made = match WORKER_EXE.get() {
            Some(exe) => decode::run_isolated(exe, file, self.cfg.child_memory, edits.as_ref()),
            None => {
                let mut bytes = Vec::new();
                if file.take(MAX_FILE).read_to_end(&mut bytes).is_err() {
                    let _ = self.db().failed(path, size, mtime, Some(&hash), index::UNREADABLE, render);
                    return;
                }
                decode::make_guarded(&bytes, &decode::Limits::for_memory(self.cfg.child_memory), edits.as_ref())
            }
        };
        match made {
            Ok(made) => {
                if made.thumbs.iter().any(|t| self.keep_thumb(&key, t).is_err()) {
                    let _ = self.db().failed(path, size, mtime, Some(&hash), "couldn't keep the thumbnails", render);
                    return;
                }
                let _ = self.db().done(path, size, mtime, &hash, &made.meta, render, &side);
                // Card 312 P3.2: its ThumbHash, from the 256-pixel thumbnail just made (decoded
                // here, with the index let go).
                let small = made.thumbs.iter().find(|t| t.size == decode::SIZES[0]).map(|t| t.bytes.as_slice());
                self.fill_thumbhash(&key, small);
                self.made.fetch_add(1, Ordering::Relaxed);
                // Its look-alike sketch, from the 256-pixel thumbnail just kept (videos have none).
                if media.starts_with("image/") {
                    self.sketch_thumb(&key);
                }
                // Then, after every waiting thumbnail, its screen copy in the best format.
                if jxl::available() {
                    self.queue.lock().unwrap_or_else(|e| e.into_inner()).screen.push_back((path.to_string(), jxl::Format::Jxl));
                }
            }
            Err(why) => {
                let _ = self.db().failed(path, size, mtime, Some(&hash), &why, render);
            }
        }
    }

    // ------------------------------------------------------------ finding files

    fn library_allows(path: &str, scope: Option<&[crate::mounts::Root]>) -> bool {
        crate::mounts::photo_allows(scope, path)
    }

    /// Whether the scanner reads `path`: the owner's library allows it, or someone else's does
    /// (a viewer who listed a server folder given to them: the owner never listed it, #365).
    fn library_ok(libraries: &HashMap<String, Vec<crate::mounts::Root>>, path: &str) -> bool {
        Self::library_allows(path, libraries.get(crate::store::space_of(path)).map(Vec::as_slice))
            || libraries.values().any(|roots| crate::mounts::photo_allows(Some(roots), path))
    }

    /// Every account's Photos library now (account → its folders), plus the folders shared by
    /// name; empty without spaces.
    fn libraries(&self) -> HashMap<String, Vec<crate::mounts::Root>> {
        if !self.store.spaces {
            return HashMap::new();
        }
        let mut out: HashMap<String, Vec<crate::mounts::Root>> = crate::auth::users(&self.store)
            .into_iter()
            .filter_map(|user| crate::mounts::photo_scope(&self.store, &user).map(|roots| (user.username, roots)))
            .collect();
        // A folder shared by name is read for the people it is shared with, whatever its owner's
        // own Photos picks (card 292: the owner's "Only these folders" left a shared folder out,
        // so it was never read and its viewer saw 0 pictures). Still only while Photos is on for
        // it (a viewer opening it turns that on); the owner's own Library keeps following the
        // picks, as it checks them itself. The key is no account name (names never hold a NUL).
        let shared: Vec<_> = self.shared_dirs().into_iter().map(crate::mounts::Root::Available).collect();
        if !shared.is_empty() {
            out.insert("\u{0}shared".into(), shared);
        }
        out
    }

    /// The folders shared by name, read again only when sharing changed (card 292 review: it was
    /// loaded for every picture the workers read).
    fn shared_dirs(&self) -> Vec<String> {
        let now = crate::sharing::access_gen(&self.store.root);
        let mut kept = self.shared_dirs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, dirs)) = kept.as_ref().filter(|(at, _)| *at == now) {
            return dirs.clone();
        }
        let dirs = crate::sharing::folders_shared_by_name(&self.store);
        *kept = Some((now, dirs.clone()));
        dirs
    }

    /// Whether Photos shows a picture at a path (card 275): Photos is on for it and it sits in
    /// some account's library. A row whose file the Drive moved outside is kept (faces and names
    /// with it) but hidden, and shown again when the file comes back. Built once per listing:
    /// the folders and libraries are read here, not per picture.
    pub(crate) fn shows(&self) -> impl Fn(&str) -> bool + use<> {
        let enabled = self.enabled.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let libraries = self.libraries();
        move |p: &str| enabled.iter().any(|f| inside(p, f)) && Self::library_ok(&libraries, p)
    }

    fn in_current_library(&self, path: &str) -> bool {
        Self::library_ok(&self.libraries(), path)
    }

    /// [`Self::not_read_of`] every picture.
    #[cfg(test)]
    pub fn not_read(&self) -> (u64, u64) {
        self.not_read_of(|_| true)
    }

    /// The pictures `which` says yes to and not read yet: (waiting to be read, hidden). Hidden ones sit outside every
    /// folder Photos is on for, or outside every account's library (a folder taken out of
    /// Settings > Photos after the scan found its pictures but before they were read, card 221).
    /// The workers skip them on purpose; they are read when their folder is added back (the scan
    /// queues every picture still not read). Counting them as waiting looked like a stuck queue.
    fn not_read_of(&self, which: impl Fn(&str) -> bool) -> (u64, u64) {
        let mut paths = self.db().pending().unwrap_or_default();
        paths.retain(|p| which(p));
        let libraries = self.libraries();
        let waiting = paths.iter().filter(|p| self.covers(p) && Self::library_ok(&libraries, p)).count() as u64;
        (waiting, paths.len() as u64 - waiting)
    }

    /// Picture files at and below `folder` (only that folder unless `deep`): path → (size,
    /// modified ns), and the pictures' sidecars (`photo.jpg.xmp`): picture path → the sidecar's
    /// stat. None when the folder isn't there (or is reached through a link).
    fn list(&self, folder: &str, deep: bool, libraries: &HashMap<String, Vec<crate::mounts::Root>>) -> Option<Listed> {
        if !self.store.no_links(folder) || !std::fs::symlink_metadata(self.store.full(folder)).is_ok_and(|m| m.is_dir()) {
            return None;
        }
        let mut out = HashMap::new();
        let mut sides = HashMap::new();
        let mut todo = vec![folder.to_string()];
        while let Some(here) = todo.pop() {
            let Ok(rd) = std::fs::read_dir(self.store.full(&here)) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                // Never through a symbolic link (store.rs walk_dir says why).
                let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
                let rel = crate::store::join(&here, &name);
                if !Self::library_ok(libraries, &rel)
                    && !(m.is_dir()
                        && libraries.values().any(|roots| {
                            roots.iter().any(|r| matches!(r, crate::mounts::Root::Available(root) if crate::mounts::within(root, &rel)))
                        }))
                {
                    continue;
                }
                if m.is_dir() {
                    if deep {
                        todo.push(rel);
                    }
                } else if m.is_file() && media_of(&name).is_some() {
                    out.insert(rel, (m.len(), mtime_ns(&m)));
                } else if m.is_file()
                    && let Some(picture) = rel.strip_suffix(".xmp")
                {
                    sides.insert(picture.to_string(), sidecar::stat_of(&m));
                }
            }
        }
        sides.retain(|p, _| out.contains_key(p));
        Some((out, sides))
    }

    /// The parts of `scopes` Photos is on for: a scope outside every such folder becomes the
    /// folders inside it that are on (when deep), or nothing.
    fn covered_scopes(&self, scopes: &[(String, bool)]) -> Vec<(String, bool)> {
        let on = self.enabled.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut out: Vec<(String, bool)> = Vec::new();
        for (f, deep) in scopes {
            if on.iter().any(|e| inside(f, e)) {
                out.push((f.clone(), *deep));
            } else if *deep {
                out.extend(on.iter().filter(|e| inside(e, f)).map(|e| (e.clone(), true)));
            }
        }
        out.sort();
        out.dedup();
        // A deep scope covers the scopes inside it.
        let deep: Vec<String> = out.iter().filter(|s| s.1).map(|s| s.0.clone()).collect();
        out.retain(|(f, is_deep)| !deep.iter().any(|d| inside(f, d) && !(*is_deep && f == d)));
        out
    }

    /// Brings the index in line with the files in `scopes` (folder, and below it if deep),
    /// all at once, so a file moved from one to another keeps its row. Only the folders Photos
    /// is on for. Returns how many picture files were found; new or changed ones are queued.
    /// Runs on the scanner thread (tests call it directly).
    fn scan(&self, scopes: &[(String, bool)]) -> usize {
        // A folder just switched on from the list is scanned in this same pass, not an hour later.
        let mut wanted = scopes.to_vec();
        wanted.extend(self.follow_libraries().into_iter().map(|f| (f, true)));
        let scopes = self.covered_scopes(&wanted);
        let libraries = self.libraries();
        let mut present: HashMap<String, (u64, i64)> = HashMap::new();
        let mut sides: HashMap<String, String> = HashMap::new();
        let mut gone_scopes = Vec::new();
        for (folder, deep) in &scopes {
            match self.list(folder, *deep, &libraries) {
                Some((found, side)) => {
                    present.extend(found);
                    sides.extend(side);
                }
                None => gone_scopes.push(folder.clone()),
            }
        }
        // Shown to the server's owner ([`Self::status`]): without the shared drives' (card 585).
        let found = present.keys().filter(|p| !self.in_drive(p)).count();
        let mut rows: HashMap<String, index::Row> = HashMap::new();
        for (folder, deep) in &scopes {
            // A folder that is gone: everything in it, at any depth.
            let deep = *deep || gone_scopes.contains(folder);
            for r in self.db().in_folder(folder, deep).unwrap_or_default() {
                rows.insert(r.path.clone(), r);
            }
        }
        // What to do, worked out without the lock; then done in batches.
        enum Op {
            Moved(String, String),
            Removed(String),
            Found(String, u64, i64),
        }
        // A picture outside every folder Photos covers is not "gone": its row, faces and names
        // stay (hidden), so a folder added back finds them again.
        let covered = |path: &str| Self::library_ok(&libraries, path);
        let gone: Vec<&index::Row> = rows.values().filter(|r| !present.contains_key(&r.path) && covered(&r.path)).collect();
        let mut new: Vec<&String> = present.keys().filter(|p| !rows.contains_key(*p)).collect();
        new.sort();
        // Pictures copied in by hand get their store ids now (card 187): the store no longer
        // walks the NAS on every request, and Photos finds pictures by those ids.
        let known = self.store.index();
        let known: HashSet<&String> = known.values().collect();
        let unknown: Vec<String> = new.iter().filter(|p| !known.contains(**p)).map(|p| (*p).clone()).collect();
        if !unknown.is_empty() {
            let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            match self.store.add_ids(&unknown) {
                Ok(true) => crate::listcache::changed(),
                Ok(false) => {}
                Err(e) => eprintln!("Photos: can't give new pictures ids: {e}"),
            }
        }
        // Moves: a gone file and a new one with the same size and modified time, one each.
        // Within one account's space (or one shared drive): the same file at another account is a copy.
        let space = |p: &str| if self.store.spaces { crate::store::space_of(p).to_string() } else { String::new() };
        let mut by_stat: HashMap<(String, u64, i64), Vec<&String>> = HashMap::new();
        for p in &new {
            let (size, mtime) = present[*p];
            by_stat.entry((space(p), size, mtime)).or_default().push(p);
        }
        let mut gone_stat: HashMap<(String, u64, i64), usize> = HashMap::new();
        for r in &gone {
            *gone_stat.entry((space(&r.path), r.size, r.mtime_ns)).or_default() += 1;
        }
        let mut ops = Vec::new();
        let mut removed_hashes = Vec::new();
        for r in &gone {
            let key = (space(&r.path), r.size, r.mtime_ns);
            match by_stat.get(&key) {
                Some(to) if to.len() == 1 && gone_stat[&key] == 1 && r.hash.is_some() => ops.push(Op::Moved(r.path.clone(), to[0].clone())),
                _ => {
                    removed_hashes.extend(r.thumb_key().map(str::to_string));
                    ops.push(Op::Removed(r.path.clone()));
                }
            }
        }
        let mut paths: Vec<&String> = present.keys().collect();
        paths.sort();
        // Read pictures whose sidecar changed (edited in another app, or deleted): made again.
        let mut edited = Vec::new();
        for p in paths {
            let (size, mtime) = present[p];
            // Unchanged rows need nothing.
            if let Some(r) = rows.get(p)
                && r.size == size
                && r.mtime_ns == mtime
                && r.state != State::Pending
            {
                if r.state == State::Ready && r.side.as_ref() != sides.get(p) {
                    edited.push(p.clone());
                }
                continue;
            }
            ops.push(Op::Found(p.clone(), size, mtime));
        }
        let mut wait = edited;
        let mut longest = Duration::ZERO;
        #[cfg(test)]
        scan_before_apply(&self.store.root);
        for chunk in ops.chunks(BATCH) {
            // Under the store lock (card 275): a Drive move renames the file and then moves its row,
            // both under this lock. Applied in between, a walk that missed the renamed file removed
            // the row (faces and names with it) before the move could carry it to its new place.
            // Only this precomputed batch is applied under it (no walks, reads, hashing or face work),
            // so a hold stays short however big the library is (card 273).
            let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let held = Instant::now();
            let r = self.db().batch(|ix| {
                let mut w = Vec::new();
                for op in chunk {
                    match op {
                        Op::Moved(from, to) => ix.moved(from, to)?,
                        // Back on disk since the walk (a Drive move undone meanwhile, card 275): kept.
                        Op::Removed(p) if self.store.full(p).exists() => {}
                        Op::Removed(p) => ix.remove(p)?,
                        Op::Found(p, size, mtime) => {
                            let Some((media, ok)) = media_of(p) else { continue };
                            // Looked at again now (card 275): the walk may have seen the empty
                            // placeholder a Drive move claims its new name with, and the move (under
                            // this lock) has since put the real picture and its row there. The walk's
                            // stale size would reset that row and hide its faces and names.
                            let Ok(m) = std::fs::metadata(self.store.full(p)) else { continue };
                            let (size, mtime) = if m.is_file() { (m.len(), mtime_ns(&m)) } else { (*size, *mtime) };
                            if ix.found(p, size, mtime, media, ok)? {
                                w.push(p.clone());
                            }
                        }
                    }
                }
                Ok(w)
            });
            let h = held.elapsed();
            longest = longest.max(h);
            LONGEST_SCAN_HOLD_US.fetch_max(h.as_micros() as u64, Ordering::AcqRel);
            drop(_g);
            match r {
                Ok(w) => wait.extend(w),
                Err(e) => eprintln!("Photos: index update failed: {e}"),
            }
        }
        if ops.len() >= BATCH {
            eprintln!("Photos: scan applied {} index changes, longest store-lock hold {} ms", ops.len(), longest.as_millis());
        }
        self.enqueue(wait, false);
        self.forget_thumbs(removed_hashes);
        self.scans_finished.fetch_add(1, Ordering::AcqRel);
        found
    }

    /// Store ids for the pictures indexed in extra folders (`<account>/starbase-mounts/...`):
    /// the Photos lists start from the store's ids, and `Store::walk` never goes into those
    /// folders, so without this they'd stay hidden until someone opened the folder in Drive.
    /// Reads the index, never the disk tree, and only once per finished scan. Under the store lock.
    pub(crate) fn give_mount_ids(&self) {
        let at = self.scans_finished.load(Ordering::Acquire);
        if self.mount_ids_at.swap(at, Ordering::AcqRel) == at {
            return;
        }
        let paths: Vec<String> = {
            let db = self.db();
            // Each account's extra folders, whether Photos is on for one of them or the whole account.
            let accounts: HashSet<String> = db.enabled().unwrap_or_default().iter().filter_map(|f| f.split('/').next().map(String::from)).collect();
            accounts
                .iter()
                .flat_map(|acct| db.in_folder(&format!("{acct}/{}", crate::mounts::DIRECTORY), true).unwrap_or_default())
                .map(|r| r.path)
                .filter(|p| crate::mounts::private_path(p))
                .collect()
        };
        if let Err(e) = self.store.give_extra_ids(&paths) {
            eprintln!("Photos: couldn't give ids to pictures in extra folders: {e}");
            self.mount_ids_at.store(0, Ordering::Release);
        }
    }

    /// Asks the scanner thread for a scan of `folder` (deep: with everything inside); `urgent`
    /// puts it first. Returns its ticket ([`Self::wait_scan`]).
    pub fn request_scan(&self, folder: &str, deep: bool, urgent: bool) -> u64 {
        let mut s = self.scans.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = s.order.iter().find(|(f, d, _)| f == folder && *d == deep).map(|x| x.2) {
            return t;
        }
        s.next += 1;
        let t = s.next;
        if urgent {
            s.order.push_front((folder.to_string(), deep, t));
        } else {
            s.order.push_back((folder.to_string(), deep, t));
        }
        drop(s);
        self.scans_wake.notify_all();
        t
    }

    /// Waits (at most `max`) for scan `ticket` to finish; true when it has.
    pub fn wait_scan(&self, ticket: u64, max: Duration) -> bool {
        let until = Instant::now() + max;
        let mut s = self.scans.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if s.done.contains(&ticket) {
                return true;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            s = self.scans_wake.wait_timeout(s, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Rescans one folder for a request (Photos mode just opened it): at most every 5 s (a
    /// whole tree: every minute). Returns the scan's ticket, or None when it was looked at just now.
    pub fn look_at(&self, folder: &str, deep: bool) -> Option<u64> {
        let key = format!("{deep}:{folder}");
        let gap = if deep { Duration::from_secs(60) } else { Duration::from_secs(5) };
        {
            let mut looked = self.looked.lock().unwrap_or_else(|e| e.into_inner());
            if looked.get(&key).is_some_and(|t| t.elapsed() < gap) {
                return None;
            }
            if looked.len() > 10_000 {
                looked.clear();
            }
            looked.insert(key, Instant::now());
        }
        Some(self.request_scan(folder, deep, true))
    }

    /// Asks for `path` to be read next (someone is waiting for its thumbnail). Returns false
    /// when it can't be (not a picture this server reads, not there, or Photos is off for it).
    pub fn hurry(&self, path: &str) -> bool {
        let Some((media, true)) = media_of(path) else { return false };
        if !self.covers(path) {
            return false;
        }
        let Some(full) = self.store.safe_file(path) else { return false };
        let Ok(m) = std::fs::symlink_metadata(&full) else { return false };
        let _ = self.db().found(path, m.len(), mtime_ns(&m), media, true);
        self.enqueue(vec![path.to_string()], true);
        true
    }

    /// Reads `path` into the index now, on the calling thread (Undo: the copies it put back must
    /// be listed when it replies). False when it isn't a picture this server reads for Photos.
    pub fn read_now(&self, path: &str) -> bool {
        if !matches!(media_of(path), Some((_, true))) || !self.covers(path) {
            return false;
        }
        self.process(path);
        self.row(path).is_some_and(|r| r.state != State::Pending)
    }

    pub fn journal(&self) -> &Arc<library::Journal> {
        &self.journal
    }

    /// Every row of the index, in one read (card 188). Tests only since card 364 slice 4a: the
    /// pages read the rows of the pictures they show ([`Self::rows_of_paths`]).
    #[cfg(test)]
    pub fn all_rows(&self) -> Vec<index::Row> {
        let rows = self.db().in_folder("", true).unwrap_or_default();
        #[cfg(test)]
        rows_read_add(&self.store.root, rows.len());
        rows
    }

    /// The rows of just these paths (card 341, P2-24). Card 364 slice 4c-1: a failed read is
    /// [`library::Unreadable`] (the page answers 503), never "no rows".
    pub(in crate::photos) fn rows_of_paths(&self, paths: &[&str]) -> Result<Vec<index::Row>, library::Unreadable> {
        #[cfg(test)]
        if library::take_fail_rows(self) {
            return Err(library::Unreadable);
        }
        let rows = self.db().rows_of_paths(paths).map_err(|_| library::Unreadable)?;
        #[cfg(test)]
        rows_read_add(&self.store.root, rows.len());
        Ok(rows)
    }

    /// [`Self::rows_of_paths`], only the path and when it was taken.
    pub(in crate::photos) fn taken_of_paths(&self, paths: &[&str]) -> Result<Vec<(String, Option<String>)>, library::Unreadable> {
        #[cfg(test)]
        if library::take_fail_rows(self) {
            return Err(library::Unreadable);
        }
        self.db().taken_of_paths(paths).map_err(|_| library::Unreadable)
    }

    /// [`Self::rows`] for a reply that must not act on a guess: a failed read is
    /// [`library::Unreadable`] (card 364 slice 4c-1), never an empty folder.
    pub(in crate::photos) fn try_rows(&self, folder: &str, deep: bool) -> Result<Vec<index::Row>, library::Unreadable> {
        #[cfg(test)]
        if library::take_fail_rows(self) {
            return Err(library::Unreadable);
        }
        self.db().in_folder(folder, deep).map_err(|_| library::Unreadable)
    }

    pub fn row(&self, path: &str) -> Option<index::Row> {
        self.db().get(path).ok().flatten()
    }

    /// A video row's length and shoot date: from the index when read before, else from the file's
    /// header (once: then kept in the index, so a restart doesn't read it again). The shoot date
    /// stands in for a missing EXIF date. Rows that aren't videos are left alone.
    pub fn video_fields(&self, r: &mut index::Row) {
        if !video::is_video(&r.media) {
            return;
        }
        if r.video.is_none() {
            let got = video::info_of(&self.store, &r.path, r.size, r.mtime_ns);
            let info = index::VideoInfo { duration: got.and_then(|i| i.duration), created: got.and_then(|i| i.created).map(routes::iso) };
            // Kept only while the file is the one read (a changed file is read again).
            let _ = self.db().video_read(&r.path, r.size, r.mtime_ns, &info);
            r.video = Some(info);
        }
        if r.meta.taken.is_none() {
            r.meta.taken = r.video.as_ref().and_then(|v| v.created.clone());
        }
    }

    /// Background fill of videos' length and date, so videos indexed before they were kept (or
    /// in folders nobody has opened) get them too. Low priority, a small batch at a time with a
    /// pause between files; videos already read are never read again (`video_read`).
    fn video_filler(self: Arc<Self>) {
        // CPU only, not idle IO: this thread takes the index lock to save each result, and an
        // idle-IO write stalled behind other disk work held it for seconds (a folder listing
        // took 8.6 s during the fill on a busy test box, 22 ms after it). The pause between
        // files already keeps the reads light.
        nice_thread();
        let nap = |d: Duration| {
            let end = Instant::now() + d;
            while !self.stopped() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
        };
        nap(Duration::from_secs(5));
        while !self.stopped() {
            if self.fill_videos(50, &|| nap(Duration::from_millis(50))) == 0 {
                nap(Duration::from_secs(60));
            }
        }
    }

    /// One batch of the background fill: up to `limit` unread videos get their header read and
    /// kept, `pause` between files. Returns how many were read (0: none left).
    fn fill_videos(&self, limit: usize, pause: &dyn Fn()) -> usize {
        let batch = self.with_db(|ix| ix.unread_videos(limit)).unwrap_or_default();
        let mut n = 0;
        for mut r in batch {
            if self.stopped() {
                break;
            }
            self.video_fields(&mut r);
            n += 1;
            pause();
        }
        n
    }

    pub fn rows(&self, folder: &str, deep: bool) -> Vec<index::Row> {
        self.db().in_folder(folder, deep).unwrap_or_default()
    }

    /// Whether the row still describes the file on disk.
    pub fn fresh(&self, r: &index::Row) -> bool {
        self.store.safe_file(&r.path).and_then(|f| std::fs::symlink_metadata(f).ok()).is_some_and(|m| m.len() == r.size && mtime_ns(&m) == r.mtime_ns)
    }

    // ------------------------------------------------------------ watching and rescans

    /// inotify on the folders Photos is on for, on a local disk only: on a network file system
    /// it would only walk the whole tree (slowly, over the network) to see this computer's own
    /// changes, and never anyone else's.
    fn start_watching(self: &Arc<Self>) {
        let state = if !self.cfg.watch {
            "off".to_string()
        } else if self.network {
            "rescans only (network storage)".to_string()
        } else {
            let me = Arc::downgrade(self);
            let handler = move |res: notify::Result<notify::Event>| {
                let Some(me) = me.upgrade() else { return };
                match res {
                    Ok(ev) if !ev.kind.is_access() => me.dirty.lock().unwrap_or_else(|e| e.into_inner()).extend(ev.paths),
                    Ok(_) => {}
                    // Events were lost (queue overflow): look at everything again.
                    Err(_) => {
                        me.dirty.lock().unwrap_or_else(|e| e.into_inner()).insert(me.store.root.clone());
                    }
                }
            };
            use notify::Watcher;
            match notify::RecommendedWatcher::new(handler, notify::Config::default().with_follow_symlinks(false)) {
                Ok(w) => {
                    *self.watcher.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
                    "inotify".to_string()
                }
                Err(e) => format!("rescans only (inotify: {e})"),
            }
        };
        *self.watching.lock().unwrap_or_else(|e| e.into_inner()) = state;
        let on = self.enabled.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for f in on {
            self.watch_folder(&f);
        }
    }

    fn watch_folder(&self, folder: &str) {
        use notify::Watcher;
        let mut w = self.watcher.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = w.as_mut()
            && let Err(e) = w.watch(&self.store.full(folder), notify::RecursiveMode::Recursive)
        {
            *self.watching.lock().unwrap_or_else(|e| e.into_inner()) = format!("inotify, with rescans for some folders ({e})");
        }
    }

    /// Card 407 tests: the watcher state text, as a failed watch leaves it.
    #[cfg(test)]
    pub(crate) fn set_watching(&self, said: &str) {
        *self.watching.lock().unwrap_or_else(|e| e.into_inner()) = said.to_string();
    }

    /// The watcher state text (test hook, card 185).
    #[cfg(test)]
    pub(crate) fn watching_now(&self) -> String {
        self.watching.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// What inotify reported since last time, as scan scopes.
    fn settle(&self) {
        #[cfg(test)]
        if tests::lagging(&self.store.root) {
            return;
        }
        let (dirty, _running): (Vec<PathBuf>, _) = {
            let mut d = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
            let running = (!d.is_empty()).then(|| self.begin_scan());
            (std::mem::take(&mut *d).into_iter().collect(), running)
        };
        if dirty.is_empty() {
            return;
        }
        let mut scopes: Vec<(String, bool)> = Vec::new();
        for p in dirty {
            let Ok(rel) = p.strip_prefix(&self.store.root) else { continue };
            let rel: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            if rel.iter().any(|c| c.starts_with('.')) {
                continue; // .starsheets (our own cache too), bins, hidden files
            }
            let rel = rel.join("/");
            // Card 345 S2: the one Photos rule's kept listing of this folder is read again.
            self.store.forget_listing(&rel);
            let is_file = std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_file());
            scopes.push((crate::store::parent_of(&rel), false));
            if !is_file {
                // A folder that appeared (moved in) or went: everything in it.
                scopes.push((rel, true));
            }
        }
        if !scopes.is_empty() {
            self.scan(&scopes);
        }
    }

    /// How often everything is rescanned.
    pub fn rescan_every(&self) -> Duration {
        Duration::from_secs(self.cfg.rescan.unwrap_or(if self.network { 600 } else { 3600 }))
    }

    /// The one thread that scans: requested scans first, then the regular rescan, then what
    /// inotify reported (every 2 s at most).
    fn scanner(self: Arc<Self>) {
        low_priority();
        let mut next_full = Instant::now();
        let mut next_settle = Instant::now();
        let mut next_copy = Instant::now() + Duration::from_secs(600);
        while !self.stop.load(Ordering::Relaxed) {
            let (job, running) = {
                let mut s = self.scans.lock().unwrap_or_else(|e| e.into_inner());
                let running = (!s.order.is_empty()).then(|| self.begin_scan());
                (s.order.pop_front(), running)
            };
            if let Some((folder, deep, ticket)) = job {
                self.scan(&[(folder.clone(), deep)]);
                let mut s = self.scans.lock().unwrap_or_else(|e| e.into_inner());
                if deep {
                    s.first.remove(&folder);
                }
                s.done.push_back(ticket);
                if s.done.len() > 256 {
                    s.done.pop_front();
                }
                drop(s);
                self.scans_wake.notify_all();
                drop(running);
                // New pictures may have faces: the face worker looks now, not after its nap.
                self.ml.poke();
                continue;
            }
            if Instant::now() >= next_full {
                self.full_scan();
                next_full = Instant::now() + self.rescan_every();
                continue;
            }
            if Instant::now() >= next_settle {
                self.settle();
                next_settle = Instant::now() + Duration::from_secs(2);
            }
            // A missed nightly copy (no backup set up, or the server was off): made when idle.
            if Instant::now() >= next_copy {
                next_copy = Instant::now() + Duration::from_secs(600);
                let idle = self.queued() == (0, 0) && self.scans.lock().unwrap_or_else(|e| e.into_inner()).order.is_empty();
                if idle && index_copy::newest_age(&self.cache.join("index.sqlite")).is_none_or(|a| a > index_copy::STALE) {
                    let _ = self.copy_index();
                }
            }
            let s = self.scans.lock().unwrap_or_else(|e| e.into_inner());
            if s.order.is_empty() {
                let _ = self.scans_wake.wait_timeout(s, Duration::from_secs(2));
            }
        }
    }

    /// Rescans every folder Photos is on for, then clears out thumbnails no picture uses and
    /// keeps the cache within its size.
    /// Whether any scan (full, requested or from the file watcher) is running.
    fn scan_busy(&self) -> bool {
        self.scanning.load(Ordering::SeqCst) || self.scans_running.load(Ordering::SeqCst) > 0
    }

    /// Marks a requested or watcher scan as running until the guard drops. Taken BEFORE the job
    /// is taken from its queue, so a looker sees the job in the queue or the scan running.
    fn begin_scan(&self) -> ScanRunning<'_> {
        self.scans_running.fetch_add(1, Ordering::SeqCst);
        ScanRunning(&self.scans_running)
    }

    pub fn full_scan(&self) {
        self.scanning.store(true, Ordering::Relaxed);
        let (started, t) = (now_secs(), Instant::now());
        self.follow_libraries();
        let on: Vec<(String, bool)> = self.enabled.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|f| (f.clone(), true)).collect();
        let found = if on.is_empty() { 0 } else { self.scan(&on) };
        // Card 345 S2 (data review #1200): every kept folder listing is read again after a full
        // rescan, so a file a listing missed (mid-rename, a remount) shows again by itself.
        self.store.forget_all_listings();
        *self.last_scan.lock().unwrap_or_else(|e| e.into_inner()) = Some((started, t.elapsed().as_secs_f64(), found));
        self.scanning.store(false, Ordering::Relaxed);
        self.clear_unused();
    }

    /// Deletes kept thumbnails of content no picture has now (older than 10 minutes, so one
    /// just made for a picture not yet marked done stays) and of older renderers; then, while
    /// the cache is over its size, the least recently shown. Counts the cache's size.
    fn clear_unused(&self) {
        let Ok(used) = self.db().thumb_keys() else { return };
        if let Some(n) = self.clear_dir(&used, "thumbs", self.cfg.cache_cap) {
            self.cache_bytes.store(n, Ordering::Relaxed);
        }
        // The JPEG screen copies: their own folder and cap, so they never push thumbnails out.
        if let Some(n) = self.clear_dir(&used, "screen", SCREEN_JPEG_CAP) {
            self.screen_jpeg_bytes.store(n, Ordering::Relaxed);
        }
        // Look-alike sketches of contents no picture has now. "Not duplicates" and "Keep all"
        // marks are never swept (card 332 S4): they are choices, a restore brings their pictures
        // back, and hiding is decided against the groups there now.
        let _ = lookalike::sweep(&self.db());
    }

    /// [`Self::clear_unused`] for one folder of the cache, kept under `cap`: its size after.
    fn clear_dir(&self, used: &HashSet<String>, dir: &str, cap: u64) -> Option<u64> {
        let dirs = std::fs::read_dir(self.cache.join(dir)).ok()?;
        let mut kept: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for d in dirs.flatten() {
            let Ok(files) = std::fs::read_dir(d.path()) else { continue };
            for f in files.flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                let mut parts = name.splitn(3, '-');
                let (hash, render) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let Ok(m) = f.metadata() else { continue };
                let when = m.modified().unwrap_or(UNIX_EPOCH);
                let old = when.elapsed().unwrap_or_default() > Duration::from_secs(600);
                if old && (!used.contains(hash) || render != decode::RENDER) {
                    let _ = std::fs::remove_file(f.path());
                } else {
                    kept.push((when, m.len(), f.path()));
                }
            }
        }
        let mut total: u64 = kept.iter().map(|k| k.1).sum();
        if total > cap {
            // Down to 90%, so it isn't done again for every new thumbnail.
            kept.sort();
            for (_, n, p) in kept {
                if total <= cap / 10 * 9 {
                    break;
                }
                if std::fs::remove_file(p).is_ok() {
                    total -= n;
                }
            }
        }
        Some(total)
    }

    /// For GET /api/photos/status (the server's owner). The picture numbers leave the shared
    /// drives out: the owner need not be in them, and learns no number of theirs (card 585).
    pub fn status(&self) -> Value {
        let (queued, working) = self.queued();
        let [_, ready, failed, unsupported] =
            if self.store.spaces { self.db().counts_without_drives() } else { self.db().counts() }.unwrap_or_default();
        let (pending, hidden) = self.not_read_of(|p| !self.in_drive(p));
        let last = *self.last_scan.lock().unwrap_or_else(|e| e.into_inner());
        json!({
            "queued": queued,
            "working": working,
            "scanning": self.scan_busy(),
            "folders": self.enabled.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            "pictures": { "pending": pending, "hidden": hidden, "ready": ready, "failed": failed, "unsupported": unsupported },
            "made_since_start": self.made.load(Ordering::Relaxed),
            "video_header_reads_since_start": video::header_reads(),
            "workers": self.cfg.workers,
            "child_memory_mb": self.cfg.child_memory / 1024 / 1024,
            "isolation": if WORKER_EXE.get().is_some() { "process" } else { "thread" },
            "watching": self.watching.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            "network_storage": self.network,
            "rescan_seconds": self.rescan_every().as_secs(),
            "cache": { "folder": self.cache.display().to_string(), "bytes": self.cache_bytes.load(Ordering::Relaxed), "cap": self.cfg.cache_cap },
            "screen": { "best": if jxl::available() { "jxl" } else { "jpeg" }, "jpeg_bytes": self.screen_jpeg_bytes.load(Ordering::Relaxed), "jpeg_cap": SCREEN_JPEG_CAP },
            "last_rescan": match last {
                Some((at, secs, files)) => json!({ "started": at, "seconds": (secs * 10.0).round() / 10.0, "files": files }),
                None => Value::Null,
            },
        })
    }

    /// Waits (at most `max`) until `path` has been read (or failed); false on running out of time.
    pub fn wait_for(&self, path: &str, max: Duration) -> bool {
        let until = Instant::now() + max;
        loop {
            if let Some(r) = self.row(path)
                && r.state != State::Pending
            {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

/// The index lock as [`Photos::db`] hands it out: it records on this thread where it was taken
/// until it is dropped, so a second take on the same thread is caught (card 331 B6).
pub(crate) struct DbGuard<'a> {
    g: std::sync::MutexGuard<'a, Index>,
    key: usize,
}

impl std::ops::Deref for DbGuard<'_> {
    type Target = Index;
    fn deref(&self) -> &Index {
        &self.g
    }
}

impl std::ops::DerefMut for DbGuard<'_> {
    fn deref_mut(&mut self) -> &mut Index {
        &mut self.g
    }
}

impl Drop for DbGuard<'_> {
    fn drop(&mut self) {
        lock_guard::released(self.key);
    }
}

/// Which index locks this thread holds, and where each was taken.
mod lock_guard {
    use std::cell::RefCell;
    use std::panic::Location;

    thread_local! {
        static HELD: RefCell<Vec<(usize, &'static Location<'static>)>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn holder(key: usize) -> Option<&'static Location<'static>> {
        HELD.with(|h| h.borrow().iter().find(|(k, _)| *k == key).map(|(_, at)| *at))
    }

    pub(super) fn taken(key: usize, at: &'static Location<'static>) {
        HELD.with(|h| h.borrow_mut().push((key, at)));
    }

    pub(super) fn released(key: usize) {
        // try_with: a guard dropped while the thread itself is ending has nothing left to clear.
        let _ = HELD.try_with(|h| {
            let mut h = h.borrow_mut();
            if let Some(i) = h.iter().rposition(|(k, _)| *k == key) {
                h.remove(i);
            }
        });
    }
}

#[cfg(test)]
mod screen_tests;
#[cfg(test)]
mod small_loops_tests;
#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;

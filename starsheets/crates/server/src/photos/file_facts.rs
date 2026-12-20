//! Card 390 S2: the details files (sidecars) a Look-alikes build needs, each read ONCE per build,
//! 8 at a time (the date reads' lanes and their one server-wide cap, `real_taken::in_lanes`),
//! before the group loop. Today's code read a sidecar up to five times per picture, one by one,
//! on the async threads.
//!
//! What is read is never more than a picture of the page's own rows (files the asking person may
//! open). Only the facts worked out from each sidecar are held for this build, never its bytes
//! (card 364: memory). Card 390 S3b: a sidecar of at most 16 KB is kept, as bytes, in the photos
//! index (`side_facts`), keyed by its row's `side`; a later gather works its facts out from those
//! bytes with today's helpers instead of reading the file (only during the gather: dropped after).
//! Every place that used to read a sidecar now
//! asks here, with ITS OWN gate unchanged (review MUST 5): a fact is used only where today's
//! code would have read the file, with the meaning today's helper gave its read:
//! `details` = `edits::details_file`, `hold` = `dups_keep::sidecar_hold`, the print =
//! `lookalike_keep::read_side` as Keep's snapshot print (`print`), stage B's read = `people`. A path that was not gathered is read
//! there and then, as before (never guessed). A failed read keeps today's meaning: not known.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use sha2::{Digest, Sha256};

use super::side_facts;
use super::sidecar::{self, Folder, OnDisk};
use crate::store::Store;

/// What one picture's details file (sidecar) told, worked out in its lane. The bytes are dropped
/// at once (card 364, memory: up to 256 KB each, for every grouped picture, for the whole build):
/// only what a site asks for stays.
struct Fact {
    /// Its folder opened (else not known).
    opened: bool,
    /// It could be read (`false` with `opened`: not known, never "none").
    read: bool,
    /// The folder takes a write (`edits::read_only_of`).
    room: bool,
    /// It has a typed date (`sidecar_meta::read(..).taken`).
    typed: bool,
    /// It holds Starbase edits (`dups_keep::edited_or_rated` = EDITED).
    edited: bool,
    /// A rating other than 0 (`dups_keep::rated`).
    rated: bool,
    /// Its sha256 (hex), the part of Keep's snapshot print; `None` it has none.
    sha: Option<String>,
    /// The people names its Keep records hold (only when the build asked for them).
    people: Vec<String>,
    /// The raw bytes kept. Always empty (mutant: kept); counted in `G1_kept_bytes`.
    raw: Vec<u8>,
}

impl Fact {
    fn size(&self) -> usize {
        std::mem::size_of::<Fact>() + self.sha.as_ref().map_or(0, String::len) + self.people.iter().map(String::len).sum::<usize>() + self.raw.len()
    }
}

/// `edits::details_file` as a build uses it: whether the folder takes a write and the file could
/// be read, and its typed date (`None`: not known; `Some(false)`: it has none or no date).
pub(super) struct Detail {
    pub writable: bool,
    pub typed: Option<bool>,
    /// The details file holds Starbase edits.
    pub edited: bool,
}

/// The sidecars of one build, by store path, and what gathering them cost.
#[derive(Default)]
pub(super) struct Facts {
    map: HashMap<String, Fact>,
    want_people: bool,
    files: usize,
    reads: usize,
    fail: usize,
    bytes: u64,
    read_ms: u64,
    wall_ms: u64,
    lanes: usize,
    /// Facts asked for (each was one sidecar read in today's code).
    uses: AtomicUsize,
    /// Asked for but not gathered: read there and then.
    late: AtomicUsize,
    /// Card 390 S3b: answered from the bytes kept in the index (no file read).
    stored: usize,
    /// Kept in the index by this build.
    stored_new: usize,
    /// A kept copy for another key (the row's details file changed since): read live.
    stale: usize,
    /// Read live, too big to keep.
    live: usize,
    /// Read live with a row key and small enough to keep (0 on a build after the first).
    misses: usize,
    /// This build's folder listings (both gathers).
    lists: Lists,
}

/// What one gathered details file cost: read live, or answered from its kept bytes.
#[derive(Clone, Copy, PartialEq)]
enum How {
    /// Read from the disk (the folder may not have opened).
    Live,
    /// Read from the disk, too big to keep (over `side_facts::MAX_STORED`).
    Big,
    /// Worked out from the bytes kept in the index (no file read).
    Kept,
}

/// The facts of one details file from its bytes (`d`: `None` there is none), with TODAY's
/// helpers (review MUST 3a: nothing worked out is ever kept, only the bytes).
fn fact_of(read: bool, room: bool, d: Option<&[u8]>, people: bool) -> Fact {
    let raw: Vec<u8> = Vec::new();
    Fact {
        opened: true,
        read,
        room,
        typed: d.is_some_and(|d| super::sidecar_meta::read(d).taken.is_some()),
        edited: d.is_some_and(|d| super::dups_keep::edited_or_rated(d) == Some(super::dups_keep::EDITED)),
        rated: d.is_some_and(super::dups_keep::rated),
        sha: d.map(|d| hex::encode(Sha256::digest(d))),
        people: if people { super::keep_merge::keep_people(d) } else { Vec::new() },
        raw,
    }
}

/// A details file whose folder could not be opened: not known.
fn not_opened() -> Fact {
    Fact { opened: false, read: false, room: false, typed: false, edited: false, rated: false, sha: None, people: Vec::new(), raw: Vec::new() }
}

/// One write check per folder (`read_only_of`, as `details_file` asks it).
fn room_of(dir: &Folder, folder: &str, rooms: &Mutex<HashMap<String, bool>>) -> bool {
    let known = rooms.lock().unwrap_or_else(|e| e.into_inner()).get(folder).copied();
    known.unwrap_or_else(|| {
        let room = super::edits::read_only_of(dir, folder).is_none();
        rooms.lock().unwrap_or_else(|e| e.into_inner()).insert(folder.to_string(), room);
        room
    })
}

/// Reads one picture's details file: one folder open, one read (today's helpers' two steps), and
/// works out its facts. Returns them with the bytes read, and what to keep in the index: only
/// for a `key` (the photos row's `side`) that the read's own stat equals (review SHOULD 1), "none"
/// only when the row records none, never a failed read, never one over `MAX_STORED`.
fn read_one(
    st: &Store,
    path: &str,
    key: Option<&Option<String>>,
    rooms: &Mutex<HashMap<String, bool>>,
    people: bool,
) -> (Fact, u64, How, Option<side_facts::Kept>) {
    let (folder, name) = super::index::split(path);
    let Some(dir) = Folder::open(st, folder) else {
        return (not_opened(), 0, How::Live, None);
    };
    #[cfg(test)]
    super::edits::count_details_read(&st.root, path);
    let read = dir.read(&sidecar::name_for(name));
    let bytes = read.as_ref().ok().and_then(|d| d.as_ref()).map_or(0, |d| d.bytes.len() as u64);
    let room = room_of(&dir, folder, rooms);
    let d = read.as_ref().ok().and_then(|d| d.as_ref());
    let fact = fact_of(read.is_ok(), room, d.map(|d| d.bytes.as_slice()), people);
    let big = matches!(read, Err(sidecar::SideError::TooBig)) || bytes as usize > side_facts::MAX_STORED;
    let keep = match (key, read) {
        (Some(None), Ok(None)) => Some(side_facts::Kept { side: None, bytes: None }),
        (Some(Some(k)), Ok(Some(OnDisk { bytes, stat }))) if &stat == k && bytes.len() <= side_facts::MAX_STORED => {
            Some(side_facts::Kept { side: Some(stat), bytes: Some(bytes) })
        }
        _ => None,
    };
    (fact, bytes, if big { How::Big } else { How::Live }, keep)
}

/// The details files a folder lists now, by name: `true` a plain file (a link or anything else:
/// `false`). Not listable (or an entry not readable): `None`.
type Listing = Option<Arc<HashMap<String, bool>>>;

/// The folder listings of ONE build, shared by both its gathers (stage B's people rows, then the
/// date stage's page rows): each folder is listed at most once per build; lanes asking for the
/// same folder at the same moment wait for that one listing (data review at 82fcd4ec, MUST 1).
/// The listing is the directory read alone (names and kinds: no stat per entry, so a details
/// file's size and time are not compared here: SHOULD 2 left out, the row's key stands).
#[derive(Default)]
pub(super) struct Lists {
    map: Mutex<HashMap<String, Arc<OnceLock<Listing>>>>,
    /// Folder listings done (`G_listings`).
    listings: AtomicUsize,
    /// Entries those listings saw (`G_listed`).
    listed: AtomicUsize,
}

impl Lists {
    pub(super) fn get(&self, st: &Store, folder: &str) -> Listing {
        let cell = self.map.lock().unwrap_or_else(|e| e.into_inner()).entry(folder.to_string()).or_default().clone();
        cell.get_or_init(|| self.list(st, folder)).clone()
    }

    fn list(&self, st: &Store, folder: &str) -> Listing {
        self.listings.fetch_add(1, Ordering::Relaxed);
        #[cfg(test)]
        hook::slow_listing(&st.root);
        let read = || -> std::io::Result<HashMap<String, bool>> {
            let mut out = HashMap::new();
            for e in std::fs::read_dir(st.full(folder))? {
                let e = e?;
                self.listed.fetch_add(1, Ordering::Relaxed);
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(".xmp") {
                    out.insert(name, e.file_type()?.is_file());
                }
            }
            Ok(out)
        };
        read().ok().map(Arc::new)
    }

    /// (listings done, entries seen).
    pub(super) fn counts(&self) -> (usize, usize) {
        (self.listings.load(Ordering::Relaxed), self.listed.load(Ordering::Relaxed))
    }
}

/// Paths gathered at a time: the kept bytes loaded, and the new ones stored, per part (review
/// SHOULD 3: at most 512 x 16 KB = 8 MB held, the index lock held for one part's selects or
/// one part's transaction only). Tests use parts of 5, so every gather of a few pictures crosses
/// parts (answers and counts the same).
const PART: usize = if cfg!(test) { 5 } else { 512 };

/// One picture's facts from its kept bytes: no details file is read. Used only when the folder
/// lists the details file as the copy says (a plain file for kept bytes, nothing for "none"):
/// one that appeared, went, or became a link since (another program, before the index's walk
/// noticed) is read live (`None`); so is any folder that can't be listed. Its folder must still
/// open (once per folder per build) and its write check is the folder's, as for a live read.
fn from_kept(
    st: &Store,
    path: &str,
    kept: &side_facts::Kept,
    rooms: &Mutex<HashMap<String, bool>>,
    lists: &Lists,
    people: bool,
) -> Option<Fact> {
    let (folder, name) = super::index::split(path);
    let list = lists.get(st, folder)?;
    match (&kept.bytes, list.get(&sidecar::name_for(name))) {
        (None, None) | (Some(_), Some(true)) => {}
        _ => return None,
    }
    let known = rooms.lock().unwrap_or_else(|e| e.into_inner()).get(folder).copied();
    let room = match known {
        Some(r) => r,
        None => match Folder::open(st, folder) {
            Some(dir) => room_of(&dir, folder, rooms),
            None => return Some(not_opened()),
        },
    };
    Some(fact_of(true, room, kept.bytes.as_deref(), people))
}

impl Facts {
    /// A build that also wants the people names of the Keep records (stage B).
    pub(super) fn with_people() -> Facts {
        Facts { want_people: true, ..Facts::default() }
    }

    /// Reads the details file of every path not gathered yet, in `lanes` lanes (the date reads'
    /// server-wide cap). If a lane panics NOTHING of this gather is kept (not only its own
    /// paths): each fact is then read when asked.
    /// Paths without a row key are always read live and never kept (tests only since S3b).
    #[cfg(test)]
    pub(super) fn gather(&mut self, st: &Store, paths: &[String], lanes: usize) {
        let items: Vec<(&String, Option<&Option<String>>)> = paths.iter().map(|p| (p, None)).collect();
        self.gather_with(st, items, lanes);
    }

    /// Card 390 S3b: `gather` of the page's rows, each with its photos row's details-file key
    /// (`Row.side`): a details file kept in the index under that same key is not read again; one
    /// read live under it is kept (one transaction per part of `PART` paths, after its reads).
    pub(super) fn gather_rows(&mut self, st: &Store, rows: &[&super::index::Row], lanes: usize) {
        let items: Vec<(&String, Option<&Option<String>>)> = rows.iter().map(|r| (&r.path, Some(&r.side))).collect();
        self.gather_with(st, items, lanes);
    }

    fn gather_with(&mut self, st: &Store, items: Vec<(&String, Option<&Option<String>>)>, lanes: usize) {
        let t = Instant::now();
        let mut todo: Vec<(&String, Option<&Option<String>>)> = items.into_iter().filter(|p| !self.map.contains_key(p.0.as_str())).collect();
        todo.sort_by(|a, b| a.0.cmp(b.0));
        todo.dedup_by(|a, b| a.0 == b.0);
        let svc = todo.iter().any(|p| p.1.is_some()).then(|| super::service(st)).flatten();
        let (rooms, lists, people) = (Mutex::new(HashMap::new()), &self.lists, self.want_people);
        let mut done = Some(Vec::with_capacity(todo.len()));
        for part in todo.chunks(PART) {
            // The kept copies of this part's keyed paths, the index held for the selects only.
            // Not readable (or Photos off): none, every one is read live as before.
            let kept = svc.as_ref().map_or_else(HashMap::new, |s| {
                let keyed: Vec<&str> = part.iter().filter(|p| p.1.is_some()).map(|p| p.0.as_str()).collect();
                s.with_db(|ix| side_facts::load(ix, &keyed)).unwrap_or_else(|e| {
                    eprintln!("photos: kept details files not read ({e}); reading them");
                    HashMap::new()
                })
            });
            let got = super::real_taken::in_lanes(part.len(), lanes, |i| {
                let t = Instant::now();
                let (path, key) = part[i];
                let hit = key.and_then(|k| kept.get(path.as_str()).filter(|s| &s.side == k));
                if let Some(fact) = hit.and_then(|s| from_kept(st, path, s, &rooms, lists, people)) {
                    return (fact, 0, How::Kept, None, t.elapsed().as_millis() as u64);
                }
                let (fact, bytes, how, keep) = read_one(st, path, key, &rooms, people);
                (fact, bytes, how, keep, t.elapsed().as_millis() as u64)
            });
            let Some(got) = got else {
                done = None;
                break;
            };
            let Some(all) = done.as_mut() else { break };
            let mut new = Vec::new();
            for (&(path, key), (fact, bytes, how, keep, ms)) in part.iter().zip(got) {
                new.extend(keep.map(|k| (path.clone(), k)));
                all.push((path, key, kept.contains_key(path.as_str()), (fact, bytes, how, ms)));
            }
            drop(kept);
            // This part's new copies in one transaction, after its reads.
            if let Some(s) = svc.as_ref().filter(|_| !new.is_empty()) {
                self.stored_new += s.with_db(|ix| side_facts::store(ix, &new)).unwrap_or_else(|e| {
                    eprintln!("photos: details files not kept ({e})");
                    0
                });
            }
        }
        self.wall_ms += t.elapsed().as_millis() as u64;
        self.lanes = self.lanes.max(lanes.clamp(1, 16).min(todo.len().max(1)));
        let Some(done) = done else { return };
        for (path, key, was_kept, (fact, bytes, how, ms)) in done {
            self.files += 1;
            if how == How::Kept {
                self.stored += 1;
            } else {
                match (fact.opened, fact.read) {
                    (true, true) => self.reads += 1,
                    (true, false) => (self.reads, self.fail) = (self.reads + 1, self.fail + 1),
                    (false, _) => self.fail += 1,
                }
                self.stale += usize::from(key.is_some() && was_kept);
                match how {
                    How::Big => self.live += 1,
                    _ => self.misses += usize::from(key.is_some()),
                }
            }
            (self.bytes, self.read_ms) = (self.bytes + bytes, self.read_ms + ms);
            self.map.insert(path.clone(), fact);
        }
    }

    /// Runs `f` on the fact of `path`: gathered, else read now (as today's code did).
    fn with<R>(&self, st: &Store, path: &str, kind: &'static str, f: impl FnOnce(&Fact) -> R) -> R {
        self.uses.fetch_add(1, Ordering::Relaxed);
        #[cfg(test)]
        hook::used(&st.root, path, kind);
        #[cfg(not(test))]
        let _ = kind;
        match self.map.get(path) {
            Some(s) => f(s),
            None => {
                self.late.fetch_add(1, Ordering::Relaxed);
                f(&read_one(st, path, None, &Mutex::new(HashMap::new()), self.want_people).0)
            }
        }
    }

    /// `edits::details_file` of `path`. `site` names the call site (tests count uses per site:
    /// "details" the page's own-and-editable files, "keeper" the stack keeper, "date" the date stage).
    pub(super) fn details(&self, st: &Store, path: &str, site: &'static str) -> Detail {
        self.with(st, path, site, |s| {
            let known = s.opened && s.read;
            Detail { writable: s.room && known, typed: known.then_some(s.typed), edited: known && s.edited }
        })
    }

    /// `dups_keep::sidecar_hold` of `path`.
    pub(super) fn hold(&self, st: &Store, path: &str) -> Option<&'static str> {
        use super::dups_keep::{RATED, UNCHECKED};
        self.with(st, path, "hold", |s| if !s.opened || !s.read { Some(UNCHECKED) } else { s.rated.then_some(RATED) })
    }

    /// `lookalike_keep::side_print` of `path` as the page shows it (`None`: not known).
    pub(super) fn print(&self, st: &Store, path: &str, edited: bool) -> Option<String> {
        self.with(st, path, "print", |s| (s.opened && s.read).then(|| super::lookalike_keep::side_print_of(edited, s.sha.as_deref())))
    }

    /// `keep_merge::keep_people` of the Keep records of `path` (none when not known). The build
    /// must have been made `with_people`.
    pub(super) fn people(&self, st: &Store, path: &str) -> Vec<String> {
        self.with(st, path, "people", |s| s.people.clone())
    }

    /// What the facts held on to, in bytes (sizes of the facts, not of the sidecars read).
    fn kept_bytes(&self) -> usize {
        self.map.values().map(Fact::size).sum()
    }

    /// Tests only: how many facts hold raw sidecar bytes.
    #[cfg(test)]
    pub(super) fn raw_buffers(&self) -> usize {
        self.map.values().filter(|f| !f.raw.is_empty()).count()
    }

    /// The sidecar part of the `lookalikes stages` line (no names, no paths). `G1_overlap` near
    /// `G1_lanes` = the lanes overlap. `reads_saved` = today's reads (one per fact asked for)
    /// less this build's (gathered and late): below 0 when more was gathered than asked for.
    pub(super) fn line(&self) -> String {
        let (uses, late) = (self.uses.load(Ordering::Relaxed), self.late.load(Ordering::Relaxed));
        let overlap = self.read_ms as f64 / self.wall_ms.max(1) as f64;
        format!(
            "G1_files={} G1_reads={} G1_fail={} G1_bytes={} G1_read_ms={} G1_overlap={overlap:.1} G1_lanes={} G1_uses={uses} G1_late={late} G1_kept_bytes={} reads_saved={} G_stored={} G_stored_new={} G_stale={} G_live={} G_misses={} G_listings={} G_listed={}",
            self.files,
            self.reads,
            self.fail,
            self.bytes,
            self.read_ms,
            self.lanes,
            self.kept_bytes(),
            uses as i64 - (self.files + late) as i64,
            self.stored,
            self.stored_new,
            self.stale,
            self.live,
            self.misses,
            self.lists.counts().0,
            self.lists.counts().1
        )
    }
}

/// Tests only: which facts a build used, per library, path and kind.
#[cfg(test)]
pub(super) mod hook {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    static USED: Mutex<Vec<(PathBuf, String, &'static str)>> = Mutex::new(Vec::new());
    static SLOW: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    /// Every folder listing of this library takes 50 ms (lanes asking at once then overlap).
    pub(crate) fn slow_listings(root: &Path) {
        SLOW.lock().unwrap_or_else(|e| e.into_inner()).push(root.to_path_buf());
    }

    pub(super) fn slow_listing(root: &Path) {
        if SLOW.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|r| r == root) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    pub(super) fn used(root: &Path, path: &str, kind: &'static str) {
        USED.lock().unwrap_or_else(|e| e.into_inner()).push((root.to_path_buf(), path.to_string(), kind));
    }

    /// How often the fact `kind` ("details", "hold", "bytes") of `path` was used so far.
    pub(crate) fn uses(root: &Path, path: &str, kind: &str) -> usize {
        USED.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|u| u.0 == root && u.1 == path && u.2 == kind).count()
    }
}

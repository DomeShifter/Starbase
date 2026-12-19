//! Card 390 S2: the details files (sidecars) a Look-alikes build needs, each read ONCE per build,
//! 8 at a time (the date reads' lanes and their one server-wide cap, `real_taken::in_lanes`),
//! before the group loop. Today's code read a sidecar up to five times per picture, one by one,
//! on the async threads.
//!
//! What is read is never more than a picture of the page's own rows (files the asking person may
//! open). The bytes are held only for this build. Every place that used to read a sidecar now
//! asks here, with ITS OWN gate unchanged (review MUST 5): a fact is used only where today's
//! code would have read the file, with the meaning today's helper gave its read:
//! `details` = `edits::details_file`, `hold` = `dups_keep::sidecar_hold`, `bytes` =
//! `lookalike_keep::read_side` (and stage B's read). A path that was not gathered is read
//! there and then, as before (never guessed). A failed read keeps today's meaning: not known.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use super::sidecar::{self, Folder, OnDisk};
use crate::store::Store;

/// One picture's details file as one read found it.
enum Side {
    /// Its folder did not open (gone, a link, no access): not known.
    NoFolder,
    /// The folder opened. `read`: `Ok(None)` it has none, `Ok(Some)` its bytes, `Err` it could not
    /// be read (not known, never "none"). `room`: the folder takes a write (`edits::read_only_of`).
    Opened { read: Result<Option<OnDisk>, ()>, room: bool },
}

/// The sidecars of one build, by store path, and what gathering them cost.
#[derive(Default)]
pub(super) struct Facts {
    map: HashMap<String, Side>,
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
}

/// Reads one picture's details file: one folder open, one read (today's helpers' two steps).
fn read_one(st: &Store, path: &str, rooms: &Mutex<HashMap<String, bool>>) -> (Side, u64) {
    let (folder, name) = super::index::split(path);
    let Some(dir) = Folder::open(st, folder) else { return (Side::NoFolder, 0) };
    #[cfg(test)]
    super::edits::count_details_read(&st.root, path);
    let read = dir.read(&sidecar::name_for(name)).map_err(|_| ());
    let bytes = read.as_ref().ok().and_then(|d| d.as_ref()).map_or(0, |d| d.bytes.len() as u64);
    // One write check per folder (`read_only_of`, as `details_file` asks it).
    let known = rooms.lock().unwrap_or_else(|e| e.into_inner()).get(folder).copied();
    let room = known.unwrap_or_else(|| {
        let room = super::edits::read_only_of(&dir, folder).is_none();
        rooms.lock().unwrap_or_else(|e| e.into_inner()).insert(folder.to_string(), room);
        room
    });
    (Side::Opened { read, room }, bytes)
}

impl Facts {
    /// Reads the details file of every path not gathered yet, in `lanes` lanes (the date reads'
    /// server-wide cap). A lane that panics leaves its paths out: they are read when asked.
    pub(super) fn gather(&mut self, st: &Store, paths: &[String], lanes: usize) {
        let t = Instant::now();
        let mut todo: Vec<&String> = paths.iter().filter(|p| !self.map.contains_key(p.as_str())).collect();
        todo.sort();
        todo.dedup();
        let rooms = Mutex::new(HashMap::new());
        let got = super::real_taken::in_lanes(todo.len(), lanes, |i| {
            let t = Instant::now();
            let (side, bytes) = read_one(st, todo[i], &rooms);
            (side, bytes, t.elapsed().as_millis() as u64)
        });
        self.wall_ms += t.elapsed().as_millis() as u64;
        self.lanes = self.lanes.max(lanes.clamp(1, 16).min(todo.len().max(1)));
        let Some(got) = got else { return };
        for (path, (side, bytes, ms)) in todo.into_iter().zip(got) {
            self.files += 1;
            match &side {
                Side::Opened { read: Ok(_), .. } => self.reads += 1,
                Side::Opened { read: Err(_), .. } => (self.reads, self.fail) = (self.reads + 1, self.fail + 1),
                Side::NoFolder => self.fail += 1,
            }
            (self.bytes, self.read_ms) = (self.bytes + bytes, self.read_ms + ms);
            self.map.insert(path.clone(), side);
        }
    }

    /// Runs `f` on the fact of `path`: gathered, else read now (as today's code did).
    fn with<R>(&self, st: &Store, path: &str, kind: &'static str, f: impl FnOnce(&Side) -> R) -> R {
        self.uses.fetch_add(1, Ordering::Relaxed);
        #[cfg(test)]
        hook::used(&st.root, path, kind);
        #[cfg(not(test))]
        let _ = kind;
        match self.map.get(path) {
            Some(s) => f(s),
            None => {
                self.late.fetch_add(1, Ordering::Relaxed);
                f(&read_one(st, path, &Mutex::new(HashMap::new())).0)
            }
        }
    }

    /// `edits::details_file` of `path`. `site` names the call site (tests count uses per site:
    /// "details" the page's own-and-editable files, "keeper" the stack keeper, "date" the date stage).
    pub(super) fn details(&self, st: &Store, path: &str, site: &'static str) -> super::edits::DetailsFile {
        self.with(st, path, site, |s| match s {
            Side::NoFolder => super::edits::DetailsFile { writable: false, side: None },
            Side::Opened { read, room } => {
                let side = read.as_ref().ok().map(|d| d.as_ref().map(|d| OnDisk { bytes: d.bytes.clone(), stat: d.stat.clone() }));
                super::edits::DetailsFile { writable: *room && side.is_some(), side }
            }
        })
    }

    /// `dups_keep::sidecar_hold` of `path`.
    pub(super) fn hold(&self, st: &Store, path: &str) -> Option<&'static str> {
        use super::dups_keep::{RATED, UNCHECKED, rated};
        self.with(st, path, "hold", |s| match s {
            Side::NoFolder | Side::Opened { read: Err(_), .. } => Some(UNCHECKED),
            Side::Opened { read: Ok(Some(d)), .. } => rated(&d.bytes).then_some(RATED),
            Side::Opened { read: Ok(None), .. } => None,
        })
    }

    /// `f` of the details file's bytes as `lookalike_keep::read_side` gives them: `None` not
    /// known, `Some(None)` it has none.
    pub(super) fn bytes<R>(&self, st: &Store, path: &str, f: impl FnOnce(Option<Option<&[u8]>>) -> R) -> R {
        self.with(st, path, "bytes", |s| match s {
            Side::NoFolder | Side::Opened { read: Err(_), .. } => f(None),
            Side::Opened { read: Ok(d), .. } => f(Some(d.as_ref().map(|d| d.bytes.as_slice()))),
        })
    }

    /// The sidecar part of the `lookalikes stages` line (no names, no paths). `G1_overlap` near
    /// `G1_lanes` = the lanes overlap. `reads_saved` = today's reads (one per fact asked for)
    /// less this build's (gathered and late): below 0 when more was gathered than asked for.
    pub(super) fn line(&self) -> String {
        let (uses, late) = (self.uses.load(Ordering::Relaxed), self.late.load(Ordering::Relaxed));
        let overlap = self.read_ms as f64 / self.wall_ms.max(1) as f64;
        format!(
            "G1_files={} G1_reads={} G1_fail={} G1_bytes={} G1_read_ms={} G1_overlap={overlap:.1} G1_lanes={} G1_uses={uses} G1_late={late} reads_saved={}",
            self.files,
            self.reads,
            self.fail,
            self.bytes,
            self.read_ms,
            self.lanes,
            uses as i64 - (self.files + late) as i64
        )
    }
}

/// Tests only: which facts a build used, per library, path and kind.
#[cfg(test)]
pub(super) mod hook {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    static USED: Mutex<Vec<(PathBuf, String, &'static str)>> = Mutex::new(Vec::new());

    pub(super) fn used(root: &Path, path: &str, kind: &'static str) {
        USED.lock().unwrap_or_else(|e| e.into_inner()).push((root.to_path_buf(), path.to_string(), kind));
    }

    /// How often the fact `kind` ("details", "hold", "bytes") of `path` was used so far.
    pub(crate) fn uses(root: &Path, path: &str, kind: &str) -> usize {
        USED.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|u| u.0 == root && u.1 == path && u.2 == kind).count()
    }
}

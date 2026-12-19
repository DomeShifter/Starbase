//! Card 368 S4a-4: is the date the photos index holds for a picture a real taken date, or
//! only the date the file was last SAVED?
//!
//! The index reads a picture's date with `decode::exif_meta`: DateTimeOriginal, else
//! DateTimeDigitized, else DateTime (the saved date), so Photos can sort a picture that records
//! nothing better. Keep never copies a saved date as a date taken (card 260; card 368 spec E2):
//! it reads the disk with `decode::exif_meta_real`. The Look-alikes page reads the index, so
//! for the pictures of its groups it asks here, and here the picture is read with the SAME
//! `exif_meta_real` Keep uses. A saved date is then no date on the page, as it is in Keep.
//!
//! The answer is kept per file under its size and time as the index holds them, so working the
//! page out again reads only files that changed. It holds two dates per file and nothing of
//! any person; it is asked only about files the asking person may view (the page's own rows).
//! Keep never reads it: Keep reads the disk and refuses what differs from the page.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::Instant;

use super::decode;
use super::index::Row;
use crate::store::Store;

/// What one file's own bytes record: its real taken date (`exif_meta_real`, Keep's reader) and
/// the date the index reader takes from it (`exif_meta`: the same, or the saved date).
#[derive(Clone, Debug, Default, PartialEq)]
struct Own {
    real: Option<String>,
    any: Option<String>,
}

/// A JPEG's details stand before its picture data, so this much of the file is read first.
const HEAD: u64 = 256 << 10;
/// Card 390 S1: how many files are read at the same time, across the whole server (the share is
/// the NAS Jellyfin streams from, and memory is short: card 364). Never more than 16.
const LANES: usize = 8;

/// A counting gate: at most `LANES` lanes work at once, whoever started them.
struct Gate(Mutex<usize>, Condvar);
static GATE: Gate = Gate(Mutex::new(0), Condvar::new());
/// Only one long read (up to `MAX_READ`, 32 MB) at a time: 8 of them would be 256 MB at once.
static LONG: Mutex<()> = Mutex::new(());

impl Gate {
    fn enter(&self) {
        let mut n = self.0.lock().unwrap_or_else(|e| e.into_inner());
        while *n >= LANES {
            n = self.1.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n += 1;
    }
    fn leave(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.1.notify_one();
    }
}

/// What one row's work cost (for the `lookalikes stages` line).
#[derive(Clone, Copy, Default)]
struct Rd {
    /// Answered from memory.
    hit: bool,
    /// The file was read (so it was not in memory).
    read: bool,
    /// Read on past the first part (the long read).
    long: bool,
    /// Could not be read.
    fail: bool,
    bytes: u64,
    ms: u64,
    /// Waited for the one long read at a time (part of `ms`).
    long_wait_ms: u64,
}

/// What a whole `saved_only_all` did, for the one log line of a build.
#[derive(Clone, Debug, Default)]
pub(super) struct Stats {
    files: usize,
    hits: usize,
    misses: usize,
    long: usize,
    fail: usize,
    bytes: u64,
    read_ms: u64,
    long_wait_ms: u64,
    wall_ms: u64,
    lanes: usize,
    p50: u64,
    p95: u64,
    max: u64,
}

impl Stats {
    fn of(rd: &[Rd], wall_ms: u64, lanes: usize) -> Stats {
        let mut t: Vec<u64> = rd.iter().filter(|r| r.read).map(|r| r.ms).collect();
        t.sort_unstable();
        let at = |q: usize| t.get((t.len().saturating_sub(1) * q) / 100).copied().unwrap_or(0);
        Stats {
            files: rd.len(),
            hits: rd.iter().filter(|r| r.hit).count(),
            misses: t.len(),
            long: rd.iter().filter(|r| r.long).count(),
            fail: rd.iter().filter(|r| r.fail).count(),
            bytes: rd.iter().map(|r| r.bytes).sum(),
            read_ms: rd.iter().map(|r| r.ms).sum(),
            long_wait_ms: rd.iter().map(|r| r.long_wait_ms).sum(),
            wall_ms,
            lanes,
            p50: at(50),
            p95: at(95),
            max: t.last().copied().unwrap_or(0),
        }
    }

    /// The date-read part of the stage line: no names, no paths. `E_overlap` near `E_lanes` =
    /// the lanes overlap; near 1 = the share serves one read at a time. Card 390 S2 (slice 1
    /// review): `E_read_ms` includes the time lanes waited for the one long read, so that wait is
    /// given apart (`E_long_wait_ms`) and `E_overlap` is worked out without it.
    pub(super) fn line(&self) -> String {
        let overlap = self.read_ms.saturating_sub(self.long_wait_ms) as f64 / self.wall_ms.max(1) as f64;
        format!(
            "E_files={} E_hits={} E_misses={} E_long={} E_fail={} E_bytes={} E_read_ms={} E_long_wait_ms={} E_overlap={overlap:.1} E_p50_ms={} E_p95_ms={} E_max_ms={} E_lanes={}",
            self.files,
            self.hits,
            self.misses,
            self.long,
            self.fail,
            self.bytes,
            self.read_ms,
            self.long_wait_ms,
            self.p50,
            self.p95,
            self.max,
            self.lanes
        )
    }
}

/// Past this many files everything kept is dropped (and read again when asked).
const MAX_FILES: usize = 400_000;

type Key = (PathBuf, String);
/// A file's size and time as the index held them when it was read, and what was read.
type Entry = (u64, i64, Own);
static KEPT: LazyLock<Mutex<HashMap<Key, Entry>>> = LazyLock::new(Default::default);

#[cfg(test)]
static READS: Mutex<Vec<Key>> = Mutex::new(Vec::new());

/// Tests only: how often the picture at `path` of the library at `root` was read for its date.
#[cfg(test)]
pub(super) fn reads(root: &std::path::Path, path: &str) -> usize {
    READS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|r| r.0 == root && r.1 == path).count()
}

/// Tests only: a restart, for the dates: what this process holds in memory is forgotten.
#[cfg(test)]
pub(super) fn restart() {
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
static BYTES:Mutex<Vec<(Key, u64)>> = Mutex::new(Vec::new());

/// Tests only: how many bytes of the picture at `path` were read for its date, all reads added.
#[cfg(test)]
pub(super) fn bytes_read(root: &std::path::Path, path: &str) -> u64 {
    BYTES.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|r| r.0.0 == root && r.0.1 == path).map(|r| r.1).sum()
}

#[cfg(test)]
fn count_bytes(st: &Store, path: &str, n: usize) {
    BYTES.lock().unwrap_or_else(|e| e.into_inner()).push(((st.root.clone(), path.to_string()), n as u64));
}

/// `head` holds a whole JPEG header: every part up to where the picture data starts. Then what
/// the details reader finds in `head` is what it finds in the whole file.
fn whole_jpeg_header(head: &[u8]) -> bool {
    if !head.starts_with(&[0xFF, 0xD8]) {
        return false;
    }
    let mut i = 2;
    while i + 4 <= head.len() {
        if head[i] != 0xFF {
            return false;
        }
        match head[i + 1] {
            0xFF => i += 1,
            0xDA => return true,
            0x00 | 0x01 | 0xD0..=0xD9 => return false,
            _ => i += 2 + usize::from(u16::from_be_bytes([head[i + 2], head[i + 3]])),
        }
    }
    false
}

/// What the first `HEAD` bytes tell is all the file tells: a whole JPEG header, a file no
/// longer than that, or (any other picture: RAW, TIFF, PNG, HEIC) a real taken date found there.
/// A real date found in part of a file is in the whole file too; NOT finding one in part of it
/// proves nothing, so then the file is read on (card 368 S4a-5: a 25 MB RAW whose details
/// stand at its start is no longer read whole).
fn first_part_tells(head: &[u8], len: u64, own: &Own) -> bool {
    whole_jpeg_header(head) || len <= HEAD || own.real.is_some()
}

fn own_of(buf: &[u8]) -> Own {
    Own { real: decode::exif_meta_real(buf).taken, any: decode::exif_meta(buf).taken }
}

/// A file's size and modified time, in the index's units.
type Stat = (u64, i64);

/// The open file's size and time.
fn stat(f: &std::fs::File) -> Option<Stat> {
    let m = f.metadata().ok()?;
    Some((m.len(), super::mtime_ns(&m)))
}

/// Reads the file: what it records, and its size and time before and after the read (both
/// must be the row's for the answer to be kept). None: it could not be opened or read (not
/// known, never "no date"). `rd` takes what the read cost.
fn read(st: &Store, path: &str, rd: &mut Rd) -> Option<(Own, Stat, Stat)> {
    #[cfg(test)]
    READS.lock().unwrap_or_else(|e| e.into_inner()).push((st.root.clone(), path.to_string()));
    #[cfg(test)]
    let _flight = hook::begin(&st.root, 0);
    #[cfg(test)]
    hook::boom(&st.root, path);
    let mut f = st.open_safe(path)?;
    let before = stat(&f)?;
    let mut buf = Vec::new();
    (&mut f).take(HEAD).read_to_end(&mut buf).ok()?;
    #[cfg(test)]
    count_bytes(st, path, buf.len());
    rd.bytes += buf.len() as u64;
    let mut own = own_of(&buf);
    if !first_part_tells(&buf, before.0, &own) {
        // Read on as Keep reads it (`keep_merge::exif_of`): ONE such read at a time (card 390
        // S1, review MUST 4), for memory: the first parts above stay in all lanes.
        let waited = Instant::now();
        let _one = LONG.lock().unwrap_or_else(|e| e.into_inner());
        rd.long_wait_ms = waited.elapsed().as_millis() as u64;
        #[cfg(test)]
        let _long = hook::begin(&st.root, 2);
        rd.long = true;
        f.seek(SeekFrom::Start(0)).ok()?;
        buf.clear();
        (&mut f).take(super::keep_merge::MAX_READ).read_to_end(&mut buf).ok()?;
        #[cfg(test)]
        {
            count_bytes(st, path, buf.len());
            hook::wait(&st.root, path);
        }
        rd.bytes += buf.len() as u64;
        own = own_of(&buf);
        // Slice 1 review (d): the up to 32 MB go when the long read ends, before the next one
        // may start, not after the last stat below.
        buf = Vec::new();
    }
    drop(buf);
    #[cfg(test)]
    hook::wait(&st.root, path);
    Some((own, before, stat(&f)?))
}

fn own(st: &Store, r: &Row, rd: &mut Rd) -> Option<Own> {
    let key = (st.root.clone(), r.path.clone());
    let row = (r.size, r.mtime_ns);
    if let Some((size, time, own)) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
        && (*size, *time) == row
    {
        rd.hit = true;
        return Some(own.clone());
    }
    // Read outside the lock. A file that can't be read is never kept: it is asked again.
    rd.read = true;
    let Some((own, before, after)) = read(st, &r.path, rd) else {
        rd.fail = true;
        return None;
    };
    // The file read is the one the row describes (card 368 S4a-5): else the answer is the disk's
    // now, but it is not kept under the row's size and time, which may describe the file again
    // later (a restore that keeps its time) while the answer would not.
    if before == row && after == row {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if kept.len() >= MAX_FILES {
            kept.clear();
        }
        kept.insert(key, (r.size, r.mtime_ns, own.clone()));
    }
    Some(own)
}

/// The index's date of `r` is only the date its file was last saved: the file records no real
/// taken date, its saved date is the date the index holds, and no date was typed for it. A
/// date in the picture's details file (typed, or filled by an earlier Keep) wins in the index
/// and is the copy's date whatever its value, also the same as the saved date (card 368
/// S4a-5). A row without a date is not read. None: the file or its details file can't be read,
/// so it is not known.
#[cfg(test)]
pub(super) fn saved_only(st: &Store, r: &Row) -> Option<bool> {
    saved_only_rd(st, r, &mut Rd::default(), &super::file_facts::Facts::default())
}

/// Card 390 S2: the details file comes from the build's gathered `facts` (one read per build),
/// asked for only where it was read before: a date that is only the saved one.
fn saved_only_rd(st: &Store, r: &Row, rd: &mut Rd, facts: &super::file_facts::Facts) -> Option<bool> {
    let Some(date) = r.meta.taken.as_deref() else { return Some(false) };
    let own = own(st, r, rd)?;
    if own.real.is_some() || own.any.as_deref() != Some(date) {
        return Some(false);
    }
    let typed = facts.details(st, &r.path, "date").typed?;
    Some(!typed)
}

/// `f(0..n)` in `lanes` lanes at once, under the one server-wide cap (`GATE`: date reads and
/// sidecar reads together never run more than `LANES` at once), results placed BY INDEX so the
/// answer is the one a serial run gives whatever order the work ends in. `None`: a lane
/// panicked, so none is known (as a panic in the one-by-one run); its permit is given back.
pub(super) fn in_lanes<T: Send>(n: usize, lanes: usize, f: impl Fn(usize) -> T + Sync) -> Option<Vec<T>> {
    let next = AtomicUsize::new(0);
    let lanes = lanes.clamp(1, 16).min(n.max(1));
    let work = || {
        GATE.enter();
        // `leave` runs also when a read panics: the permit is never lost.
        struct Leave;
        impl Drop for Leave {
            fn drop(&mut self) {
                GATE.leave();
            }
        }
        let _leave = Leave;
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= n {
                break;
            }
            done.push((i, f(i)));
        }
        done
    };
    let all: Vec<_> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..lanes).map(|_| s.spawn(work)).collect();
        hs.into_iter().map(|h| h.join().ok()).collect::<Option<Vec<_>>>()
    })?;
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    for (i, t) in all.into_iter().flatten() {
        out[i] = Some(t);
    }
    out.into_iter().collect()
}

/// `saved_only` of every row in `lanes` lanes (card 390 S1). `None`: a lane panicked.
fn all_in_lanes(st: &Store, rows: &[Row], lanes: usize, facts: &super::file_facts::Facts) -> Option<(Vec<Option<bool>>, Stats)> {
    let t = Instant::now();
    let got = in_lanes(rows.len(), lanes, |i| {
        let (t, mut rd) = (Instant::now(), Rd::default());
        let a = saved_only_rd(st, &rows[i], &mut rd, facts);
        rd.ms = t.elapsed().as_millis() as u64;
        (a, rd)
    })?;
    let (out, rds): (Vec<Option<bool>>, Vec<Rd>) = got.into_iter().unzip();
    Some((out, Stats::of(&rds, t.elapsed().as_millis() as u64, lanes.clamp(1, 16).min(rows.len().max(1)))))
}

/// `saved_only` of every row, read off the async threads (a picture may be read up to 32 MB),
/// with what it cost. A row whose answer is missing (the read failed as a whole) is not known:
/// None. Rows with the same path give the later row's answer, as before.
#[cfg(test)]
pub(super) async fn saved_only_all_lanes(app: &crate::Shared, rows: Vec<Row>, lanes: usize) -> (HashMap<String, Option<bool>>, Stats) {
    let (all, stats, _) = dates_and_facts(app, rows, None, lanes).await;
    (all, stats)
}

/// Card 390 S2: first, given `facts`, the details files of `rows` it does not hold yet (review
/// SHOULD 5: off the async threads; `None`: none is gathered, each is read when asked), then `saved_only` of every row, both in the same lanes.
/// The facts come back for the group loop; if the work fails as a whole they are empty, and each
/// is read when asked, as before.
pub(super) async fn dates_and_facts(
    app: &crate::Shared,
    rows: Vec<Row>,
    facts: Option<super::file_facts::Facts>,
    lanes: usize,
) -> (HashMap<String, Option<bool>>, Stats, super::file_facts::Facts) {
    let a = app.clone();
    let got = super::routes::off(move || {
        let gather = facts.is_some();
        let mut facts = facts.unwrap_or_default();
        if gather {
            let paths: Vec<String> = rows.iter().map(|r| r.path.clone()).collect();
            facts.gather(&a.store, &paths, lanes);
        }
        let dates = all_in_lanes(&a.store, &rows, lanes, &facts)
            .map(|(answers, stats)| (rows.into_iter().map(|r| r.path).zip(answers).collect::<HashMap<_, _>>(), stats));
        let (all, stats) = dates.unwrap_or_default();
        (all, stats, facts)
    })
    .await;
    got.unwrap_or_default()
}

/// `dates_and_facts` of a page's rows in the server's lanes, without the cost and the facts.
pub(super) async fn saved_only_all(app: &crate::Shared, rows: Vec<Row>) -> HashMap<String, Option<bool>> {
    dates_and_facts(app, rows, None, LANES).await.0
}

/// The lanes of a Look-alikes build.
pub(super) const BUILD_LANES: usize = LANES;

/// The answer for `path` in `all` (`saved_only_all`): missing is not known.
pub(super) fn of(all: &HashMap<String, Option<bool>>, path: &str) -> Option<bool> {
    all.get(path).copied().flatten()
}

/// Tests only: what the date reads of a library did at the same time, and a pause to give a path.
#[cfg(test)]
pub(super) mod hook {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// Per library: (reads in flight now, most at once, long reads in flight now, most at once).
    static FLIGHT: Mutex<Vec<(PathBuf, [usize; 4])>> = Mutex::new(Vec::new());
    /// Per library and path: milliseconds the read waits before it ends (to finish out of order).
    static PAUSE: Mutex<Vec<(PathBuf, HashMap<String, u64>)>> = Mutex::new(Vec::new());

    pub(super) struct Flight(PathBuf, usize);
    impl Drop for Flight {
        fn drop(&mut self) {
            let mut f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(e) = f.iter_mut().find(|e| e.0 == self.0) {
                e.1[self.1] -= 1;
            }
        }
    }

    /// A read (kind 0) or a long read (kind 2) begins; the guard ends it.
    pub(super) fn begin(root: &Path, kind: usize) -> Flight {
        let mut f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        let at = f.iter().position(|e| e.0 == root).unwrap_or_else(|| {
            f.push((root.to_path_buf(), [0; 4]));
            f.len() - 1
        });
        let e = &mut f[at].1;
        e[kind] += 1;
        e[kind + 1] = e[kind + 1].max(e[kind]);
        Flight(root.to_path_buf(), kind)
    }

    /// The most reads (`long`: long reads) that were in flight at once in the library at `root`.
    pub(crate) fn most_at_once(root: &Path, long: bool) -> usize {
        let f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        f.iter().find(|e| e.0 == root).map_or(0, |e| e.1[if long { 3 } else { 1 }])
    }

    pub(crate) fn pause(root: &Path, path: &str, ms: u64) {
        let mut p = PAUSE.lock().unwrap_or_else(|e| e.into_inner());
        match p.iter_mut().find(|e| e.0 == root) {
            Some(e) => drop(e.1.insert(path.to_string(), ms)),
            None => p.push((root.to_path_buf(), HashMap::from([(path.to_string(), ms)]))),
        }
    }

    /// Per library: paths whose read panics (a lane that dies mid-build).
    static BOOM: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

    pub(crate) fn set_boom(root: &Path, path: &str, on: bool) {
        let mut b = BOOM.lock().unwrap_or_else(|e| e.into_inner());
        b.retain(|e| !(e.0 == root && e.1 == path));
        if on {
            b.push((root.to_path_buf(), path.to_string()));
        }
    }

    pub(super) fn boom(root: &Path, path: &str) {
        let hit = BOOM.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|e| e.0 == root && e.1 == path);
        assert!(!hit, "test: the read of {path} panics");
    }

    pub(super) fn wait(root: &Path, path: &str) {
        let ms = PAUSE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == root).and_then(|e| e.1.get(path).copied());
        if let Some(ms) = ms {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    }
}

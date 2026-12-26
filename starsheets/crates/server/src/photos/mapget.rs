//! The larger world maps (card 45): "Towns" and "Villages", which the owner may add to a server and
//! take away again. `maproute.rs` asks who it is; everything here is already the owner's wish.
//!
//! - **What is on the disk is the setting.** The larger maps lie in `<photos cache>/maps/`, a local
//!   disk outside every backup; the most detailed whole file there is the map everybody sees, and
//!   without one it is the map that came with Starbase. One larger map is kept: a new one is whole
//!   and checked before the old one goes.
//! - **Only files named in maps.json** are fetched, opened or deleted, by their exact name. The
//!   request carries the start of a file's checksum, never an address or a path. A link or a folder
//!   where a file should be is left alone.
//! - **One job at a time.** `disk` is held by whoever changes a file, `st` only for a moment. Every
//!   start and every stop takes a new `number`; a thread writes only while holding `disk` and while
//!   its number is still the current one, so a thread that was stopped can't touch a file again.
//! - **A part is written after its checksum fits**, so what lies on the disk is good up to its last
//!   whole part. Continue reads it once more and goes on after the last part that is right.
//! - **Nothing is fetched without a click**: after a restart of the server a download stands still.

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value, json};

use super::mapfile::{self, Bad, FORMAT, Known, MapFile};
use super::maproute::Map;

/// What must stay free on the disk beside the map (bytes).
pub(super) const SPARE: u64 = 1_000_000_000;
/// How often one part is asked for when the network fails, and when the answer is wrong.
const NETWORK_TRIES: u32 = 5;
const DAMAGED_TRIES: u32 = 3;
/// The longest one part (16 MB) may take.
const PART_TIME: Duration = Duration::from_secs(600);
/// Threads that may exist: the one at work, and stopped ones that still wait for the network.
const MOST_THREADS: usize = 3;
/// The largest part a list may ask for: it is held in memory until its checksum fits.
const MOST_PART: u64 = 64 << 20;
/// Our own releases, the only place larger maps come from.
const RELEASES: &str = "https://github.com/DomeShifter/Starbase/releases/download";

/// How the job reaches the network and the disk; the tests put their own in.
pub(super) struct Ways {
    pub base: String,
    pub agent: ureq::Agent,
    /// The wait before the second try; it doubles each time.
    pub pause: Duration,
    pub free: fn(&Path) -> Option<u64>,
    pub write: fn(&File, &[u8], u64) -> io::Result<()>,
}

impl Ways {
    fn real() -> Ways {
        Ways {
            base: RELEASES.into(),
            agent: super::ml::agent(PART_TIME),
            pause: Duration::from_secs(1),
            free: super::index_copy::free_bytes,
            write: |f, b, at| f.write_all_at(b, at),
        }
    }
}

struct Job {
    k: Known,
    /// Bytes of whole parts on the disk, and with what has arrived of the next one.
    kept: u64,
    got: u64,
    running: bool,
    /// Everything is here; the whole file is read once more.
    checking: bool,
    /// Why it stopped; None: somebody stopped it, or the server was restarted.
    why: Option<String>,
}

#[derive(Default)]
struct St {
    used: Option<(Known, Arc<Map>)>,
    /// Larger maps that are here and can't be used, with the reason.
    faulty: Vec<(Known, Bad)>,
    job: Option<Job>,
    /// A download that ended and left nothing behind: which map, and why.
    said: Option<(Known, String)>,
    number: u64,
}

pub(super) struct Maps {
    dir: PathBuf,
    known: Vec<Known>,
    /// The map that came with Starbase.
    base: Option<(Known, Arc<Map>)>,
    ways: Ways,
    disk: Mutex<()>,
    st: Mutex<St>,
    ended: Condvar,
    threads: AtomicUsize,
}

/// A refusal: the HTTP status and a sentence for the owner.
pub(super) type No = (u16, String);

/// Why the thread ended without a map.
enum End {
    /// Somebody stopped it: that is written down already.
    Stopped,
    /// It stopped by itself; the whole parts stay.
    Failed(String),
    /// The disk is full: the unfinished file goes, room matters more.
    Full,
}

fn is_full(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(libc::ENOSPC | libc::EDQUOT))
}

/// Whether the disk holds a regular file of this name, and its size. A link or a folder is not ours.
fn size_of(path: &Path) -> io::Result<Option<u64>> {
    match std::fs::symlink_metadata(path) {
        Ok(m) => Ok(m.is_file().then_some(m.len())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Whether a listed map can be fetched in parts at all.
fn sound(k: &Known) -> bool {
    let whole = k.part_bytes > 0 && k.part_bytes <= MOST_PART && k.parts.len() as u64 == k.bytes.div_ceil(k.part_bytes);
    whole && !k.file.contains(['/', '\\']) && k.file.ends_with(".pmtiles") && !k.file.starts_with('.')
}

pub(super) fn id(k: &Known) -> &str {
    k.sha256.get(..8).unwrap_or(&k.sha256)
}

impl Maps {
    /// The maps of the server whose photos cache is `cache`.
    pub fn open(cache: &Path) -> Arc<Maps> {
        let known = mapfile::known();
        let base = mapfile::best(&mapfile::folder(), &known).and_then(|f| {
            let k = known.iter().find(|k| k.sha256.starts_with(&f.version))?.clone();
            Some((k, Arc::new(Map::new(f))))
        });
        #[allow(unused_mut)]
        let mut ways = Ways::real();
        // Browser checks bring a small release server of their own. Not in a program people run.
        #[cfg(debug_assertions)]
        if let Some(base) = std::env::var("STARBASE_CHECK_MAP_RELEASES").ok().filter(|b| b.starts_with("http://")) {
            ways.base = base;
            ways.agent = ureq::Agent::new_with_config(ureq::Agent::config_builder().timeout_global(Some(PART_TIME)).build());
        }
        Maps::with(cache, known, base, ways)
    }

    pub fn with(cache: &Path, known: Vec<Known>, base: Option<(Known, Arc<Map>)>, ways: Ways) -> Arc<Maps> {
        let m = Maps {
            dir: cache.join("maps"),
            known,
            base,
            ways,
            disk: Mutex::new(()),
            st: Mutex::default(),
            ended: Condvar::new(),
            threads: AtomicUsize::new(0),
        };
        m.look();
        Arc::new(m)
    }

    fn st(&self) -> MutexGuard<'_, St> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn disk(&self) -> MutexGuard<'_, ()> {
        self.disk.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn file(&self, k: &Known) -> PathBuf {
        self.dir.join(&k.file)
    }
    fn part(&self, k: &Known) -> PathBuf {
        self.dir.join(format!("{}.part", k.file))
    }

    /// The published maps with more than the one that came with Starbase, the most detailed first
    /// and of one level the current one first.
    fn larger(&self) -> Vec<&Known> {
        let least = self.base.as_ref().map_or(6, |b| b.0.level);
        let mut l: Vec<&Known> = self.known.iter().filter(|k| k.level > least && sound(k)).collect();
        l.sort_by_key(|k| std::cmp::Reverse((k.level, k.current)));
        l
    }

    /// Whether our folder is a real one. A link in its place is never followed.
    fn folder(&self) -> io::Result<bool> {
        match std::fs::symlink_metadata(&self.dir) {
            Ok(m) if m.is_dir() => Ok(true),
            Ok(_) => Err(io::Error::other("there is something else where the maps folder should be")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// What is on the disk when the server starts: the map in use, and a download that was cut off.
    fn look(&self) {
        let _disk = self.disk();
        match self.folder() {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => return eprintln!("the larger world maps can't be read: {e}"),
        }
        let (mut used, mut faulty, mut spare) = (None, vec![], vec![]);
        let mut job = None;
        for k in self.larger() {
            match size_of(&self.file(k)) {
                Ok(None) => {}
                Ok(Some(_)) if used.is_some() => spare.push(k),
                Ok(Some(_)) if k.format != FORMAT => faulty.push((k.clone(), "it was made for another version of Starbase")),
                Ok(Some(_)) => match MapFile::open_installed(&self.file(k), k) {
                    Ok(f) => used = Some((k.clone(), Arc::new(Map::new(f)))),
                    Err(why) => faulty.push((k.clone(), why)),
                },
                Err(e) => eprintln!("the world map {} can't be read: {e}", k.file),
            }
            if let (None, Ok(Some(n))) = (&job, size_of(&self.part(k))) {
                let kept = n.min(k.bytes) / k.part_bytes * k.part_bytes;
                job = Some(Job { k: k.clone(), kept, got: kept, running: false, checking: false, why: None });
            }
        }
        // The server went away after a new map got its name and before the old one was deleted.
        spare.iter().for_each(|k| self.delete(&self.file(k)).unwrap_or_else(|e| eprintln!("the world map {} can't be deleted: {e}", k.file)));
        faulty.iter().for_each(|(k, why)| eprintln!("the world map {} can't be used, {why}", k.file));
        let mut st = self.st();
        (st.used, st.faulty, st.job) = (used, faulty, job);
    }

    /// Deletes one of our files. A link or a folder of that name stays; one that is gone already is fine.
    fn delete(&self, path: &Path) -> io::Result<()> {
        self.folder()?;
        if size_of(path)?.is_some() {
            std::fs::remove_file(path)?;
            crate::store::sync_dir(&self.dir);
        }
        Ok(())
    }

    /// The map everybody sees.
    pub fn in_use(&self) -> Option<Arc<Map>> {
        self.st().used.as_ref().or(self.base.as_ref()).map(|u| u.1.clone())
    }

    /// For the owner: every map with its size, the download, and the room on the disk.
    /// `outside`: this server shows a map from somewhere else, so only taking away is offered.
    pub fn state(&self, outside: bool) -> Value {
        // The folder may not be there yet: its disk is that of the nearest folder above.
        let free = self.dir.ancestors().find(|d| d.is_dir()).and_then(self.ways.free);
        let st = self.st();
        let row = |k: &Known| json!({"id": id(k), "name": k.name, "level": k.level, "bytes": k.bytes});
        let using = st.used.as_ref().or(self.base.as_ref());
        let mut rows = vec![];
        if let Some((k, _)) = &self.base {
            let mut r = row(k);
            r["comes_with"] = json!(true);
            r["in_use"] = json!(st.used.is_none() && !outside);
            rows.push(r);
        }
        let larger = self.larger();
        let mut levels: Vec<u8> = larger.iter().map(|k| k.level).collect();
        levels.dedup();
        for level in levels.into_iter().rev() {
            // What is here of this level, and the one published last.
            let here = st.used.as_ref().filter(|u| u.0.level == level).map(|u| (&u.0, None));
            let here = here.or_else(|| st.faulty.iter().find(|f| f.0.level == level).map(|f| (&f.0, Some(f.1))));
            let new = larger.iter().copied().find(|k| k.level == level && k.current && k.format == FORMAT);
            let Some(k) = here.map(|h| h.0).or(new) else { continue };
            let mut r = row(k);
            r["here"] = json!(here.is_some());
            r["in_use"] = json!(here.is_some_and(|h| h.1.is_none()) && !outside);
            r["fault"] = json!(here.and_then(|h| h.1));
            r["included_in"] = json!(using.filter(|u| u.0.level > level).map(|u| &u.0.name));
            // A newer version, or the same file again in place of a damaged one after Remove.
            r["offer"] = json!(new.filter(|n| !outside && here.is_none_or(|h| id(h.0) != id(n))).map(|n| json!({"id": id(n), "bytes": n.bytes})));
            if let Some((_, why)) = st.said.as_ref().filter(|s| s.0.level == level) {
                r["said"] = json!(why);
            }
            rows.push(r);
        }
        let job = st.job.as_ref().map(|j| {
            json!({
                "id": id(&j.k), "name": j.k.name, "level": j.k.level, "bytes": j.k.bytes, "got": j.got, "kept": j.kept,
                "running": j.running, "checking": j.checking, "why": j.why, "old": !self.offered(&j.k),
            })
        });
        json!({"rows": rows, "job": job, "free": free, "spare": SPARE, "outside": outside})
    }

    /// Whether a new download of this file may begin.
    fn offered(&self, k: &Known) -> bool {
        k.current && k.format == FORMAT
    }

    /// Download, Continue and Update: the same thing, from whatever is here already. Asked again
    /// while it runs, nothing changes.
    pub fn start(self: &Arc<Self>, want: &str) -> Result<(), No> {
        let _disk = self.disk();
        let Some(k) = self.larger().into_iter().find(|k| id(k) == want && self.offered(k)).cloned() else {
            return Err((409, "This map isn't offered any more. Look at the list again.".into()));
        };
        {
            let st = self.st();
            match &st.job {
                Some(j) if j.running => return Ok(()),
                Some(j) if j.k.sha256 != k.sha256 => {
                    return Err((409, format!("The download of {} isn't finished. Continue or discard it first.", j.k.name)));
                }
                _ => {}
            }
            if let Some((u, _)) = &st.used {
                if u.sha256 == k.sha256 {
                    return Ok(());
                }
                if u.level > k.level {
                    return Err((409, format!("{} already holds everything {} has.", u.name, k.name)));
                }
            }
        }
        let cant = |e: io::Error| (500, format!("The maps folder can't be used: {e}"));
        if !self.folder().map_err(cant)? {
            std::fs::create_dir_all(&self.dir).map_err(cant)?;
        }
        let kept = size_of(&self.part(&k)).map_err(cant)?.unwrap_or(0).min(k.bytes) / k.part_bytes * k.part_bytes;
        self.room(&k, kept).map_err(|why| (409, why))?;
        if self.threads.fetch_add(1, Ordering::SeqCst) >= MOST_THREADS {
            self.threads.fetch_sub(1, Ordering::SeqCst);
            return Err((409, "The download before is still ending. Try again in a minute.".into()));
        }
        let mine = {
            let mut st = self.st();
            st.number += 1;
            st.said = None;
            st.job = Some(Job { k: k.clone(), kept, got: kept, running: true, checking: false, why: None });
            st.number
        };
        let me = self.clone();
        let made = std::thread::Builder::new().name("world-map".into()).spawn(move || {
            let r = me.fetch(mine, &k);
            me.end(mine, r);
            {
                let _st = me.st();
                me.threads.fetch_sub(1, Ordering::SeqCst);
            }
            me.ended.notify_all();
        });
        if let Err(e) = made {
            self.threads.fetch_sub(1, Ordering::SeqCst);
            let mut st = self.st();
            st.number += 1;
            if let Some(j) = &mut st.job {
                j.running = false;
            }
            return Err((500, format!("The download couldn't start: {e}")));
        }
        Ok(())
    }

    /// Whether the rest of the file fits with [`SPARE`] left. Not known: the disk will say.
    fn room(&self, k: &Known, kept: u64) -> Result<(), String> {
        let rest = k.bytes.saturating_sub(kept);
        match (self.ways.free)(&self.dir) {
            Some(free) if free < rest.saturating_add(SPARE) => Err("there isn't enough free space on this server.".into()),
            _ => Ok(()),
        }
    }

    pub fn stop(&self, want: &str) -> Result<(), No> {
        let _disk = self.disk();
        let mut st = self.st();
        match &mut st.job {
            Some(j) if id(&j.k) != want => return Err((409, "Another download is running now.".into())),
            Some(j) if j.running => {
                (j.running, j.checking, j.got) = (false, false, j.kept);
                st.number += 1;
                self.ended.notify_all();
            }
            // Finished or stopped a moment ago.
            _ => {}
        }
        Ok(())
    }

    /// Deletes what a stopped download left.
    pub fn discard(&self, want: &str) -> Result<(), No> {
        let _disk = self.disk();
        let path = match &self.st().job {
            None => return Ok(()),
            Some(j) if id(&j.k) != want => return Err((409, "This is another download now.".into())),
            Some(j) if j.running => return Err((409, "Stop the download first.".into())),
            Some(j) => self.part(&j.k),
        };
        self.delete(&path).map_err(|e| (500, format!("The unfinished map can't be deleted: {e}")))?;
        self.st().job = None;
        Ok(())
    }

    /// Takes a larger map away; everybody is back to the one that came with Starbase. The request
    /// names the file, so that a map that took its place meanwhile stays.
    pub fn remove(&self, want: &str) -> Result<(), No> {
        let _disk = self.disk();
        let path = {
            let st = self.st();
            let mut here = st.used.iter().map(|u| &u.0).chain(st.faulty.iter().map(|f| &f.0));
            let Some(k) = here.find(|k| id(k) == want) else {
                return Err((409, "This map isn't here any more. Look at the list again.".into()));
            };
            self.file(k)
        };
        self.delete(&path).map_err(|e| (500, format!("The map can't be deleted: {e}")))?;
        let mut st = self.st();
        st.faulty.retain(|f| id(&f.0) != want);
        if st.used.as_ref().is_some_and(|u| id(&u.0) == want) {
            st.used = None;
        }
        Ok(())
    }

    fn mine(&self, number: u64) -> bool {
        self.st().number == number
    }

    /// The right to change files, unless the job was stopped.
    fn turn(&self, number: u64) -> Result<MutexGuard<'_, ()>, End> {
        let g = self.disk();
        if self.mine(number) { Ok(g) } else { Err(End::Stopped) }
    }

    /// Writes down how the thread ended.
    fn end(&self, number: u64, r: Result<(), End>) {
        let _disk = self.disk();
        let mut st = self.st();
        if st.number != number {
            return;
        }
        let st = &mut *st;
        let Some(j) = &mut st.job else { return };
        (j.running, j.checking, j.got) = (false, false, j.kept);
        match r {
            // `finish` wrote it down, together with the new map.
            Ok(()) | Err(End::Stopped) => {}
            Err(End::Failed(why)) => j.why = Some(why),
            Err(End::Full) => match self.delete(&self.part(&j.k)) {
                Ok(()) => {
                    st.said = Some((j.k.clone(), "The download stopped: this server's disk is full. What was here of it is deleted again.".into()));
                    st.job = None;
                }
                Err(e) => j.why = Some(format!("this server's disk is full ({e}).")),
            },
        }
    }

    fn fetch(&self, mine: u64, k: &Known) -> Result<(), End> {
        let cant = |e: io::Error| if is_full(&e) { End::Full } else { End::Failed(format!("the map can't be saved on this server ({e}).")) };
        let path = self.part(k);
        let file = {
            let _turn = self.turn(mine)?;
            self.folder().map_err(cant)?;
            let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK;
            let f = OpenOptions::new().read(true).write(true).create(true).truncate(false).custom_flags(flags).open(&path).map_err(cant)?;
            if !f.metadata().map_err(cant)?.is_file() {
                return Err(cant(io::Error::other("there is something else in its place")));
            }
            f
        };
        let len = file.metadata().map_err(cant)?.len();
        let size = |i: usize| (k.bytes - i as u64 * k.part_bytes).min(k.part_bytes);
        let mut next = 0;
        while next < k.parts.len() && (next as u64 * k.part_bytes) + size(next) <= len {
            if !self.mine(mine) {
                return Err(End::Stopped);
            }
            let mut b = vec![0u8; size(next) as usize];
            file.read_exact_at(&mut b, next as u64 * k.part_bytes).map_err(cant)?;
            if sha(&b) != k.parts[next] {
                break;
            }
            next += 1;
        }
        let kept = |i: usize| (i as u64 * k.part_bytes).min(k.bytes);
        {
            let _turn = self.turn(mine)?;
            file.set_len(kept(next)).map_err(cant)?;
            self.progress(mine, |j| (j.kept, j.got) = (kept(next), kept(next)));
        }
        for i in next..k.parts.len() {
            self.room(k, kept(i)).map_err(End::Failed)?;
            let b = self.ask(mine, k, i, size(i))?;
            let _turn = self.turn(mine)?;
            (self.ways.write)(&file, &b, kept(i)).and_then(|()| file.sync_data()).map_err(cant)?;
            self.progress(mine, |j| (j.kept, j.got) = (kept(i + 1), kept(i + 1)));
        }
        self.progress(mine, |j| j.checking = true);
        // From the disk, not from memory: this is what will be drawn from.
        match mapfile::checksum_while(&file, k.bytes, || self.mine(mine)) {
            Ok(s) if s == k.sha256 => {}
            _ if !self.mine(mine) => return Err(End::Stopped),
            // Continue reads every part again and goes on at the bad one.
            _ => return Err(End::Failed("the map on this server's disk isn't what was written.".into())),
        }
        let _turn = self.turn(mine)?;
        self.finish(k, &file).map_err(|e| if is_full(&e) { End::Full } else { End::Failed(format!("the map can't be put in its place ({e}).")) })
    }

    /// Gives the whole file its name, uses it, and only then deletes the one before. `disk` is held.
    fn finish(&self, k: &Known, file: &File) -> io::Result<()> {
        self.folder()?;
        let (path, part) = (self.file(k), self.part(k));
        // Opened before it gets its name: a map we can't draw never takes the place of one we can.
        let map = MapFile::open_installed(&part, k).map_err(io::Error::other)?;
        // Last of all: still the file that was checked, and whole (a second server on this folder may
        // have cut it off since).
        let (a, b) = (file.metadata()?, std::fs::symlink_metadata(&part)?);
        if !b.is_file() || (a.dev(), a.ino()) != (b.dev(), b.ino()) || b.len() != k.bytes {
            return Err(io::Error::other("the file was replaced"));
        }
        // A new name takes the place of whatever has it: a link there is somebody's and stays.
        if std::fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
            return Err(io::Error::other("there is something else under its name"));
        }
        std::fs::rename(&part, &path)?;
        crate::store::sync_dir(&self.dir);
        {
            let mut st = self.st();
            st.used = Some((k.clone(), Arc::new(Map::new(map))));
            st.faulty.clear();
            st.job = None;
        }
        for old in self.larger().into_iter().filter(|o| o.file != k.file) {
            // Pages that still show it keep it open until they have the new one.
            self.delete(&self.file(old)).unwrap_or_else(|e| eprintln!("the world map {} can't be deleted: {e}", old.file));
        }
        Ok(())
    }

    fn progress(&self, mine: u64, f: impl FnOnce(&mut Job)) {
        let mut st = self.st();
        if st.number == mine
            && let Some(j) = &mut st.job
        {
            f(j);
        }
    }

    /// One part, checked. Tried again when the network or the answer fails, a little later each time.
    fn ask(&self, mine: u64, k: &Known, i: usize, size: u64) -> Result<Vec<u8>, End> {
        let (mut network, mut damaged) = (0, 0);
        loop {
            let (why, last) = match self.ask_once(mine, k, i, size) {
                Ok(b) if sha(&b) == k.parts[i] => return Ok(b),
                _ if !self.mine(mine) => return Err(End::Stopped),
                Ok(_) => {
                    damaged += 1;
                    ("a part of the map arrives damaged.", damaged >= DAMAGED_TRIES)
                }
                Err(Miss::Wrong) => {
                    damaged += 1;
                    ("github.com sends something else than the map.", damaged >= DAMAGED_TRIES)
                }
                Err(Miss::Gone) => ("github.com doesn't have this map.", true),
                Err(Miss::Network) => {
                    network += 1;
                    ("github.com can't be reached.", network >= NETWORK_TRIES)
                }
            };
            self.progress(mine, |j| j.got = j.kept);
            if last {
                return Err(End::Failed(why.into()));
            }
            let wait = self.ways.pause * 2u32.pow(network + damaged - 1);
            let st = self.st();
            drop(self.ended.wait_timeout_while(st, wait, |st| st.number == mine).unwrap_or_else(|e| e.into_inner()));
        }
    }

    fn ask_once(&self, mine: u64, k: &Known, i: usize, size: u64) -> Result<Vec<u8>, Miss> {
        let from = i as u64 * k.part_bytes;
        let to = from + size - 1;
        // Always our own address: the one it leads to is only good for some minutes.
        let resp = self.ways.agent.get(format!("{}/{}/{}", self.ways.base, k.release, k.file)).header("Range", format!("bytes={from}-{to}")).call();
        let resp = match resp {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(c)) if (400..500).contains(&c) && c != 408 && c != 429 => return Err(Miss::Gone),
            Err(_) => return Err(Miss::Network),
        };
        let range = resp.headers().get("content-range").and_then(|v| v.to_str().ok()).unwrap_or("");
        // A server that ignores the question sends the whole file from its start.
        if resp.status().as_u16() != 206 || range != format!("bytes {from}-{to}/{}", k.bytes) {
            return Err(Miss::Wrong);
        }
        let mut rd = resp.into_body().into_with_config().limit(size + 1).reader();
        let (mut out, mut buf) = (Vec::with_capacity(size as usize), vec![0u8; 1 << 16]);
        loop {
            if !self.mine(mine) {
                return Err(Miss::Network);
            }
            let n = rd.read(&mut buf).map_err(|_| Miss::Network)?;
            if n == 0 {
                break;
            }
            if out.len() + n > size as usize {
                return Err(Miss::Wrong);
            }
            out.extend_from_slice(&buf[..n]);
            self.progress(mine, |j| j.got = j.kept + out.len() as u64);
        }
        if out.len() as u64 == size { Ok(out) } else { Err(Miss::Network) }
    }

    /// The number of the download started or stopped last, and whether that number may still change
    /// files (tests: the moment between a part's arrival and its writing is too short to meet).
    #[cfg(test)]
    pub fn number(&self) -> u64 {
        self.st().number
    }
    #[cfg(test)]
    pub fn may_write(&self, number: u64) -> bool {
        self.turn(number).is_ok()
    }

    /// Waits until no download runs (tests).
    #[cfg(test)]
    pub fn settle(&self) {
        let st = self.st();
        let quiet = |_: &mut St| self.threads.load(Ordering::SeqCst) > 0;
        let (_g, late) = self.ended.wait_timeout_while(st, Duration::from_secs(60), quiet).unwrap();
        assert!(!late.timed_out(), "the download doesn't end");
    }
}

/// Why a part didn't come.
enum Miss {
    Network,
    /// An answer that isn't the part asked for.
    Wrong,
    /// The address doesn't exist.
    Gone,
}

fn sha(b: &[u8]) -> String {
    use sha2::Digest;
    mapfile::hex(&sha2::Sha256::digest(b))
}

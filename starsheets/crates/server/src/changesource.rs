//! Where the server learns that a folder changed outside it (card 26-A, plan v3: "one
//! ChangeSource layer"). Each configured root gets one method, picked at start:
//!
//! - **live**: the computer's own change alerts (the `notify` crate: inotify on Linux) where they
//!   really hear every change, i.e. a local disk;
//! - **checking**: a network share (CIFS/SMB, NFS, FUSE…). On Linux the kernel only hears its
//!   own changes there, never another computer's, so no watcher is started; the folders on
//!   screen are looked at every few seconds instead (card 26-B);
//! - **unavailable**: the root is not there or its mount is missing. Never "empty".
//!
//! ("told by the NAS" comes with card 26-C.)
//!
//! Alerts become "folder X changed" (X relative to the root, "" = the root itself): a folder is
//! reported once it has been quiet for `stable` (2 s), or after `max_wait` while it keeps
//! changing; at most one report per folder is being handled at a time (a change during it is
//! reported once more afterwards). Paths outside a root, and the server's own `.starsheets`
//! folder, are never reported or watched.

use notify::event::{EventKind, ModifyKind};
use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How a root hears about changes (shown in Settings > Storage).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    /// "Live": the computer tells us.
    Live,
    /// "Checking every few seconds".
    Checking,
    /// Not there (missing folder or mount): never shown as empty.
    Unavailable,
}

/// One folder to watch, e.g. My files (the store) or a server folder.
#[derive(Clone, Debug)]
pub struct RootSpec {
    /// What Settings shows (never an absolute server path).
    pub label: String,
    pub path: PathBuf,
    /// A server folder is a mount: no mount there = unavailable, even if the folder exists.
    pub must_be_mount: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RootStatus {
    pub label: String,
    pub method: Method,
    /// In plain words, why this method (for Settings and the log).
    pub reason: String,
}

/// What the filesystem under a root is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsKind {
    Local,
    Network(String),
    Missing(String),
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub stable: Duration,
    pub max_wait: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Config { stable: Duration::from_secs(2), max_wait: Duration::from_secs(10) }
    }
}

/// Called with (root index, folder relative to that root) once per settled change.
pub type OnChange = Arc<dyn Fn(usize, &str) + Send + Sync>;

/// Filesystem type names (from mountinfo) where other computers change files unheard.
fn network_name(t: &[u8]) -> bool {
    matches!(t, b"cifs" | b"smb3" | b"smbfs" | b"nfs" | b"nfs4" | b"ceph" | b"afs" | b"9p" | b"glusterfs" | b"davfs" | b"sshfs")
        || t.starts_with(b"fuse")
}

/// statfs magic numbers of the same: CIFS, SMB2, SMB, NFS, FUSE, Ceph, AFS, 9p.
fn network_magic(m: i64) -> bool {
    const NET: [i64; 8] = [0xFF534D42u32 as i64, 0xFE534D42u32 as i64, 0x517B, 0x6969, 0x65735546, 0x00C36400, 0x5346414F, 0x01021997];
    NET.contains(&m)
}

fn statfs_magic(path: &Path) -> Option<i64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: statfs fills the struct we give it; the path is a valid C string.
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statfs(c.as_ptr(), &mut s) } == 0).then_some(s.f_type as i64)
}

/// Decide from the facts (kept apart from the system calls so tests can give any facts).
pub fn classify(is_dir: bool, must_be_mount: bool, is_mount_point: bool, fstype: Option<&[u8]>, magic: Option<i64>) -> FsKind {
    if !is_dir {
        return FsKind::Missing("the folder is not there".into());
    }
    if must_be_mount && !is_mount_point {
        return FsKind::Missing("the folder's mount is missing".into());
    }
    if let Some(t) = fstype.filter(|t| network_name(t)) {
        return FsKind::Network(format!("on a network share ({})", String::from_utf8_lossy(t)));
    }
    if magic.is_some_and(network_magic) {
        return FsKind::Network("on a network share".into());
    }
    FsKind::Local
}

/// The real probe: /proc/self/mountinfo (via mounts.rs) and statfs.
pub fn probe(spec: &RootSpec) -> FsKind {
    let Ok(path) = std::fs::canonicalize(&spec.path) else { return classify(false, spec.must_be_mount, false, None, None) };
    let is_dir = path.is_dir();
    let (here, fstype) = crate::mounts::mount_facts(&path);
    classify(is_dir, spec.must_be_mount, here, fstype.as_deref(), statfs_magic(&path))
}

/// The folder (relative to `root`, "" = root) whose list an alert about `path` changes, or None
/// when the path is outside the root or inside the server's own `.starsheets` folder.
pub fn folder_of(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    if rel
        .components()
        .any(|c| !matches!(c, Component::Normal(_)) || c.as_os_str().to_str().is_some_and(|s| s.starts_with(".starsheets") || s == crate::notes::DIR))
    {
        return None;
    }
    if rel.as_os_str().is_empty() {
        return Some(String::new());
    }
    Some(rel.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default())
}

enum Msg {
    Event(usize, notify::Result<notify::Event>),
    Done(usize, String),
    Stop,
}

struct Root {
    spec: RootSpec,
    /// Canonical path (alerts carry it).
    path: PathBuf,
    status: RootStatus,
    dev: u64,
    watcher: Option<notify::RecommendedWatcher>,
}

pub struct ChangeSource {
    statuses: Arc<Mutex<Vec<RootStatus>>>,
    tx: Mutex<Sender<Msg>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl ChangeSource {
    /// Picks each root's method (with `probe`), starts the watchers for the live ones and the
    /// thread that turns alerts into reports.
    pub fn start(specs: Vec<RootSpec>, cfg: Config, probe: impl Fn(&RootSpec) -> FsKind, on_change: OnChange) -> ChangeSource {
        let (tx, rx) = channel::<Msg>();
        let mut roots = Vec::new();
        for (i, spec) in specs.iter().enumerate() {
            let path = std::fs::canonicalize(&spec.path).unwrap_or_else(|_| spec.path.clone());
            let (method, reason) = match probe(spec) {
                FsKind::Missing(r) => (Method::Unavailable, r),
                FsKind::Network(r) => (Method::Checking, format!("{r}: looked at every few seconds")),
                FsKind::Local => (Method::Live, "on this computer's disk: told of changes as they happen".into()),
            };
            let dev = std::fs::metadata(&path).map(|m| m.dev()).unwrap_or(0);
            let mut root = Root { spec: spec.clone(), path, status: RootStatus { label: spec.label.clone(), method, reason }, dev, watcher: None };
            if method == Method::Live {
                let tx = tx.clone();
                let handler = move |r: notify::Result<notify::Event>| {
                    let _ = tx.send(Msg::Event(i, r));
                };
                match notify::RecommendedWatcher::new(handler, notify::Config::default().with_follow_symlinks(false)) {
                    Ok(w) => root.watcher = Some(w),
                    Err(e) => fall_back(&mut root, &format!("can't start the change alerts ({e})")),
                }
            }
            roots.push(root);
        }
        // Other roots inside a root are theirs alone: never watched twice.
        let all: Vec<PathBuf> = roots.iter().map(|r| r.path.clone()).collect();
        for (i, root) in roots.iter_mut().enumerate() {
            if root.watcher.is_some() {
                let others: Vec<PathBuf> = all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, p)| p.clone()).collect();
                let (path, dev) = (root.path.clone(), root.dev);
                if let Err(e) = watch_tree(root, &path, dev, &others) {
                    fall_back(root, &e);
                }
            }
        }
        let statuses = Arc::new(Mutex::new(roots.iter().map(|r| r.status.clone()).collect()));
        let worker = Worker { roots, all, cfg, on_change, tx: tx.clone(), pending: HashMap::new(), busy: HashSet::new(), statuses: statuses.clone() };
        let thread = std::thread::Builder::new().name("changesource".into()).spawn(move || worker.run(rx)).ok();
        ChangeSource { statuses, tx: Mutex::new(tx), thread: Mutex::new(thread) }
    }

    pub fn status(&self) -> Vec<RootStatus> {
        self.statuses.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Stops the watchers and the thread (tests; the server keeps it for its whole life).
    pub fn stop(&self) {
        let _ = self.tx.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::Stop);
        if let Some(t) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = t.join();
        }
    }
}

impl Drop for ChangeSource {
    fn drop(&mut self) {
        self.stop();
    }
}

fn fall_back(root: &mut Root, why: &str) {
    root.watcher = None;
    root.status.method = Method::Checking;
    root.status.reason = format!("{why}: looked at every few seconds");
}

/// Watches `dir` and every folder below it on the same disk, one folder at a time (so a share
/// or another root mounted inside is never walked), skipping `.starsheets`.
fn watch_tree(root: &mut Root, dir: &Path, dev: u64, others: &[PathBuf]) -> Result<(), String> {
    let Some(w) = root.watcher.as_mut() else { return Ok(()) };
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        match w.watch(&d, RecursiveMode::NonRecursive) {
            Ok(()) => {}
            Err(e) if matches!(e.kind, notify::ErrorKind::MaxFilesWatch) => return Err("too many folders for the change alerts".into()),
            // Gone again already, or not readable: the parent's alerts still cover its name.
            Err(_) => continue,
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_dir() || e.file_name().to_str().is_some_and(|n| n.starts_with(".starsheets") || n == crate::notes::DIR) {
                continue;
            }
            let p = e.path();
            if others.contains(&p) || e.metadata().map(|m| m.dev()).unwrap_or(dev) != dev {
                continue;
            }
            stack.push(p);
        }
    }
    Ok(())
}

struct Worker {
    roots: Vec<Root>,
    all: Vec<PathBuf>,
    cfg: Config,
    on_change: OnChange,
    tx: Sender<Msg>,
    /// (root, folder) -> (first alert, last alert) not yet reported.
    pending: HashMap<(usize, String), (Instant, Instant)>,
    /// Reports being handled now.
    busy: HashSet<(usize, String)>,
    statuses: Arc<Mutex<Vec<RootStatus>>>,
}

impl Worker {
    fn run(mut self, rx: Receiver<Msg>) {
        let tick = (self.cfg.stable / 4).clamp(Duration::from_millis(20), Duration::from_millis(250));
        loop {
            match rx.recv_timeout(tick) {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Msg::Event(i, r)) => self.event(i, r),
                Ok(Msg::Done(i, f)) => {
                    self.busy.remove(&(i, f));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.report_due();
        }
        for r in &mut self.roots {
            r.watcher = None;
        }
    }

    fn mark(&mut self, i: usize, folder: String) {
        let now = Instant::now();
        self.pending.entry((i, folder)).and_modify(|(_, last)| *last = now).or_insert((now, now));
    }

    fn event(&mut self, i: usize, r: notify::Result<notify::Event>) {
        let Some(root) = self.roots.get(i) else { return };
        let path = root.path.clone();
        let ev = match r {
            Ok(ev) => ev,
            // A lost alert (queue overflow…): the whole root may have changed.
            Err(_) => return self.mark(i, String::new()),
        };
        if ev.need_rescan() {
            return self.mark(i, String::new());
        }
        if matches!(ev.kind, EventKind::Access(_)) {
            return;
        }
        let mut new_dirs = Vec::new();
        for p in &ev.paths {
            let Some(folder) = folder_of(&path, p) else { continue };
            self.mark(i, folder);
            let made = matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_)));
            if made && p != &path && p.is_dir() {
                new_dirs.push(p.clone());
            }
        }
        // A folder made or moved in: watch it (and what's in it) too.
        for d in new_dirs {
            let others: Vec<PathBuf> = self.all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, p)| p.clone()).collect();
            let dev = self.roots[i].dev;
            if let Err(e) = watch_tree(&mut self.roots[i], &d, dev, &others) {
                fall_back(&mut self.roots[i], &e);
                let st = self.roots[i].status.clone();
                if let Some(s) = self.statuses.lock().unwrap_or_else(|e| e.into_inner()).get_mut(i) {
                    *s = st;
                }
            }
        }
    }

    fn report_due(&mut self) {
        let now = Instant::now();
        let due: Vec<(usize, String)> = self
            .pending
            .iter()
            .filter(|(k, (first, last))| !self.busy.contains(*k) && (now - *last >= self.cfg.stable || now - *first >= self.cfg.max_wait))
            .map(|(k, _)| k.clone())
            .collect();
        for k in due {
            self.pending.remove(&k);
            self.busy.insert(k.clone());
            let k_again = k.clone();
            let (on, tx) = (self.on_change.clone(), self.tx.clone());
            let label = self.roots[k.0].spec.label.clone();
            let spawned = std::thread::Builder::new().name("changesource-report".into()).spawn(move || {
                on(k.0, &k.1);
                let _ = tx.send(Msg::Done(k.0, k.1));
            });
            if let Err(e) = spawned {
                self.busy.remove(&k_again);
                self.pending.insert(k_again, (now, now));
                eprintln!("Folder changes ({label}): can't report a change ({e})");
            }
        }
    }
}

/// The server's one change source (started in main), for Settings > Storage.
pub static SOURCE: OnceLock<ChangeSource> = OnceLock::new();

/// Each root's method, for `GET /api/storage/watch` (empty until the source has started).
pub fn status() -> Vec<RootStatus> {
    SOURCE.get().map(ChangeSource::status).unwrap_or_default()
}

#[cfg(test)]
#[path = "changesource_tests.rs"]
mod tests;

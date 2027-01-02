//! Backups: a copy of every file, version, bin and account, made on a schedule into a folder the
//! owner chooses (a USB disk, a NAS share, any folder the server can reach), encrypted, in restic's
//! repository format (written with rustic_core). Because the format is restic's, any restic or
//! rustic program can read these backups too: if this server is lost, `restic -r <folder> restore
//! latest --target <somewhere>` with the recovery key gets everything back.
//!
//! Settings live in `<base>/.starsheets-backup.json` (next to `.starsheets-root`, outside the files
//! folder, so they aren't in the backups themselves). That file also holds the recovery key (the
//! repository password), which the owner is asked to keep somewhere else as well: a backup can't
//! be opened without it.
//!
//! What a backup holds: the files folder in use (STORE's chosen folder), stored under the path
//! `/starbase` inside the backup, so a restore with restic gives one `starbase` folder.
//!
//! The schedule: once a day at the hour chosen (server time). A run that was missed (the server
//! was off) happens at the next check. After each backup, old ones are thinned out (keep the last
//! 7 days, 4 weeks, 12 months by default) and the space they used is freed about a week later.
//!
//! Only this server's own backups are ever thinned (card 703): `made` in the settings lists when
//! they were made. What else is in the folder (a lost server's backups, another server's) stays
//! until someone deletes it by hand.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use rustic_backend::BackendOptions;
use rustic_core::{
    BackupOptions, CheckOptions, ConfigOptions, Credentials, DevIdOption, IndexedFull, IndexedTree, KeepOptions, KeyOptions, LimitOption,
    LocalDestination, LsOptions, OpenStatus, PathList, PruneOptions, RepairIndexOptions, RepairSnapshotsOptions, Repository, RepositoryOptions,
    RestoreOptions, SnapshotOptions, TimeOption, TreeId,
    repofile::{IndexFile, Node, SnapshotFile, Tree},
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

/// Inside a backup, the files folder is called this (restic shows it as a folder `starbase`).
const AS_PATH: &str = "/starbase";
/// Files never worth keeping: half-written saves, a move in progress, these settings (they
/// hold the recovery key; they sit inside the files folder when that is the top of STORE) and
/// the photo index with its thumbnails (photos/: made again from the pictures).
const SKIP: &[&str] = &[
    "!*.tmp",
    "!.moving-*",
    "!**/.starbase-restoring-*",
    "!.starsheets-backup.json",
    "!**/.starsheets/photos-cache",
    "!**/.starsheets/*.unread",
    "!**/.starsheets/*.moved",
    // Only room, no data (store/reserve.rs).
    "!**/.starsheets/room-to-delete",
];
/// The name backups are made under (restic's "host"). A container's own name changes whenever it
/// is made again, and restic compares a backup with the last one from the same host.
const HOST: &str = "starbase";

/// The servers (by their data folder) with a backup running (true), or one being deleted or started
/// again (false). A program is one server; the tests run many side by side.
static RUNNING: Mutex<BTreeMap<PathBuf, bool>> = Mutex::new(BTreeMap::new());
/// Settings file reads and writes, one at a time.
static FILE: Mutex<()> = Mutex::new(());
/// By data folder, what couldn't be saved (a full disk, card 703): how the last run went, and the
/// backups made. Saved with the next change; until then a full disk isn't a backup a minute.
static UNSAVED: Mutex<BTreeMap<PathBuf, Map<String, Value>>> = Mutex::new(BTreeMap::new());
const REMEMBERED: &[&str] = &["last", "last_ok", "started", "cut", "since", MADE];
/// The settings' list of when this server's own backups were made.
const MADE: &str = "made";
/// Days before anything goes that can't be brought back. Pieces no backup uses: another server may
/// be writing its first backup here, which is in no list until it is done, so this is also how long
/// that may take. And a damaged backup before it is written over: its pieces may come back (a share
/// that was half connected).
const WAIT_DAYS: i64 = 7;
/// How long a server that has made or tried a backup before waits with the next one after a start.
const AFTER_START: Duration = Duration::from_secs(300);

pub const DISABLED: &str = "Backups are turned off.";

pub fn settings_path(base: &Path) -> PathBuf {
    base.join(".starsheets-backup.json")
}

pub fn running(base: &Path) -> bool {
    at_work(base).is_some()
}

/// What this process does with the backups now: `Some(true)` makes one, `Some(false)` deletes one or
/// starts again.
pub(crate) fn at_work(base: &Path) -> Option<bool> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()).get(base).copied()
}

/// What `read` reads, and what was at work (`ask`) before or after: a backup that ends or begins in
/// between is still open in what was read, and isn't one cut off.
pub(crate) fn beside<T>(ask: impl Fn() -> Option<bool>, read: impl FnOnce() -> T) -> (T, Option<bool>) {
    let before = ask();
    let read = read();
    (read, before.max(ask()))
}

pub fn load(base: &Path) -> Map<String, Value> {
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    read_settings(base).unwrap_or_default()
}

/// Whether the settings can be read, or what to do about it: asked before a folder is set up with
/// a key that then couldn't be saved.
pub fn settings_readable(base: &Path) -> Result<(), String> {
    settings_or_why(base).map(|_| ())
}

/// The settings, or why they can't be read ([`load`] takes those for none).
pub fn settings_or_why(base: &Path) -> Result<Map<String, Value>, String> {
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    read_settings(base)
}

/// A time in the settings. One still to come (over an hour: a clock that ran ahead) is no time at all.
pub fn moment(v: Option<&Value>, now: jiff::Timestamp) -> Option<jiff::Timestamp> {
    v.and_then(Value::as_str).and_then(|t| t.parse::<jiff::Timestamp>().ok()).filter(|t| (*t - now).get_seconds() <= 3600)
}

pub fn enabled(settings: &Map<String, Value>) -> bool {
    settings.get("enabled").and_then(Value::as_bool).unwrap_or(true)
}

/// Caller holds FILE. No file is no settings yet; one that can't be read is an error, never "none":
/// it may hold the only copy of the recovery key.
fn read_settings(base: &Path) -> Result<Map<String, Value>, String> {
    let path = settings_path(base);
    let bad = |e: &dyn std::fmt::Display| {
        eprintln!("backup: settings {}: {e}", path.display());
        "Starbase can't read its backup settings (.starsheets-backup.json in its data folder). Repair that file, or move it somewhere safe: it may hold your recovery key.".to_string()
    };
    let mut s = match std::fs::read(&path) {
        Ok(b) => serde_json::from_slice::<Map<String, Value>>(&b).map_err(|e| bad(&e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(bad(&e)),
    };
    if let Some(unsaved) = UNSAVED.lock().unwrap_or_else(|e| e.into_inner()).get(base) {
        s.extend(unsaved.clone());
    }
    Ok(s)
}

/// Changes some settings (the rest stay), written the safe way (a new file, then renamed), readable
/// only by the server's own user: it holds the recovery key.
pub fn update(base: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> std::io::Result<()> {
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = read_settings(base).map_err(std::io::Error::other)?;
    let was = s.clone();
    change(&mut s);
    let saved = write_settings(base, &s);
    let mut unsaved = UNSAVED.lock().unwrap_or_else(|e| e.into_inner());
    if saved.is_ok() {
        unsaved.remove(base);
    } else {
        // A choice that isn't kept starts no new count either (count_anew in backup_notice.rs).
        if ["to", "on", "enabled"].iter().any(|k| s.get(*k) != was.get(*k)) {
            match was.get("since") {
                Some(t) => s.insert("since".into(), t.clone()),
                None => s.remove("since"),
            };
        }
        s.retain(|k, _| REMEMBERED.contains(&k.as_str()));
        unsaved.insert(base.to_path_buf(), s);
    }
    saved
}

fn write_settings(base: &Path, s: &Map<String, Value>) -> std::io::Result<()> {
    let tmp = base.join(".starsheets-backup.json.tmp");
    let mut file = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut file, &serde_json::to_vec_pretty(s)?)?;
    // On the disk before it takes the old file's place: a power cut never leaves an empty one.
    file.sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, settings_path(base))
}

/// A new recovery key: 32 random hex characters in groups of four, easy to copy and type.
pub fn new_key() -> String {
    let hex = crate::store::random_hex(16);
    hex.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

/// A key as someone typed it (spaces, capitals, no dashes) in the form it was given out.
pub fn clean_key(typed: &str) -> String {
    let hex: String = typed.chars().filter(char::is_ascii_hexdigit).map(|c| c.to_ascii_lowercase()).collect();
    if hex.len() == 32 {
        hex.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
    } else {
        // Someone else's restic password (a repository made elsewhere): use it as it is.
        typed.trim().to_string()
    }
}

fn num(s: &Map<String, Value>, key: &str, default: i64) -> i64 {
    s.get(key).and_then(Value::as_i64).unwrap_or(default)
}

fn repo(to: &str) -> Result<Repository<()>, String> {
    // Without rustic's own copies of the folder lists: reading one through them panics when its
    // pack was cut short, and a copy says nothing about what is in the backup folder.
    let mut opts = RepositoryOptions::default();
    opts.no_cache = true;
    let backends = BackendOptions::default().repository(to).to_backends().map_err(|e| unreadable("folder", e))?;
    Repository::new(&opts, &backends).map_err(|e| unreadable("folder", e))
}

fn open(to: &str, key: &str) -> Result<Repository<OpenStatus>, String> {
    repo(to)?.open(&Credentials::Password(key.to_string())).map_err(|e| {
        let said = e.to_string().to_lowercase();
        if said.contains("password") || said.contains("key") {
            eprintln!("backup: open: {e}");
            "The recovery key doesn't open the backups in that folder.".to_string()
        } else {
            unreadable("open", e)
        }
    })
}

/// Whether a folder already holds a restic repository (its `config` file and `keys` folder).
pub fn is_repository(dir: &Path) -> bool {
    dir.join("config").is_file() && std::fs::read_dir(dir.join("keys")).is_ok_and(|mut k| k.next().is_some())
}

/// The note left in every backup folder (card 212); restic ignores files it doesn't know.
pub const README: &str = "README.txt";
const README_TEXT: &str = "This folder holds Starbase's backups. Don't delete or move files in here by hand: backups share pieces,\n\
so deleting one file can break other backups. To remove a backup, use Settings > Backups > Delete in Starbase.\n";
/// restic's own parts of a backup folder.
const STORE_PARTS: &[&str] = &["config", "keys", "data", "index", "snapshots", "locks"];
/// Someone deleted the files that open the backups (`config`, `keys`) outside Starbase.
pub const DAMAGED: &str =
    "The backup folder is damaged: files Starbase needs to open it were deleted outside Starbase. These backups can't be opened any more.";
/// The nightly run found the folder empty (on the same disk) and started again.
pub const EMPTY_STARTED: &str = "The backup folder was empty, so a new set of backups was started. Older backups are gone.";
/// Deleting a backup or starting again while a backup runs.
pub const BUSY: &str = "A backup is running, try again in a minute.";

/// What a backup folder holds.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Missing,
    /// Nothing (or only our note and hidden files).
    Empty,
    Store,
    /// Some of restic's parts, but not the ones that open it.
    Damaged,
    /// Other people's things, no backups.
    Other,
}

pub fn found(dir: &Path) -> Found {
    if !dir.is_dir() {
        return Found::Missing;
    }
    if is_repository(dir) {
        return Found::Store;
    }
    let names: Vec<String> =
        std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    if names.iter().any(|n| STORE_PARTS.contains(&n.as_str())) {
        Found::Damaged
    } else if names.iter().any(|n| !n.starts_with('.') && n != README) {
        Found::Other
    } else {
        Found::Empty
    }
}

fn write_readme(dir: &Path) {
    let at = dir.join(README);
    if !at.exists() {
        let _ = std::fs::write(at, README_TEXT);
    }
}

/// The disk a folder is on: an empty folder on another disk than before is a mount point whose
/// disk isn't there, not deleted backups.
#[cfg(unix)]
pub fn device(dir: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    dir.metadata().ok().map(|m| m.dev())
}

#[cfg(not(unix))]
pub fn device(_dir: &Path) -> Option<u64> {
    None
}

fn not_there(to: &str) -> String {
    format!("The backup folder {to} isn't there (a disk not plugged in, or a share not mounted?).")
}

const CANT_READ: &str = "Part of the backup folder can't be read, so nothing was changed there. Is its disk or share fully connected?";

fn cant_read(what: &str, e: impl std::fmt::Display) -> String {
    went_wrong(CANT_READ, what, e)
}

/// The pack files (`data/xx/<id>`) in a backup folder. What can't be listed is an error, and so is
/// no `data` folder at all: the disk or share isn't all there, which isn't the same as deleted.
fn packs_on_disk(to: &Path) -> Result<HashSet<String>, String> {
    list_packs(to, true)
}

/// [`packs_on_disk`]; not `strict` (a restore), one of its folders that can't be listed is left out.
fn list_packs(to: &Path, strict: bool) -> Result<HashSet<String>, String> {
    let cant = |e: std::io::Error| cant_read("data", e);
    let mut all = HashSet::new();
    for sub in std::fs::read_dir(to.join("data")).map_err(cant)? {
        let sub = sub.map_err(cant)?;
        // Only rustic's own folders: a NAS puts things of its own beside them.
        if sub.file_name().len() != 2 {
            continue;
        }
        let names = std::fs::read_dir(sub.path())
            .and_then(|r| r.map(|p| p.map(|p| p.file_name().to_string_lossy().into_owned())).collect::<Result<Vec<_>, _>>());
        match names {
            Ok(names) => all.extend(names),
            Err(e) if strict => return Err(cant(e)),
            Err(e) => eprintln!("backup: data: {}: {e}", sub.path().display()),
        }
    }
    Ok(all)
}

/// Every backup in the folder `to`, or an error. rustic's own list alone takes a `snapshots` folder
/// that can't be read for one without backups, and then no piece looks used.
fn every_backup<S: rustic_core::Open>(repo: &Repository<S>, to: &Path) -> Result<Vec<SnapshotFile>, String> {
    let cant = |e: std::io::Error| cant_read("snapshots", e);
    let mut there = HashSet::new();
    for f in std::fs::read_dir(to.join("snapshots")).map_err(cant)? {
        let name = f.map_err(cant)?.file_name().to_string_lossy().into_owned();
        if name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
            there.insert(name);
        }
    }
    let snaps = repo.get_all_snapshots().map_err(|e| cant_read("snapshots", e))?;
    for sn in &snaps {
        there.remove(&*sn.id.to_hex());
    }
    if there.is_empty() { Ok(snaps) } else { Err(cant_read("snapshots", format!("{there:?} can't be read"))) }
}

/// rustic's repair keeps a damaged file, cut down to the pieces that are left, under its name plus
/// this suffix. Restore skips such a file (by its first name): a short file is worse than none.
const REPAIRED: &str = ".repaired";
/// After the name of a folder that a restore leaves out as a whole.
const WHOLE_FOLDER: &str = " (the whole folder)";

/// The backups this server made, by the time each was made (it stays when a backup is mended).
fn made(s: &Map<String, Value>) -> HashSet<String> {
    s.get(MADE).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

fn time_of(sn: &SnapshotFile) -> String {
    sn.time.timestamp().to_string()
}

/// Whether this server made every one of these backups.
fn all_own(snaps: &[SnapshotFile], made: &HashSet<String>) -> bool {
    snaps.iter().all(|sn| made.contains(&time_of(sn)))
}

/// Pieces no backup needed at an earlier freeing of space: still there, but the index doesn't have
/// them. If a backup does use them after all, [`mend`] takes them back.
fn waiting<S: rustic_core::Open>(repo: &Repository<S>, packs: &HashSet<String>) -> Result<HashSet<String>, String> {
    let mut all = HashSet::new();
    for f in repo.stream_files::<IndexFile>().map_err(|e| failed("index files", e))? {
        let (_, f) = f.map_err(|e| failed("index file", e))?;
        for p in f.packs_to_delete.iter().chain(&f.packs_to_recover).filter(|p| packs.contains(&*p.id.to_hex())) {
            all.extend(p.blobs.iter().map(|b| b.id.to_hex().to_string()));
        }
    }
    Ok(all)
}

/// A file whose pieces are gone (not in the index, or its pack deleted).
fn lost<S: IndexedFull>(repo: &Repository<S>, packs: &HashSet<String>, n: &Node) -> bool {
    n.content.as_ref().is_some_and(|c| c.iter().any(|b| repo.get_index_entry(b).map_or(true, |e| !packs.contains(&*e.pack.to_hex()))))
}

/// Whether the folder holds a pack no index names. After a repair of the index that is one whose own
/// list of contents can't be read: what is in it looks lost, but may not be.
fn unnamed_pack<S: rustic_core::Open>(repo: &Repository<S>, to: &Path) -> Result<bool, String> {
    let mut packs = packs_on_disk(to)?;
    packs.retain(|p| p.len() == 64 && p.bytes().all(|b| b.is_ascii_hexdigit()));
    for f in repo.stream_files::<IndexFile>().map_err(|e| failed("index files", e))? {
        let (_, f) = f.map_err(|e| failed("index file", e))?;
        for p in f.packs.iter().chain(&f.packs_to_delete).chain(&f.packs_to_recover) {
            packs.remove(&*p.id.to_hex());
        }
    }
    Ok(!packs.is_empty())
}

/// Everything below a folder in a backup, each folder before what is in it, with what `list` said
/// when a folder's own list couldn't be had. Not rustic's own walk: after a list that is gone, that
/// one gives the files that follow the wrong folder.
struct Walk<F> {
    list: F,
    open: Vec<(PathBuf, std::vec::IntoIter<Node>)>,
}

impl<F> Walk<F> {
    fn new(top: Tree, list: F) -> Self {
        Self { list, open: vec![(PathBuf::new(), top.nodes.into_iter())] }
    }
}

impl<E, F: Fn(&TreeId) -> Result<Tree, E>> Iterator for Walk<F> {
    type Item = (PathBuf, Node, Option<E>);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (at, nodes) = self.open.last_mut()?;
            let Some(n) = nodes.next() else {
                self.open.pop();
                continue;
            };
            let path = at.join(n.name());
            let no_list = match n.subtree.as_ref().map(|id| (self.list)(id)) {
                Some(Ok(tree)) => {
                    self.open.push((path.clone(), tree.nodes.into_iter()));
                    None
                }
                Some(Err(e)) => Some(e),
                None => None,
            };
            return Some((path, n, no_list));
        }
    }
}

/// One backup's damage: when it was made (its key in the settings file), the files lost (and the
/// folders whose list is), whether its list of files itself is gone, the ids of the pieces and
/// lists lost, whether some of its pieces are among the waiting ones, and the ids of the lists that
/// can't be read although their pack is there. Those are not lost: another reading, or a repair of
/// the disk, may bring them back. So they never let a backup be written over.
struct Hurt {
    time: String,
    files: Vec<String>,
    unreadable: bool,
    lost: BTreeSet<String>,
    waits: bool,
    unread: BTreeSet<String>,
}

/// Why a folder's list couldn't be had.
#[derive(Clone, Copy, PartialEq)]
enum NoList {
    Gone,
    Waits,
    Unread,
}

impl Hurt {
    /// Exactly what is lost, as one short text. Not the names: a mark holds only so many of them,
    /// and a file can lose more of its pieces.
    fn print(&self) -> String {
        hex::encode(Sha256::digest(self.lost.iter().flat_map(|id| id.bytes()).collect::<Vec<u8>>()))
    }
}

/// Those of `snaps` with pieces the index or the disk doesn't have, also those that only wait.
fn damage_in<S: IndexedFull>(repo: &Repository<S>, packs: &HashSet<String>, snaps: &[SnapshotFile]) -> Result<Vec<Hurt>, String> {
    let waiting = waiting(repo, packs)?;
    // An empty folder's list is always the same, so nothing is missing when it can't be read.
    let empty = Tree::default().serialize().map_err(|e| failed("empty list", e))?.1;
    let list = |id: &TreeId| -> Result<Tree, NoList> {
        if repo.get_index_entry(id).is_ok_and(|e| packs.contains(&*e.pack.to_hex())) {
            return match repo.get_tree(id) {
                Err(_) if *id == empty => Ok(Tree::default()),
                tree => tree.map_err(|e| {
                    eprintln!("backup: folder list {id}: {e}");
                    NoList::Unread
                }),
            };
        }
        Err(if waiting.contains(&*id.to_hex()) { NoList::Waits } else { NoList::Gone })
    };
    let mut hurt = Vec::new();
    for sn in snaps {
        let mut h = Hurt { time: time_of(sn), files: Vec::new(), unreadable: false, lost: BTreeSet::new(), waits: false, unread: BTreeSet::new() };
        let mut top = Some(sn.tree);
        let files = list(&sn.tree).and_then(|all| {
            top = all.nodes.iter().find(|n| Path::new("/").join(n.name()) == Path::new(AS_PATH)).and_then(|n| n.subtree);
            top.map_or(Err(NoList::Gone), |id| list(&id))
        });
        match files {
            Ok(files) => {
                for (path, n, no_list) in Walk::new(files, list) {
                    let id = n.subtree.map(|id| id.to_hex().to_string());
                    match no_list {
                        Some(NoList::Waits) => h.waits = true,
                        Some(NoList::Gone) => h.lost.extend(id),
                        Some(NoList::Unread) => h.unread.extend(id),
                        None => {}
                    }
                    let mut gone = no_list.is_some_and(|why| why != NoList::Waits);
                    for b in n.content.iter().flatten() {
                        if !repo.get_index_entry(b).is_ok_and(|e| packs.contains(&*e.pack.to_hex())) {
                            if waiting.contains(&*b.to_hex()) {
                                h.waits = true;
                            } else {
                                gone = true;
                                h.lost.insert(b.to_hex().to_string());
                            }
                        }
                    }
                    if gone {
                        h.files.push(path.to_string_lossy().into_owned());
                    }
                }
            }
            Err(NoList::Waits) => h.waits = true,
            Err(NoList::Unread) => {
                h.unreadable = true;
                h.unread.extend(top.map(|id| id.to_hex().to_string()));
            }
            // Readable but without a files folder: written over after its list was lost. Its lasting
            // mark says so; nothing more is lost now.
            Err(NoList::Gone) => {
                h.unreadable = top.is_some();
                h.lost.extend(top.map(|id| id.to_hex().to_string()));
            }
        }
        if !h.lost.is_empty() || h.waits || !h.unread.is_empty() {
            let (files, unread) = (h.files.len(), h.unread.len());
            eprintln!(
                "backup {}: {files} files lost, list of files gone: {}, pieces waiting: {}, lists that can't be read: {unread}",
                sn.id, h.unreadable, h.waits
            );
            hurt.push(h);
        }
    }
    Ok(hurt)
}

/// The part of a backup's mark in the settings that stays: what was lost when it was written over.
/// A mark with `since` is what the last look found, and goes when the pieces are back; one without
/// (all of them, before card 703) is of a backup that was written over. `over` is the backup's id
/// from just before that: the mark stays once that one isn't `there` any more, so a stop in between
/// leaves no whole backup marked for good.
fn lasting(mark: &Value, there: impl Fn(&str) -> bool) -> Value {
    if mark["since"].is_null() {
        mark.clone()
    } else if mark["over"].as_str().is_some_and(|old| !there(old)) {
        json!({ "files": mark["files"], "unreadable": mark["unreadable"] })
    } else {
        mark["lasting"].clone()
    }
}

/// A lasting mark with what was found now added.
fn mark_with(lasting: &Value, h: &Hurt) -> Value {
    let mut files: BTreeSet<String> = lasting["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    files.extend(h.files.iter().cloned());
    // Deferred hardening: a cap on how many names are kept (card 212).
    let files: Vec<String> = files.into_iter().take(5000).collect();
    json!({ "files": files, "unreadable": h.unreadable || lasting["unreadable"] == true })
}

/// Whether damage marked like this was there long enough, and often enough, to be there for good: a
/// week, and found on two days since the first, today being the second. Only asked of a mark of
/// exactly the same loss ([`Hurt::print`]): any other starts the week again.
fn for_good(mark: &Value, now: jiff::Timestamp) -> bool {
    let since = mark["since"].as_str().and_then(|t| t.parse::<jiff::Timestamp>().ok());
    since.is_some_and(|t| (now - t).get_seconds() >= WAIT_DAYS * 86400) && mark["again"].as_str().is_some_and(|d| d != day(&now.to_string()))
}

/// The day (UTC) of a saved time.
fn day(time: &str) -> &str {
    time.get(..10).unwrap_or(time)
}

/// How the lists of folders are written (0 to 3), in the settings. rustic stores a list only if the
/// index doesn't have it, and the index still has one that can't be read. Its name is made from what
/// is in it, so with a detail nobody needs written another way every list gets a new name, and is
/// stored anew from the disk. What is in the files is not read again. There are four ways for
/// the whole backup folder, so this helps three times in all, whichever folders are hit; after that a
/// new backup can lack an unchanged folder again, and says so.
const LISTS: &str = "lists";

fn lists_written(opts: &mut BackupOptions, way: i64) {
    opts.ignore_save_opts.set_atime = (way & 1 != 0).then_some(TimeOption::No);
    opts.ignore_save_opts.set_devid = (way & 2 != 0).then_some(DevIdOption::Yes);
}

/// Marks the backup just made, if something isn't in it. Returns whether that is so.
fn new_one_damaged(base: &Path, to: &str, key: &str, snap: &SnapshotFile) -> Result<bool, String> {
    let repo = open(to, key)?.to_indexed().map_err(|e| failed("index", e))?;
    let found = damage_in(&repo, &packs_on_disk(Path::new(to))?, std::slice::from_ref(snap))?;
    let Some(h) = found.iter().find(|h| !h.lost.is_empty() || !h.unread.is_empty()) else { return Ok(false) };
    let mut mark = mark_with(&Value::Null, h);
    mark["lost"] = json!(h.print());
    mark["since"] = json!(jiff::Timestamp::now().to_string());
    update(base, |s| {
        let marks = s.entry("damaged").or_insert_with(|| json!({}));
        if !marks.is_object() {
            *marks = json!({});
        }
        marks[&h.time] = mark;
    })
    .map_err(|e| failed("settings", e))?;
    Ok(true)
}

/// Before each nightly backup (card 212): notices pieces deleted outside Starbase. Mends the index
/// (so the backup puts back what the live files still have) and marks the backups that can't be
/// fully restored now in the settings file. One that stays damaged for a week is written over
/// without what it lost, so that space can be freed again; not in a folder that holds others'
/// backups too (card 703), and never for what can't be read while its pack is there (card 718). Returns how many backups were newly found damaged this time.
fn mend(base: &Path, to: &str, key: &str) -> Result<usize, String> {
    let (new, over, repo) = look(base, to, key)?;
    if !over.is_empty() {
        let mut opts = RepairSnapshotsOptions::default();
        opts.delete = true;
        opts.suffix = REPAIRED.to_string();
        repo.repair_snapshots(&opts, over, false).map_err(|e| failed("repair snapshots", e))?;
    }
    Ok(new)
}

/// [`mend`] without the writing over: how many are newly damaged, and the backups to write over.
/// Also the store as it was looked at: what is written over is what was found lost in that index.
fn look(base: &Path, to: &str, key: &str) -> Result<(usize, Vec<SnapshotFile>, Repository<impl IndexedFull>), String> {
    let dir = Path::new(to);
    let full = || open(to, key)?.to_indexed().map_err(|e| failed("index", e));
    let packs = packs_on_disk(dir)?;
    let mut repo = full()?;
    let mut snaps = every_backup(&repo, dir)?;
    let s = load(base);
    let marked: BTreeMap<String, Value> = s.get("damaged").and_then(Value::as_object).map(|m| m.clone().into_iter().collect()).unwrap_or_default();
    // Stopped while a backup was written over: the old one is still there too. Start again from that.
    let half = |sn: &SnapshotFile| {
        let over = marked.get(&time_of(sn))?["over"].as_str()?;
        let old = snaps.iter().find(|old| old.id.to_string() == over)?;
        (old.id != sn.id && old.original == sn.original).then_some(sn.id)
    };
    let halves: Vec<_> = snaps.iter().filter_map(half).collect();
    let there: HashSet<String> = snaps.iter().map(|sn| sn.id.to_string()).collect();
    if !halves.is_empty() {
        repo.delete_snapshots(&halves).map_err(|e| failed("forget half", e))?;
        snaps.retain(|sn| !halves.contains(&sn.id));
    }
    // What the last look found, if exactly that is lost now.
    let same = |h: &Hurt| marked.get(&h.time).filter(|m| m["lost"].as_str() == Some(h.print().as_str()));
    let mut hurt = damage_in(&repo, &packs, &snaps)?;
    if hurt.iter().any(|h| h.waits || !h.lost.is_empty()) {
        // Also when pieces only wait: an index that names a deleted piece keeps it from being stored
        // again. Every pack is read anew at new damage: a waiting piece that a backup does use is
        // taken back at once (left to rustic that takes another waiting time, and until then backups
        // that use it can't be restored), and one marked before its own server had listed what is in
        // it stays unknown otherwise. Not at damage known already: while all are read there is no
        // index, so nothing can be restored, and pieces that wait start waiting again. Packs that
        // came back are read either way.
        let mut opts = RepairIndexOptions::default();
        opts.read_all = hurt.iter().any(|h| h.waits || same(h).is_none());
        open(to, key)?.repair_index(&opts, false).map_err(|e| failed("repair index", e))?;
        repo = full()?;
        hurt = damage_in(&repo, &packs_on_disk(dir)?, &snaps)?;
        hurt.retain(|h| !h.lost.is_empty() || !h.unread.is_empty());
    }
    let own = made(&s);
    let newest = snaps.iter().filter(|sn| own.contains(&time_of(sn))).max_by(|a, b| a.time.cmp(&b.time)).map(time_of);
    if hurt.iter().any(|h| !h.unread.is_empty() && Some(&h.time) == newest.as_ref()) {
        let saved = update(base, |s| {
            s.insert(LISTS.into(), json!((num(s, LISTS, 0) + 1) % 4));
        });
        if let Err(e) = saved {
            eprintln!("backup: the settings couldn't be saved, so the damaged folder list isn't stored anew: {e}");
        }
    }
    let now = jiff::Timestamp::now();
    // rustic takes waiting pieces for lost ones, so not while any wait.
    let mut over: HashSet<&str> = HashSet::new();
    if all_own(&snaps, &own) {
        over.extend(hurt.iter().filter(|h| !h.waits && h.unread.is_empty() && same(h).is_some_and(|m| for_good(m, now))).map(|h| h.time.as_str()));
    }
    if !over.is_empty() && (packs_on_disk(dir)? != packs || unnamed_pack(&repo, dir)?) {
        over.clear();
    }
    let mut marks: BTreeMap<String, Value> =
        marked.iter().map(|(t, m)| (t.clone(), lasting(m, |id| there.contains(id)))).filter(|(_, m)| !m.is_null()).collect();
    for h in &hurt {
        let stays = marks.get(&h.time).cloned().unwrap_or(Value::Null);
        let mut mark = mark_with(&stays, h);
        let was = same(h);
        mark["lost"] = json!(h.print());
        let now = now.to_string();
        mark["since"] = was.map(|m| m["since"].clone()).filter(|t| !t.is_null()).unwrap_or_else(|| json!(now));
        mark["again"] = was.map(|m| m["again"].clone()).unwrap_or_default();
        if mark["again"].is_null() && mark["since"].as_str().map(day) != Some(day(&now)) {
            mark["again"] = json!(day(&now));
        }
        mark["lasting"] = stays;
        if over.contains(h.time.as_str()) {
            mark["over"] = json!(snaps.iter().find(|sn| time_of(sn) == h.time).map(|sn| sn.id.to_string()));
        }
        marks.insert(h.time.clone(), mark);
    }
    if marks != marked {
        let saved = update(base, |s| {
            s.insert("damaged".into(), json!(marks));
        });
        // Its mark is all that tells a backup written over from a whole one.
        if let Err(e) = saved {
            eprintln!("backup: the settings couldn't be saved, so no damaged backup is written over: {e}");
            over.clear();
        }
    }
    let new = hurt.iter().filter(|h| !marked.contains_key(&h.time)).count();
    snaps.retain(|sn| over.contains(time_of(sn).as_str()));
    Ok((new, snaps, repo))
}

/// Takes the one backup slot for work other than a backup (delete, start again).
fn reserve(base: &Path, busy: &str) -> Result<Run, String> {
    take_slot(base, busy, false)
}

fn take_slot(base: &Path, busy: &str, backup: bool) -> Result<Run, String> {
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if running.contains_key(base) {
        return Err(busy.into());
    }
    running.insert(base.to_path_buf(), backup);
    Ok(Run { reserved: base.to_path_buf() })
}

fn folder_and_key(base: &Path) -> Result<(String, String), String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?.to_string();
    Ok((to, s.get("key").and_then(Value::as_str).unwrap_or("").to_string()))
}

/// About how much deleting backup `id` frees: the pieces only it holds.
pub fn frees(base: &Path, id: &str) -> Result<u64, String> {
    let (to, key) = folder_and_key(base)?;
    let repo = open(&to, &key)?.to_indexed().map_err(|e| unreadable("index", e))?;
    let (mut mine, mut others) = (HashSet::new(), HashSet::new());
    for sn in repo.get_all_snapshots().map_err(|e| unreadable("snapshots", e))? {
        let sid = sn.id.to_string();
        let opts = LsOptions::default();
        let Ok(node) = repo.node_from_snapshot_path(&format!("{sid}:{AS_PATH}"), |_| true) else {
            continue;
        };
        let Ok(ls) = repo.ls(&node, &opts) else {
            continue;
        };
        for (_, n) in ls.flatten() {
            if let Some(c) = n.content {
                if sid == id { mine.extend(c) } else { others.extend(c) }
            }
        }
    }
    Ok(mine.difference(&others).filter_map(|b| repo.get_index_entry(b).ok()).map(|e| u64::from(e.location.length)).sum())
}

/// Deletes backup `id` (no Undo, card 212). The space only it used is freed at a clean-up a week or more later.
pub fn delete(base: &Path, id: &str) -> Result<(), String> {
    let _run = reserve(base, BUSY)?;
    let (to, key) = folder_and_key(base)?;
    let repo = open(&to, &key)?;
    let snaps = repo.get_all_snapshots().map_err(|e| unreadable("snapshots", e))?;
    let Some(sn) = snaps.iter().find(|s| s.id.to_string() == id) else {
        return Err("That backup isn't there any more.".into());
    };
    let time = time_of(sn);
    // Stopped while it was written over: the other copy keeps the mark.
    let twice = snaps.iter().any(|s| s.id != sn.id && time_of(s) == time);
    repo.delete_snapshots(&[sn.id]).map_err(|e| went_wrong("The backup couldn't be deleted.", "forget", e))?;
    update(base, |s| {
        if twice {
            return;
        }
        forget(s, std::slice::from_ref(&time));
        if let Some(d) = s.get_mut("damaged").and_then(Value::as_object_mut) {
            d.remove(&time);
        }
    })
    .ok();
    // The next clean-up is when this one's pieces have waited long enough.
    let cleaned = prune(base, Path::new(&to), &repo, true);
    update(base, |s| {
        s.insert("pruned".into(), json!(cleaned.to_string()));
    })
    .ok();
    Ok(())
}

/// Backups that are gone leave the list of this server's own.
fn forget(s: &mut Map<String, Value>, times: &[String]) {
    if let Some(m) = s.get_mut(MADE).and_then(Value::as_array_mut) {
        m.retain(|t| !times.iter().any(|gone| t == gone));
    }
}

/// "Start new backups here" (card 212): a damaged or emptied folder gets a new set of backups,
/// locked with the same recovery key. Only restic's own parts are removed.
pub fn fresh(base: &Path) -> Result<(), String> {
    let _run = reserve(base, BUSY)?;
    let (to, key) = folder_and_key(base)?;
    let dir = Path::new(&to);
    match found(dir) {
        Found::Damaged | Found::Empty => {}
        Found::Store => return Err("That folder has working backups in it already.".into()),
        Found::Missing => return Err(not_there(&to)),
        Found::Other => return Err(no_store(&to)),
    }
    for part in STORE_PARTS {
        let p = dir.join(part);
        let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
    }
    prepare(&to, &key)?;
    let dev = device(dir);
    update(base, |s| {
        s.remove("damaged");
        if let Some(d) = dev {
            s.insert("dev".into(), json!(d));
        }
    })
    .map_err(|e| went_wrong("The new backups couldn't be started.", "settings", e))
}

/// Card 407: where among Starbase's own files `to` lies, if it does: "files" (what it shows) or
/// "data" (elsewhere in the data folder, which the owner can choose as the files). Backups hold every
/// shared drive, and the owner has their key: from there they could be downloaded and opened at home.
fn among_the_files(to: &str, base: &Path, root: &Path) -> std::io::Result<Option<&'static str>> {
    for (top, place) in [(root, "files"), (base, "data")] {
        if crate::mounts::shown_by_the_app(Path::new(to), &[top])? {
            return Ok(Some(place));
        }
    }
    Ok(None)
}

/// Refuses a newly chosen folder among the files, or one that can't be told.
pub fn refuse_among_the_files(to: &str, base: &Path, root: &Path) -> Result<(), String> {
    match among_the_files(to, base, root) {
        Ok(None) => Ok(()),
        Ok(Some(place)) => Err(lies_inside(place)),
        Err(e) => Err(went_wrong(
            "Starbase can't tell whether that folder lies outside its own files, so it can't be used for backups: see \"Backups\" in the install guide.",
            "where",
            e,
        )),
    }
}

fn lies_inside(place: &str) -> String {
    let place = if place == "files" { "the files Starbase shows" } else { "Starbase's data folder" };
    format!(
        "That folder lies inside {place}. Backups hold everyone's files and every shared drive, so choose another folder, best on another disk or share."
    )
}

/// The folder in use lies among the files (chosen before this was refused, or linked in since):
/// said in Settings.
pub fn lies_among_the_files(to: &str, base: &Path, root: &Path) -> Option<&'static str> {
    if to.is_empty() { None } else { among_the_files(to, base, root).ok().flatten() }
}

/// The setting that says what [`outside_now`] answered when the folder was found outside the files.
pub const OUTSIDE: &str = "outside";

/// The backup folder `to` and the folder it really is, links followed.
pub fn outside_now(to: &str) -> Value {
    json!({ "to": to, "is": std::fs::canonicalize(to).ok() })
}

/// Before a backup: once outside the files, `to` may not become a link to a folder among them. The
/// same folder as before goes on whatever was linked in since, and so does one chosen before this
/// was asked: no backups at all would be worse, and Settings says where it lies. For the same reason
/// it goes on, with a line in the log, when that can't be told or can't be remembered.
fn still_outside(base: &Path, to: &str, was: Option<&Value>, root: &Path) -> Result<(), String> {
    let now = outside_now(to);
    if was == Some(&now) {
        return Ok(());
    }
    match among_the_files(to, base, root) {
        Ok(None) => {
            let saved = update(base, |s| {
                s.insert(OUTSIDE.into(), now);
            });
            if let Err(e) = saved {
                eprintln!("backup: settings: {e}");
            }
            Ok(())
        }
        Ok(Some(place)) if was.is_some_and(|w| w["to"] == now["to"]) => Err(lies_inside(place)),
        Ok(Some(_)) => Ok(()),
        Err(e) => {
            eprintln!("backup: can't tell whether the backup folder lies among the files: {e}");
            Ok(())
        }
    }
}

/// Slips in a backup folder's path, before anything else is asked about it.
pub fn path_makes_sense(to: &str) -> Result<(), String> {
    let dir = Path::new(to);
    if !dir.is_absolute() {
        return Err("Give the whole path of the folder, starting with /.".into());
    }
    if !dir.is_dir() && !dir.parent().is_some_and(Path::is_dir) {
        return Err("That folder doesn't exist, and neither does the one it would go in.".into());
    }
    Ok(())
}

/// Checks a folder chosen for backups and gets it ready: an empty (or new) folder becomes a new
/// backup store locked with `key`; one that already holds backups must open with `key`.
pub fn prepare(to: &str, key: &str) -> Result<&'static str, String> {
    path_makes_sense(to)?;
    let dir = Path::new(to);
    match found(dir) {
        Found::Store => {
            open(to, key)?;
            write_readme(dir);
            return Ok("found");
        }
        Found::Damaged => return Err(format!("{DAMAGED} Press \"Start new backups here\" to use it again.")),
        Found::Other => {
            return Err("That folder has other things in it. Choose an empty folder (or make a new one inside it) for the backups.".into());
        }
        Found::Empty => {}
        Found::Missing => {
            std::fs::create_dir(dir).map_err(|e| format!("Can't make that folder: {e}"))?;
        }
    }
    // Can the server write there? (A read-only disk fails here, not at 3 am.)
    let probe = dir.join(".starbase-write-test");
    std::fs::write(&probe, b"ok").map_err(|e| format!("The server can't write in that folder: {e}"))?;
    let _ = std::fs::remove_file(&probe);
    repo(to)?
        .init(&Credentials::Password(key.to_string()), &KeyOptions::default(), &ConfigOptions::default())
        .map_err(|e| went_wrong("The backups couldn't be set up in that folder.", "init", e))?;
    write_readme(dir);
    Ok("made")
}

/// Reserves the one backup slot before starting work, including work handed to a thread.
pub struct Run {
    reserved: PathBuf,
}

impl Drop for Run {
    fn drop(&mut self) {
        RUNNING.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.reserved);
    }
}

pub fn start(base: &Path) -> Result<Run, String> {
    // Changing the master switch and admitting new work cannot race. Turning backups off
    // leaves already admitted work to finish.
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if !enabled(&read_settings(base)?) {
        return Err(DISABLED.into());
    }
    take_slot(base, "A backup is running already.", true)
}

impl Run {
    /// Makes one backup of `root`, then thins out old ones.
    pub fn run(self, base: &Path, root: &Path, why: &str) -> Result<String, String> {
        run_reserved(base, root, why)
    }
}

/// A backup begins. One that never came to its end is remembered as `cut` until one does: else each
/// night's backup would hide that the one before it was cut off.
fn begin(s: &mut Map<String, Value>, started: jiff::Timestamp) {
    if let Some(before) = s.insert("started".into(), json!(started.to_string())) {
        s.insert("cut".into(), before);
    }
    // Never a good one, and settings from before `since`: the notice (backup_notice.rs) counts from here.
    if moment(s.get("last_ok"), started).or_else(|| moment(s.get("since"), started)).is_none() {
        s.insert("since".into(), json!(started.to_string()));
    }
}

/// A backup that panics has failed, like any other: without this it would seem cut off by the server.
fn caught(work: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| Err(failed("backup", "it panicked")))
}

fn run_reserved(base: &Path, root: &Path, why: &str) -> Result<String, String> {
    let started = jiff::Timestamp::now();
    update(base, |s| begin(s, started)).ok();
    let mut folders = Vec::new();
    let r = caught(|| {
        // Extra folders (bind mounts) the owner left out, or on a network share by default: skipped.
        let store = crate::store::Store { root: root.to_path_buf(), keep: 0, spaces: true };
        folders = crate::mounts::extra_folders(&store);
        // A fresh checked copy of the photo index in the settings folder, for this backup to carry
        // (the live index is left out: a file copy of a live database may not open; card 196).
        crate::photolink::copy_index_of(&store);
        run_inner(base, root, why, &crate::mounts::backup_excludes(&folders))
    })
    .map_err(|e| crate::backup_notice::reason(base, e));
    let finished = jiff::Timestamp::now();
    update(base, |s| {
        s.remove("started");
        s.remove("cut");
        let mut last =
            json!({ "when": finished.to_string(), "ok": r.is_ok(), "message": r.as_ref().map_or_else(|e| e.clone(), Clone::clone), "why": why });
        // Card 303 review 4 (L5): a drive's `+<id>` is for its members only, never in "last".
        last["folders"] = json!(
            folders
                .iter()
                .filter(|f| !crate::sharing::drive_top(&f.path))
                .map(|f| json!({ "account": f.account, "name": f.name, "included": f.included }))
                .collect::<Vec<_>>()
        );
        if r.is_ok() {
            s.insert("last_ok".into(), json!(finished.to_string()));
        } else {
            last["seconds"] = json!((finished - started).get_seconds());
        }
        s.insert("last".into(), last);
    })
    .ok();
    r
}

const HURT: &str = ": files in the backup folder are missing or can't be read (marked in Settings). To be safe, choose a new, empty folder for backups, and keep the old one";
const NEW_DAMAGED: &str = "The new backup is damaged: something in the backup folder can't be read, so not everything is in it. What is missing is marked in Settings > Backups. Choose a new, empty folder for backups, and keep the old one: the rest can still be restored from it.";

fn run_inner(base: &Path, root: &Path, why: &str, left_out: &[String]) -> Result<String, String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?.to_string();
    let key = s.get("key").and_then(Value::as_str).ok_or("There is no recovery key.")?.to_string();
    let dir = Path::new(&to);
    if dir.is_dir() {
        still_outside(base, &to, s.get(OUTSIDE), root)?;
    }
    let mut fresh = "";
    match found(dir) {
        Found::Store => {}
        Found::Missing => return Err(not_there(&to)),
        Found::Damaged => return Err(DAMAGED.into()),
        Found::Other => return Err(no_store(&to)),
        // Emptied outside Starbase. A person clicking "Back up now" starts a new set there with the
        // saved key (#482). The nightly run starts again by itself only on the disk the folder was
        // on (James, card 212): an unmounted share or a missing disk looks like an empty folder.
        Found::Empty => {
            let same_disk = matches!(s.get("dev").and_then(Value::as_u64), Some(d) if Some(d) == device(dir));
            if why == "daily" && !same_disk {
                if s.get("dev").is_some() {
                    return Err(not_there(&to));
                }
                return Err(format!("{} Click \"Back up now\" to start new backups there.", no_store(&to)));
            }
            prepare(&to, &key)?;
            fresh = EMPTY_STARTED;
        }
    }
    write_readme(dir);
    let hurt = mend(base, &to, &key)?;
    // Pieces left behind by a backup deleted by hand are freed within two weeks (card 212). Before
    // the backup: on a full disk that fails, and would never get to it.
    let pruned = s.get("pruned").and_then(Value::as_str).and_then(|t| t.parse::<jiff::Timestamp>().ok());
    let mut cleaned = None;
    if pruned.is_some_and(|t| (jiff::Timestamp::now() - t).get_seconds() > WAIT_DAYS * 86400) {
        cleaned = Some(prune(base, dir, &open(&to, &key)?, false));
    }
    let repo = open(&to, &key)?;
    let repo = repo.to_indexed_ids().map_err(|e| failed("index", e))?;
    let mut opts = BackupOptions::default().as_path(PathBuf::from(AS_PATH));
    lists_written(&mut opts, num(&load(base), LISTS, 0));
    opts.excludes.globs = SKIP.iter().map(|g| (*g).to_string()).chain(left_out.iter().cloned()).collect();
    let source = PathList::from_iter([root.to_path_buf()]).sanitize().map_err(|e| failed("source", e))?;
    let snap = SnapshotOptions::default()
        .label("starbase".to_string())
        .host(HOST.to_string())
        .add_tags(&format!("starbase,{why}"))
        .and_then(|o| o.to_snapshot())
        .map_err(|e| failed("snapshot", e))?;
    let snap = repo.backup(&opts, &source, snap).map_err(|e| failed("backup", e))?;
    let (files, added) = snap.summary.as_ref().map_or((0, 0), |m| (m.total_files_processed, m.data_added_packed));
    // Saved before anything is thinned: only what is on the list may go. Not saved, nothing goes.
    let just_made = time_of(&snap);
    let mut own = HashSet::new();
    let listed = update(base, |s| {
        own = made(s);
        own.insert(just_made.clone());
        let mut all: Vec<&String> = own.iter().collect();
        all.sort();
        s.insert(MADE.into(), json!(all));
    });
    if let Err(e) = &listed {
        eprintln!("backup: the settings couldn't be saved, so no old backups are removed: {e}");
    }
    // Nothing older goes while the new one isn't whole.
    if new_one_damaged(base, &to, &key, &snap)? {
        return Err(NEW_DAMAGED.into());
    }
    // The new backup is good even if no old one could go; why is in the log.
    let gone = if listed.is_ok() { thin_out(&repo, &s, &own, &just_made).unwrap_or_default() } else { Vec::new() };
    let removed = gone.len();
    if removed > 0 {
        cleaned = Some(prune(base, dir, &repo, true));
    }
    if jiff::Zoned::now().weekday() == jiff::civil::Weekday::Sunday {
        weekly_check(&to, &key);
    }
    let dev = device(dir);
    update(base, |s| {
        forget(s, &gone);
        if cleaned.is_some() || pruned.is_none() {
            s.insert("pruned".into(), json!(cleaned.unwrap_or_else(jiff::Timestamp::now).to_string()));
        }
        if let Some(d) = dev {
            s.insert("dev".into(), json!(d));
        }
    })
    .ok();
    Ok(format!(
        "{fresh}{}Backed up {files} files ({} new){}{}",
        if fresh.is_empty() { "" } else { " " },
        human(added),
        match removed {
            0 => String::new(),
            1 => "; 1 old backup removed".to_string(),
            n => format!("; {n} old backups removed"),
        },
        match hurt {
            0 => String::new(),
            1 => format!("; 1 older backup is damaged{HURT}"),
            n => format!("; {n} older backups are damaged{HURT}"),
        }
    ))
}

/// Sundays: restic's own quick check (no data read), for anything the nightly look misses. Log only.
fn weekly_check(to: &str, key: &str) {
    match open(to, key).map(|r| r.check(CheckOptions::default())) {
        Ok(Ok(res)) if !res.0.is_empty() => eprintln!("backup: weekly check found {} problems", res.0.len()),
        Ok(Err(e)) => eprintln!("backup: weekly check: {e}"),
        _ => {}
    }
}

/// How space is freed. Never at once: another server may be writing its first backup here, and
/// pieces that are in no list yet look unused. rustic marks them, and deletes them at a later
/// freeing if they are still unused after the waiting time.
fn freeing() -> PruneOptions {
    let mut opts = PruneOptions::default();
    opts.instant_delete = false;
    opts.keep_marked = jiff::Span::new().hours(WAIT_DAYS * 24);
    opts
}

/// Frees the space no backup uses. A backup with lost pieces stops it, and nothing is freed: that
/// goes to the log, for the backup just made or deleted is fine. Every backup must be readable, and
/// no backups at all where this server made some is no reason to throw away every piece. Returns
/// when it was done: never (1970) when it didn't work, so that the next run tries again.
/// `repack` also packs half-used packs together, which needs room first: not on a disk that may be full.
fn prune<S: rustic_core::Open>(base: &Path, to: &Path, repo: &Repository<S>, repack: bool) -> jiff::Timestamp {
    let mut opts = freeing();
    if !repack {
        opts.max_repack = LimitOption::Percentage(0);
    }
    let clean = || -> Result<(), String> {
        let none = every_backup(repo, to)?.is_empty();
        if none && !packs_on_disk(to)?.is_empty() && !made(&load(base)).is_empty() {
            return Err(cant_read("clean-up", "no backups in the folder, but there are pieces, and this server made some"));
        }
        let plan = repo.prune_plan(&opts).map_err(|e| failed("prune plan", e))?;
        repo.prune(&opts, plan).map_err(|e| failed("prune", e))
    };
    if clean().is_ok() { jiff::Timestamp::now() } else { jiff::Timestamp::UNIX_EPOCH }
}

/// Removes this server's `own` backups the keep rules no longer want, never the one `just_made`.
/// Returns when the removed ones were made.
fn thin_out<S: rustic_core::Open>(
    repo: &Repository<S>,
    s: &Map<String, Value>,
    own: &HashSet<String>,
    just_made: &str,
) -> Result<Vec<String>, String> {
    let keep = KeepOptions::default().keep_daily(num(s, "keep_daily", 7) as i32).keep_weekly(num(s, "keep_weekly", 4) as i32).keep_monthly(num(
        s,
        "keep_monthly",
        12,
    )
        as i32);
    let mut snaps = repo.get_all_snapshots().map_err(|e| failed("snapshots", e))?;
    snaps.retain(|sn| own.contains(&time_of(sn)));
    let decided = keep.apply(snaps, &jiff::Zoned::now()).map_err(|e| failed("keep", e))?;
    let gone: Vec<_> = decided.iter().filter(|f| !f.keep && time_of(&f.snapshot) != just_made).map(|f| &f.snapshot).collect();
    if gone.is_empty() {
        return Ok(Vec::new());
    }
    repo.delete_snapshots(&gone.iter().map(|sn| sn.id).collect::<Vec<_>>()).map_err(|e| failed("forget", e))?;
    Ok(gone.into_iter().map(time_of).collect())
}

pub fn human(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.0} KB", b / 1e3)
    } else {
        format!("{bytes} bytes")
    }
}

/// The backups in the chosen folder, newest first: id, when, how many files, how big.
pub fn list(base: &Path) -> Result<Vec<Value>, String> {
    list_naming(base, &|_| true)
}

/// [`list`], where a damaged backup names only the lost files `may_name` allows (their paths in
/// the files folder); how many were lost counts them all.
pub fn list_naming(base: &Path, may_name: &dyn Fn(&str) -> bool) -> Result<Vec<Value>, String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?;
    let key = s.get("key").and_then(Value::as_str).unwrap_or("");
    match found(Path::new(to)) {
        Found::Missing => return Err(not_there(to)),
        Found::Damaged => return Err(DAMAGED.into()),
        Found::Store => {}
        // A folder with no backups in it (new, or its old backups deleted): none, not an error.
        Found::Empty | Found::Other => return Ok(Vec::new()),
    }
    let damaged = s.get("damaged").cloned().unwrap_or(Value::Null);
    let repo = open(to, key)?;
    let mut snaps = repo.get_all_snapshots().map_err(|e| unreadable("snapshots", e))?;
    snaps.sort_by(|a, b| b.time.cmp(&a.time));
    Ok(snaps
        .iter()
        .map(|sn| {
            let (files, size) = sn.summary.as_ref().map_or((0, 0), |m| (m.total_files_processed, m.total_bytes_processed));
            // Pieces deleted outside Starbase (card 212): what can't be restored any more.
            let hurt = &damaged[sn.time.timestamp().to_string()];
            let hurt = hurt.is_object().then(|| {
                let names = hurt["files"].as_array().cloned().unwrap_or_default();
                let count = names.len();
                let named: Vec<Value> = names.into_iter().filter(|n| n.as_str().is_some_and(may_name)).take(50).collect();
                json!({ "count": count, "files": named, "unreadable": hurt["unreadable"] == true })
            });
            json!({
                "damaged": hurt,
                "id": sn.id.to_string(),
                "short": sn.id.to_string().chars().take(8).collect::<String>(),
                "time": sn.time.timestamp().to_string(),
                // For names people read: "2026-11-24 03.00" (UTC, no ":" for Windows and SMB).
                "label": sn.time.timestamp().strftime("%Y-%m-%d %H.%M").to_string(),
                "files": files,
                "size": human(size),
            })
        })
        .collect())
}

/// What a person sees when something inside rustic goes wrong: never its own words (they can say
/// "please report this bug"). The details go to the server's log.
fn unreadable(what: &str, e: impl std::fmt::Display) -> String {
    went_wrong("That backup couldn't be read.", what, e)
}

/// How a failure begins that says nothing about its cause.
pub const DIDNT_WORK: &str = "The backup didn't work.";

/// `unreadable` for making a backup (the line at the top of Settings > Backups).
fn failed(what: &str, e: impl std::fmt::Display) -> String {
    went_wrong(DIDNT_WORK, what, e)
}

/// `said` for people, rustic's own words (`e`) only in the server's log.
fn went_wrong(said: &str, what: &str, e: impl std::fmt::Display) -> String {
    eprintln!("backup: {what}: {e}");
    format!("{said} The server's log has the details.")
}

/// What a folder with no backup store in it says (its old backups deleted, say).
pub fn no_store(to: &str) -> String {
    format!("There are no backups in {to} yet.")
}

/// The files folder (`/starbase`) inside backup `id`, and the names of the folders at its top
/// (the server's own `.` folders left out).
fn top<S: IndexedTree>(repo: &Repository<S>, id: &str) -> Result<(Node, Vec<String>), String> {
    let node = repo.node_from_snapshot_path(&format!("{id}:{AS_PATH}"), |_| true).map_err(|e| unreadable(id, e))?;
    let Some(tree) = node.subtree else { return Ok((node, Vec::new())) };
    let tree = repo.get_tree(&tree).map_err(|e| unreadable(id, e))?;
    let names = tree.nodes.iter().filter(|n| n.is_dir()).map(|n| n.name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    Ok((node, names))
}

/// The folders at the top of the files folder in any backup kept (with sign-in on, one per
/// person, including people whose accounts are gone), sorted.
pub fn people(base: &Path) -> Result<Vec<String>, String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?;
    let key = s.get("key").and_then(Value::as_str).unwrap_or("");
    // The same answers as `list` (card 212): a damaged folder says so, never "nobody".
    match found(Path::new(to)) {
        Found::Missing => return Err(not_there(to)),
        Found::Damaged => return Err(DAMAGED.into()),
        Found::Store => {}
        Found::Empty | Found::Other => return Ok(Vec::new()),
    }
    let repo = open(to, key)?.to_indexed_ids().map_err(|e| unreadable("index", e))?;
    let snaps = repo.get_all_snapshots().map_err(|e| unreadable("snapshots", e))?;
    let mut all = std::collections::BTreeSet::new();
    for sn in &snaps {
        // A backup damaged outside Starbase (card 212) is left out (its error goes to the log): the
        // others still say whose files they hold, and Settings > Backups shows no error for it.
        if let Ok((_, names)) = top(&repo, &sn.id.to_string()) {
            all.extend(names);
        }
    }
    Ok(all.into_iter().collect())
}

/// Whose folder a restore brings back. `asker` is who asks (None: sign-in is off), `whose` what
/// they chose (None: their own; Some("") everyone's). Only the server's owner (or anyone, with
/// sign-in off) may bring back someone else's files.
pub fn whose_folder(asker: Option<&str>, owner: bool, whose: Option<&str>) -> Result<String, String> {
    let whose = whose.map(str::trim);
    let chosen = match (asker, whose) {
        (None, w) => w.unwrap_or("").to_string(),
        (Some(me), None) => me.to_string(),
        (Some(me), Some(w)) if w == me => me.to_string(),
        (Some(_), Some(w)) if owner => w.to_string(),
        (Some(_), Some(_)) => return Err("You can only restore your own files.".into()),
    };
    if chosen.contains(['/', '\\']) || chosen.starts_with('.') {
        return Err("There's no folder of that name in the backups.".into());
    }
    Ok(chosen)
}

/// Where restored files go (a path in the files folder, not there yet), for backup `label`:
/// beside the person's own folder ("ann/Restored from backup <label>") when they are `theirs` to get
/// (restored_to.rs says so); otherwise, or for everyone's files, into the asker's own folder, named
/// after whose they are. With sign-in off, at the top.
pub fn restore_into(label: &str, whose: &str, theirs: bool, asker: Option<&str>, exists: impl Fn(&str) -> bool) -> String {
    let stem = format!("Restored from backup {label}");
    let (folder, stem) = match asker {
        _ if theirs && !whose.is_empty() => (whose.to_string(), stem),
        Some(me) if whose.is_empty() => (me.to_string(), format!("{stem} (everyone)")),
        Some(me) => (me.to_string(), format!("{stem} ({whose})")),
        None if whose.is_empty() => (String::new(), stem),
        None => (String::new(), format!("{stem} ({whose})")),
    };
    let at = |name: &str| if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") };
    let mut name = stem.clone();
    let mut n = 2;
    while exists(&at(&name)) {
        name = format!("{stem} ({n})");
        n += 1;
    }
    at(&name)
}

/// Copies a folder out of backup `id` into `dest` (a new folder), without touching anything else.
/// `inside` is the folder within the files folder ("" = all of it, e.g. "james" = James's own).
/// All of it leaves out the server's own folders at the top (`.starsheets`: accounts, versions);
/// Private mounts are also left in the repository: restoring them under a new parent would
/// lose their account access boundary. Restic can recover both directly. Returns the file count
/// and (card 212) the names of what was left out because its pieces are gone or can't be read.
/// `closed` (card 407): the shared drive the asker is not in that a path in the files folder lies
/// in, if any; nothing of it is copied, and only how many such drives there were is returned.
pub fn restore_skipping(
    base: &Path,
    id: &str,
    inside: &str,
    dest: &Path,
    closed: &dyn Fn(&str) -> Option<String>,
) -> Result<(u64, Vec<String>, usize), String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?;
    let key = s.get("key").and_then(Value::as_str).unwrap_or("");
    if !is_repository(Path::new(to)) {
        return Err(no_store(to));
    }
    if dest.exists() {
        return Err("That folder exists already.".into());
    }
    let packs = list_packs(Path::new(to), false)?;
    let repo = open(to, key)?.to_indexed().map_err(|e| unreadable("index", e))?;
    let time = repo.get_all_snapshots().ok().and_then(|v| v.into_iter().find(|sn| sn.id.to_string() == id)).map(|sn| sn.time.timestamp().to_string());
    let mark = time.map_or(Value::Null, |t| s.get("damaged").map_or(Value::Null, |d| d[&t].clone()));
    let no_list = || "That backup can't be restored: its list of files is missing or damaged.".to_string();
    let no_list_of = |who: &str| format!("That backup can't be restored for {who}: the list of those files is gone.");
    // What else is lost is looked up below: the pieces may be back since the mark was made.
    let stays = lasting(&mark, |old| old == id);
    if stays["unreadable"] == true {
        return Err(no_list());
    }
    let gone: HashSet<String> = stays["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let (node, names) = top(&repo, id).map_err(|e| if mark["unreadable"] == true { no_list() } else { e })?;
    let node = if inside.is_empty() {
        node
    } else if gone.contains(inside) {
        return Err(no_list_of(inside));
    } else {
        // Looked up first: rustic's own answer for a missing folder is an internal error
        // (a new server whose owner has another name asked for a folder no backup has).
        let missing = || format!("That backup has no files for {inside}.");
        if !names.iter().any(|n| n == inside) {
            return Err(missing());
        }
        let tree = node.subtree.ok_or_else(missing)?;
        repo.node_from_path(tree, Path::new(inside)).map_err(|e| unreadable(inside, e))?
    };
    let sub = |id: &TreeId| repo.get_tree(id).map_err(|e| eprintln!("backup {id}: folder list: {e}"));
    let start = node.subtree.and_then(|id| sub(&id).ok()).ok_or_else(|| if inside.is_empty() { no_list() } else { no_list_of(inside) })?;
    let all = inside.is_empty();
    let visible = move |p: &Path| {
        // Card 407: an old second copy of the files has its own: accounts, versions, the ids.
        if p.components().any(|c| c.as_os_str() == ".starsheets") {
            return false;
        }
        let mut parts = p.components();
        if all && parts.next().is_some_and(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
            return false;
        }
        !parts.next().is_some_and(|c| c.as_os_str() == crate::mounts::DIRECTORY)
    };
    let prefix = if all { String::new() } else { format!("{inside}/") };
    let skipped = std::cell::RefCell::new(BTreeSet::new());
    let (repo_ref, gone, packs, skipped_ref) = (&repo, &gone, &packs, &skipped);
    let drives = std::cell::RefCell::new(BTreeSet::new());
    let drives_ref = &drives;
    let whole = move |p: &Path, n: &Node, no_list: bool| {
        let mut name = format!("{prefix}{}", p.to_string_lossy());
        if let Some(drive) = closed(&name) {
            drives_ref.borrow_mut().insert(drive);
            return false;
        }
        if let Some(first) = name.strip_suffix(REPAIRED).filter(|f| gone.contains(*f)) {
            name = first.to_string();
        }
        let bad = no_list || gone.contains(&name) || lost(repo_ref, packs, n);
        if bad {
            skipped_ref.borrow_mut().insert(if n.is_dir() { name + WHOLE_FOLDER } else { name });
        }
        !bad
    };
    let ls = || Walk::new(start.clone(), sub).filter(|(p, n, no_list)| visible(p) && whole(p, n, no_list.is_some())).map(|(p, n, _)| Ok((p, n)));
    let dest_s = dest.to_string_lossy().into_owned();
    let target = LocalDestination::new(&dest_s, true, false)
        .map_err(|e| went_wrong("The folder for the restored files couldn't be made.", "restore folder", e))?;
    let opts = RestoreOptions::default();
    // rustic can panic on a piece that's gone (card 212): a plain message, never a crash.
    let guard = |f: &mut dyn FnMut() -> Result<(), String>| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
            eprintln!("backup {id}: restore panicked");
            Err("That backup couldn't be restored completely: some of its pieces are missing or damaged.".into())
        })
    };
    let mut planned = None;
    guard(&mut || {
        planned = Some(repo.prepare_restore(&opts, ls(), &target, false).map_err(|e| unreadable("plan", e))?);
        Ok(())
    })?;
    let plan = planned.ok_or("That backup couldn't be read.")?;
    let files = plan.stats.files.restore + plan.stats.files.unchanged + plan.stats.files.verified + plan.stats.files.modify;
    let mut plan = Some(plan);
    guard(&mut || repo.restore(plan.take().ok_or("")?, &opts, ls(), &target).map_err(|e| unreadable("restore", e)))?;
    let skipped: Vec<String> = skipped.borrow().iter().cloned().collect();
    let left_out = drives.borrow().len();
    Ok((files, skipped, left_out))
}

/// Is a backup due? Once a day at the hour chosen (server time), and straight away if the last
/// good one is more than a day and a bit old (the server was off at that hour). One that was made but
/// is damaged counts here as good: a try each hour would only add more of them. A time still to come
/// counts as none. `up`: how long the server has been running.
pub fn due(s: &Map<String, Value>, now: &jiff::Zoned, up: Duration) -> bool {
    if !enabled(s) || !s.get("on").and_then(Value::as_bool).unwrap_or(false) || s.get("to").and_then(Value::as_str).unwrap_or("").is_empty() {
        return false;
    }
    // After a power cut the disk or share for the backups may come up later than this. A new
    // installation doesn't wait: somebody has just set backups up and looks for the first one.
    if up < AFTER_START && ["last_ok", "last", "started"].iter().any(|k| s.contains_key(*k)) {
        return false;
    }
    let hour = num(s, "hour", 3);
    let known = |v| moment(v, now.timestamp());
    let damaged = s.get("last").filter(|l| l["message"] == NEW_DAMAGED).and_then(|l| l.get("when"));
    let last = known(s.get("last_ok")).max(known(damaged));
    // A failed run is tried again an hour later, not every minute; one cut off (`started` is still
    // there) an hour after it began.
    let tries = [known(s.get("last").and_then(|l| l.get("when"))), known(s.get("started"))];
    if tries.into_iter().flatten().any(|t| (now.timestamp() - t).get_seconds() < 3600) {
        return false;
    }
    let Some(last) = last else { return true };
    let age = (now.timestamp() - last).get_seconds();
    (i64::from(now.hour()) == hour && age > 3 * 3600) || age > 26 * 3600
}

#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;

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
//! 7 days, 4 weeks, 12 months by default) and the space they used is freed.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use rustic_backend::BackendOptions;
use rustic_core::{
    BackupOptions, CheckOptions, ConfigOptions, Credentials, IndexedFull, IndexedTree, KeepOptions, KeyOptions, LocalDestination, LsOptions,
    OpenStatus, PathList, PruneOptions, RepairIndexOptions, RepairSnapshotsOptions, Repository, RepositoryOptions, RestoreOptions, SnapshotOptions,
    repofile::Node,
};
use serde_json::{Map, Value, json};

/// Inside a backup, the files folder is called this (restic shows it as a folder `starbase`).
const AS_PATH: &str = "/starbase";
/// Files never worth keeping: half-written saves, a move in progress, these settings (they
/// hold the recovery key; they sit inside the files folder when that is the top of STORE) and
/// the photo index with its thumbnails (photos/: made again from the pictures).
const SKIP: &[&str] = &["!*.tmp", "!.moving-*", "!**/.starbase-restoring-*", "!.starsheets-backup.json", "!**/.starsheets/photos-cache"];
/// The name backups are made under (restic's "host"). A container's own name changes whenever it
/// is made again, and restic compares a backup with the last one from the same host.
const HOST: &str = "starbase";

static RUNNING: AtomicBool = AtomicBool::new(false);
/// Settings file reads and writes, one at a time.
static FILE: Mutex<()> = Mutex::new(());

pub const DISABLED: &str = "Backups are turned off.";

pub fn settings_path(base: &Path) -> PathBuf {
    base.join(".starsheets-backup.json")
}

pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

pub fn load(base: &Path) -> Map<String, Value> {
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    read_settings(base)
}

pub fn enabled(settings: &Map<String, Value>) -> bool {
    settings.get("enabled").and_then(Value::as_bool).unwrap_or(true)
}

/// Caller holds FILE.
fn read_settings(base: &Path) -> Map<String, Value> {
    std::fs::read(settings_path(base))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Changes some settings (the rest stay), written the safe way (a new file, then renamed), readable
/// only by the server's own user: it holds the recovery key.
pub fn update(base: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> std::io::Result<()> {
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = settings_path(base);
    let mut s = read_settings(base);
    change(&mut s);
    let tmp = base.join(".starsheets-backup.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&Value::Object(s)).unwrap_or_default())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path)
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
    let backends = BackendOptions::default().repository(to).to_backends().map_err(|e| unreadable("folder", e))?;
    Repository::new(&RepositoryOptions::default(), &backends).map_err(|e| unreadable("folder", e))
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

/// The pack files (`data/xx/<id>`) in a backup folder.
fn packs_on_disk(to: &Path) -> HashSet<String> {
    let mut all = HashSet::new();
    for sub in std::fs::read_dir(to.join("data")).into_iter().flatten().flatten() {
        all.extend(std::fs::read_dir(sub.path()).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()));
    }
    all
}

/// rustic's repair keeps a damaged file, cut down to the pieces that are left, under its name plus
/// this suffix. Restore skips such a file (by its first name): a short file is worse than none.
const REPAIRED: &str = ".repaired";

/// A file whose pieces are gone (not in the index, or its pack deleted).
fn lost<S: IndexedFull>(repo: &Repository<S>, packs: &HashSet<String>, n: &Node) -> bool {
    n.content.as_ref().is_some_and(|c| c.iter().any(|b| repo.get_index_entry(b).map_or(true, |e| !packs.contains(&*e.pack.to_hex()))))
}

/// One backup's damage: when it was made (its key in the settings file), the files lost, and
/// whether its list of files itself is gone.
struct Hurt {
    time: String,
    files: Vec<String>,
    unreadable: bool,
}

fn damage_in<S: IndexedFull>(repo: &Repository<S>, packs: &HashSet<String>) -> Result<Vec<Hurt>, String> {
    let mut hurt = Vec::new();
    for sn in repo.get_all_snapshots().map_err(|e| failed("snapshots", e))? {
        let mut h = Hurt { time: sn.time.timestamp().to_string(), files: Vec::new(), unreadable: false };
        let id = sn.id.to_string();
        let node = repo.node_from_snapshot_path(&format!("{id}:{AS_PATH}"), |_| true);
        let opts = LsOptions::default();
        let ls = match &node {
            Ok(node) => repo.ls(node, &opts),
            Err(e) => {
                eprintln!("backup {id}: unreadable: {e}");
                h.unreadable = true;
                hurt.push(h);
                continue;
            }
        };
        match ls {
            Err(e) => {
                eprintln!("backup {id}: unreadable: {e}");
                h.unreadable = true;
            }
            Ok(ls) => {
                for item in ls {
                    match item {
                        Ok((p, n)) if lost(repo, packs, &n) => h.files.push(p.to_string_lossy().into_owned()),
                        Ok(_) => {}
                        Err(e) => {
                            eprintln!("backup {id}: a folder list is missing: {e}");
                            h.files.push("(the files in a folder)".into());
                        }
                    }
                }
            }
        }
        if h.unreadable || !h.files.is_empty() {
            hurt.push(h);
        }
    }
    Ok(hurt)
}

/// Before each nightly backup (card 212): notices pieces deleted outside Starbase. Mends the index
/// (so the backup puts back what the live files still have), marks the backups that can't be fully
/// restored any more in the settings file, and lets the keep rules work on them again. Returns how
/// many backups were found damaged this time.
fn mend(base: &Path, to: &str, key: &str) -> Result<usize, String> {
    let packs = packs_on_disk(Path::new(to));
    let full = || open(to, key)?.to_indexed().map_err(|e| failed("index", e));
    let mut hurt = damage_in(&full()?, &packs)?;
    if hurt.is_empty() {
        return Ok(0);
    }
    open(to, key)?.repair_index(&RepairIndexOptions::default(), false).map_err(|e| failed("repair index", e))?;
    let repo = full()?;
    hurt = damage_in(&repo, &packs_on_disk(Path::new(to)))?;
    if hurt.is_empty() {
        return Ok(0);
    }
    let times: HashSet<&str> = hurt.iter().map(|h| h.time.as_str()).collect();
    let snaps: Vec<_> = repo
        .get_all_snapshots()
        .map_err(|e| failed("snapshots", e))?
        .into_iter()
        .filter(|s| times.contains(s.time.timestamp().to_string().as_str()))
        .collect();
    let mut opts = RepairSnapshotsOptions::default();
    opts.delete = true;
    opts.suffix = REPAIRED.to_string();
    repo.repair_snapshots(&opts, snaps, false).map_err(|e| failed("repair snapshots", e))?;
    update(base, |s| {
        let mut all: BTreeMap<String, Value> =
            s.get("damaged").and_then(Value::as_object).map(|m| m.clone().into_iter().collect()).unwrap_or_default();
        for h in &hurt {
            let was = all.get(&h.time).cloned().unwrap_or(Value::Null);
            let mut files: BTreeSet<String> = was["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            files.extend(h.files.iter().cloned());
            // Deferred hardening: a cap on how many names are kept (card 212).
            let files: Vec<String> = files.into_iter().take(5000).collect();
            all.insert(h.time.clone(), json!({ "files": files, "unreadable": h.unreadable || was["unreadable"] == true }));
        }
        s.insert("damaged".into(), json!(all));
    })
    .ok();
    Ok(hurt.len())
}

/// Takes the one backup slot for work other than a backup (delete, start again).
fn reserve(busy: &str) -> Result<Run, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err(busy.into());
    }
    Ok(Run { _reserved: () })
}

fn folder_and_key(base: &Path) -> Result<(String, String), String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?.to_string();
    Ok((to, s.get("key").and_then(Value::as_str).unwrap_or("").to_string()))
}

fn bytes_in(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => bytes_in(&e.path()),
            _ => e.metadata().map_or(0, |m| m.len()),
        })
        .sum()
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

/// Deletes backup `id` and frees the space only it used straight away (no Undo, card 212).
/// Returns the bytes freed.
pub fn delete(base: &Path, id: &str) -> Result<u64, String> {
    let _run = reserve(BUSY)?;
    let (to, key) = folder_and_key(base)?;
    let repo = open(&to, &key)?;
    let snaps = repo.get_all_snapshots().map_err(|e| unreadable("snapshots", e))?;
    let Some(sn) = snaps.iter().find(|s| s.id.to_string() == id) else {
        return Err("That backup isn't there any more.".into());
    };
    let time = sn.time.timestamp().to_string();
    let before = bytes_in(Path::new(&to));
    repo.delete_snapshots(&[sn.id]).map_err(|e| went_wrong("The backup couldn't be deleted.", "forget", e))?;
    prune(&repo)?;
    update(base, |s| {
        if let Some(d) = s.get_mut("damaged").and_then(Value::as_object_mut) {
            d.remove(&time);
        }
    })
    .ok();
    Ok(before.saturating_sub(bytes_in(Path::new(&to))))
}

/// "Start new backups here" (card 212): a damaged or emptied folder gets a new set of backups,
/// locked with the same recovery key. Only restic's own parts are removed.
pub fn fresh(base: &Path) -> Result<(), String> {
    let _run = reserve(BUSY)?;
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

/// Checks a folder chosen for backups and gets it ready: an empty (or new) folder becomes a new
/// backup store locked with `key`; one that already holds backups must open with `key`.
pub fn prepare(to: &str, key: &str) -> Result<&'static str, String> {
    let dir = Path::new(to);
    if !dir.is_absolute() {
        return Err("Give the whole path of the folder, starting with /.".into());
    }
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
            if !dir.parent().is_some_and(Path::is_dir) {
                return Err("That folder doesn't exist, and neither does the one it would go in.".into());
            }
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
    _reserved: (),
}

impl Drop for Run {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

pub fn start(base: &Path) -> Result<Run, String> {
    // Changing the master switch and admitting new work cannot race. Turning backups off
    // leaves already admitted work to finish.
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if !enabled(&read_settings(base)) {
        return Err(DISABLED.into());
    }
    reserve("A backup is running already.")
}

impl Run {
    /// Makes one backup of `root`, then thins out old ones.
    pub fn run(self, base: &Path, root: &Path, why: &str) -> Result<String, String> {
        run_reserved(base, root, why)
    }
}

fn run_reserved(base: &Path, root: &Path, why: &str) -> Result<String, String> {
    let started = jiff::Timestamp::now();
    update(base, |s| {
        s.insert("started".into(), json!(started.to_string()));
    })
    .ok();
    // Extra folders (bind mounts) the owner left out, or on a network share by default: skipped.
    let store = crate::store::Store { root: root.to_path_buf(), keep: 0, spaces: true };
    let folders = crate::mounts::extra_folders(&store);
    // A fresh checked copy of the photo index in the settings folder, for this backup to carry
    // (the live index is left out: a file copy of a live database may not open; card 196).
    crate::photos::copy_index_of(&store);
    let r = run_inner(base, root, why, &crate::mounts::backup_excludes(&folders));
    let finished = jiff::Timestamp::now();
    update(base, |s| {
        s.remove("started");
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

fn run_inner(base: &Path, root: &Path, why: &str, left_out: &[String]) -> Result<String, String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?.to_string();
    let key = s.get("key").and_then(Value::as_str).ok_or("There is no recovery key.")?.to_string();
    let dir = Path::new(&to);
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
    let repo = open(&to, &key)?;
    let repo = repo.to_indexed_ids().map_err(|e| failed("index", e))?;
    let mut opts = BackupOptions::default().as_path(PathBuf::from(AS_PATH));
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
    let removed = thin_out(&repo, &s)?;
    // Pieces left behind by a backup deleted by hand are freed within a week (card 212).
    let now = jiff::Timestamp::now();
    let pruned = s.get("pruned").and_then(Value::as_str).and_then(|t| t.parse::<jiff::Timestamp>().ok());
    let prune_now = removed == 0 && pruned.is_some_and(|t| (now - t).get_seconds() > 7 * 86400);
    if prune_now {
        prune(&repo)?;
    }
    if jiff::Zoned::now().weekday() == jiff::civil::Weekday::Sunday {
        weekly_check(&to, &key);
    }
    let dev = device(dir);
    update(base, |s| {
        if removed > 0 || prune_now || pruned.is_none() {
            s.insert("pruned".into(), json!(now.to_string()));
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
            1 => "; 1 backup was damaged by files deleted outside Starbase (marked in Settings)".to_string(),
            n => format!("; {n} backups were damaged by files deleted outside Starbase (marked in Settings)"),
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

fn prune<S: rustic_core::Open>(repo: &Repository<S>) -> Result<(), String> {
    // Space is freed at once (card 212: Delete has no Undo). Safe: every prune runs while this
    // server holds the one backup slot, and nothing else writes to the folder.
    let mut opts = PruneOptions::default();
    opts.instant_delete = true;
    let plan = repo.prune_plan(&opts).map_err(|e| failed("prune plan", e))?;
    repo.prune(&opts, plan).map_err(|e| failed("prune", e))
}

/// Removes the backups the keep rules no longer want, and frees their space.
fn thin_out<S: rustic_core::Open>(repo: &Repository<S>, s: &Map<String, Value>) -> Result<usize, String> {
    let keep = KeepOptions::default().keep_daily(num(s, "keep_daily", 7) as i32).keep_weekly(num(s, "keep_weekly", 4) as i32).keep_monthly(num(
        s,
        "keep_monthly",
        12,
    )
        as i32);
    let snaps = repo.get_all_snapshots().map_err(|e| failed("snapshots", e))?;
    let decided = keep.apply(snaps, &jiff::Zoned::now()).map_err(|e| failed("keep", e))?;
    let gone: Vec<_> = decided.iter().filter(|f| !f.keep).map(|f| f.snapshot.id).collect();
    if gone.is_empty() {
        return Ok(0);
    }
    repo.delete_snapshots(&gone).map_err(|e| failed("forget", e))?;
    prune(repo)?;
    Ok(gone.len())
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
                json!({ "count": names.len(), "files": names.into_iter().take(50).collect::<Vec<_>>(), "unreadable": hurt["unreadable"] == true })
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

/// `unreadable` for making a backup (the line at the top of Settings > Backups).
fn failed(what: &str, e: impl std::fmt::Display) -> String {
    went_wrong("The backup didn't work.", what, e)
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
/// beside the person's own folder ("ann/Restored from backup <label>"); for someone with no
/// folder here (an account that's gone, or a server made again), or for everyone's files, into
/// the asker's own folder, named after whose they are. With sign-in off, at the top.
pub fn restore_into(label: &str, whose: &str, asker: Option<&str>, exists: impl Fn(&str) -> bool) -> String {
    let stem = format!("Restored from backup {label}");
    let (folder, stem) = match asker {
        _ if !whose.is_empty() && exists(whose) => (whose.to_string(), stem),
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
/// and (card 212) the names of files left out because their pieces were deleted outside Starbase.
pub fn restore_skipping(base: &Path, id: &str, inside: &str, dest: &Path) -> Result<(u64, Vec<String>), String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?;
    let key = s.get("key").and_then(Value::as_str).unwrap_or("");
    if !is_repository(Path::new(to)) {
        return Err(no_store(to));
    }
    if dest.exists() {
        return Err("That folder exists already.".into());
    }
    let repo = open(to, key)?.to_indexed().map_err(|e| unreadable("index", e))?;
    let time = repo.get_all_snapshots().ok().and_then(|v| v.into_iter().find(|sn| sn.id.to_string() == id)).map(|sn| sn.time.timestamp().to_string());
    let hurt = time.map_or(Value::Null, |t| s.get("damaged").map_or(Value::Null, |d| d[&t].clone()));
    if hurt["unreadable"] == true {
        return Err("That backup can't be restored: its list of files was deleted outside Starbase.".into());
    }
    let gone: HashSet<String> = hurt["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let packs = packs_on_disk(Path::new(to));
    let (node, names) = top(&repo, id)?;
    let node = if inside.is_empty() {
        node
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
    let all = inside.is_empty();
    let visible = move |p: &Path| {
        let mut parts = p.components();
        if all && parts.next().is_some_and(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
            return false;
        }
        !parts.next().is_some_and(|c| c.as_os_str() == crate::mounts::DIRECTORY)
    };
    let prefix = if all { String::new() } else { format!("{inside}/") };
    let skipped = std::cell::RefCell::new(BTreeSet::new());
    let (repo_ref, gone, packs, skipped_ref) = (&repo, &gone, &packs, &skipped);
    let whole = move |p: &Path, n: &Node| {
        let mut name = format!("{prefix}{}", p.to_string_lossy());
        if let Some(first) = name.strip_suffix(REPAIRED).filter(|f| gone.contains(*f)) {
            name = first.to_string();
        }
        let bad = gone.contains(&name) || lost(repo_ref, packs, n);
        if bad {
            skipped_ref.borrow_mut().insert(name);
        }
        !bad
    };
    let ls = repo
        .ls(&node, &LsOptions::default())
        .map_err(|e| unreadable("list", e))?
        .filter(move |r| r.as_ref().map_or(true, |(p, n)| visible(p) && whole(p, n)));
    let dest_s = dest.to_string_lossy().into_owned();
    let target = LocalDestination::new(&dest_s, true, !node.is_dir()).map_err(|e| format!("Can't make the folder for the restored files: {e}"))?;
    let opts = RestoreOptions::default();
    // rustic can panic on a piece that's gone (card 212): a plain message, never a crash.
    let guard = |f: &mut dyn FnMut() -> Result<(), String>| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
            eprintln!("backup {id}: restore panicked");
            Err("That backup couldn't be restored completely: some of its pieces were deleted outside Starbase.".into())
        })
    };
    let mut planned = None;
    guard(&mut || {
        planned = Some(repo.prepare_restore(&opts, ls.clone(), &target, false).map_err(|e| unreadable("plan", e))?);
        Ok(())
    })?;
    let plan = planned.ok_or("That backup couldn't be read.")?;
    let files = plan.stats.files.restore + plan.stats.files.unchanged + plan.stats.files.verified + plan.stats.files.modify;
    let mut plan = Some(plan);
    guard(&mut || repo.restore(plan.take().ok_or("")?, &opts, ls.clone(), &target).map_err(|e| unreadable("restore", e)))?;
    let skipped: Vec<String> = skipped.borrow().iter().cloned().collect();
    Ok((files, skipped))
}

/// Is a backup due? Once a day at the hour chosen (server time), and straight away if the last
/// good one is more than a day and a bit old (the server was off at that hour).
pub fn due(s: &Map<String, Value>, now: &jiff::Zoned) -> bool {
    if !enabled(s) || !s.get("on").and_then(Value::as_bool).unwrap_or(false) || s.get("to").and_then(Value::as_str).unwrap_or("").is_empty() {
        return false;
    }
    let hour = num(s, "hour", 3);
    let last = s.get("last_ok").and_then(Value::as_str).and_then(|t| t.parse::<jiff::Timestamp>().ok());
    // A failed run is tried again an hour later, not every minute.
    let last_try = s.get("last").and_then(|l| l.get("when")).and_then(Value::as_str).and_then(|t| t.parse::<jiff::Timestamp>().ok());
    if last_try.is_some_and(|t| (now.timestamp() - t).get_seconds() < 3600) {
        return false;
    }
    let Some(last) = last else { return true };
    let age = (now.timestamp() - last).get_seconds();
    (i64::from(now.hour()) == hour && age > 3 * 3600) || age > 26 * 3600
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("starbase-backup-test-{name}-{}", crate::store::random_hex(4)));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Only one backup runs at a time (RUNNING), and tests run side by side: take turns.
    static TURN: Mutex<()> = Mutex::new(());

    fn restore(base: &Path, id: &str, inside: &str, dest: &Path) -> Result<u64, String> {
        restore_skipping(base, id, inside, dest).map(|r| r.0)
    }

    fn run_one(base: &Path, root: &Path) -> Result<String, String> {
        run_as(base, root, "test")
    }

    fn run_as(base: &Path, root: &Path, why: &str) -> Result<String, String> {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        waiting(|| start(base))?.run(base, root, why)
    }

    /// The route tests in main.rs can't share TURN (they hold the slot across awaits): wait out
    /// a slot they hold for a moment instead of failing.
    fn waiting<T>(f: impl Fn() -> Result<T, String>) -> Result<T, String> {
        for _ in 0..100 {
            match f() {
                Err(e) if e == BUSY || e == "A backup is running already." => std::thread::sleep(std::time::Duration::from_millis(50)),
                r => return r,
            }
        }
        f()
    }

    #[test]
    fn keys_are_typed_back_in_any_form() {
        let k = new_key();
        assert_eq!(k.len(), 39);
        assert_eq!(clean_key(&k.to_uppercase().replace('-', " ")), k);
        assert_eq!(clean_key("  my restic password "), "my restic password");
    }

    #[test]
    fn back_up_then_restore_one_persons_folder() {
        let base = tmp("base");
        let root = base.join("files");
        std::fs::create_dir_all(root.join("james/Budget")).unwrap();
        let private = root.join("james").join(crate::mounts::DIRECTORY).join("Photos");
        std::fs::create_dir_all(&private).unwrap();
        std::fs::write(private.join("original.jpg"), b"private fixture").unwrap();
        std::fs::create_dir_all(root.join(".starsheets")).unwrap();
        std::fs::write(root.join("james/Budget/2026.xlsx"), b"spreadsheet bytes").unwrap();
        std::fs::write(root.join("james/half.tmp"), b"half a save").unwrap();
        std::fs::write(root.join(".starsheets/users.json"), b"{}").unwrap();
        std::fs::create_dir_all(root.join(".starsheets/photos-cache/thumbs/ab")).unwrap();
        std::fs::write(root.join(".starsheets/photos-cache/thumbs/ab/ab12-r1-256.jpg"), b"thumbnail").unwrap();
        std::fs::write(root.join(".starsheets-backup.json"), b"{\"key\": \"secret\"}").unwrap();
        let to = base.join("backups");
        let key = new_key();
        assert_eq!(prepare(to.to_str().unwrap(), &key).unwrap(), "made");
        assert_eq!(prepare(to.to_str().unwrap(), &key).unwrap(), "found");
        assert!(prepare(to.to_str().unwrap(), &new_key()).is_err(), "another key must not open it");
        update(&base, |s| {
            s.insert("to".into(), json!(to.to_str().unwrap()));
            s.insert("key".into(), json!(key));
        })
        .unwrap();
        let said = run_one(&base, &root).unwrap();
        assert!(said.starts_with("Backed up 3 files"), "{said}");
        // The file changes after the backup; the backup still has the old one.
        std::fs::write(root.join("james/Budget/2026.xlsx"), b"changed").unwrap();
        update(&base, |s| {
            s.insert("enabled".into(), json!(false));
        })
        .unwrap();
        assert_eq!(start(&base).err().as_deref(), Some(DISABLED));
        assert!(load(&base).get("last").is_some_and(|v| v["ok"] == true));
        let snaps = list(&base).unwrap();
        assert_eq!(snaps.len(), 1);
        let id = snaps[0]["id"].as_str().unwrap();
        let dest = base.join("restored");
        let n = restore(&base, id, "james", &dest).unwrap();
        assert_eq!(n, 1);
        assert_eq!(std::fs::read(dest.join("Budget/2026.xlsx")).unwrap(), b"spreadsheet bytes");
        assert!(!dest.join("half.tmp").exists(), "half-written saves are skipped");
        assert!(!dest.join(crate::mounts::DIRECTORY).exists());
        let all = base.join("everything");
        restore(&base, id, "", &all).unwrap();
        assert!(all.join("james/Budget/2026.xlsx").is_file());
        assert!(!all.join("james").join(crate::mounts::DIRECTORY).exists());
        assert!(!all.join(".starsheets").exists(), "accounts stay out of a folder people can open");
        assert!(!all.join(".starsheets-backup.json").exists(), "the key never goes into a backup");
        assert!(load(&base)["last"]["ok"].as_bool().unwrap());
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn extra_folders_left_out_are_not_in_the_backup_and_the_status_says_so() {
        let base = tmp("extra");
        let root = base.join("files");
        let mounts = root.join("james").join(crate::mounts::DIRECTORY);
        for (dir, file) in [("In", "kept.txt"), ("Out", "skipped.txt")] {
            std::fs::create_dir_all(mounts.join(dir)).unwrap();
            std::fs::write(mounts.join(dir).join(file), b"fixture").unwrap();
        }
        std::fs::create_dir_all(root.join(".starsheets")).unwrap();
        let grants = json!({ "k1": { "in": "james/starbase-mounts/In", "out": "james/starbase-mounts/Out" } });
        std::fs::write(root.join(".starsheets/mounts.json"), grants.to_string()).unwrap();
        // Not real mounts here (local by default: included); the owner left one out.
        std::fs::write(root.join(".starsheets/mount-backup.json"), br#"{"james/starbase-mounts/Out": false}"#).unwrap();
        let to = base.join("backups");
        let key = new_key();
        prepare(to.to_str().unwrap(), &key).unwrap();
        update(&base, |s| {
            s.insert("to".into(), json!(to.to_str().unwrap()));
            s.insert("key".into(), json!(key));
        })
        .unwrap();
        run_one(&base, &root).unwrap();
        let id = list(&base).unwrap()[0]["id"].as_str().unwrap().to_string();
        let repo = open(to.to_str().unwrap(), &key).unwrap().to_indexed().unwrap();
        let (node, _) = top(&repo, &id).unwrap();
        let paths: Vec<String> =
            repo.ls(&node, &LsOptions::default()).unwrap().filter_map(Result::ok).map(|(p, _)| p.to_string_lossy().into_owned()).collect();
        assert!(paths.iter().any(|p| p.ends_with("starbase-mounts/In/kept.txt")), "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains("starbase-mounts/Out")), "{paths:?}");
        let folders = &load(&base)["last"]["folders"];
        assert_eq!(
            folders,
            &json!([{ "account": "james", "name": "In", "included": true }, { "account": "james", "name": "Out", "included": false }])
        );
        std::fs::remove_dir_all(&base).ok();
    }

    /// A server with two people (james the owner, ann), backed up once. Returns (base, root, key, id).
    fn two_people() -> (PathBuf, PathBuf, String, String) {
        let base = tmp("two");
        let root = base.join("files");
        for (who, file, bytes) in [("james", "Budget.xlsx", &b"james's sheet"[..]), ("ann", "Notes.docx", &b"ann's notes"[..])] {
            std::fs::create_dir_all(root.join(who)).unwrap();
            std::fs::write(root.join(who).join(file), bytes).unwrap();
        }
        std::fs::create_dir_all(root.join(".starsheets")).unwrap();
        std::fs::write(root.join(".starsheets/users.json"), b"{}").unwrap();
        let to = base.join("backups");
        let key = new_key();
        prepare(to.to_str().unwrap(), &key).unwrap();
        update(&base, |s| {
            s.insert("to".into(), json!(to.to_str().unwrap()));
            s.insert("key".into(), json!(key));
        })
        .unwrap();
        run_one(&base, &root).unwrap();
        let id = list(&base).unwrap()[0]["id"].as_str().unwrap().to_string();
        (base, root, key, id)
    }

    /// What the restore route does: whose files, where they go, then the copy.
    fn restore_as(base: &Path, root: &Path, id: &str, asker: &str, owner: bool, whose: Option<&str>) -> Result<(String, u64), String> {
        let whose = whose_folder(Some(asker), owner, whose)?;
        let rel = restore_into("2026-11-24 03.00", &whose, Some(asker), |p| root.join(p).exists());
        let n = restore(base, id, &whose, &root.join(&rel))?;
        Ok((rel, n))
    }

    #[test]
    fn restore_as_the_same_owner() {
        let (base, root, _, id) = two_people();
        let (rel, n) = restore_as(&base, &root, &id, "james", true, None).unwrap();
        assert_eq!((rel.as_str(), n), ("james/Restored from backup 2026-11-24 03.00", 1));
        assert_eq!(std::fs::read(root.join(&rel).join("Budget.xlsx")).unwrap(), b"james's sheet");
        // A second time: a new folder beside the first.
        let (rel2, _) = restore_as(&base, &root, &id, "james", true, None).unwrap();
        assert_eq!(rel2, "james/Restored from backup 2026-11-24 03.00 (2)");
        assert_eq!(people(&base).unwrap(), vec!["ann", "james"]);
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn restore_on_a_new_server_whose_owner_has_another_name() {
        let (old, _, key, id) = two_people();
        // The server is lost; a new one (owner "boss") opens the same backups with the key.
        let base = tmp("new");
        let root = base.join("files");
        std::fs::create_dir_all(root.join("boss")).unwrap();
        let to = old.join("backups");
        assert_eq!(prepare(to.to_str().unwrap(), &key).unwrap(), "found");
        update(&base, |s| {
            s.insert("to".into(), json!(to.to_str().unwrap()));
            s.insert("key".into(), json!(key));
        })
        .unwrap();
        // Their own folder isn't in the backup: a plain answer, not rustic's internal error.
        let e = restore_as(&base, &root, &id, "boss", true, None).unwrap_err();
        assert_eq!(e, "That backup has no files for boss.");
        // james's account is gone: his files come back into boss's folder, named after him.
        let (rel, n) = restore_as(&base, &root, &id, "boss", true, Some("james")).unwrap();
        assert_eq!((rel.as_str(), n), ("boss/Restored from backup 2026-11-24 03.00 (james)", 1));
        assert_eq!(std::fs::read(root.join(&rel).join("Budget.xlsx")).unwrap(), b"james's sheet");
        // Everyone's: one folder each, without the server's own (accounts).
        let (rel, n) = restore_as(&base, &root, &id, "boss", true, Some("")).unwrap();
        assert_eq!((rel.as_str(), n), ("boss/Restored from backup 2026-11-24 03.00 (everyone)", 2));
        assert!(root.join(&rel).join("ann/Notes.docx").is_file());
        assert!(!root.join(&rel).join(".starsheets").exists());
        std::fs::remove_dir_all(&base).ok();
        std::fs::remove_dir_all(&old).ok();
    }

    #[test]
    fn owner_restores_another_persons_folder_beside_it() {
        let (base, root, _, id) = two_people();
        std::fs::write(root.join("ann/Notes.docx"), b"changed since").unwrap();
        let (rel, n) = restore_as(&base, &root, &id, "james", true, Some("ann")).unwrap();
        assert_eq!((rel.as_str(), n), ("ann/Restored from backup 2026-11-24 03.00", 1));
        assert_eq!(std::fs::read(root.join(&rel).join("Notes.docx")).unwrap(), b"ann's notes");
        assert_eq!(std::fs::read(root.join("ann/Notes.docx")).unwrap(), b"changed since", "nothing is overwritten");
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn others_only_restore_their_own() {
        let (base, root, _, id) = two_people();
        assert_eq!(restore_as(&base, &root, &id, "ann", false, Some("james")).unwrap_err(), "You can only restore your own files.");
        assert_eq!(restore_as(&base, &root, &id, "ann", false, Some("")).unwrap_err(), "You can only restore your own files.");
        assert!(!root.join("james").read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("Restored")));
        let (rel, _) = restore_as(&base, &root, &id, "ann", false, Some("ann")).unwrap();
        assert_eq!(rel, "ann/Restored from backup 2026-11-24 03.00");
        assert!(whose_folder(Some("james"), true, Some("../etc")).is_err());
        assert!(whose_folder(Some("james"), true, Some(".starsheets")).is_err());
        std::fs::remove_dir_all(&base).ok();
    }

    /// Prod on 2026-12-03 (card 211): backups off, the folder still named, its old backups deleted.
    fn emptied(enabled: bool) -> (PathBuf, PathBuf) {
        let base = tmp("emptied-base");
        let to = tmp("emptied-to");
        update(&base, |s| {
            s.insert("to".into(), json!(to.to_string_lossy()));
            s.insert("key".into(), json!(new_key()));
            s.insert("on".into(), json!(true));
            s.insert("enabled".into(), json!(enabled));
        })
        .unwrap();
        (base, to)
    }

    #[test]
    fn backups_off_with_an_emptied_folder_say_no_error() {
        // While off the panel asks quietly: an emptied folder lists none, never an error.
        let (base, to) = emptied(false);
        assert_eq!(list(&base).unwrap(), Vec::<Value>::new());
        assert_eq!(people(&base).unwrap(), Vec::<String>::new());
        assert_eq!(restore(&base, "abc", "", &base.join("out")).unwrap_err(), no_store(&to.to_string_lossy()));
        assert_eq!(start(&base).err().as_deref(), Some(DISABLED));
    }

    #[test]
    fn an_empty_backup_folder_has_no_backups_in_plain_words() {
        let (base, to) = emptied(true);
        assert_eq!(list(&base).unwrap(), Vec::<Value>::new());
        assert_eq!(people(&base).unwrap(), Vec::<String>::new());
        let said = restore(&base, "abc", "", &base.join("out")).unwrap_err();
        assert_eq!(said, format!("There are no backups in {} yet.", to.to_string_lossy()));
        let root = tmp("emptied-root");
        std::fs::create_dir_all(root.join("ada")).unwrap();
        std::fs::write(root.join("ada/note.txt"), b"hello").unwrap();
        // The nightly run never starts a new store by itself (an unmounted share looks empty).
        let said = run_as(&base, &root, "daily").unwrap_err();
        assert!(said.starts_with(&no_store(&to.to_string_lossy())) && said.contains("Back up now"), "{said}");
        assert!(!is_repository(&to));
        // "Back up now" in the emptied folder starts new backups there with the saved key.
        run_one(&base, &root).unwrap();
        assert!(is_repository(&to));
        assert_eq!(list(&base).unwrap().len(), 1);
    }

    /// A folder that looks like a backup store but isn't one: rustic's error stays in the log.
    #[test]
    fn rustics_own_words_never_reach_a_person() {
        let (base, to) = emptied(true);
        std::fs::write(to.join("config"), b"not a config").unwrap();
        std::fs::create_dir(to.join("keys")).unwrap();
        let root = tmp("broken-root");
        let saids = [
            list(&base).unwrap_err(),
            people(&base).unwrap_err(),
            restore(&base, "abc", "", &base.join("out")).unwrap_err(),
            run_one(&base, &root).unwrap_err(),
        ];
        for said in saids {
            let lower = said.to_lowercase();
            for raw in ["rustic", "backtrace", "experienced an error", "please check", "config file"] {
                assert!(!lower.contains(raw), "{said:?} has rustic's words ({raw})");
            }
        }
        // And in the code: no rustic error is passed on as it is.
        let code = include_str!("backup.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        assert!(!code.contains("e.to_string())"), "a rustic error is passed through with e.to_string()");
    }

    #[test]
    fn a_folder_with_other_things_is_refused() {
        let d = tmp("busy");
        std::fs::write(d.join("holiday.jpg"), b"x").unwrap();
        assert!(prepare(d.to_str().unwrap(), &new_key()).is_err());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn due_once_a_day_at_the_hour() {
        let at = |s: &str| s.parse::<jiff::Zoned>().unwrap();
        let mut s = Map::new();
        s.insert("on".into(), json!(true));
        s.insert("to".into(), json!("/backups"));
        s.insert("hour".into(), json!(3));
        assert!(due(&s, &at("2026-11-24T10:00:00+00:00[UTC]")), "legacy settings still run when due");
        s.insert("enabled".into(), json!(false));
        assert!(!due(&s, &at("2026-11-24T10:00:00+00:00[UTC]")), "the master switch stops scheduled runs");
        s.insert("enabled".into(), json!(true));
        s.insert("last_ok".into(), json!("2026-11-24T03:01:00Z"));
        assert!(!due(&s, &at("2026-11-24T10:00:00+00:00[UTC]")));
        assert!(!due(&s, &at("2026-11-24T03:30:00+00:00[UTC]")), "already done this hour");
        assert!(due(&s, &at("2026-11-25T03:00:00+00:00[UTC]")));
        assert!(due(&s, &at("2026-11-26T09:00:00+00:00[UTC]")), "missed one: catch up");
        s.insert("last".into(), json!({ "when": "2026-11-26T08:30:00Z", "ok": false }));
        assert!(!due(&s, &at("2026-11-26T09:00:00+00:00[UTC]")), "failed 30 min ago: wait an hour");
    }

    #[test]
    fn time_zones_work_without_the_systems_list() {
        // Slim Docker images have no /usr/share/zoneinfo: the built-in copy still knows TZ names.
        let db = jiff::tz::TimeZoneDatabase::bundled();
        let london = db.get("Europe/London").expect("Europe/London from the built-in list");
        assert_eq!(london.iana_name(), Some("Europe/London"));
        let summer = "2026-07-01T12:00:00Z".parse::<jiff::Timestamp>().unwrap().to_zoned(london);
        assert_eq!(summer.hour(), 13, "British Summer Time");
    }

    // ---- card 212: backup files deleted outside Starbase (cases from the design probe)

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut v = vec![];
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { v.extend(walk(&p)) } else { v.push(p) }
        }
        v.sort();
        v
    }

    fn plain(said: &str) -> &str {
        assert!(!said.to_lowercase().contains("rustic"), "rustic's words reached a person: {said}");
        said
    }

    struct Fx {
        base: PathBuf,
        root: PathBuf,
        to: PathBuf,
        /// The data files the second backup added (f1's pieces and its folder lists).
        b2: Vec<PathBuf>,
    }

    /// Three backups, 3, 2 and 1 days old: f0 in all, f1 from the second, f2 only in the third.
    fn three(name: &str) -> Fx {
        let base = tmp(name);
        let root = base.join("files");
        std::fs::create_dir_all(root.join("james")).unwrap();
        let to = base.join("backups");
        let key = new_key();
        prepare(to.to_str().unwrap(), &key).unwrap();
        update(&base, |s| {
            s.insert("to".into(), json!(to.to_str().unwrap()));
            s.insert("key".into(), json!(key));
            s.insert("dev".into(), json!(device(&to)));
        })
        .unwrap();
        let mut b2 = vec![];
        for i in 0..3 {
            std::fs::write(root.join(format!("james/f{i}.bin")), crate::store::random_hex(200_000)).unwrap();
            let before = walk(&to.join("data"));
            let repo = open(to.to_str().unwrap(), &key).unwrap().to_indexed_ids().unwrap();
            let source = PathList::from_iter([root.clone()]).sanitize().unwrap();
            let mut so = SnapshotOptions::default().label("starbase".to_string()).host(HOST.to_string());
            so.time = Some(jiff::Zoned::now().checked_sub(jiff::Span::new().hours(24 * (3 - i))).unwrap());
            repo.backup(&BackupOptions::default().as_path(PathBuf::from(AS_PATH)), &source, so.to_snapshot().unwrap()).unwrap();
            if i == 1 {
                b2 = walk(&to.join("data")).into_iter().filter(|p| !before.contains(p)).collect();
            }
        }
        Fx { base, root, to, b2 }
    }

    fn ids(fx: &Fx) -> Vec<String> {
        list(&fx.base).unwrap().iter().map(|b| b["id"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn a_hand_deleted_backup_leaves_the_list_and_its_space_is_freed_within_a_week() {
        let fx = three("c212-one");
        let newest = ids(&fx)[0].clone();
        let file = walk(&fx.to.join("snapshots")).into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&newest[..8])));
        std::fs::remove_file(file.unwrap_or_else(|| panic!("no snapshot file for {newest}: {:?}", walk(&fx.to.join("snapshots"))))).unwrap();
        std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
        assert_eq!(ids(&fx).len(), 2);
        assert!(plain(&restore(&fx.base, &newest, "james", &fx.base.join("rx")).unwrap_err()).contains("couldn't be read"));
        let week_ago = (jiff::Timestamp::now() - jiff::Span::new().hours(8 * 24)).to_string();
        update(&fx.base, |s| {
            s.insert("pruned".into(), json!(week_ago));
        })
        .unwrap();
        let before = bytes_in(&fx.to);
        plain(&run_one(&fx.base, &fx.root).unwrap());
        assert!(bytes_in(&fx.to) + 50_000 < before, "f2's pieces were freed: {before} -> {}", bytes_in(&fx.to));
        assert_ne!(load(&fx.base)["pruned"], json!(week_ago));
    }

    #[test]
    fn deleted_pieces_mark_the_damaged_backups_and_restore_brings_back_the_rest() {
        let fx = three("c212-packs");
        for p in &fx.b2 {
            std::fs::remove_file(p).unwrap();
        }
        let said = run_one(&fx.base, &fx.root).unwrap();
        assert!(plain(&said).contains("2 backups were damaged by files deleted outside Starbase"), "{said}");
        let l = list(&fx.base).unwrap();
        assert_eq!(l.len(), 4);
        let marks: Vec<&Value> = l.iter().map(|b| &b["damaged"]).collect();
        assert!(marks[0].is_null() && marks[3].is_null(), "the new and the oldest backup are whole: {marks:?}");
        assert_eq!(marks[2]["unreadable"], true, "the second backup's list of files is gone");
        // Whose files (Settings > Backups) still answers: the unreadable backup is left out, no error.
        assert_eq!(people(&fx.base).unwrap(), vec!["james"]);
        assert_eq!((marks[1]["unreadable"].clone(), marks[1]["files"].clone()), (json!(false), json!(["james/f1.bin"])));
        // The third backup: f0 and f2 come back, f1 is named; never a crash.
        let (n, skipped) = restore_skipping(&fx.base, l[1]["id"].as_str().unwrap(), "james", &fx.base.join("r3")).unwrap();
        assert_eq!((n, skipped), (2, vec!["james/f1.bin".to_string()]));
        assert!(fx.base.join("r3/f2.bin").is_file() && !fx.base.join("r3/f1.bin").exists());
        assert!(!fx.base.join("r3/f1.bin.repaired").exists(), "never a short copy of a damaged file");
        assert!(plain(&restore(&fx.base, l[2]["id"].as_str().unwrap(), "james", &fx.base.join("r2")).unwrap_err()).contains("can't be restored"));
        // The new backup put f1's pieces back from the live file.
        let (_, skipped) = restore_skipping(&fx.base, l[0]["id"].as_str().unwrap(), "james", &fx.base.join("r0")).unwrap();
        assert!(skipped.is_empty());
        assert_eq!(std::fs::read(fx.base.join("r0/f1.bin")).unwrap(), std::fs::read(fx.root.join("james/f1.bin")).unwrap());
        // The keep rules work again (no "Tree ID not found" every night).
        update(&fx.base, |s| {
            s.extend(json!({ "keep_daily": 1, "keep_weekly": 0, "keep_monthly": 0 }).as_object().unwrap().clone());
        })
        .unwrap();
        plain(&run_one(&fx.base, &fx.root).unwrap());
        plain(&run_one(&fx.base, &fx.root).unwrap());
    }

    #[test]
    fn an_emptied_index_is_mended_and_every_backup_restores() {
        let fx = three("c212-index");
        for p in walk(&fx.to.join("index")) {
            std::fs::remove_file(p).unwrap();
        }
        assert!(!plain(&run_one(&fx.base, &fx.root).unwrap()).contains("damaged"));
        for (k, b) in list(&fx.base).unwrap().iter().enumerate() {
            assert!(b["damaged"].is_null());
            let (_, skipped) = restore_skipping(&fx.base, b["id"].as_str().unwrap(), "james", &fx.base.join(format!("r{k}"))).unwrap();
            assert!(skipped.is_empty());
        }
    }

    #[test]
    fn a_deleted_folder_is_never_made_again() {
        let fx = three("c212-gone");
        std::fs::remove_dir_all(&fx.to).unwrap();
        assert!(plain(&run_one(&fx.base, &fx.root).unwrap_err()).contains("isn't there"));
        assert!(plain(&list(&fx.base).unwrap_err()).contains("isn't there"));
        assert!(!fx.to.exists());
    }

    #[test]
    fn an_emptied_folder_starts_again_only_on_the_same_disk() {
        let fx = three("c212-empty");
        let empty = || {
            std::fs::remove_dir_all(&fx.to).unwrap();
            std::fs::create_dir(&fx.to).unwrap();
        };
        empty();
        assert_eq!(list(&fx.base).unwrap().len(), 0);
        let said = run_as(&fx.base, &fx.root, "daily").unwrap();
        assert!(plain(&said).starts_with(EMPTY_STARTED), "{said}");
        assert_eq!(list(&fx.base).unwrap().len(), 1);
        empty();
        update(&fx.base, |s| {
            s.insert("dev".into(), json!(device(&fx.to).unwrap() + 1));
        })
        .unwrap();
        assert!(plain(&run_as(&fx.base, &fx.root, "daily").unwrap_err()).contains("isn't there"));
        assert!(!fx.to.join("config").exists());
        // A person clicking "Back up now" may start again in any empty folder (#482).
        assert!(plain(&run_one(&fx.base, &fx.root).unwrap()).starts_with(EMPTY_STARTED));
    }

    #[test]
    fn deleted_config_or_keys_say_damaged_and_start_again() {
        for part in ["config", "keys"] {
            let fx = three(&format!("c212-{part}"));
            let p = fx.to.join(part);
            if p.is_dir() {
                for k in walk(&p) {
                    std::fs::remove_file(k).unwrap();
                }
            } else {
                std::fs::remove_file(p).unwrap();
            }
            assert_eq!(list(&fx.base).unwrap_err(), DAMAGED);
            assert_eq!(run_one(&fx.base, &fx.root).unwrap_err(), DAMAGED);
            let key = load(&fx.base)["key"].as_str().unwrap().to_string();
            assert!(plain(&prepare(fx.to.to_str().unwrap(), &key).unwrap_err()).starts_with(DAMAGED));
            {
                let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
                waiting(|| fresh(&fx.base)).unwrap();
            }
            assert_eq!(list(&fx.base).unwrap().len(), 0);
            plain(&run_one(&fx.base, &fx.root).unwrap());
            assert_eq!(list(&fx.base).unwrap().len(), 1);
        }
    }

    #[test]
    fn delete_frees_the_space_only_that_backup_held_at_once() {
        let fx = three("c212-delete");
        let l = ids(&fx);
        assert!(frees(&fx.base, &l[0]).unwrap() > 50_000, "the newest alone holds f2");
        assert!(frees(&fx.base, &l[2]).unwrap() < 10_000, "the oldest holds nothing of its own");
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        {
            let _busy = reserve("x").unwrap();
            assert_eq!(delete(&fx.base, &l[0]).unwrap_err(), BUSY);
        }
        assert!(delete(&fx.base, &l[0]).unwrap() > 50_000);
        assert_eq!(ids(&fx), l[1..].to_vec());
        assert_eq!(delete(&fx.base, &l[0]).unwrap_err(), "That backup isn't there any more.");
    }

    #[test]
    fn the_folder_note_is_written_kept_and_ignored() {
        let fx = three("c212-readme");
        assert!(fx.to.join(README).is_file());
        std::fs::remove_file(fx.to.join(README)).unwrap();
        plain(&run_one(&fx.base, &fx.root).unwrap());
        assert!(fx.to.join(README).is_file());
        let only = tmp("c212-note");
        std::fs::write(only.join(README), "x").unwrap();
        assert_eq!(found(&only), Found::Empty);
        assert_eq!(prepare(only.to_str().unwrap(), &new_key()).unwrap(), "made");
    }
}

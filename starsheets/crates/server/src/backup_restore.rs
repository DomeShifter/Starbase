//! Restoring: a folder copied out of a backup (backup.rs) into a new one.

use std::collections::btree_map::Entry;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Component;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, MutexGuard, PoisonError, mpsc};

use rustic_core::{BlobId, DataId, LocalDestination, RestoreOptions, repofile::BlobType};

use super::*;

/// Why a restore stopped (card 704). Files whose pieces are damaged don't stop it: they are named.
const AWAY: &str = "The backup folder can't be reached any more. Is its disk or share connected?";
const NO_ROOM: &str = "There is no room left on the disk for the restored files.";
const CANT_WRITE: &str = "Starbase couldn't write the restored files. The server's log has the reason.";
/// Every file was copied, and then rustic stopped.
const NOT_ALL: &str = "Starbase couldn't finish the restored folder. The server's log has the reason.";
/// Every file was copied, and then the folder didn't get its name.
pub const NOT_LANDED: &str = "Starbase couldn't finish the restored folder. The server's log has the reason. Nothing was restored.";
/// The list of everything that was left out, in the restored folder.
const LEFT_OUT: &str = "Not restored";
/// Files copied at the same time.
const COPIERS: usize = 8;

/// How far a restore is. The totals are 0 until the backup's list was read.
#[derive(Default)]
pub struct Progress {
    files: AtomicU64,
    bytes: AtomicU64,
    all_files: AtomicU64,
    all_bytes: AtomicU64,
}

/// The restores running now, by the server's data folder and who asked. A person's second one
/// takes the place of their first.
static RESTORING: Mutex<BTreeMap<(PathBuf, String), Arc<Progress>>> = Mutex::new(BTreeMap::new());

/// A restore that [`how_far`] tells about, until this is dropped.
pub struct Told {
    key: (PathBuf, String),
    pub progress: Arc<Progress>,
}

pub fn tell(base: &Path, who: &str) -> Told {
    let told = Told { key: (base.to_path_buf(), who.to_string()), progress: Arc::default() };
    held(&RESTORING).insert(told.key.clone(), told.progress.clone());
    told
}

impl Drop for Told {
    fn drop(&mut self) {
        let mut all = held(&RESTORING);
        if all.get(&self.key).is_some_and(|p| Arc::ptr_eq(p, &self.progress)) {
            all.remove(&self.key);
        }
    }
}

/// How far the restore that `who` asked for is; null when there is none.
pub fn how_far(base: &Path, who: &str) -> Value {
    let Some(p) = held(&RESTORING).get(&(base.to_path_buf(), who.to_string())).cloned() else { return Value::Null };
    let (files, bytes, all_files, all_bytes) = (p.files.load(Relaxed), p.bytes.load(Relaxed), p.all_files.load(Relaxed), p.all_bytes.load(Relaxed));
    json!({ "files": files, "size": human(bytes), "all_files": all_files, "all_size": human(all_bytes) })
}

/// A lock that is good whatever happened to a thread that had it.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the backup folder still answers, and holds this pack.
fn there(to: &Path, pack: Option<&str>) -> bool {
    is_repository(to)
        && std::fs::read(to.join("config")).is_ok()
        && pack.is_none_or(|p| p.get(..2).is_some_and(|two| to.join("data").join(two).join(p).try_exists().unwrap_or(false)))
}

fn is_full(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::StorageFull | ErrorKind::QuotaExceeded)
}

/// [`is_full`] for what rustic said, as an error or while it panicked: it has the system's words.
fn says_full(said: &str) -> bool {
    ["StorageFull", "QuotaExceeded", "No space left", "quota exceeded"].iter().any(|w| said.contains(w))
}

/// The same file under two names, as rustic tells it: the second name becomes a link to the first.
fn link_key(n: &Node) -> Option<(u64, u64)> {
    (n.is_file() && n.meta.links > 1 && n.meta.device_id != 0 && n.meta.inode != 0).then_some((n.meta.device_id, n.meta.inode))
}

/// Why one file couldn't be copied.
enum Failed {
    /// A piece in this pack is damaged or can't be read.
    Piece(String),
    Write(std::io::Error),
    /// Another file ended the whole restore.
    Stopped,
}

/// Copies contents out of the backup folder `to` into `dest`.
struct Copier<'a, S> {
    repo: &'a Repository<S>,
    to: &'a Path,
    dest: &'a Path,
    progress: &'a Progress,
    bad: Mutex<BTreeSet<PathBuf>>,
    /// The packs the damaged pieces are in.
    bad_packs: Mutex<BTreeSet<String>>,
    stop: AtomicBool,
    /// What the person is told when it stopped: the first reason.
    why: Mutex<Option<&'static str>>,
}

impl<S: IndexedFull + Sync> Copier<'_, S> {
    fn stop(&self, why: &'static str) {
        held(&self.why).get_or_insert(why);
        self.stop.store(true, Relaxed);
    }

    fn cant_write(&self, at: &Path, e: &std::io::Error) {
        eprintln!("backup: restore: {}: {e}", at.display());
        self.stop(if is_full(e.kind()) { NO_ROOM } else { CANT_WRITE });
    }

    /// Copies every file of `nodes` (each folder before what is in it).
    fn copy(&self, nodes: impl Iterator<Item = (PathBuf, Node)>) {
        let (give, take) = mpsc::sync_channel::<(PathBuf, Node)>(64);
        let take = Mutex::new(take);
        let mut first = BTreeMap::new();
        let mut links = Vec::new();
        std::thread::scope(|s| {
            for _ in 0..COPIERS {
                s.spawn(|| {
                    loop {
                        let Ok((path, node)) = held(&take).recv() else { return };
                        self.file(&path, &node);
                    }
                });
            }
            for (path, node) in nodes {
                if self.stop.load(Relaxed) {
                    break;
                }
                // Anything else is rustic's to refuse.
                if !path.components().all(|c| matches!(c, Component::Normal(_))) {
                    continue;
                }
                if node.is_dir() {
                    let at = self.dest.join(&path);
                    if let Err(e) = std::fs::create_dir_all(&at) {
                        self.cant_write(&at, &e);
                    }
                    continue;
                }
                if !node.is_file() {
                    continue;
                }
                if let Some(key) = link_key(&node) {
                    match first.entry(key) {
                        Entry::Vacant(e) => drop(e.insert(path.clone())),
                        Entry::Occupied(e) => {
                            links.push((path, e.get().clone()));
                            self.progress.files.fetch_add(1, Relaxed);
                            continue;
                        }
                    }
                }
                if give.send((path, node)).is_err() {
                    break;
                }
            }
            drop(give);
        });
        // A link to a file that is left out.
        let mut bad = held(&self.bad);
        for (link, to) in links {
            if bad.contains(&to) {
                bad.insert(link);
            }
        }
    }

    /// One file, whole or not at all.
    fn file(&self, path: &Path, n: &Node) {
        if self.stop.load(Relaxed) {
            return;
        }
        let at = self.dest.join(path);
        let mut file = match File::create_new(&at) {
            Ok(f) => f,
            // Two names that are one on this disk (only their case differs): rustic's, as before.
            Err(e) if e.kind() == ErrorKind::AlreadyExists => return,
            Err(e) => return self.cant_write(&at, &e),
        };
        let mut copied = 0;
        let Err(failed) = self.fill(&mut file, &at, n, &mut copied) else {
            self.progress.files.fetch_add(1, Relaxed);
            return;
        };
        drop(file);
        self.progress.bytes.fetch_sub(copied, Relaxed);
        let removed = std::fs::remove_file(&at);
        match failed {
            Failed::Write(e) => self.cant_write(&at, &e),
            Failed::Stopped => {}
            // Asked once for each pack: is it damaged, or is the disk with the backups gone?
            Failed::Piece(pack) => {
                if held(&self.bad_packs).insert(pack.clone()) && !there(self.to, Some(&pack)) {
                    self.stop(AWAY);
                }
                held(&self.bad).insert(path.to_path_buf());
            }
        }
        if let Err(e) = removed {
            self.cant_write(&at, &e);
        }
    }

    fn fill(&self, file: &mut File, at: &Path, n: &Node, copied: &mut u64) -> Result<(), Failed> {
        for id in n.content.iter().flatten() {
            if self.stop.load(Relaxed) {
                return Err(Failed::Stopped);
            }
            let read = catch_unwind(AssertUnwindSafe(|| self.repo.get_blob_cached(&BlobId::from(*id), BlobType::Data)));
            let data = match read {
                Ok(Ok(data)) => data,
                Ok(Err(e)) => return Err(self.piece(at, id, &format!("{e}"))),
                Err(_) => return Err(self.piece(at, id, "it panicked")),
            };
            write(file, &data, at).map_err(Failed::Write)?;
            *copied += data.len() as u64;
            self.progress.bytes.fetch_add(data.len() as u64, Relaxed);
        }
        // Its date is how rustic sees that the file is done (without one it reads the file).
        if let Some(t) = n.meta.mtime {
            file.set_modified(t.into()).ok();
        }
        // On the disk before the folder gets its name: a power cut leaves no half file under it.
        file.sync_all().map_err(Failed::Write)
    }

    fn piece(&self, at: &Path, id: &DataId, e: &str) -> Failed {
        let pack = self.repo.get_index_entry(id).map(|e| e.pack.to_hex().to_string()).unwrap_or_default();
        eprintln!("backup: restore: {}: a piece in pack {pack}: {e}", at.display());
        Failed::Piece(pack)
    }
}

fn write(file: &mut File, data: &[u8], _at: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    if tests::FULL.lock().unwrap().contains(_at) {
        return Err(ErrorKind::StorageFull.into());
    }
    file.write_all(data)
}

/// Writes the names of everything that was left out into the restored folder `dir`, in a file with a
/// name the backup doesn't have there; that name. When it can't be written they go to the log.
pub fn write_left_out(dir: &Path, names: &[String]) -> Option<String> {
    let mut made = Err(ErrorKind::AlreadyExists.into());
    let mut name = String::new();
    for n in 1..100 {
        name = if n == 1 { format!("{LEFT_OUT}.txt") } else { format!("{LEFT_OUT} ({n}).txt") };
        made = File::create_new(dir.join(&name));
        if !matches!(&made, Err(e) if e.kind() == ErrorKind::AlreadyExists) {
            break;
        }
    }
    let at = dir.join(&name);
    let failed = match made {
        Ok(mut file) => match write(&mut file, (names.join("\n") + "\n").as_bytes(), &at).and_then(|()| file.sync_all()) {
            Ok(()) => return Some(name),
            Err(e) => {
                std::fs::remove_file(&at).ok();
                e
            }
        },
        Err(e) => e,
    };
    eprintln!("backup: restore: {}: {failed}. Not restored: {}", at.display(), names.join(", "));
    None
}

/// [`restore_telling`] when nobody looks how far it is.
#[cfg(test)]
pub fn restore_skipping(
    base: &Path,
    id: &str,
    inside: &str,
    dest: &Path,
    closed: &dyn Fn(&str) -> Option<String>,
) -> Result<(u64, Vec<String>, usize), String> {
    restore_telling(base, id, inside, dest, closed, &Progress::default())
}

/// Copies a folder out of backup `id` into `dest` (a new folder), without touching anything else.
/// `inside` is the folder within the files folder ("" = all of it, e.g. "james" = James's own).
/// All of it leaves out the server's own folders at the top (`.starsheets`: accounts, versions);
/// Private mounts are also left in the repository: restoring them under a new parent would
/// lose their account access boundary. Restic can recover both directly. Returns the file count
/// and (card 212) the names of what was left out because its pieces are gone or can't be read.
/// `closed` (card 407): the shared drive the asker is not in that a path in the files folder lies
/// in, if any; nothing of it is copied, and only how many such drives there were is returned.
/// `progress` (card 704) counts what is copied so far. After an error `dest` may hold part of the
/// files: it is a hidden folder (store/landing.rs) that the caller then throws away.
///
/// The contents are copied here, piece by piece: rustic panics at the first damaged one. Its own
/// restore runs over the same folder afterwards. It finds the files there and sets dates, rights
/// and links.
pub fn restore_telling(
    base: &Path,
    id: &str,
    inside: &str,
    dest: &Path,
    closed: &dyn Fn(&str) -> Option<String>,
    progress: &Progress,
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
    // A folder that went away meanwhile isn't a backup that can't be read.
    let or_away = |e: String| if there(Path::new(to), None) { e } else { AWAY.to_string() };
    let repo = open(to, key).and_then(|r| r.to_indexed().map_err(|e| unreadable("index", e))).map_err(or_away)?;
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
    let (node, names) = top(&repo, id).map_err(|e| or_away(if mark["unreadable"] == true { no_list() } else { e }))?;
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
        repo.node_from_path(tree, Path::new(inside)).map_err(|e| or_away(unreadable(inside, e)))?
    };
    let sub = |id: &TreeId| repo.get_tree(id).map_err(|e| eprintln!("backup {id}: folder list: {e}"));
    let start = node.subtree.and_then(|id| sub(&id).ok()).ok_or_else(|| or_away(if inside.is_empty() { no_list() } else { no_list_of(inside) }))?;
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
    // Files with a piece that turned out to be damaged, as paths below `dest`.
    let bad = std::cell::RefCell::new(BTreeSet::new());
    let (repo_ref, gone, packs, skipped_ref, bad_ref) = (&repo, &gone, &packs, &skipped, &bad);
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
        let out = no_list || gone.contains(&name) || bad_ref.borrow().contains(p) || lost(repo_ref, packs, n);
        if out {
            skipped_ref.borrow_mut().insert(if n.is_dir() { name + WHOLE_FOLDER } else { name });
        }
        !out
    };
    let ls = || Walk::new(start.clone(), sub).filter(|(p, n, no_list)| visible(p) && whole(p, n, no_list.is_some())).map(|(p, n, _)| (p, n));
    // Whether the backup folder can still be opened and holds these packs. If not, what seemed lost
    // in it may be there again once its disk or share is back.
    let still_there = |packs: &BTreeSet<String>| {
        if packs.iter().all(|p| there(Path::new(to), Some(p))) && open(to, key).is_ok() { Ok(()) } else { Err(AWAY.to_string()) }
    };
    let none = BTreeSet::new();

    // How much there is, before anything is on the disk.
    let (mut files, mut bytes) = (0, 0);
    let mut links = BTreeSet::new();
    for (_, n) in ls().filter(|(_, n)| n.is_file()) {
        files += 1;
        if link_key(&n).is_none_or(|k| links.insert(k)) {
            bytes += n.meta.size;
        }
    }
    if !skipped.borrow().is_empty() {
        still_there(&none)?;
    }
    progress.all_bytes.store(bytes, Relaxed);
    progress.all_files.store(files, Relaxed);

    let nothing = |why: &str| format!("{why} Nothing was restored.");
    // What rustic's own words (an error's, or a panic's) mean. They are only for the log.
    let meant = |said: &str| {
        eprintln!("backup {id}: restore: {said}");
        if says_full(said) { NO_ROOM } else { NOT_ALL }
    };
    let dest_s = dest.to_string_lossy().into_owned();
    let target = LocalDestination::new(&dest_s, true, false).map_err(|e| {
        let said = went_wrong("The folder for the restored files couldn't be made.", "restore folder", &e);
        if says_full(&format!("{e:?}")) { NO_ROOM.to_string() } else { said }
    })?;

    let copier = Copier {
        repo: &repo,
        to: Path::new(to),
        dest,
        progress,
        bad: Mutex::default(),
        bad_packs: Mutex::default(),
        stop: AtomicBool::new(false),
        why: Mutex::default(),
    };
    copier.copy(ls());
    let why = *held(&copier.why);
    if let Some(why) = why {
        return Err(nothing(why));
    }
    let bad_packs = std::mem::take(&mut *held(&copier.bad_packs));
    bad.replace(std::mem::take(&mut *held(&copier.bad)));
    if !bad.borrow().is_empty() || !skipped.borrow().is_empty() {
        still_there(&bad_packs).map_err(|e| nothing(&e))?;
    }

    let opts = RestoreOptions::default();
    let finished = catch_unwind(AssertUnwindSafe(|| {
        let plan = repo.prepare_restore(&opts, ls().map(Ok), &target, false)?;
        let stats = plan.stats.files;
        repo.restore(plan, &opts, ls().map(Ok), &target)?;
        Ok::<u64, Box<rustic_core::RusticError>>(stats.restore + stats.unchanged + stats.verified + stats.modify)
    }));
    let files = match finished {
        Ok(Ok(files)) => files,
        failed => {
            let said = match &failed {
                Ok(Err(e)) => format!("{e:?}"),
                Err(p) => p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default(),
                Ok(Ok(_)) => String::new(),
            };
            let why = meant(&said);
            let why = if why == NOT_ALL && !there(Path::new(to), None) { AWAY } else { why };
            return Err(nothing(why));
        }
    };
    // A list of files that could be read before and then not.
    if !skipped.borrow().is_empty() {
        still_there(&bad_packs).map_err(|e| nothing(&e))?;
    }
    let skipped: Vec<String> = skipped.borrow().iter().cloned().collect();
    let left_out = drives.borrow().len();
    Ok((files, skipped, left_out))
}

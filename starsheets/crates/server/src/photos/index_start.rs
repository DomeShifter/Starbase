//! Card 702: which list (`index.sqlite`) Photos starts with. The list holds choices kept nowhere
//! else (the folders Photos is on for, AI tags taken off, the switches), and it goes missing in
//! ordinary ways: a cache folder is added or taken away, or the data comes from a backup, which
//! leaves the cache out. Photos then takes the newest good copy from a short list of places
//! ([`places`]) and starts empty only when there is none.
//!
//! - **Newest**: every start, and every copy just before it is made, writes a mark ([`USED`]) that
//!   only goes up. A copy with a higher mark than the list in the cache folder means that this list
//!   isn't the one used last (it stayed behind when the cache folder changed). Lists from before
//!   the mark go by their file's time, after the marked ones.
//! - **Empty**: a list nothing was ever switched on in ([`FILLED`]) never replaces a copy. One that
//!   somebody emptied is as good as any other.
//! - **None usable**: Photos doesn't start, says why to the owner, and changes nothing.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use super::index::{self, Index};
use super::{choices, decisions, faces, forget, index_copy};

/// The setting with the mark: seconds since 1970, or one more than the last one when that is higher.
const USED: &str = "list_used";
/// The setting that says something was switched on in this list at some time.
pub(super) const FILLED: &str = "list_filled";
/// The setting that says this list was a copy a moment ago, and nothing was brought up to date yet.
const COPIED: &str = "list_copied";
/// A list over this size is got ready beside the server's start ([`super::service`]).
const LARGE: u64 = 512 << 20;

/// Where a list that is missing at `index` may still be.
pub(super) fn places(index: &Path, meta: &Path) -> Vec<PathBuf> {
    let inside = meta.join("photos-cache").join("index.sqlite");
    let mut all = vec![inside.clone()];
    all.extend(index_copy::local_copies(&inside));
    all.extend(index_copy::copies(index, Some(meta)));
    let mut out: Vec<PathBuf> = Vec::new();
    for p in all {
        if p != index && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// What lies at a place.
enum Found {
    Nothing,
    Newer,
    /// It can't be used, and why. `damaged`: whatever it held is lost; else it may be good, and only
    /// can't be read just now.
    Unread {
        why: String,
        damaged: bool,
    },
    List(List),
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct List {
    filled: bool,
    mark: i64,
    at: SystemTime,
    size: u64,
}

/// Opens a list on its own, as it is.
pub(super) fn open(p: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    c.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
    Ok(c)
}

fn side(p: &Path, ext: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(ext);
    PathBuf::from(s)
}

fn look(p: &Path) -> Found {
    let unread = |why: String| Found::Unread { why, damaged: false };
    let m = match fs::metadata(p) {
        Ok(m) if m.is_file() => m,
        Ok(_) => return unread("not a file".into()),
        Err(e) if e.kind() == ErrorKind::NotFound && p.symlink_metadata().is_err() => return Found::Nothing,
        Err(e) => return unread(e.to_string()),
    };
    if let Err(e) = File::open(p).and_then(|mut f| f.read(&mut [0; 1])) {
        return unread(e.to_string());
    }
    match index::file_version(p) {
        _ if m.len() == 0 => return Found::Nothing,
        Some(0) => return Found::Nothing,
        Some(v) if v > index::SCHEMA => return Found::Newer,
        None => return Found::Unread { why: "damaged".into(), damaged: true },
        _ => {}
    }
    // Before it is opened: that may write what its journal still holds.
    let time = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let at = time(p).max(time(&side(p, "-wal"))).unwrap_or(SystemTime::UNIX_EPOCH);
    let read = || -> rusqlite::Result<(bool, i64)> {
        let c = open(p)?;
        Ok((filled(&c)?, setting(&c, USED)?.and_then(|v| v.parse().ok()).unwrap_or(0)))
    };
    match read() {
        Ok((filled, mark)) => Found::List(List { filled, mark, at, size: m.len() }),
        Err(e) => Found::Unread { why: e.to_string(), damaged: index_copy::is_damage(&e) },
    }
}

fn has(c: &Connection, table: &str) -> rusqlite::Result<bool> {
    c.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)", [table], |r| r.get(0))
}

pub(super) fn setting(c: &Connection, k: &str) -> rusqlite::Result<Option<String>> {
    if !has(c, "settings")? {
        return Ok(None);
    }
    c.query_row("SELECT v FROM settings WHERE k = ?1", [k], |r| r.get(0)).optional()
}

/// Whether anybody ever chose something in this list.
fn filled(c: &Connection) -> rusqlite::Result<bool> {
    // A folder that is on only because it was shared (card 292) was nobody's choice.
    let on = "SELECT EXISTS(SELECT 1 FROM folders WHERE enabled_by <> ?1)";
    if has(c, "folders")? && c.query_row(on, [index::SHARE_ON], |r| r.get(0))? {
        return Ok(true);
    }
    for t in ["people", "person_names", "ai_tags_removed", "lookalike_dismissed", "merges"] {
        if has(c, t)? && c.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {t})"), [], |r| r.get(0))? {
            return Ok(true);
        }
    }
    Ok(setting(c, FILLED)?.is_some())
}

impl Index {
    /// Marks this list as the one in use now. `fresh`: it was made just now, with nothing in it.
    pub(super) fn mark_used(&self, fresh: bool) -> rusqlite::Result<()> {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let was: i64 = setting(self.conn(), USED)?.and_then(|v| v.parse().ok()).unwrap_or(0);
        faces::set_setting(self, USED, &now.max(was.saturating_add(1)).to_string())?;
        // One from before the mark that is empty now may have been emptied by its people.
        if !fresh && was == 0 {
            faces::set_setting(self, FILLED, "1")?;
        }
        // Last: a stop before this does the catching up again.
        self.conn().execute("DELETE FROM settings WHERE k = ?1", [COPIED]).map(|_| ())
    }

    /// Whether this list came from a copy and wasn't in use since.
    pub(super) fn just_copied(&self) -> rusqlite::Result<bool> {
        Ok(setting(self.conn(), COPIED)?.is_some())
    }

    /// Whether a copy of this list may take the place of an older copy.
    pub(super) fn may_replace_copies(&self) -> rusqlite::Result<bool> {
        filled(self.conn())
    }
}

/// Writes into a copy that isn't at its place yet that it is one ([`Index::just_copied`]): so the
/// next start still knows it when the server stops before the list was brought up to date.
pub(super) fn note_copied(p: &Path) -> rusqlite::Result<()> {
    let c = open(p)?;
    // A list without settings is from before faces: nothing to bring up to date.
    if has(&c, "settings")? {
        c.execute("INSERT OR REPLACE INTO settings(k, v) VALUES(?1, '1')", [COPIED])?;
    }
    Ok(())
}

/// Whether there is no list at `index`, or a file a start left before it wrote anything.
pub(super) fn nothing_at(index: &Path) -> bool {
    matches!(look(index), Found::Nothing)
}

/// What to do before the list at `index` is opened.
struct Plan {
    /// The copies to try, newest first.
    take: Vec<(PathBuf, List)>,
    /// Those that can't be used, and why; `true`: only not readable now, so it may be a good one.
    unread: Vec<(PathBuf, String, bool)>,
    /// Second copies (`index.good-2.sqlite`), each with the list in the first one beside it. The
    /// second is always the older: [`index_copy::keep`], the only writer of both, makes it by
    /// renaming the first. Not where nothing was ever chosen in the first: versions before
    /// [`FILLED`] wrote such a list over a good one.
    second: Vec<(PathBuf, List)>,
    /// A list is at `index`, but it isn't the one used last.
    stale: bool,
}

fn plan(index: &Path, meta: &Path) -> Result<Option<Plan>, String> {
    let live = match look(index) {
        Found::Nothing => None,
        Found::List(l) => Some(l),
        // Damaged or from a newer version: `Index::open_or_rebuild` sees to it.
        Found::Newer | Found::Unread { .. } => return Ok(None),
    };
    let mut p = Plan { take: Vec::new(), unread: Vec::new(), second: Vec::new(), stale: live.is_some() };
    for from in places(index, meta) {
        match look(&from) {
            Found::Nothing => {}
            Found::Newer if live.is_none() => return Err(index::NEWER_INDEX.into()),
            Found::Newer => p.unread.push((from, "made by a newer Starbase".into(), false)),
            Found::Unread { why, damaged } => p.unread.push((from, why, !damaged)),
            Found::List(l) => {
                let [one, two] = index_copy::local_copies(&from);
                if l.filled && from == one {
                    p.second.push((two, l));
                }
                if live.is_none_or(|now| l.filled && (l.mark > now.mark || now.mark > 0 && !now.filled)) {
                    p.take.push((from, l));
                }
            }
        }
    }
    p.take.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    Ok((!p.take.is_empty() || !p.unread.is_empty()).then_some(p))
}

/// Whether getting the list ready will take long enough to do it beside the server's start.
pub(super) fn large(index: &Path, meta: &Path) -> bool {
    #[cfg(test)]
    if tests::HELD.lock().unwrap().contains_key(meta) || tests::BREAKS.lock().unwrap().contains(meta) {
        return true;
    }
    // Sizes first: nothing is opened for the usual small list.
    let big = |p: &PathBuf| fs::metadata(p).is_ok_and(|m| m.len() > LARGE);
    places(index, meta).iter().any(big) && plan(index, meta).is_ok_and(|p| p.is_some_and(|p| p.take.iter().any(|(_, l)| l.size > LARGE)))
}

/// Makes sure the list used last is at `index`, if there is any. What was taken and how old it is;
/// None: nothing had to be done, or there is nothing to take. An error is for the owner: Photos
/// must not start.
pub(super) fn ready(index: &Path, meta: &Path) -> Result<Option<(PathBuf, Duration)>, String> {
    #[cfg(test)]
    tests::wait_if_held(meta);
    let Some(mut p) = plan(index, meta)? else { return Ok(None) };
    if !p.take.is_empty() {
        let what = if p.stale { "isn't the one used last" } else { "is missing" };
        eprintln!("Photos: the list of pictures {} {what}; looking for the newest good copy. Please don't stop the server.", index.display());
    }
    let (mut taken, mut unchecked) = (None, false);
    for (from, l) in std::mem::take(&mut p.take) {
        eprintln!("Photos: checking {} ({} MB) ...", from.display(), l.size >> 20);
        if let Err((why, damaged)) = index_copy::checked(&from) {
            p.unread.push((from, why, !damaged));
            unchecked |= !damaged;
            continue;
        }
        // First: its message names every file in the way, also those that can't be read.
        choices::may_take(index, meta, std::slice::from_ref(&from))?;
        // One that can't be read now may be the newer one, and the next copy would go over it.
        // Not a second copy whose first one was used no later than this list.
        let older = |u: &Path| p.second.iter().any(|(two, one)| two == u && *one <= l);
        if p.unread.iter().any(|u| u.2 && !older(&u.0)) {
            return Err(unusable(index, &p.unread));
        }
        let aside = p.stale.then(|| side(index, ".moved"));
        match copy_beside(&from, index).and_then(|_| swap(index, aside.as_deref())) {
            Ok(()) => {
                let age = l.at.elapsed().unwrap_or_default();
                eprintln!(
                    "Photos: took the list of pictures from {} ({} h old). Pictures added or changed since are read again.",
                    from.display(),
                    age.as_secs() / 3600
                );
                taken = Some((from, age));
                break;
            }
            // Not the copy's fault: an older one, or the list that stayed behind, would only hide that.
            Err(e) => return Err(no_place(index, &from, &e)),
        }
    }
    // `unchecked`: a copy newer than the list that stayed behind, and it may be a good one.
    if taken.is_none() && (!p.stale || unchecked) {
        return Err(unusable(index, &p.unread));
    }
    // Photos goes on without these. The next copy must not be written over them.
    let written = index_copy::copies(index, Some(meta));
    for (from, why, passing) in p.unread {
        eprintln!("Photos: couldn't use {} ({why}).", from.display());
        if !passing && written.contains(&from) {
            let _ = fs::rename(&from, side(&from, ".unread"));
        }
    }
    Ok(taken)
}

/// The newest good one of `copies` ([`index_copy::copies`]), for the repair of a damaged list. An
/// error when one that can't be read now may be the newest: nothing was touched yet. With the first
/// copy good it isn't missed: [`index_copy::keep`] makes the others before it or from it.
pub(super) fn good_copy(copies: &[PathBuf]) -> rusqlite::Result<Option<PathBuf>> {
    let (mut good, mut unread) = (Vec::new(), Vec::new());
    for c in copies {
        match look(c) {
            Found::Nothing => {}
            Found::Newer => unread.push((c, index::NEWER_INDEX.to_string())),
            Found::Unread { why, damaged: false } => unread.push((c, why)),
            Found::Unread { .. } => {}
            Found::List(l) => match index_copy::checked(c) {
                Ok(()) => good.push((c, l)),
                Err((why, false)) => unread.push((c, why)),
                Err(_) => {}
            },
        }
    }
    let first = good.iter().any(|(c, l)| copies.first() == Some(*c) && l.filled);
    for (c, why) in unread {
        if first {
            eprintln!("Photos: passed over {} ({why}).", c.display());
        } else if why == index::NEWER_INDEX {
            return Err(index::newer_error());
        } else {
            return Err(index::place_error(format!(
                "{} can't be read and may be the newest copy: {why}. Let the server read it and start Starbase again. Or move it to another folder first: Photos then takes another good copy, or starts with an empty list if there is none",
                c.display()
            )));
        }
    }
    // Without marks to tell: the first copy is newer than the second, whatever their file times.
    good.sort_by_key(|(c, l)| std::cmp::Reverse((l.filled, l.mark, copies.first() == Some(*c), l.at)));
    Ok(good.first().map(|(c, _)| c.to_path_buf()))
}

/// Repairs the damaged list at `index` from a good copy; the damaged one is kept as `aside`. An
/// error: the copy couldn't be written beside it, and nothing was touched.
pub(super) fn repair(from: &Path, index: &Path, aside: &Path) -> rusqlite::Result<()> {
    let copied = copy_beside(from, index).and_then(|tmp| {
        index_copy::checked(&tmp).map_err(|(why, _)| {
            let _ = fs::remove_file(&tmp);
            why
        })
    });
    copied.and_then(|()| swap(index, Some(aside))).map_err(|e| index::place_error(no_room(index, from, &e)))
}

/// The newest copy is good: only what keeps it from its place has to change.
fn no_place(index: &Path, from: &Path, why: &str) -> String {
    format!(
        "Photos doesn't start: its list of pictures {} is missing or isn't the one used last, and {}. Nothing was changed.",
        index.display(),
        no_room(index, from, why)
    )
}

fn no_room(index: &Path, from: &Path, why: &str) -> String {
    format!(
        "the newest good copy {} can't be put in its place: {why}. Make room on the disk, or let the server write to {}, and start Starbase again",
        from.display(),
        index.parent().unwrap_or(Path::new(".")).display()
    )
}

fn unusable(index: &Path, why: &[(PathBuf, String, bool)]) -> String {
    let list: Vec<String> = why.iter().map(|(p, e, _)| format!("{} ({e})", p.display())).collect();
    let without = if nothing_at(index) {
        "starts with an empty list, and the folders Photos is on for and its settings are chosen again"
    } else {
        "goes on with the list that is in place"
    };
    format!(
        "Photos doesn't start: its list of pictures {} is missing or isn't the one used last, and the copy to use can't be used: {}. Nothing was changed. Let the server read these files, and start Starbase again. To go on without these files, move them to another folder first: Photos then takes another good copy if there is one, else it {without}.",
        index.display(),
        list.join(", ")
    )
}

/// Where a test can stop the server while a copy is put in place.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Half,
    Copied,
    Aside,
    Placed,
}

fn step(_s: Step) {
    #[cfg(test)]
    tests::stop_here(_s);
}

fn not_copied(index: &Path, e: impl std::fmt::Display) -> String {
    format!("it can't be copied to {}: {e}", index.display())
}

/// Writes a checked copy beside `index` under another name, synced; [`swap`] puts it in place.
fn copy_beside(from: &Path, index: &Path) -> Result<PathBuf, String> {
    let said = |e: std::io::Error| not_copied(index, e);
    let dir = index.parent().unwrap_or(Path::new("."));
    let tmp = index_copy::tmp_of(index);
    let _ = fs::remove_file(&tmp);
    let mut r = File::open(from).map_err(said)?;
    let size = r.metadata().map_err(said)?.len();
    if let Some(free) = index_copy::free_bytes(dir).filter(|f| *f < size) {
        return Err(format!("{} has {} MB free, the copy needs {}", dir.display(), free >> 20, (size >> 20) + 1));
    }
    let mut copy = || -> std::io::Result<()> {
        // Not `fs::copy`: that brings the rights of the old file along.
        let mut w = File::create(&tmp)?;
        let mut done = 0;
        while done < size {
            let n = std::io::copy(&mut (&mut r).take(1 << 30), &mut w)?;
            if n == 0 {
                return Err(ErrorKind::UnexpectedEof.into());
            }
            step(Step::Half);
            done += n;
            if size > LARGE {
                eprintln!("Photos: copied {} of {} MB ...", done >> 20, size >> 20);
            }
        }
        w.flush()?;
        w.sync_all()
    };
    copy().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        said(e)
    })?;
    note_copied(&tmp).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        not_copied(index, e)
    })?;
    step(Step::Copied);
    Ok(tmp)
}

/// Renames what [`copy_beside`] wrote to `index`. The list there now is kept as `aside`.
fn swap(index: &Path, aside: Option<&Path>) -> Result<(), String> {
    if let Some(old) = aside {
        fs::rename(index, old).map_err(|e| not_copied(index, e))?;
    }
    let placed = drop_journals(index).and_then(|()| {
        step(Step::Aside);
        fs::rename(index_copy::tmp_of(index), index)
    });
    placed.map_err(|e| {
        if let Some(old) = aside {
            let _ = fs::rename(old, index);
        }
        not_copied(index, e)
    })?;
    index_copy::sync_dir(index.parent().unwrap_or(Path::new(".")));
    step(Step::Placed);
    Ok(())
}

/// A journal beside a list that is gone belongs to that one.
pub(super) fn drop_journals(index: &Path) -> std::io::Result<()> {
    for ext in ["-wal", "-shm", "-journal"] {
        match fs::remove_file(side(index, ext)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Removes the lists kept aside: they hold the faces that were just deleted.
pub(super) fn drop_aside(index: &Path, meta: &Path) {
    let _ = fs::remove_file(side(index, ".moved"));
    for p in index_copy::copies(index, Some(meta)) {
        let _ = fs::remove_file(side(&p, ".unread"));
    }
}

/// For a copy from before choices.rs: "Delete all face data… Everyone" after it was made: its faces and names go too, and
/// People is off. (Names given since are in the decisions file and come from there.)
pub(super) fn forget_since(ix: &Index, meta: &Path) -> Result<(), String> {
    let lines = match decisions::read(&meta.join(super::decisions_move::FILE)) {
        Ok(decisions::Read::Lines { lines, .. }) => lines,
        Ok(_) => return Ok(()),
        Err(e) => {
            eprintln!("Photos: can't tell whether face data was deleted since the copy was made: {e}");
            return Ok(());
        }
    };
    let known = |id: &str| ix.conn().query_row("SELECT EXISTS(SELECT 1 FROM decision_line WHERE id = ?1)", params![id], |r| r.get::<_, bool>(0));
    for l in lines.iter().filter(|l| l.k == "reset:faces") {
        if !known(&l.id).map_err(|e| e.to_string())? {
            forget::delete_faces(ix, &forget::Scope::Everyone, &l.by, "").map_err(|e| e.to_string())?;
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "index_start_steps_tests.rs"]
pub(super) mod tests;

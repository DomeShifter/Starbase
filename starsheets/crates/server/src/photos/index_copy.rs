//! Checked copies of the photo index, so a damaged index is repaired in seconds instead of
//! rebuilt over hours (card 196).
//!
//! The index holds things that exist nowhere else: People's names, "not this person"
//! corrections, merges, AI tags someone removed, and which folders Photos is on for. Before this,
//! a damaged index was moved aside and everything was read again, and those were lost.
//!
//! - **Making a copy**: `VACUUM INTO` writes a consistent, compacted copy of the live database in
//!   one statement (the only step under the index lock). The copy is then opened on its own and
//!   checked (`PRAGMA quick_check`) before it replaces anything: a copy taken after damage began
//!   must never push out the last good one. Written as `.tmp`, synced, then renamed, so a crash
//!   mid-copy never leaves a half file that looks good.
//! - **Kept**: two nights beside the index (`index.good-1.sqlite`, `index.good-2.sqlite`; only one
//!   when the disk has under 1 GB free) and one in the store's settings folder
//!   ([`META_COPY`]), which Starbase's own backup carries off the box (the live index is left out
//!   of that backup on purpose: a file copy of a live database may not open).
//! - **When**: just before Starbase's nightly backup, and from the scan thread when the newest copy
//!   is over 26 hours old and Photos is idle.
//! - **Repair** ([`Index::open_or_rebuild`]): newest copy first, then the older one, then the one in
//!   the settings folder; the first that opens and passes the check wins. The scan then re-reads
//!   only what changed since (it compares size and modified time). None usable: a new index, as
//!   before.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::Connection;

use super::index::Index;

/// The copy in the store's settings folder (`.starsheets/`), carried by Starbase's backup.
pub const META_COPY: &str = "photos-index-copy.sqlite";
/// Below this much free space beside the index, only one local copy is kept.
const LOW_DISK: u64 = 1 << 30;
/// Damaged indexes kept aside (`index.sqlite.broken-<time>`): the newest this many.
pub const KEEP_BROKEN: usize = 2;
/// A copy older than this is renewed by the scan thread when Photos is idle.
pub const STALE: Duration = Duration::from_secs(26 * 3600);

/// The two local copies beside `index`, newest first.
pub fn local_copies(index: &Path) -> [PathBuf; 2] {
    [index.with_file_name("index.good-1.sqlite"), index.with_file_name("index.good-2.sqlite")]
}

/// Every copy a repair may use, in the order to try them.
pub fn copies(index: &Path, meta: Option<&Path>) -> Vec<PathBuf> {
    let mut v = local_copies(index).to_vec();
    if let Some(m) = meta {
        v.push(m.join(META_COPY));
    }
    v
}

/// The name a copy is written under before it is checked (never used for a repair).
pub fn tmp_of(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".tmp");
    PathBuf::from(s)
}

impl Index {
    /// Writes a consistent, compacted copy of the index to `to` (`VACUUM INTO`). The caller holds
    /// the index lock; this is the only part of a copy that needs it.
    pub fn vacuum_into(&self, to: &Path) -> rusqlite::Result<()> {
        let _ = fs::remove_file(to);
        self.conn().execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
        Ok(())
    }
}

/// The checked copy taken just before the schema-18 step (card 332): its own file beside the
/// index, so it never pushes out the nightly copies, and never overwritten once there.
pub const PRE_SCHEMA18: &str = "index.pre-schema18.sqlite";

/// Makes the [`PRE_SCHEMA18`] copy of the index open on `conn` at `index`, the card-196 way
/// (`VACUUM INTO` a `.tmp`, `quick_check`, fsync, rename, fsync the folder). `Ok(false)`: a copy
/// is there already (only a checked copy is ever renamed into place). An error (too little free
/// disk, the copy failed or its check failed) leaves no copy and the caller must not step.
pub fn pre_schema18_copy(conn: &Connection, index: &Path) -> Result<bool, String> {
    let to = index.with_file_name(PRE_SCHEMA18);
    if to.exists() {
        return Ok(false);
    }
    let dir = index.parent().unwrap_or(Path::new("."));
    let size = fs::metadata(index).map(|m| m.len()).unwrap_or(0);
    if let Some(free) = free_bytes(dir)
        && free < size
    {
        return Err(format!("{free} bytes free, the index is {size}"));
    }
    let tmp = tmp_of(&to);
    let _ = fs::remove_file(&tmp);
    conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy()]).map_err(|e| e.to_string())?;
    if !check(&tmp) {
        let _ = fs::remove_file(&tmp);
        return Err("the copy failed its check".into());
    }
    sync_file(&tmp).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &to).map_err(|e| e.to_string())?;
    sync_dir(dir);
    Ok(true)
}

/// Whether `p` is a usable index file: opened on its own, journal turned back into a plain file
/// (so no `-wal` is needed beside it), and `PRAGMA quick_check` passes.
pub fn check(p: &Path) -> bool {
    p.is_file() && checked(p).is_ok()
}

/// [`check`] with why not, and whether that is damage (else the file may be good: a disk or its
/// rights didn't let it be read).
pub(super) fn checked(p: &Path) -> Result<(), (String, bool)> {
    let read = || {
        let c = Connection::open(p)?;
        c.pragma_update(None, "journal_mode", "DELETE")?;
        c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
    };
    match read() {
        Ok(s) if s == "ok" => Ok(()),
        Ok(_) => Err(("damaged".into(), true)),
        Err(e) => Err((e.to_string(), is_damage(&e))),
    }
}

pub(super) fn is_damage(e: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    matches!(e.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase))
}

pub(super) fn sync_file(p: &Path) -> std::io::Result<()> {
    File::open(p)?.sync_all()
}

pub(super) fn sync_dir(d: &Path) {
    if let Ok(f) = File::open(d) {
        let _ = f.sync_all();
    }
}

/// Free bytes on the disk holding `dir` (None when unknown).
#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
pub(super) fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs fills the struct we give it; `c` is a valid NUL-terminated path.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
}

#[cfg(not(unix))]
pub(super) fn free_bytes(_dir: &Path) -> Option<u64> {
    None
}

/// After [`Index::vacuum_into`]`(tmp)` (outside the lock): checks the copy, keeps it as the
/// newest, moves the previous one down, and puts a copy in `meta`. Returns the copy's size and,
/// if the settings-folder copy failed, why (the local copies are still made).
pub fn keep(tmp: &Path, index: &Path, meta: Option<&Path>) -> Result<(u64, Option<String>), String> {
    if !check(tmp) {
        let _ = fs::remove_file(tmp);
        return Err("the new copy failed its check; the previous copies are kept".into());
    }
    sync_file(tmp).map_err(|e| e.to_string())?;
    let [one, two] = local_copies(index);
    let dir = index.parent().unwrap_or(Path::new("."));
    if one.is_file() {
        if free_bytes(dir).is_some_and(|f| f < LOW_DISK) {
            let _ = fs::remove_file(&two);
        } else {
            fs::rename(&one, &two).map_err(|e| e.to_string())?;
        }
    }
    fs::rename(tmp, &one).map_err(|e| e.to_string())?;
    sync_dir(dir);
    let bytes = fs::metadata(&one).map(|m| m.len()).unwrap_or(0);
    Ok((bytes, meta.and_then(|m| copy_to(&one, m).err())))
}

fn copy_to(from: &Path, meta: &Path) -> Result<(), String> {
    fs::create_dir_all(meta).map_err(|e| e.to_string())?;
    let to = meta.join(META_COPY);
    let tmp = tmp_of(&to);
    fs::copy(from, &tmp).map_err(|e| e.to_string())?;
    sync_file(&tmp).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &to).map_err(|e| e.to_string())?;
    sync_dir(meta);
    Ok(())
}

/// How long ago the newest local copy was made (None: there is none).
pub fn newest_age(index: &Path) -> Option<Duration> {
    let [one, _] = local_copies(index);
    fs::metadata(one).ok()?.modified().ok()?.elapsed().ok()
}

/// Removes damaged indexes kept aside beyond the newest [`KEEP_BROKEN`].
pub fn prune_broken(index: &Path) {
    let Some(dir) = index.parent() else { return };
    let Some(name) = index.file_name().map(|n| format!("{}.broken-", n.to_string_lossy())) else { return };
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut aside: Vec<(u64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let stamp = n.strip_prefix(&name)?.parse().ok()?;
            Some((stamp, e.path()))
        })
        .collect();
    aside.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, p) in aside.into_iter().skip(KEEP_BROKEN) {
        let _ = fs::remove_file(p);
    }
}

/// The note Photos shows after a repair. `age`: how old the copy was; `busy`: still re-reading.
pub fn note(age: Duration, busy: bool) -> String {
    let secs = age.as_secs();
    let ago = |n: u64, unit: &str| if n == 1 { format!("1 {unit} ago") } else { format!("{n} {unit}s ago") };
    let when = if secs < 2 * 3600 {
        ago((secs / 60).max(1), "minute")
    } else if secs < 48 * 3600 {
        ago(secs / 3600, "hour")
    } else {
        ago((secs + 43_200) / 86_400, "day")
    };
    let from = format!("the copy made {when}");
    let busy = if busy { ", catching up on recent pictures" } else { "" };
    format!("Repaired from {from}{busy}. Some choices made in Photos after that are lost")
}

#[cfg(test)]
#[path = "index_copy_tests.rs"]
mod tests;

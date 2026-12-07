//! Card 177 step C (part 1): is a newly appeared file the same one as a file that went missing
//! outside Starbase (Windows Explorer, a phone, Nextcloud)? Spec `card177-spec.md` D2, D3, D3a,
//! D6, D8.
//!
//! This module only DECIDES; it never writes. It is pure on purpose so card 26's watcher, the My
//! files walk, server-folder listings and Photos scans can all call the same matcher (spec D5,
//! D10, E5 "one implementation"). Reading a quick hash ([`quick_hash`]) is the only disk access,
//! and callers do it outside the store lock (D5: candidate list under the lock from stat data,
//! hashes outside it, adoption under the lock after re-checking both sides).
//!
//! Wiring (missing.json, adoption, history line, sidecar, 30-day purge) is step C part 2, which
//! needs card 26 step 1 (gone / unknown / unavailable answers) and card 148 step 0 (purge job).
//!
//! # Caller contract (step C part 2 must keep all of these; data review of PR #668)
//!
//! - **`appeared` (one rule, threat T3):** the server's clock when Starbase first saw this path in
//!   a listing, and ONLY if the folder it is in had been listed before without it (watcher, My
//!   files walk, or an earlier lazy listing). Everything in a folder listed for the first time
//!   gets `None`: there is no evidence of when it appeared, so it is never matched (a months-old
//!   file in a server folder opened for the first time is not new). Never the file's own birth
//!   time (a rename keeps it, so renames would be missed) or change time (chmod, xattr and DOS
//!   attribute writes bump it, so an old copy would look new). `same_pass` is set only when that
//!   same listing also saw the old path gone; it has no effect when `appeared` is `None`. The
//!   same holds for [`FolderSeen::appeared`]. Cost: a file moved into a never-listed folder stays
//!   missing until the user finds it (Find it, step E).
//! - **Unconfirmed twins (blocker B1).** Pass to [`match_all`] the fingerprint of every OTHER
//!   anchored item whose path is not confirmed present in this pass: one "gone" answer so far,
//!   unknown, unavailable, or in a folder never listed. "Not confirmed present" means the store's
//!   CURRENT answer for that path is gone, unknown or unavailable, or its folder has never been
//!   listed; the last known present state counts as present. It does NOT mean "not re-listed in
//!   this pass" (a watcher pass over one folder would make every other anchored item a twin and
//!   quietly empty the feature). A candidate that also passes against one
//!   of those is a tie: which of two identical files came back can't be known until the other one
//!   is settled. A twin is counted broadly (B1a): an equal size while its hash is unread or its
//!   time unknown counts, and a same real inode OR equal content counts (a different inode never
//!   rules a twin out). Folders the same way: pass every other anchored folder not confirmed
//!   present to [`match_all_folders`] as `unconfirmed`; a candidate that qualifies for one of them
//!   under rule (a), (b) or (c), owner and time ignored, is a tie (B1b).
//! - **No duplicate candidates.** Pass each path once; [`match_all`] and [`match_all_folders`]
//!   also ignore later copies of the same owner + path, so a doubled entry never makes a tie.
//! - **`real_inode` and `dev` from the live mount on every stat cycle.** `real_inode` comes from
//!   the mount's options read at that moment (CIFS can switch `serverino` off by itself at run
//!   time), never from config. `dev` is the raw `st_dev`, which a remount can change or give to
//!   another mount: re-stat stored fingerprints after a remount. This fails safe: a changed
//!   device makes the inode "can't tell" (content decides), and a reused device number can only
//!   say "same" with an equal inode AND an equal birth time.
//! - **Links and odd files.** [`Fingerprint::stat`] never follows a symlink and refuses anything
//!   but a regular file or folder; [`quick_hash`] refuses a final symlink, FIFO or device and reads
//!   at most 128 KiB. Walkers still check every folder they enter for links themselves.
//! - **Every candidate in one call.** [`match_all`] / [`match_all_folders`] must see every missing
//!   item and every candidate of the pass together, so the tie rules (same name, one candidate
//!   wanted by two missing items) can run. The D5 limit of 20 hashed candidates per pass is applied
//!   AFTER those rules: if the limit would cut the list, adopt nothing this pass (a later pass
//!   with all hashes read decides).
//! - **Re-check under the lock.** Just before adoption, under the store lock, check again that the
//!   candidate is still not `anchored`, still the owner's, and that both sides' stat data are
//!   unchanged (D5). If anything changed, adopt nothing.
//! - **Fingerprints from [`Fingerprint::stat`]** so the device and birth time are filled in; a
//!   record without them never lets the inode decide.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Bytes read from each end of a file for the quick hash (D2).
pub const QUICK_EDGE: u64 = 64 * 1024;
/// Files smaller than this are only ever matched by a real inode, never by content (D3a i).
pub const SMALL_FILE: u64 = 4 * 1024;
/// A new item counts only if it appeared this close to when the old path was first seen gone
/// (D3a ii), unless the same pass saw both.
pub const WINDOW_SECS: i64 = 10 * 60;
/// Share of child names two folders must have in common to be the same folder (D6 b, c).
pub const FOLDER_SHARE: f64 = 0.8;
/// A folder renamed in place needs at least this many children to be matched (D6 c); a folder
/// moved under the same name needs this many children in common, or one file whose id moved in
/// (D6 b, safe option pending James's decision).
pub const FOLDER_MIN_CHILDREN: usize = 3;

/// What is remembered about an anchored file (D2), kept in `.starsheets/fingerprints.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub size: u64,
    /// Modified time, whole seconds since 1970. `None` = unknown (a time before 1970 or not
    /// readable): it never counts as equal.
    #[serde(default)]
    pub mtime: Option<i64>,
    /// The file number the file system gave, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inode: Option<u64>,
    /// True only where inodes survive a rename (local disk, or a NAS mount with `serverino`).
    /// A client-made inode (CIFS without `serverino`) is never used to decide anything (D3.5).
    #[serde(default)]
    pub real_inode: bool,
    /// The device (`st_dev`) the inode number belongs to: inode numbers are compared only on the
    /// same device (each server folder is its own mount).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<u64>,
    /// Birth time (`statx` btime), nanoseconds since 1970. It survives a rename but not the reuse
    /// of a freed inode number, so the inode only decides when this is known on both sides and
    /// equal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub born: Option<i64>,
    /// [`quick_hash`] of the content, hex; `None` until the background job has read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quick: Option<String>,
}

impl Fingerprint {
    /// The stat-only part of a fingerprint (no content read). Never follows a symlink: a link,
    /// FIFO, socket or device is refused (`InvalidInput`), so it can never borrow its target's
    /// inode, device and birth time. `real_inode` must come from the live mount (contract).
    pub fn stat(path: &Path, real_inode: bool) -> io::Result<Fingerprint> {
        let md = fs::symlink_metadata(path)?;
        if !(md.file_type().is_file() || md.file_type().is_dir()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a regular file or folder"));
        }
        let mtime = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).and_then(|d| i64::try_from(d.as_secs()).ok());
        #[cfg(unix)]
        let (inode, dev) = {
            use std::os::unix::fs::MetadataExt;
            (Some(md.ino()), Some(md.dev()))
        };
        #[cfg(not(unix))]
        let (inode, dev) = (None, None);
        // `created()` is statx btime on Linux; an error means the file system does not keep it.
        let born = md.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).and_then(|d| i64::try_from(d.as_nanos()).ok());
        Ok(Fingerprint { size: md.len(), mtime, inode, real_inode, dev, born, quick: None })
    }

    /// Whether the routine (stat-only) cycle must read the content again: only when size or
    /// modified time changed, or it was never read (D2 cost control).
    pub fn needs_hash(&self, now: &Fingerprint) -> bool {
        self.quick.is_none() || self.size != now.size || self.mtime != now.mtime
    }

    /// What a real inode says: `Some(true)` = the same file, `Some(false)` = another file,
    /// `None` = it can't tell (then size, time and hash decide). Only inodes on the same known
    /// device count; equal numbers decide only with an equal known birth time, because a freed
    /// inode number is handed out again at once (ext4, ZFS).
    fn same_real_inode(&self, other: &Fingerprint) -> Option<bool> {
        if !(self.real_inode && other.real_inode) {
            return None;
        }
        let (Some(a), Some(b), Some(da), Some(db)) = (self.inode, other.inode, self.dev, other.dev) else {
            return None;
        };
        if da != db {
            return None;
        }
        if a != b {
            // A rename keeps the inode: another number on the same device is another file.
            return Some(false);
        }
        match (self.born, other.born) {
            (Some(x), Some(y)) => Some(x == y),
            // Birth time unknown: the number may have been reused, so it never decides alone.
            _ => None,
        }
    }
}

/// D2 quick hash: SHA-256 of the size, the first 64 KiB and the last 64 KiB; a file under
/// 128 KiB is hashed whole. Reads at most 128 KiB, even if the file grows meanwhile. Only a
/// regular file: a symlink as the last part of the path is not followed, and a FIFO is opened
/// without blocking and then refused, like a device. Never call it under the store lock.
pub fn quick_hash(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let mut f = opts.open(path)?;
    let md = f.metadata()?;
    if !md.file_type().is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a regular file"));
    }
    let size = md.len();
    let mut h = Sha256::new();
    h.update(size.to_le_bytes());
    let mut buf = Vec::new();
    if size < 2 * QUICK_EDGE {
        (&mut f).take(2 * QUICK_EDGE).read_to_end(&mut buf)?;
        h.update(&buf);
    } else {
        (&mut f).take(QUICK_EDGE).read_to_end(&mut buf)?;
        h.update(&buf);
        buf.clear();
        f.seek(SeekFrom::Start(size - QUICK_EDGE))?;
        f.take(QUICK_EDGE).read_to_end(&mut buf)?;
        h.update(&buf);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// An anchored file whose path is gone (D4), as kept in `.starsheets/missing.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Missing {
    pub id: String,
    pub owner: String,
    /// Path inside the owner's space where it was last seen.
    pub last_path: String,
    /// When the old path was first seen gone (seconds since 1970).
    pub gone_since: i64,
    pub fp: Fingerprint,
}

/// A newly appeared file that might be a missing one.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub owner: String,
    pub path: String,
    /// When Starbase first saw it in a folder listed before (seconds since 1970); `None` when
    /// that is not known. See the caller contract.
    pub appeared: Option<i64>,
    /// Seen by the same pass that saw the old path vanish.
    pub same_pass: bool,
    /// It already has its own share, star, versions or the like (D3a iii).
    pub anchored: bool,
    pub fp: Fingerprint,
}

/// The matcher's answer for one missing file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Index into the candidates: that file takes over the missing file's id.
    Same(usize),
    /// Can't be known: the file stays missing (D3.5, D7).
    NotFound(Why),
}

/// Why nothing was matched (kept for logs and tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No candidate passed every check.
    NoneSure,
    /// More than one passed and the same-name rule could not pick one (D3.4).
    Tie,
}

fn file_name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

/// D3a ii, for files and folders: within [`WINDOW_SECS`] of the vanish, either side. An unknown
/// appearance time never passes, not even in the same pass.
fn in_window(appeared: Option<i64>, gone_since: i64, same_pass: bool) -> bool {
    match appeared {
        None => false,
        Some(a) => same_pass || a.abs_diff(gone_since) <= WINDOW_SECS.unsigned_abs(),
    }
}

/// The fingerprint part of D3.3: do these two fingerprints say "the same file"?
fn same_file(old: &Fingerprint, new: &Fingerprint) -> bool {
    match old.same_real_inode(new) {
        // Same real inode: the same file, even if edited before the move (D3.3).
        Some(true) => return true,
        // A real-inode mount says it is another file.
        Some(false) => return false,
        None => {}
    }
    // D3a i: small files (empty ones too) never by content.
    if old.size < SMALL_FILE {
        return false;
    }
    old.size == new.size && old.mtime.is_some() && old.mtime == new.mtime && old.quick.is_some() && old.quick == new.quick
}

/// Could this candidate be the unconfirmed twin `twin` (B1a)? A twin only ever adds a tie, so it is
/// counted broadly: the same real inode, or equal content, or an equal size while a hash or a
/// modified time is still unknown on either side. A different inode on the same device does NOT
/// rule it out: a phone or Nextcloud can move a file as delete + create, which gives it a new
/// inode, while the missing file (on another device) can still match on content.
fn may_be_twin(twin: &Fingerprint, c: &Fingerprint) -> bool {
    if twin.same_real_inode(c) == Some(true) {
        return true;
    }
    if twin.size != c.size {
        return false;
    }
    match (twin.mtime, c.mtime, &twin.quick, &c.quick) {
        (Some(a), Some(b), Some(x), Some(y)) => a == b && x == y,
        // Hash not read yet or time unknown: can't rule it out.
        _ => true,
    }
}

/// Keeps the first of each owner + path (contract: no duplicate candidates). Returns the kept
/// indices into the caller's list.
fn first_of_each<'a>(keys: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<usize> {
    let mut seen = BTreeSet::new();
    keys.enumerate().filter(|(_, k)| seen.insert(*k)).map(|(i, _)| i).collect()
}

/// Maps verdicts over a de-duplicated list back to the caller's indices.
fn back_to(kept: &[usize], v: Vec<Verdict>) -> Vec<Verdict> {
    v.into_iter()
        .map(|v| match v {
            Verdict::Same(k) => Verdict::Same(kept[k]),
            v => v,
        })
        .collect()
}

/// Does this one candidate pass every check for this missing file (D3.3, D3a, D8)?
pub fn passes(m: &Missing, c: &Candidate) -> bool {
    // D8: never across owners; D3a iii: never merge into something with its own anchors.
    if c.owner != m.owner || c.anchored {
        return false;
    }
    // D3a ii: close in time to the vanish. Counted on both sides: Windows moves across shares
    // by copying first and deleting seconds later, so the copy can be seen before the vanish.
    if !in_window(c.appeared, m.gone_since, c.same_pass) {
        return false;
    }
    same_file(&m.fp, &c.fp)
}

/// D3 for one missing file, ignoring the other missing files. Private: callers use
/// [`match_all`], which also refuses a candidate wanted by two missing files.
fn match_one(m: &Missing, cands: &[Candidate]) -> Verdict {
    let ok: Vec<usize> = (0..cands.len()).filter(|&i| passes(m, &cands[i])).collect();
    match ok.as_slice() {
        [] => Verdict::NotFound(Why::NoneSure),
        [one] => Verdict::Same(*one),
        many => {
            // D3.4: the one with the same name wins; anything else is a tie.
            let name = file_name(&m.last_path);
            let same: Vec<usize> = many.iter().copied().filter(|&i| file_name(&cands[i].path) == name).collect();
            match same.as_slice() {
                [one] => Verdict::Same(*one),
                _ => Verdict::NotFound(Why::Tie),
            }
        }
    }
}

/// A candidate that qualifies for more than one missing item is a tie for all of them: which of
/// two identical shared files came back can't be known, and a wrong guess hands one person's
/// file to another.
fn refuse_shared_claims(verdicts: Vec<Verdict>, claims: &[usize]) -> Vec<Verdict> {
    verdicts
        .into_iter()
        .map(|v| match v {
            Verdict::Same(j) if claims[j] > 1 => Verdict::NotFound(Why::Tie),
            v => v,
        })
        .collect()
}

/// D3 over a whole pass: one verdict per missing file, in order. `unconfirmed` holds the
/// fingerprints of the other anchored items whose path is not confirmed present (contract, B1):
/// a candidate that is also one of those is a tie. Hashes must already be in the candidates'
/// fingerprints (read outside the lock, D5). See the caller contract at the top.
pub fn match_all(missing: &[Missing], unconfirmed: &[Fingerprint], cands: &[Candidate]) -> Vec<Verdict> {
    let kept = first_of_each(cands.iter().map(|c| (c.owner.as_str(), c.path.as_str())));
    let cands: Vec<Candidate> = kept.iter().map(|&i| cands[i].clone()).collect();
    let mut claims = vec![0usize; cands.len()];
    for (j, c) in cands.iter().enumerate() {
        claims[j] += missing.iter().filter(|m| passes(m, c)).count();
        // An unsettled twin counts as one more claim whatever its owner or time: it may be the
        // file that came back (B1a: counted broadly, see `may_be_twin`).
        claims[j] += usize::from(unconfirmed.iter().any(|u| may_be_twin(u, &c.fp)));
    }
    back_to(&kept, refuse_shared_claims(missing.iter().map(|m| match_one(m, &cands)).collect(), &claims))
}

/// A folder in the comparison of D6: where it is and the names of its children.
#[derive(Clone, Debug, Default)]
pub struct FolderSeen {
    pub owner: String,
    /// Path inside the owner's space.
    pub path: String,
    pub children: BTreeSet<String>,
    /// It already has its own share or star (D3a iii, for folders).
    pub anchored: bool,
    /// When the folder was first seen in a parent listed before (seconds since 1970); `None` when
    /// not known. See the caller contract.
    pub appeared: Option<i64>,
    /// Seen by the same pass that saw the missing folder vanish.
    pub same_pass: bool,
    /// D6 a: per missing folder id, the names (as they were in that missing folder) of its
    /// anchored files whose ids were adopted into this folder.
    pub adopted: BTreeMap<String, BTreeSet<String>>,
}

/// An anchored folder whose path is gone (D4).
#[derive(Clone, Debug)]
pub struct MissingFolder {
    pub id: String,
    /// Owner, last path and the child names last known.
    pub seen: FolderSeen,
    /// When the old path was first seen gone (seconds since 1970).
    pub gone_since: i64,
}

fn parent_of(path: &str) -> &str {
    path.trim_end_matches('/').rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

fn share_in_common(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let most = a.len().max(b.len());
    if most == 0 { 0.0 } else { a.intersection(b).count() as f64 / most as f64 }
}

/// D6 a: files adopted into `c` decide only when, counting those adopted ids and the child names
/// it has in common, most of the missing folder's known children are in it, and they are also
/// most of `c`'s children. One file moved into a big Archive folder never makes Archive the
/// missing folder (it would take the missing folder's sharing).
fn adopted_majority(old: &MissingFolder, c: &FolderSeen) -> bool {
    let Some(adopted) = c.adopted.get(&old.id).filter(|a| !a.is_empty()) else {
        return false;
    };
    let known = &old.seen.children;
    let here = known.iter().filter(|n| adopted.contains(*n) || c.children.contains(*n)).count();
    here * 2 > known.len() && here * 2 > c.children.len()
}

/// Which candidates qualify for this missing folder, by the strongest rule that finds any.
/// `twin` (B1b): `old` is an unconfirmed folder, not a confirmed-gone one. Owner and time are then
/// ignored and every candidate that qualifies under (a), (b) or (c) is returned, because each one
/// only adds a claim.
fn folder_qualifiers(old: &MissingFolder, cands: &[FolderSeen], twin: bool) -> Vec<usize> {
    let o = &old.seen;
    let fair = |c: &FolderSeen| twin || (c.owner == o.owner && !c.anchored && in_window(c.appeared, old.gone_since, c.same_pass));
    // (a) Strongest: most of its children came here, at least one by an adopted id.
    let a: Vec<usize> = (0..cands.len()).filter(|&i| fair(&cands[i]) && adopted_majority(old, &cands[i])).collect();
    if !a.is_empty() && !twin {
        return a;
    }
    let name = file_name(&o.path);
    let parent = parent_of(&o.path);
    (0..cands.len())
        .filter(|&i| {
            let c = &cands[i];
            // B1c: rule (a) has no name-share test, so an (a) match counts first.
            if a.contains(&i) {
                return true;
            }
            if !fair(c) || share_in_common(&o.children, &c.children) < FOLDER_SHARE {
                return false;
            }
            let (c_name, c_parent) = (file_name(&c.path), parent_of(&c.path));
            // (b) same name under another parent, with at least FOLDER_MIN_CHILDREN children in
            // common or one anchored file whose id moved in (never on one shared name alone);
            // (c) renamed in the same parent with enough children.
            let common = o.children.intersection(&c.children).count();
            let moved_in = c.adopted.get(&old.id).is_some_and(|a| !a.is_empty());
            (c_name == name && c_parent != parent && (common >= FOLDER_MIN_CHILDREN || moved_in))
                || (c_parent == parent && c_name != name && o.children.len() >= FOLDER_MIN_CHILDREN)
        })
        .collect()
}

/// D6 over a whole pass: one verdict per missing folder, in order. More than one qualifying
/// candidate, or a candidate that qualifies for two missing folders, means no match.
/// `unconfirmed` holds the other anchored folders whose path is not confirmed present (contract,
/// B1b): a candidate that qualifies for one of those under any rule, owner and time ignored, is a
/// tie.
pub fn match_all_folders(missing: &[MissingFolder], unconfirmed: &[MissingFolder], cands: &[FolderSeen]) -> Vec<Verdict> {
    let kept = first_of_each(cands.iter().map(|c| (c.owner.as_str(), c.path.as_str())));
    let cands: Vec<FolderSeen> = kept.iter().map(|&i| cands[i].clone()).collect();
    let cands = &cands[..];
    let mut claims = vec![0usize; cands.len()];
    for u in unconfirmed {
        for j in folder_qualifiers(u, cands, true) {
            claims[j] += 1;
        }
    }
    let verdicts = missing
        .iter()
        .map(|m| {
            let ok = folder_qualifiers(m, cands, false);
            for &j in &ok {
                claims[j] += 1;
            }
            match ok.as_slice() {
                [] => Verdict::NotFound(Why::NoneSure),
                [one] => Verdict::Same(*one),
                _ => Verdict::NotFound(Why::Tie),
            }
        })
        .collect();
    back_to(&kept, refuse_shared_claims(verdicts, &claims))
}

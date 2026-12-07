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
//! - **`appeared` is when the item really appeared**, not when Starbase first listed it. Server
//!   folders are listed lazily: a months-old file in a folder opened for the first time is not
//!   new. Where the real time is not known, pass the file's own birth or change time, never "now",
//!   and never set `same_pass` for it. The same holds for [`FolderSeen::appeared`].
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
/// A folder renamed in place needs at least this many children to be matched (D6 c).
pub const FOLDER_MIN_CHILDREN: usize = 3;

/// What is remembered about an anchored file (D2), kept in `.starsheets/fingerprints.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub size: u64,
    /// Modified time, whole seconds since 1970.
    pub mtime: i64,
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
    /// The stat-only part of a fingerprint (no content read).
    pub fn stat(path: &Path, real_inode: bool) -> io::Result<Fingerprint> {
        let md = fs::metadata(path)?;
        let mtime = md.modified()?.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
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
/// 128 KiB is hashed whole. Reads at most 128 KiB. Never call it under the store lock.
pub fn quick_hash(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = fs::File::open(path)?;
    let size = f.metadata()?.len();
    let mut h = Sha256::new();
    h.update(size.to_le_bytes());
    let mut buf = Vec::new();
    if size < 2 * QUICK_EDGE {
        f.read_to_end(&mut buf)?;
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
    /// When it was first seen (seconds since 1970).
    pub appeared: i64,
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

/// D3a ii, for files and folders: within [`WINDOW_SECS`] of the vanish, either side.
fn in_window(appeared: i64, gone_since: i64, same_pass: bool) -> bool {
    same_pass || (appeared - gone_since).abs() <= WINDOW_SECS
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
    let (old, new) = (&m.fp, &c.fp);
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
    old.size == new.size && old.mtime == new.mtime && old.quick.is_some() && old.quick == new.quick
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

/// D3 over a whole pass: one verdict per missing file, in order. Hashes must already be in the
/// candidates' fingerprints (read outside the lock, D5). See the caller contract at the top.
pub fn match_all(missing: &[Missing], cands: &[Candidate]) -> Vec<Verdict> {
    let mut claims = vec![0usize; cands.len()];
    for m in missing {
        for (j, c) in cands.iter().enumerate() {
            if passes(m, c) {
                claims[j] += 1;
            }
        }
    }
    refuse_shared_claims(missing.iter().map(|m| match_one(m, cands)).collect(), &claims)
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
    /// When the folder was first seen (seconds since 1970); see the caller contract.
    pub appeared: i64,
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
fn folder_qualifiers(old: &MissingFolder, cands: &[FolderSeen]) -> Vec<usize> {
    let o = &old.seen;
    let fair = |c: &FolderSeen| c.owner == o.owner && !c.anchored && in_window(c.appeared, old.gone_since, c.same_pass);
    // (a) Strongest: most of its children came here, at least one by an adopted id.
    let a: Vec<usize> = (0..cands.len()).filter(|&i| fair(&cands[i]) && adopted_majority(old, &cands[i])).collect();
    if !a.is_empty() {
        return a;
    }
    let name = file_name(&o.path);
    let parent = parent_of(&o.path);
    (0..cands.len())
        .filter(|&i| {
            let c = &cands[i];
            if !fair(c) || share_in_common(&o.children, &c.children) < FOLDER_SHARE {
                return false;
            }
            let (c_name, c_parent) = (file_name(&c.path), parent_of(&c.path));
            // (b) same name under another parent, (c) renamed in the same parent with enough children.
            (c_name == name && c_parent != parent) || (c_parent == parent && c_name != name && o.children.len() >= FOLDER_MIN_CHILDREN)
        })
        .collect()
}

/// D6 over a whole pass: one verdict per missing folder, in order. More than one qualifying
/// candidate, or a candidate that qualifies for two missing folders, means no match.
pub fn match_all_folders(missing: &[MissingFolder], cands: &[FolderSeen]) -> Vec<Verdict> {
    let mut claims = vec![0usize; cands.len()];
    let verdicts = missing
        .iter()
        .map(|m| {
            let ok = folder_qualifiers(m, cands);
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
    refuse_shared_claims(verdicts, &claims)
}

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
// Callers arrive in step C part 2 and card 26 step 3; until then only the tests use this.
#![allow(dead_code)]

use std::collections::BTreeSet;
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
        let inode = {
            use std::os::unix::fs::MetadataExt;
            Some(md.ino())
        };
        #[cfg(not(unix))]
        let inode = None;
        Ok(Fingerprint { size: md.len(), mtime, inode, real_inode, quick: None })
    }

    /// Whether the routine (stat-only) cycle must read the content again: only when size or
    /// modified time changed, or it was never read (D2 cost control).
    pub fn needs_hash(&self, now: &Fingerprint) -> bool {
        self.quick.is_none() || self.size != now.size || self.mtime != now.mtime
    }

    fn same_real_inode(&self, other: &Fingerprint) -> Option<bool> {
        match (self.real_inode && other.real_inode, self.inode, other.inode) {
            (true, Some(a), Some(b)) => Some(a == b),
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

/// Does this one candidate pass every check for this missing file (D3.3, D3a, D8)?
pub fn passes(m: &Missing, c: &Candidate) -> bool {
    // D8: never across owners; D3a iii: never merge into something with its own anchors.
    if c.owner != m.owner || c.anchored {
        return false;
    }
    // D3a ii: close in time to the vanish. Counted on both sides: Windows moves across shares
    // by copying first and deleting seconds later, so the copy can be seen before the vanish.
    if !c.same_pass && (c.appeared - m.gone_since).abs() > WINDOW_SECS {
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

/// D3: which candidate, if any, is the missing file. Hashes must already be in the candidates'
/// fingerprints (read outside the lock, at most 20 per pass, D5).
pub fn match_file(m: &Missing, cands: &[Candidate]) -> Verdict {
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

/// A folder in the comparison of D6: where it is and the names of its children.
#[derive(Clone, Debug)]
pub struct FolderSeen {
    pub owner: String,
    /// Path inside the owner's space.
    pub path: String,
    pub children: BTreeSet<String>,
    /// It already has its own share or star (D3a iii, for folders).
    pub anchored: bool,
    /// How many of the missing folder's anchored files were adopted into it (D6 a).
    pub adopted: usize,
}

fn parent_of(path: &str) -> &str {
    path.trim_end_matches('/').rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

fn share_in_common(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let most = a.len().max(b.len());
    if most == 0 { 0.0 } else { a.intersection(b).count() as f64 / most as f64 }
}

/// D6: which candidate folder, if any, is the missing anchored folder `old`.
pub fn match_folder(old: &FolderSeen, cands: &[FolderSeen]) -> Verdict {
    let fair = |c: &FolderSeen| c.owner == old.owner && !c.anchored;
    let pick = |ok: Vec<usize>| match ok.as_slice() {
        [] => None,
        [one] => Some(Verdict::Same(*one)),
        _ => Some(Verdict::NotFound(Why::Tie)),
    };
    // (a) Strongest: its anchored files were adopted into it. The most adopted wins; equal = tie.
    let best = cands.iter().filter(|c| fair(c)).map(|c| c.adopted).max().unwrap_or(0);
    if best > 0 {
        return pick((0..cands.len()).filter(|&i| fair(&cands[i]) && cands[i].adopted == best).collect()).unwrap();
    }
    let name = file_name(&old.path);
    let parent = parent_of(&old.path);
    let ok: Vec<usize> = (0..cands.len())
        .filter(|&i| {
            let c = &cands[i];
            if !fair(c) || share_in_common(&old.children, &c.children) < FOLDER_SHARE {
                return false;
            }
            let (c_name, c_parent) = (file_name(&c.path), parent_of(&c.path));
            // (b) same name under another parent, (c) renamed in the same parent with enough children.
            (c_name == name && c_parent != parent)
                || (c_parent == parent && c_name != name && old.children.len() >= FOLDER_MIN_CHILDREN)
        })
        .collect();
    pick(ok).unwrap_or(Verdict::NotFound(Why::NoneSure))
}

//! Decision lines (card 332 slice S1): the line, heads, and the file format. The index side
//! (decisions_ix) uses the line and heads since S3; the file part is wired in S5.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// One decision: a random id, the line ids it replaces (`prev`), and the new value (`null` = removed).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    pub k: String,
    #[serde(default)]
    pub prev: Vec<String>,
    pub at: u64,
    pub by: String,
    #[serde(default)]
    pub v: serde_json::Value,
}

/// The format this build reads and writes.
pub const FORMAT: u64 = 1;

pub fn new_id() -> String {
    format!("{:032x}", rand::random::<u128>())
}

/// Current line per key: a line no other line names in `prev`. Two heads: the larger `(at, id)` shows.
/// Heads listed in a `reset:faces` line's `clears` (any reset line, they add up) are dropped.
pub fn heads(lines: &[Line]) -> HashMap<String, Line> {
    let replaced: HashSet<&str> = lines.iter().flat_map(|l| l.prev.iter().map(String::as_str)).collect();
    let mut cleared: HashSet<String> = HashSet::new();
    for l in lines.iter().filter(|l| l.k == "reset:faces") {
        if let Some(a) = l.v.get("clears").and_then(|c| c.as_array()) {
            cleared.extend(a.iter().filter_map(|x| x.as_str().map(String::from)));
        }
    }
    let mut out: HashMap<String, Line> = HashMap::new();
    for l in lines.iter().filter(|l| !replaced.contains(l.id.as_str()) && !cleared.contains(&l.id)) {
        match out.get(&l.k) {
            Some(cur) if (cur.at, &cur.id) >= (l.at, &l.id) => {}
            _ => {
                out.insert(l.k.clone(), l.clone());
            }
        }
    }
    out
}

/// What the file held when read.
#[derive(Debug, PartialEq)]
pub enum Read {
    /// No file, or an empty one.
    Missing,
    /// A later format: not read, not written.
    Newer(u64),
    /// Lines in file order; `skipped` counts torn or unreadable lines.
    Lines { lines: Vec<Line>, skipped: usize },
}

/// Reads the file. A line that does not parse (a torn tail) is skipped; a first line that is not
/// `{"format": N}` with N >= 1 is an error and nothing is changed.
pub fn read(path: &Path) -> io::Result<Read> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Read::Missing),
        Err(e) => return Err(e),
    };
    parse(&bytes)
}

/// [`read`] on bytes already in memory (the data move checks its file text before writing it).
pub fn parse(bytes: &[u8]) -> io::Result<Read> {
    let mut rows = bytes.split(|b| *b == b'\n').map(<[u8]>::trim_ascii).filter(|r| !r.is_empty());
    let Some(first) = rows.next() else { return Ok(Read::Missing) };
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "decision file: first line is not a format header");
    let f =
        row_text(first).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.get("format")?.as_u64()).filter(|f| *f >= 1);
    match f {
        None => return Err(bad()),
        Some(f) if f > FORMAT => return Ok(Read::Newer(f)),
        _ => {}
    }
    let (mut lines, mut skipped) = (Vec::new(), 0);
    for r in rows {
        // Invalid UTF-8 is skipped like a torn line, never decoded with replacement characters.
        match row_text(r).and_then(|t| serde_json::from_str::<Line>(&t).ok()) {
            Some(l) => lines.push(l),
            None => skipped += 1,
        }
    }
    Ok(Read::Lines { lines, skipped })
}

/// One row as text; `None` when it is not valid UTF-8.
fn row_text(r: &[u8]) -> Option<std::borrow::Cow<'_, str>> {
    std::str::from_utf8(r).ok().map(std::borrow::Cow::Borrowed)
}

/// What the file looked like (size, modified time, inode): a cheap "did someone else change it" check.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stamp {
    len: u64,
    mtime: Option<SystemTime>,
    ino: u64,
}

fn stamp(path: &Path) -> io::Result<Option<Stamp>> {
    match std::fs::metadata(path) {
        Ok(m) => {
            #[cfg(unix)]
            let ino = std::os::unix::fs::MetadataExt::ino(&m);
            #[cfg(not(unix))]
            let ino = 0;
            Ok(Some(Stamp { len: m.len(), mtime: m.modified().ok(), ino }))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// An open file plus the ids it holds.
pub struct Decisions {
    path: PathBuf,
    ids: HashSet<String>,
    /// The file has its `{"format": N}` first line (a missing or blank-only file has not).
    header: bool,
    /// The file as it was when `ids` was built (or after this writer's own last append).
    seen: Option<Stamp>,
}

pub enum Opened {
    Ready(Decisions, Vec<Line>),
    Newer(u64),
}

impl Decisions {
    pub fn open(path: &Path) -> io::Result<Opened> {
        // Stamped before reading: a change made while reading shows as a change next time.
        let seen = stamp(path)?;
        Ok(match read(path)? {
            Read::Newer(f) => Opened::Newer(f),
            Read::Missing => Opened::Ready(Self { path: path.into(), ids: HashSet::new(), header: false, seen }, Vec::new()),
            Read::Lines { lines, .. } => {
                let ids = lines.iter().map(|l| l.id.clone()).collect();
                Opened::Ready(Self { path: path.into(), ids, header: true, seen }, lines)
            }
        })
    }

    /// Whether the file changed (size, modified time or inode) since the id set was built or this
    /// writer last appended: someone restored it or another writer appended. A writer checks
    /// this before [`Self::append`] and re-reads ([`Self::reload_if_changed`]) when it did.
    pub fn changed(&self) -> io::Result<bool> {
        Ok(stamp(&self.path)? != self.seen)
    }

    /// Re-reads the file when [`Self::changed`]: `Some(lines)` then (the id set is rebuilt), `None`
    /// when unchanged. A file now in a later format is an `Unsupported` error (write nothing).
    pub fn reload_if_changed(&mut self) -> io::Result<Option<Vec<Line>>> {
        if !self.changed()? {
            return Ok(None);
        }
        match Self::open(&self.path)? {
            Opened::Ready(d, lines) => {
                *self = d;
                Ok(Some(lines))
            }
            Opened::Newer(f) => Err(io::Error::new(io::ErrorKind::Unsupported, format!("decision file: format {f} is newer"))),
        }
    }

    /// The file had its `{"format": N}` first line when read (or got it from this writer).
    pub fn has_header(&self) -> bool {
        self.header
    }

    #[cfg(test)]
    pub fn has(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Appends the lines whose id the file does not hold yet, each starting with `\n`, then `sync_all`.
    /// Returns how many were written. The ids join the set only after the sync worked.
    pub fn append(&mut self, lines: &[Line]) -> io::Result<usize> {
        use std::io::Write;
        let mut seen = HashSet::new();
        let fresh: Vec<&Line> = lines.iter().filter(|l| !self.ids.contains(&l.id) && seen.insert(l.id.clone())).collect();
        if fresh.is_empty() {
            return Ok(0);
        }
        // A file read with its header is never made again here: gone since = an error (the sync
        // thread then runs the gated move, never a bare create).
        let mut f = std::fs::OpenOptions::new().append(true).create(!self.header).open(&self.path)?;
        let before = f.metadata()?.len();
        let mut buf = String::new();
        // A missing, empty or blank-only file gets its header first (else the next read refuses it).
        if !self.header {
            buf.push_str(&format!("{{\"format\":{FORMAT}}}"));
        }
        for l in &fresh {
            buf.push('\n');
            buf.push_str(&serde_json::to_string(l).map_err(io::Error::other)?);
        }
        f.write_all(buf.as_bytes())?;
        f.sync_all()?;
        // The file must have grown by exactly what was written (else someone else wrote or the
        // NAS lost bytes): an error, the ids stay out of the set and are sent again.
        let after = f.metadata()?.len();
        if after != before + buf.len() as u64 {
            return Err(io::Error::other(format!("the file grew by {} bytes, {} written", after.saturating_sub(before), buf.len())));
        }
        self.header = true;
        self.ids.extend(fresh.iter().map(|l| l.id.clone()));
        self.seen = stamp(&self.path)?;
        Ok(fresh.len())
    }
}

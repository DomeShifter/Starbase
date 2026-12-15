//! Decision lines (card 332 slice S1): the file format only. Nothing calls this yet.
#![cfg_attr(not(test), expect(dead_code, reason = "card 332: wired in S3 (writers) and S5 (sync); remove this line then"))]
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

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
    let text = String::from_utf8_lossy(&bytes);
    let mut rows = text.split('\n').map(str::trim).filter(|r| !r.is_empty());
    let Some(first) = rows.next() else { return Ok(Read::Missing) };
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "decision file: first line is not a format header");
    let f = serde_json::from_str::<serde_json::Value>(first).ok().and_then(|v| v.get("format")?.as_u64()).filter(|f| *f >= 1);
    match f {
        None => return Err(bad()),
        Some(f) if f > FORMAT => return Ok(Read::Newer(f)),
        _ => {}
    }
    let (mut lines, mut skipped) = (Vec::new(), 0);
    for r in rows {
        match serde_json::from_str::<Line>(r) {
            Ok(l) => lines.push(l),
            Err(_) => skipped += 1,
        }
    }
    Ok(Read::Lines { lines, skipped })
}

/// An open file plus the ids it holds.
pub struct Decisions {
    path: PathBuf,
    ids: HashSet<String>,
}

pub enum Opened {
    Ready(Decisions, Vec<Line>),
    Newer(u64),
}

impl Decisions {
    pub fn open(path: &Path) -> io::Result<Opened> {
        Ok(match read(path)? {
            Read::Newer(f) => Opened::Newer(f),
            Read::Missing => Opened::Ready(Self { path: path.into(), ids: HashSet::new() }, Vec::new()),
            Read::Lines { lines, .. } => {
                let ids = lines.iter().map(|l| l.id.clone()).collect();
                Opened::Ready(Self { path: path.into(), ids }, lines)
            }
        })
    }

    pub fn has(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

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
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(&self.path)?;
        let mut buf = String::new();
        if f.metadata()?.len() == 0 {
            buf.push_str(&format!("{{\"format\":{FORMAT}}}"));
        }
        for l in &fresh {
            buf.push('\n');
            buf.push_str(&serde_json::to_string(l).map_err(io::Error::other)?);
        }
        f.write_all(buf.as_bytes())?;
        f.sync_all()?;
        self.ids.extend(fresh.iter().map(|l| l.id.clone()));
        Ok(fresh.len())
    }
}

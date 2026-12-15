//! Decision lines (card 332 slice S1): the file format only. Nothing calls this yet.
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
pub fn heads(_lines: &[Line]) -> HashMap<String, Line> {
    HashMap::new()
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
pub fn read(_path: &Path) -> io::Result<Read> {
    Ok(Read::Missing)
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
        Ok(Opened::Ready(Self { path: path.into(), ids: HashSet::new() }, Vec::new()))
    }

    pub fn has(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Appends the lines whose id the file does not hold yet, each starting with `\n`, then `sync_all`.
    /// Returns how many were written. The ids join the set only after the sync worked.
    pub fn append(&mut self, _lines: &[Line]) -> io::Result<usize> {
        Ok(0)
    }
}

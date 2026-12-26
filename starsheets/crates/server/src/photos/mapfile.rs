//! Reads the detailed world map (card 45): one file in the PMTiles v3 format, cut by
//! `starsheets/scripts/worldmap-tiles.py` and described in `starsheets/map/maps.json`, which is
//! built into the server. A file is used only when its size and checksum are the ones listed there.
//!
//! The reader still trusts nothing it reads: a disk can go bad after the check. Every length and
//! place is compared with the file's own size and with a fixed limit before memory is asked for,
//! so a damaged file costs one refused piece, never the server.

use std::fs::File;
use std::io::Read;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What the map files this program can draw are marked with (`format` in maps.json).
pub const FORMAT: u32 = 1;
const HEADER: usize = 127;
/// An index as stored, and unpacked. The spec keeps the first one under 16 KB; ours have 2,048 rows.
const MAX_INDEX: u64 = 256 << 10;
const MAX_INDEX_OPEN: usize = 1 << 20;
/// A piece as stored, and unpacked. The largest of level 6 is 89 KB, unpacked 124 KB.
const MAX_PIECE: u64 = 4 << 20;
const MAX_PIECE_OPEN: usize = 8 << 20;
/// The deepest level a file may claim.
const MAX_LEVEL: u8 = 14;
/// Second-level indexes kept in memory (about 50 KB each).
const LEAVES_KEPT: usize = 32;

/// Why a map file, or one piece of it, can't be used. Never says which piece.
pub type Bad = &'static str;

/// One published map, as listed in maps.json. Every published version stays listed.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Known {
    pub file: String,
    pub format: u32,
    pub level: u8,
    pub name: String,
    pub current: bool,
    pub bytes: u64,
    pub sha256: String,
    /// The release of this project that holds the file.
    pub release: String,
    /// The checksums of the file's parts, each `part_bytes` long (the last one shorter).
    pub part_bytes: u64,
    pub parts: Vec<String>,
}

#[derive(serde::Deserialize)]
struct Listed {
    maps: Vec<Known>,
}

/// The maps this program knows.
pub fn known() -> Vec<Known> {
    serde_json::from_str::<Listed>(include_str!("../../../../map/maps.json")).map(|l| l.maps).unwrap_or_default()
}

/// Where the image keeps its map; `STARBASE_MAP_DIR` names another folder.
pub fn folder() -> PathBuf {
    std::env::var_os("STARBASE_MAP_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/usr/share/starbase/map"))
}

/// One row of an index: `run` pieces from number `first` share the bytes at `off`; run 0 = another index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    first: u64,
    off: u64,
    len: u64,
    run: u64,
}

type Leaf = (u64, u64, Arc<Vec<Entry>>);

pub struct MapFile {
    file: File,
    pub level: u8,
    /// The first eight characters of the file's checksum.
    pub version: String,
    pub name: String,
    root: Vec<Entry>,
    /// Second-level indexes read lately: (place, last use, rows).
    leaves: Mutex<Vec<Leaf>>,
    leaf_at: u64,
    leaf_len: u64,
    data_at: u64,
    data_len: u64,
}

impl std::fmt::Debug for MapFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "map {} (level {})", self.version, self.level)
    }
}

/// Reads one number of up to 64 bits; None at the end of the bytes or when it is longer.
pub fn varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let c = *b.get(*at)?;
        *at += 1;
        v |= u64::from(c & 0x7F) << shift;
        if c & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Unpacks gzip, giving up as soon as more than `most` bytes come out.
fn gunzip(b: &[u8], most: usize) -> Result<Vec<u8>, Bad> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(b).take(most as u64 + 1).read_to_end(&mut out).map_err(|_| "it doesn't unpack")?;
    if out.len() > most {
        return Err("it unpacks to too much");
    }
    Ok(out)
}

/// An unpacked index. `data` and `leaf` are the lengths of the parts its rows may point into;
/// `leaf` None = this one may not point to further indexes (so an index can't lead in a circle).
fn index(b: &[u8], data: u64, leaf: Option<u64>) -> Result<Vec<Entry>, Bad> {
    const CUT: Bad = "an index is cut off";
    let at = &mut 0usize;
    let n = varint(b, at).ok_or(CUT)?;
    // Four numbers a row, a byte each at least: a made-up count can't ask for memory.
    if n > (b.len() / 4) as u64 {
        return Err("an index lists more than it holds");
    }
    let mut out: Vec<Entry> = Vec::with_capacity(n as usize);
    let mut last = 0u64;
    for i in 0..n {
        let step = varint(b, at).ok_or(CUT)?;
        if i > 0 && step == 0 {
            return Err("an index is out of order");
        }
        last = last.checked_add(step).ok_or("an index is out of order")?;
        out.push(Entry { first: last, off: 0, len: 0, run: 0 });
    }
    for e in &mut out {
        e.run = varint(b, at).ok_or(CUT)?;
    }
    for e in &mut out {
        e.len = varint(b, at).ok_or(CUT)?;
    }
    let mut next = None;
    for e in &mut out {
        let v = varint(b, at).ok_or(CUT)?;
        e.off = match (v, next) {
            (0, Some(n)) => n,
            (0, None) => return Err("an index has no first place"),
            (v, _) => v - 1,
        };
        let (room, most) = match (e.run, leaf) {
            (0, None) => return Err("an index leads to another one again"),
            (0, Some(l)) => (l, MAX_INDEX),
            _ => (data, MAX_PIECE),
        };
        let end = e.off.checked_add(e.len).filter(|end| *end <= room).ok_or("an index points outside the file")?;
        if e.len == 0 || e.len > most {
            return Err("an index names a piece of an impossible size");
        }
        next = Some(end);
    }
    Ok(out)
}

/// The number of a piece: levels one after another, each along a Hilbert curve.
pub fn number(z: u8, x: u32, y: u32) -> u64 {
    let before = ((1u64 << (2 * u32::from(z))) - 1) / 3;
    let (mut x, mut y, mut d) = (u64::from(x), u64::from(y), 0u64);
    for bit in (0..z).rev() {
        let s = 1u64 << bit;
        let (rx, ry) = (u64::from(x & s != 0), u64::from(y & s != 0));
        d += s * s * ((3 * rx) ^ ry);
        x &= s - 1;
        y &= s - 1;
        if ry == 0 {
            if rx == 1 {
                (x, y) = (s - 1 - x, s - 1 - y);
            }
            (x, y) = (y, x);
        }
    }
    before + d
}

/// The size and SHA-256 of an open file.
fn checksum(f: &File, len: u64) -> Result<String, Bad> {
    checksum_while(f, len, || true)
}

/// [`checksum`], given up as soon as `go_on` says no.
pub(super) fn checksum_while(f: &File, len: u64, go_on: impl Fn() -> bool) -> Result<String, Bad> {
    use sha2::Digest;
    let (mut h, mut buf, mut at) = (sha2::Sha256::new(), vec![0u8; 1 << 20], 0u64);
    while at < len {
        if !go_on() {
            return Err("it was stopped");
        }
        let n = f.read_at(&mut buf, at).map_err(|_| "it can't be read")?;
        if n == 0 {
            return Err("it is cut off");
        }
        h.update(&buf[..n]);
        at += n as u64;
    }
    Ok(hex(&h.finalize()))
}

pub(super) fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

impl MapFile {
    /// Opens a file only when it is exactly the published one.
    pub fn open(path: &Path, k: &Known) -> Result<MapFile, Bad> {
        let file = File::open(path).map_err(|_| "it can't be opened")?;
        let m = file.metadata().map_err(|_| "it can't be read")?;
        if !m.is_file() || m.len() != k.bytes {
            return Err("it has the wrong size");
        }
        if checksum(&file, m.len())? != k.sha256 {
            return Err("its checksum is wrong");
        }
        Self::listed(file, k)
    }

    /// Opens a larger map that `mapget.rs` checked as a whole before it got its name. Reading
    /// 1.3 GB again at every start would only find a disk that went bad since, and that shows by
    /// itself: every piece and every index carries a checksum of its own (gzip). A link is not followed.
    pub fn open_installed(path: &Path, k: &Known) -> Result<MapFile, Bad> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .map_err(|_| "it can't be opened")?;
        let m = file.metadata().map_err(|_| "it can't be read")?;
        if !m.is_file() || m.len() != k.bytes {
            return Err("it has the wrong size");
        }
        Self::listed(file, k)
    }

    fn listed(file: File, k: &Known) -> Result<MapFile, Bad> {
        let f = Self::read(file, k)?;
        if f.level != k.level {
            return Err("it has another level than listed");
        }
        Ok(f)
    }

    /// Reads the head and the first index of an open file.
    pub(super) fn read(file: File, k: &Known) -> Result<MapFile, Bad> {
        let size = file.metadata().map_err(|_| "it can't be read")?.len();
        let mut h = [0u8; HEADER];
        file.read_exact_at(&mut h, 0).map_err(|_| "it is cut off")?;
        if &h[..8] != b"PMTiles\x03" {
            return Err("it isn't a map file");
        }
        let num = |i: usize| u64::from_le_bytes(std::array::from_fn(|k| h[8 + 8 * i + k]));
        // Packed with gzip both, vector pieces, and a level we can count with.
        if (h[97], h[98], h[99]) != (2, 2, 1) || h[101] > MAX_LEVEL {
            return Err("it is a kind of map file we don't read");
        }
        let part = |at: u64, len: u64| at.checked_add(len).is_some_and(|end| end <= size);
        let (root_at, root_len, leaf_at, leaf_len, data_at, data_len) = (num(0), num(1), num(4), num(5), num(6), num(7));
        if !part(root_at, root_len) || !part(leaf_at, leaf_len) || !part(data_at, data_len) || root_len > MAX_INDEX {
            return Err("it is cut off");
        }
        let mut b = vec![0u8; root_len as usize];
        file.read_exact_at(&mut b, root_at).map_err(|_| "it is cut off")?;
        let root = index(&gunzip(&b, MAX_INDEX_OPEN)?, data_len, Some(leaf_len))?;
        let version = k.sha256.chars().take(8).collect();
        let name = k.name.clone();
        Ok(MapFile { file, level: h[101], version, name, root, leaves: Mutex::default(), leaf_at, leaf_len, data_at, data_len })
    }

    /// The row that holds piece `id`, if any.
    fn row(rows: &[Entry], id: u64) -> Option<Entry> {
        let i = rows.partition_point(|e| e.first <= id).checked_sub(1)?;
        let e = rows[i];
        (e.run == 0 || id - e.first < e.run).then_some(e)
    }

    fn leaf(&self, e: Entry) -> Result<Arc<Vec<Entry>>, Bad> {
        {
            let mut l = self.leaves.lock().unwrap_or_else(|e| e.into_inner());
            let now = l.iter().map(|x| x.1).max().unwrap_or(0) + 1;
            if let Some(x) = l.iter_mut().find(|x| x.0 == e.off) {
                x.1 = now;
                return Ok(x.2.clone());
            }
        }
        // `index` checked the place and the size of every row it returned.
        debug_assert!(e.off + e.len <= self.leaf_len);
        let mut b = vec![0u8; e.len as usize];
        self.file.read_exact_at(&mut b, self.leaf_at + e.off).map_err(|_| "it is cut off")?;
        let rows = Arc::new(index(&gunzip(&b, MAX_INDEX_OPEN)?, self.data_len, None)?);
        let mut l = self.leaves.lock().unwrap_or_else(|e| e.into_inner());
        if l.len() >= LEAVES_KEPT
            && let Some(i) = (0..l.len()).min_by_key(|i| l[*i].1)
        {
            l.swap_remove(i);
        }
        let now = l.iter().map(|x| x.1).max().unwrap_or(0) + 1;
        l.push((e.off, now, rows.clone()));
        Ok(rows)
    }

    /// One piece, unpacked. `Ok(None)`: the map has nothing there (open sea); an error: it is damaged.
    pub fn piece(&self, z: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>, Bad> {
        if z > self.level || x >> z != 0 || y >> z != 0 {
            return Err("there is no such piece");
        }
        let id = number(z, x, y);
        let mut e = Self::row(&self.root, id);
        if let Some(l) = e.filter(|e| e.run == 0) {
            e = Self::row(&self.leaf(l)?, id);
        }
        let Some(e) = e else { return Ok(None) };
        let mut b = vec![0u8; e.len as usize];
        self.file.read_exact_at(&mut b, self.data_at + e.off).map_err(|_| "it is cut off")?;
        gunzip(&b, MAX_PIECE_OPEN).map(Some)
    }
}

/// The best map in `dir`: the most detailed one this program can draw, the current version first.
/// Why a listed file that is there can't be used is said once, at the start.
pub fn best(dir: &Path, known: &[Known]) -> Option<MapFile> {
    let mut fit: Vec<&Known> = known.iter().filter(|k| k.format == FORMAT).collect();
    fit.sort_by_key(|k| std::cmp::Reverse((k.level, k.current)));
    for k in fit {
        let path = dir.join(&k.file);
        if !path.exists() {
            continue;
        }
        match MapFile::open(&path, k) {
            Ok(f) => return Some(f),
            Err(why) => eprintln!("the world map {} can't be used, {why}", k.file),
        }
    }
    eprintln!("no detailed world map in {}: Photos shows the built-in outline", dir.display());
    None
}

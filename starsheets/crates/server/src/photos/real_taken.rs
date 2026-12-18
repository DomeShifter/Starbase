//! Card 368 S4a-4: is the date the photos index holds for a picture a real taken date, or
//! only the date the file was last SAVED?
//!
//! The index reads a picture's date with `decode::exif_meta`: DateTimeOriginal, else
//! DateTimeDigitized, else DateTime (the saved date), so Photos can sort a picture that records
//! nothing better. Keep never copies a saved date as a date taken (card 260; card 368 spec E2):
//! it reads the disk with `decode::exif_meta_real`. The Look-alikes page reads the index, so
//! for the pictures of its groups it asks here, and here the picture is read with the SAME
//! `exif_meta_real` Keep uses. A saved date is then no date on the page, as it is in Keep.
//!
//! The answer is kept per file under its size and time as the index holds them, so working the
//! page out again reads only files that changed. It holds two dates per file and nothing of
//! any person; it is asked only about files the asking person may view (the page's own rows).
//! Keep never reads it: Keep reads the disk and refuses what differs from the page.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use super::decode;
use super::index::Row;
use crate::store::Store;

/// What one file's own bytes record: its real taken date (`exif_meta_real`, Keep's reader) and
/// the date the index reader takes from it (`exif_meta`: the same, or the saved date).
#[derive(Clone, Debug, Default, PartialEq)]
struct Own {
    real: Option<String>,
    any: Option<String>,
}

/// A JPEG's details stand before its picture data, so this much of the file is read first.
const HEAD: u64 = 256 << 10;
/// Past this many files everything kept is dropped (and read again when asked).
const MAX_FILES: usize = 400_000;

type Key = (PathBuf, String);
/// A file's size and time as the index held them when it was read, and what was read.
type Entry = (u64, i64, Own);
static KEPT: LazyLock<Mutex<HashMap<Key, Entry>>> = LazyLock::new(Default::default);

#[cfg(test)]
static READS: Mutex<Vec<Key>> = Mutex::new(Vec::new());

/// Tests only: how often the picture at `path` of the library at `root` was read for its date.
#[cfg(test)]
pub(super) fn reads(root: &std::path::Path, path: &str) -> usize {
    READS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|r| r.0 == root && r.1 == path).count()
}

#[cfg(test)]
static BYTES: Mutex<Vec<(Key, u64)>> = Mutex::new(Vec::new());

/// Tests only: how many bytes of the picture at `path` were read for its date, all reads added.
#[cfg(test)]
pub(super) fn bytes_read(root: &std::path::Path, path: &str) -> u64 {
    BYTES.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|r| r.0.0 == root && r.0.1 == path).map(|r| r.1).sum()
}

#[cfg(test)]
fn count_bytes(st: &Store, path: &str, n: usize) {
    BYTES.lock().unwrap_or_else(|e| e.into_inner()).push(((st.root.clone(), path.to_string()), n as u64));
}

/// `head` holds a whole JPEG header: every part up to where the picture data starts. Then what
/// the details reader finds in `head` is what it finds in the whole file.
fn whole_jpeg_header(head: &[u8]) -> bool {
    if !head.starts_with(&[0xFF, 0xD8]) {
        return false;
    }
    let mut i = 2;
    while i + 4 <= head.len() {
        if head[i] != 0xFF {
            return false;
        }
        match head[i + 1] {
            0xFF => i += 1,
            0xDA => return true,
            0x00 | 0x01 | 0xD0..=0xD9 => return false,
            _ => i += 2 + usize::from(u16::from_be_bytes([head[i + 2], head[i + 3]])),
        }
    }
    false
}

/// What the first `HEAD` bytes tell is all the file tells: a whole JPEG header, a file no
/// longer than that, or (any other picture: RAW, TIFF, PNG, HEIC) a real taken date found there.
/// A real date found in part of a file is in the whole file too; NOT finding one in part of it
/// proves nothing, so then the file is read on (card 368 S4a-5: a 25 MB RAW whose details
/// stand at its start is no longer read whole).
fn first_part_tells(head: &[u8], len: u64, own: &Own) -> bool {
    whole_jpeg_header(head) || len <= HEAD || own.real.is_some()
}

fn own_of(buf: &[u8]) -> Own {
    Own { real: decode::exif_meta_real(buf).taken, any: decode::exif_meta(buf).taken }
}

/// A file's size and modified time, in the index's units.
type Stat = (u64, i64);

/// The open file's size and time.
fn stat(f: &std::fs::File) -> Option<Stat> {
    let m = f.metadata().ok()?;
    Some((m.len(), super::mtime_ns(&m)))
}

/// Reads the file: what it records, and its size and time before and after the read (both
/// must be the row's for the answer to be kept). None: it could not be opened or read (not
/// known, never "no date").
fn read(st: &Store, path: &str) -> Option<(Own, Stat, Stat)> {
    #[cfg(test)]
    READS.lock().unwrap_or_else(|e| e.into_inner()).push((st.root.clone(), path.to_string()));
    let mut f = st.open_safe(path)?;
    let before = stat(&f)?;
    let mut buf = Vec::new();
    (&mut f).take(HEAD).read_to_end(&mut buf).ok()?;
    #[cfg(test)]
    count_bytes(st, path, buf.len());
    let mut own = own_of(&buf);
    if !first_part_tells(&buf, before.0, &own) {
        // Read on as Keep reads it (`keep_merge::exif_of`).
        f.seek(SeekFrom::Start(0)).ok()?;
        buf.clear();
        (&mut f).take(super::keep_merge::MAX_READ).read_to_end(&mut buf).ok()?;
        #[cfg(test)]
        count_bytes(st, path, buf.len());
        own = own_of(&buf);
    }
    Some((own, before, stat(&f)?))
}

fn own(st: &Store, r: &Row) -> Option<Own> {
    let key = (st.root.clone(), r.path.clone());
    let row = (r.size, r.mtime_ns);
    if let Some((size, time, own)) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
        && (*size, *time) == row
    {
        return Some(own.clone());
    }
    // Read outside the lock. A file that can't be read is never kept: it is asked again.
    let (own, before, after) = read(st, &r.path)?;
    // The file read is the one the row describes (card 368 S4a-5): else the answer is the disk's
    // now, but it is not kept under the row's size and time, which may describe the file again
    // later (a restore that keeps its time) while the answer would not.
    if before == row && after == row {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if kept.len() >= MAX_FILES {
            kept.clear();
        }
        kept.insert(key, (r.size, r.mtime_ns, own.clone()));
    }
    Some(own)
}

/// The index's date of `r` is only the date its file was last saved: the file records no real
/// taken date, its saved date is the date the index holds, and no date was typed for it. A
/// date in the picture's details file (typed, or filled by an earlier Keep) wins in the index
/// and is the copy's date whatever its value, also the same as the saved date (card 368
/// S4a-5). A row without a date is not read. None: the file or its details file can't be read,
/// so it is not known.
pub(super) fn saved_only(st: &Store, r: &Row) -> Option<bool> {
    let Some(date) = r.meta.taken.as_deref() else { return Some(false) };
    let own = own(st, r)?;
    if own.real.is_some() || own.any.as_deref() != Some(date) {
        return Some(false);
    }
    let side = super::edits::details_file(st, &r.path).side?;
    Some(!side.is_some_and(|d| super::sidecar_meta::read(&d.bytes).taken.is_some()))
}

/// `saved_only` of every row, read off the async threads (a picture may be read up to 32 MB).
/// A row whose answer is missing (the read failed as a whole) is not known: None.
pub(super) async fn saved_only_all(app: &crate::Shared, rows: Vec<Row>) -> HashMap<String, Option<bool>> {
    let a = app.clone();
    super::routes::off(move || rows.iter().map(|r| (r.path.clone(), saved_only(&a.store, r))).collect()).await.unwrap_or_default()
}

/// The answer for `path` in `all` (`saved_only_all`): missing is not known.
pub(super) fn of(all: &HashMap<String, Option<bool>>, path: &str) -> Option<bool> {
    all.get(path).copied().flatten()
}

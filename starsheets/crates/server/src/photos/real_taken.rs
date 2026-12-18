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

/// Reads the file. None: it could not be opened or read (not known, never "no date").
fn read(st: &Store, path: &str) -> Option<Own> {
    #[cfg(test)]
    READS.lock().unwrap_or_else(|e| e.into_inner()).push((st.root.clone(), path.to_string()));
    let mut f = st.open_safe(path)?;
    let mut buf = Vec::new();
    (&mut f).take(HEAD).read_to_end(&mut buf).ok()?;
    #[cfg(test)]
    count_bytes(st, path, buf.len());
    if !whole_jpeg_header(&buf) {
        // Anything else is read as Keep reads it (`keep_merge::exif_of`).
        f.seek(SeekFrom::Start(0)).ok()?;
        buf.clear();
        (&mut f).take(super::keep_merge::MAX_READ).read_to_end(&mut buf).ok()?;
        #[cfg(test)]
        count_bytes(st, path, buf.len());
    }
    Some(Own { real: decode::exif_meta_real(&buf).taken, any: decode::exif_meta(&buf).taken })
}

fn own(st: &Store, r: &Row) -> Option<Own> {
    let key = (st.root.clone(), r.path.clone());
    if let Some((size, time, own)) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
        && (*size, *time) == (r.size, r.mtime_ns)
    {
        return Some(own.clone());
    }
    // Read outside the lock. A file that can't be read is never kept: it is asked again.
    let own = read(st, &r.path)?;
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() >= MAX_FILES {
        kept.clear();
    }
    kept.insert(key, (r.size, r.mtime_ns, own.clone()));
    Some(own)
}

/// The index's date of `r` is only the date its file was last saved: the file records no real
/// taken date, and its saved date is the date the index holds. (A date from the picture's
/// details file wins in the index and is always a real one: it is then not the file's saved
/// date.) A row without a date is not read. None: the file can't be read, so it is not known.
pub(super) fn saved_only(st: &Store, r: &Row) -> Option<bool> {
    let Some(date) = r.meta.taken.as_deref() else { return Some(false) };
    let own = own(st, r)?;
    Some(own.real.is_none() && own.any.as_deref() == Some(date))
}

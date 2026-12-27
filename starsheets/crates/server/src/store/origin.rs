//! Who wrote a file Sheets, Docs or Slides opens (cards 499 and 690): one of them, or a program outside
//! Starbase. None of them keeps everything another program can put in a file, so what came from outside is
//! kept by name before that (`Store::keep_version_before`).
//!
//! An Office or OpenDocument file says itself who wrote it. A .csv or a password-protected file can't, nor
//! can a document the server put a comment in (it still names Word): for those the store notes what
//! Starbase wrote last (`Store::note_wrote`).

use serde_json::{Value, json};
use std::io::{Read, Seek};
use std::path::Path;

/// Where our writers and everybody else's put the program's name, and what ours put there: Sheets, Slides
/// and Docs in an Office file, Docs in an OpenDocument one. Each app has a test that it does.
const STAMPS: [(&str, &[&str]); 2] = [
    ("docProps/app.xml", &["<Application>GridCraft</Application>", "<Application>DeckCraft</Application>", "<Application>WordCraft</Application>"]),
    ("meta.xml", &["<meta:generator>WordCraft</meta:generator>"]),
];
/// The most of such a part that is read (Word's is about a kilobyte).
const STAMP_WITHIN: u64 = 256 * 1024;

/// The blank document and the letter, CV and meeting-notes templates handed out until card 499, and the
/// American blank document until card 631 (SHA-256): documents made from them and not saved since are
/// ours too. (Those of Sheets and Slides never changed.)
const EARLIER_OWN: [&str; 5] = [
    "e6dc445260734acee939648f52410e45e233c5038fdc31f8199229f0984dea49",
    "b904dfba18b0105754d3cfe9bfa5a8ff0649e3d7fee923f6c0e6a6a54fa3fa01",
    "ab6bb28e24503624375ddc3398bb6625a7990696005f3ed24ae5d4c371e3f39c",
    "5a70a9c9ac235d0dd4570548a2404e1fe28948f32549db372bf0ae24520dccd8",
    "01d6ccbcba2e132cb1690ab65b67d82e3fa2470b2060631e98e1ddc4eb7e92f8",
];
/// No blank file or template of ours is bigger than this: a bigger file is not read for it.
const OWN_AT_MOST: u64 = 64 * 1024;

/// Whether the file says one of our apps wrote it; none when it can't say (it is no package).
fn says_ours(file: impl Read + Seek) -> Option<bool> {
    let mut zip = zip::ZipArchive::new(file).ok()?;
    Some(STAMPS.iter().any(|(part, ours)| {
        let Ok(part) = zip.by_name(part) else { return false };
        let mut said = String::new();
        part.take(STAMP_WITHIN).read_to_string(&mut said).is_ok() && ours.iter().any(|stamp| said.contains(stamp))
    }))
}

/// Whether the file is of a kind that can say who wrote it.
pub(super) fn is_package(file: &[u8]) -> bool {
    says_ours(std::io::Cursor::new(file)).is_some()
}

/// What `Store::note_wrote` notes of our own writing: nothing when the file says so itself.
/// `sha` is its hash, when that is known already; `at` its size and time on the disk (`Store::version_of`).
pub(super) fn note_of(file: &[u8], sha: Option<&str>, at: &str) -> Value {
    if says_ours(std::io::Cursor::new(file)) == Some(true) {
        return json!("");
    }
    json!({"sha": sha.map_or_else(|| hash(file), str::to_string), "at": at})
}

/// Whether what the file holds came from outside. `wrote`: what was noted of our last writing; `first`:
/// nothing is kept of the file yet. A file that can't say who wrote it, with a history from before that was
/// noted, is not called one from outside: Starbase may well have written it. With the size and time (`at`) it
/// had when we wrote it, it is not read at all: this runs at every save, while everybody waits.
pub(super) fn from_outside(path: &Path, wrote: Option<&Value>, at: &str, first: bool) -> bool {
    if wrote.is_some_and(|w| w["at"] == at) {
        return false;
    }
    let says = std::fs::File::open(path).ok().and_then(says_ours);
    if says == Some(true) || is_own_file(path) {
        return false;
    }
    match wrote {
        Some(wrote) => !wrote["sha"].as_str().is_some_and(|sha| std::fs::read(path).is_ok_and(|file| hash(&file) == sha)),
        None => says == Some(false) || first,
    }
}

fn is_own_file(path: &Path) -> bool {
    if !std::fs::metadata(path).is_ok_and(|m| m.len() <= OWN_AT_MOST) {
        return false;
    }
    let Ok(file) = std::fs::read(path) else { return false };
    starbase_templates::is_own_file(&file) || EARLIER_OWN.contains(&hash(&file).as_str())
}

fn hash(file: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(file))
}

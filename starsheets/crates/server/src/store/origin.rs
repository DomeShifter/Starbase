//! Who wrote a Word file (card 499): Docs, or a program outside Starbase. Docs drops some of Word's
//! tracked changes when it saves, so what came from outside is kept by name before that
//! (`Store::keep_version_before`). The file itself says who wrote it, so nothing has to be noted.
//! Anything not known to be ours is from outside.

use std::io::{Read, Seek};
use std::path::Path;

/// What Docs' writer puts in `docProps/app.xml` of every file; Word and others put their own name there.
const STAMP: &str = "<Application>WordCraft</Application>";
/// The most of `docProps/app.xml` that is read (Word's is about a kilobyte).
const STAMP_WITHIN: u64 = 256 * 1024;

/// The blank document and the letter, CV and meeting-notes templates handed out until card 499, and the
/// American blank document until card 631 (SHA-256): documents made from them and not saved since are
/// ours too.
const EARLIER_OWN: [&str; 5] = [
    "e6dc445260734acee939648f52410e45e233c5038fdc31f8199229f0984dea49",
    "b904dfba18b0105754d3cfe9bfa5a8ff0649e3d7fee923f6c0e6a6a54fa3fa01",
    "ab6bb28e24503624375ddc3398bb6625a7990696005f3ed24ae5d4c371e3f39c",
    "5a70a9c9ac235d0dd4570548a2404e1fe28948f32549db372bf0ae24520dccd8",
    "01d6ccbcba2e132cb1690ab65b67d82e3fa2470b2060631e98e1ddc4eb7e92f8",
];
/// No blank document or template of ours is bigger than this: a bigger file is not read for it.
const OWN_AT_MOST: u64 = 64 * 1024;

/// Whether Docs wrote this file.
pub(super) fn docs_wrote(file: impl Read + Seek) -> bool {
    let Ok(mut zip) = zip::ZipArchive::new(file) else { return false };
    let Ok(part) = zip.by_name("docProps/app.xml") else { return false };
    let mut said = String::new();
    part.take(STAMP_WITHIN).read_to_string(&mut said).is_ok() && said.contains(STAMP)
}

/// Whether what the file holds came from outside: not Docs' writing, nor a blank document or template
/// of ours, untouched. One that can't be read is not known to be ours.
pub(super) fn from_outside(path: &Path) -> bool {
    !std::fs::File::open(path).is_ok_and(docs_wrote) && !is_own_document(path)
}

fn is_own_document(path: &Path) -> bool {
    use sha2::{Digest, Sha256};
    if !std::fs::metadata(path).is_ok_and(|m| m.len() <= OWN_AT_MOST) {
        return false;
    }
    let Ok(file) = std::fs::read(path) else { return false };
    starbase_templates::is_own_document(&file) || EARLIER_OWN.contains(&hex::encode(Sha256::digest(&file)).as_str())
}

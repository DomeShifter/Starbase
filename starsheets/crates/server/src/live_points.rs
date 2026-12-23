//! Card 401: which revisions of a file showed exactly what is on the disk now. A room's revisions
//! mean nothing to the next one; with this it still knows that a paste made offline, before the
//! room closed or the server restarted, was made on these very contents. Kept beside the file's
//! earlier versions, for any kind of file, and tied to the contents by their hash: a file changed
//! outside, or an earlier version put back, has another. Whatever can't be read or written here
//! only means that such a paste is refused.

use serde_json::json;
use sha2::Digest as _;

use crate::store::Store;

/// The most revisions kept: one for each time the file was opened and nothing changed.
const MOST: usize = 50;

fn write(store: &Store, file: &str, sha: &str, revs: &[u64]) {
    let revs = &revs[revs.len().saturating_sub(MOST)..];
    let path = store.live_points(file);
    // A file never saved here has no folder for its versions yet.
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    if let Err(e) = folder.and_then(|()| store.save_json_unrelated(&path, &json!({ "sha": sha, "revs": revs }))) {
        // The old note may stay: it names other contents or older revisions, never these.
        crate::log::note(store, &format!("couldn't note the revision of {file}: {e}"));
    }
}

/// The note: the hash and the revisions. None: missing, or not understood as a whole.
fn read(store: &Store, file: &str) -> Option<(String, Vec<u64>)> {
    let note = store.load_json(&store.live_points(file));
    let revs = note.get("revs")?.as_array()?.iter().map(serde_json::Value::as_u64).collect::<Option<Vec<u64>>>()?;
    Some((note.get("sha")?.as_str()?.to_string(), revs))
}

pub(super) fn hash(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The file was saved with contents of this `sha`, as it is at revision `rev`. Under the same lock
/// as the file itself.
pub(super) fn saved(store: &Store, file: &str, sha: &str, rev: u64) {
    write(store, file, sha, &[rev]);
}

/// The file was opened with contents of this `sha`, which is revision `rev` now. The earlier
/// revisions that showed the same.
pub(super) fn opened(store: &Store, file: &str, sha: &str, rev: u64) -> Vec<u64> {
    let earlier = read(store, file).filter(|(known, _)| known == sha).map(|(_, revs)| revs).unwrap_or_default();
    write(store, file, sha, &[&earlier[..], &[rev]].concat());
    earlier
}

/// Revision `rev` changed nothing after `before`. Only when the note is about `before`: revisions
/// are never used twice, so it is about these contents then.
pub(super) fn same_again(store: &Store, file: &str, before: u64, rev: u64) {
    if let Some((sha, revs)) = read(store, file).filter(|(_, revs)| revs.contains(&before)) {
        write(store, file, &sha, &[&revs[..], &[rev]].concat());
    }
}

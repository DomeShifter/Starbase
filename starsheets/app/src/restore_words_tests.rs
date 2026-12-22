//! Card 407 part 3: what Settings > Backups says after a restore, from the server's own answers
//! (`POST /api/backup/restore`; the names and values are checked in drives_restore_tests.rs).

use super::*;
use serde_json::json;

#[test]
fn a_restore_says_how_many_shared_drives_were_left_out() {
    let folder = "boss/Restored from backup 2026-12-22 03.00 (everyone)";
    let said = |drives: u64, skipped: Json| {
        let n = skipped.as_array().map_or(0, Vec::len);
        restored_words(&json!({"ok": true, "folder": folder, "files": 12, "skipped": skipped, "skipped_count": n, "drives_left_out": drives}))
    };
    let copied = format!("Copied 12 files into the folder \"{folder}\".");
    assert_eq!(said(0, json!([])), copied);
    assert_eq!(
        said(1, json!([])),
        format!(
            "{copied} 1 shared drive was left out: you are not in it, or it no longer exists. To get its files, ask one of its Managers to add you, then restore again."
        )
    );
    assert_eq!(
        said(2, json!(["ann/Box/Beach.csv"])),
        format!(
            "{copied} 2 shared drives were left out: you are not in them, or they no longer exist. \
             To get their files, ask one of each drive's Managers to add you, then restore again. \
             1 file couldn't be restored because their backup pieces were deleted: ann/Box/Beach.csv"
        )
    );
}

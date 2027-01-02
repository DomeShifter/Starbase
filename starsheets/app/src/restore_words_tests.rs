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
            "{copied} 1 shared drive was left out: you are not in it, or it no longer exists. To get its files, ask one of its Managers to add you, then restore again. A deleted drive can be put back by hand: see the install guide."
        )
    );
    assert_eq!(
        said(2, json!(["ann/Box/Beach.csv"])),
        format!(
            "{copied} 2 shared drives were left out: you are not in them, or they no longer exist. \
             To get their files, ask one of each drive's Managers to add you, then restore again. A deleted drive can be put back by hand: see the install guide. \
             1 item couldn't be restored, because pieces of this backup are missing or can't be read: ann/Box/Beach.csv"
        )
    );
}

/// Card 704: more were left out than the page names: where the others are.
#[test]
fn a_restore_says_where_all_the_names_are() {
    let said = |count: u64, list: Json| {
        restored_words(&json!({"folder": "F", "files": 3, "skipped": ["a", "b"], "skipped_count": count, "skipped_list": list}))
    };
    let all = " All their names are in the file \"Not restored.txt\" in that folder.";
    assert!(said(3, json!("Not restored.txt")).ends_with(&format!("a, b, \u{2026}.{all}")), "{}", said(3, json!("Not restored.txt")));
    let v = said(2, json!("Not restored.txt"));
    assert!(!v.contains("All their names"), "{v}");
    let v = said(3, Json::Null);
    assert!(v.ends_with("a, b, \u{2026}. The file with all their names couldn't be written. They are in the server's log."), "{v}");
    assert!(said(2, Json::Null).ends_with(": a, b"), "every name is there");
}

#[test]
fn a_restore_says_to_whom_the_files_went() {
    let said = |to: Json, yours: bool| restored_words(&json!({"ok": true, "folder": "F", "files": 3, "to": to, "yours": yours}));
    let copied = "Copied 3 files into the folder \"F\".";
    assert_eq!(said(json!("ann"), false), format!("{copied} They are in ann's files now."));
    assert_eq!(said(json!("boss"), true), format!("{copied} They are in your own files now."));
    // A shared drive, or a server without accounts.
    assert_eq!(said(json!(null), false), copied);
}

/// Under the folder in Settings > Backups, from what `GET /api/backup` says.
#[test]
fn a_backup_folder_among_the_files_is_said_in_settings() {
    assert_eq!(backups_among_files_line(&json!({"to": "/backups", "among_files": null})), None);
    let line = backups_among_files_line(&json!({"to": "/data/boss/B", "among_files": "files"})).expect("said");
    assert!(line.starts_with("This folder lies inside the files Starbase shows."), "{line}");
    assert!(line.contains("Backups still run") && line.contains("Choose a folder somewhere else."), "{line}");
    let line = backups_among_files_line(&json!({"to": "/data/B", "among_files": "data"})).expect("said");
    assert!(line.starts_with("This folder lies inside Starbase's data folder."), "{line}");
}

/// Card 692: the server's own sentence about a folder that is lost with the container.
#[test]
fn a_folder_that_wont_last_is_said_in_the_servers_words() {
    assert_eq!(wont_last_line(&json!({"to": "/backups", "wont_last": null})), None);
    assert_eq!(wont_last_line(&json!({"to": "/backups"})), None, "an older server");
    assert_eq!(wont_last_line(&json!({"wont_last": "Backups in /backups won't last."})).as_deref(), Some("Backups in /backups won't last."));
}

/// Card 704: how far a restore is, from `GET /api/backup/restoring` (its names and values are
/// checked in drives_restore_tests.rs).
#[test]
fn a_running_restore_says_how_far_it_is() {
    let v = json!({"files": 1204, "all_files": 5000, "size": "12.0 GB", "all_size": "52.0 GB"});
    assert_eq!(
        restoring_words(&v).as_deref(),
        Some(
            "Restoring\u{2026} 1,204 of 5,000 files copied so far (12.0 GB of 52.0 GB). A large backup can take hours, and goes on when you close this page. The new folder appears when everything is in it, in your files or in the files of the person they are for. If the server restarts before that, nothing is restored: start it again then."
        )
    );
    let v = json!({"files": 0, "all_files": 0, "size": "0 bytes", "all_size": "0 bytes"});
    let said = restoring_words(&v).expect("said");
    assert!(said.contains("looking up which files") && !said.contains("0 of 0"), "{said}");
    assert_eq!(restoring_words(&Json::Null), None, "no restore, or an older server's answer");
    assert_eq!(restoring_words(&json!({"error": "x"})), None);
}

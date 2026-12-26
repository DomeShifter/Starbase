//! A notebook changed from outside (a sync tool, a network folder) in the instant of a save is not
//! written over: the save, one note's Bin buttons and the daily clean-up. Two people in Starbase take
//! turns under the store lock, so they meet at the version check, not here.

use super::notes_bin_items_tests::{dir, give, notebook, op, open, save, two};
use super::nothing_lost_tests::{assert_theirs_stands, in_the_gap, theirs_in_the_gap};
use super::tests::send;
use super::*;
use std::path::{Path, PathBuf};

const START: &str = r#"{"format":1,"notes":[{"id":"a","text":"start"},{"id":"b","text":"other"}]}"#;

fn file_of(app: &Shared, id: &str) -> PathBuf {
    std::fs::read_dir(dir(app, "ann")).unwrap().flatten().map(|e| e.path()).find(|p| p.is_file() && p.to_string_lossy().contains(id)).unwrap()
}

fn nothing_half_made(file: &Path) {
    let left: Vec<_> = std::fs::read_dir(file.parent().unwrap().join(".incoming")).unwrap().flatten().map(|e| e.path()).collect();
    assert!(left.is_empty(), "nothing half-made is left: {left:?}");
}

#[tokio::test]
async fn a_save_does_not_write_over_a_change_from_outside_in_the_same_instant() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Shared").await;
    give(&app, &ip, &id, &ann, "edit").await;
    for (who, word) in [(&ann, "ann typed"), (&bob, "bob typed")] {
        save(&app, &ip, &id, &ann, START).await;
        let file = file_of(&app, &id);
        let etag = notes::version(&open(&app, &ip, &id, who).await.bytes);
        let ran = theirs_in_the_gap(&file);
        let typed = START.replace("start", word).into_bytes();
        let got = send(&app, &ip, "PUT", &format!("/api/notes/{id}"), who, &[("if-match", &etag)], typed).await;
        assert_eq!(got.status, 409, "the answer the page knows as changed elsewhere: {:?}", got.json);
        assert_theirs_stands(&file, &ran);
        nothing_half_made(&file);
        let now = notes::version(&std::fs::read(&file).unwrap());
        assert_eq!(got.json["etag"], json!(now), "and it names the version that is there now");
    }
}

#[tokio::test]
async fn a_notes_bin_button_does_not_write_over_a_change_from_outside() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Mine").await;
    for what in ["bin", "restore", "forget"] {
        save(&app, &ip, &id, &ann, START).await;
        if what != "bin" {
            assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
        }
        let file = file_of(&app, &id);
        let ran = theirs_in_the_gap(&file);
        let got = op(&app, &ip, &id, "a", what, &ann).await;
        // Not 409: the page takes that as "deleted again since" and lets go of the button. After a 500 it keeps it for Try again.
        assert_eq!(got.status, 500, "{what}: {:?}", got.json);
        assert!(got.json["error"].as_str().unwrap().contains("Nothing has been changed"), "{what}: {:?}", got.json);
        assert_theirs_stands(&file, &ran);
        nothing_half_made(&file);
        std::fs::write(&file, START).unwrap();
    }
}

#[tokio::test]
async fn the_clean_up_of_old_notes_leaves_a_notebook_that_changes_meanwhile_for_the_next_time() {
    const DAY: i64 = 86_400;
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Mine").await;
    save(&app, &ip, &id, &ann, START).await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    let list = async || assert_eq!(send(&app, &ip, "GET", "/api/notes", &ann, &[], vec![]).await.status, 200);
    list().await; // the Bin's clock has looked once
    let d = dir(&app, "ann");
    notes::CLOCK_SHIFT.lock().unwrap().push((d.clone(), 31 * DAY));
    list().await; // a jump of more than two days: paused
    let file = file_of(&app, &id);
    let theirs = std::fs::read_to_string(&file).unwrap().replace("other", "from outside");
    let (ran, at, new) = (Arc::new(std::sync::atomic::AtomicBool::new(false)), file.clone(), theirs.clone());
    let said = ran.clone();
    in_the_gap(&file, move || {
        std::fs::write(&at, new).unwrap();
        said.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    list().await;
    assert!(ran.load(std::sync::atomic::Ordering::SeqCst), "the clean-up never wrote: this test saw nothing");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs, "the change from outside is still the file");
    nothing_half_made(&file);
    // The next time the old note goes, and what came from outside stays.
    list().await;
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(!after.contains("start") && after.contains("from outside"), "{after}");
    notes::CLOCK_SHIFT.lock().unwrap().retain(|(x, _)| *x != d);
}

//! Card 148 step 2b: binned notes go for good after 30 days by the server's own `binned` stamp,
//! in the hourly job and the notes list's purge, with the notebook Bin's clock guard and
//! one-minute skip. Data-safety classes 6 (time), 8 (concurrency), 9 (partial failure) and 10
//! (through the real HTTP routes).

use super::notes_bin_items_tests::{dir, give, note, notebook, op, open, save, two};
use super::tests::{Got, send};
use super::*;
use std::path::PathBuf;

const DAY: i64 = 86_400;

/// Moves `who`'s server clock on by `secs` (adds to any earlier move).
fn shift(app: &Shared, who: &str, secs: i64) {
    notes::CLOCK_SHIFT.lock().unwrap().push((dir(app, who), secs));
}

fn unshift(app: &Shared, who: &[&str]) {
    for w in who {
        let d = dir(app, w);
        notes::CLOCK_SHIFT.lock().unwrap().retain(|(x, _)| *x != d);
    }
}

/// The notebook file `id` on disk (live, or in the Notes Bin).
fn file_of(app: &Shared, who: &str, id: &str) -> PathBuf {
    let d = dir(app, who);
    let live = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).find(|p| p.is_file() && p.to_string_lossy().contains(id));
    live.unwrap_or_else(|| d.join(".bin").join(format!("{id}.notes")))
}

/// The note ids in a notebook file, as stored.
fn ids_in(p: &std::path::Path) -> Vec<String> {
    let b: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
    b["notes"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap_or("").to_string()).collect()
}

fn stamp_in(p: &std::path::Path, nid: &str) -> String {
    let b: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
    b["notes"].as_array().unwrap().iter().find(|n| n["id"] == json!(nid)).map(|n| n["binned"].as_str().unwrap_or("").to_string()).unwrap_or_default()
}

fn iso_at(secs: i64) -> String {
    format!("{}Z", photos::routes::iso(secs))
}

async fn list(app: &Shared, ip: &str, c: &str) -> Got {
    let g = send(app, ip, "GET", "/api/notes", c, &[], vec![]).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    g
}

#[tokio::test]
async fn a_note_binned_31_days_ago_is_gone_without_anyone_opening_it_and_29_days_stays() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Shared").await;
    let other = notebook(&app, &ip, &ann, "Other").await;
    save(
        &app,
        &ip,
        &id,
        &ann,
        r#"{"format":1,"notes":[{"id":"a","text":"old"},{"id":"k","text":"keep"},{"id":"r","text":"archived","state":"archived"}]}"#,
    )
    .await;
    save(&app, &ip, &other, &ann, r#"{"format":1,"notes":[{"id":"x","text":"untouched"}]}"#).await;
    // Bob can edit Ann's notebook and bins a note: it is in Ann's store, so Ann's pass clears it.
    give(&app, &ip, &id, &ann, "edit").await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &bob).await.status, 200);
    assert_eq!(op(&app, &ip, &id, "r", "bin", &ann).await.status, 200);
    list(&app, &ip, &ann).await; // the Bin's clock has looked once
    let other_bytes = std::fs::read(file_of(&app, "ann", &other)).unwrap();
    let f = file_of(&app, "ann", &id);
    // Day 29: the first pass after a jump of more than 2 days is paused; the next one keeps it.
    shift(&app, "ann", 29 * DAY);
    assert_eq!(notes::purge_all(&app.store), (0, 0), "a clock that jumped pauses one pass");
    assert_eq!(notes::purge_all(&app.store), (0, 0), "day 29 kept");
    // Two minutes before 30 days: still kept (the early edge).
    shift(&app, "ann", DAY - 120);
    assert_eq!(notes::purge_all(&app.store), (0, 0), "just under 30 days kept");
    assert_eq!(ids_in(&f), ["a", "k", "r"]);
    let tab = open(&app, &ip, &id, &ann).await;
    let tab_etag = tab.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).unwrap_or("").trim_matches('"').to_string();
    // Two minutes after 30 days: gone (the late edge), nobody opened anything.
    shift(&app, "ann", 240);
    assert_eq!(notes::purge_all(&app.store), (0, 2), "both binned notes, the archived one too");
    assert_eq!(ids_in(&f), ["k"], "only the binned notes went");
    assert_eq!(note(&app, &ip, &id, &bob, "k").await["text"], "keep", "the editor sees the rest unchanged");
    assert_eq!(std::fs::read(file_of(&app, "ann", &other)).unwrap(), other_bytes, "a notebook with nothing binned isn't rewritten");
    // A tab still open from before the purge can't write the gone notes back blindly.
    let late = send(&app, &ip, "PUT", &format!("/api/notes/{id}"), &ann, &[("if-match", &tab_etag)], tab.bytes.clone()).await;
    assert_eq!(late.status, 409, "{:?}", late.json);
    assert_eq!(notes::purge_all(&app.store), (0, 0), "a second pass changes nothing");
    unshift(&app, &["ann"]);
}

#[tokio::test]
async fn a_clock_jump_purges_no_notes_and_a_future_stamp_starts_again_from_now() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"},{"id":"b","text":"two"}]}"#).await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    list(&app, &ip, &ann).await;
    let f = file_of(&app, "ann", &id);
    // Note b was binned while the server clock was a year ahead (L3): never kept for ever.
    let mut book: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    book["notes"][1]["state"] = json!("binned");
    book["notes"][1]["binned"] = json!(iso_at(store::now() as i64 + 365 * DAY));
    std::fs::write(&f, serde_json::to_vec(&book).unwrap()).unwrap();
    // The lower bound is taken before the jump: the restamp happens in the list call just below
    // (a slow box ticks the second over before the later look).
    let before = iso_at(store::now() as i64 + 40 * DAY);
    // The clock jumps 40 days: the notes list's own purge deletes nothing this time.
    shift(&app, "ann", 40 * DAY);
    let g = list(&app, &ip, &ann).await;
    assert_eq!(ids_in(&f), ["a", "b"], "nothing purged on the jump: {:?}", g.json);
    let bin = send(&app, &ip, "GET", "/api/notes/bin", &ann, &[], vec![]).await;
    assert_eq!(bin.status, 200);
    // The next look (not a jump) clears note a; b's future stamp became the server's now.
    list(&app, &ip, &ann).await;
    assert_eq!(ids_in(&f), ["b"]);
    let b = stamp_in(&f, "b");
    assert!(before <= b && b <= iso_at(store::now() as i64 + 40 * DAY), "restamped to now, not the future: {b}");
    shift(&app, "ann", 29 * DAY);
    notes::purge_all(&app.store);
    assert_eq!(notes::purge_all(&app.store), (0, 0), "a full 30 days from the restamp");
    shift(&app, "ann", DAY + 120);
    assert_eq!(notes::purge_all(&app.store), (0, 1));
    unshift(&app, &["ann"]);
}

#[tokio::test]
async fn an_unopened_notebook_with_old_binned_notes_gets_30_days_in_every_account_and_the_notes_bin() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Old").await;
    let mine = notebook(&app, &ip, &bob, "Bobs").await;
    for c in [&ann, &bob] {
        list(&app, &ip, c).await;
    }
    // Written before step 2a: binned notes with no stamp, a browser date, a made-up day.
    let fa = file_of(&app, "ann", &id);
    std::fs::write(
        &fa,
        r#"{"format":1,"notes":[{"id":"u","state":"binned"},{"id":"w","state":"binned","binned":"2020-01-01T00:00:00.000Z"},{"id":"g","state":"binned","binned":"2020-02-30T00:00:00Z"},{"id":"o","state":"binned","binned":"2020-01-01T00:00:00Z"},{"id":"k","text":"keep"}]}"#,
    )
    .unwrap();
    std::fs::write(file_of(&app, "bob", &mine), r#"{"format":1,"notes":[{"id":"u","state":"binned"},{"id":"k"}]}"#).unwrap();
    // Written in the last minute: left alone this pass, even the note with a real old stamp.
    assert_eq!(notes::purge_all(&app.store), (0, 0), "a notebook written in the last minute is skipped");
    assert_eq!(ids_in(&fa).len(), 5);
    shift(&app, "ann", 120);
    shift(&app, "bob", 120);
    let start = iso_at(store::now() as i64 + 120);
    // Only the note with the server's own old stamp goes; the unknown dates start 30 days now.
    assert_eq!(notes::purge_all(&app.store), (0, 1));
    assert_eq!(ids_in(&fa), ["u", "w", "g", "k"]);
    for n in ["u", "w", "g"] {
        assert!(stamp_in(&fa, n) >= start, "{n} stamped from now: {}", stamp_in(&fa, n));
    }
    let stamped = std::fs::read(&fa).unwrap();
    assert_eq!(notes::purge_all(&app.store), (0, 0));
    assert_eq!(std::fs::read(&fa).unwrap(), stamped, "the stamp is made once, never moved on");
    // Five days on, Bob bins his whole notebook: its notes keep their own 30 days in the Notes Bin.
    shift(&app, "ann", 5 * DAY);
    shift(&app, "bob", 5 * DAY);
    notes::purge_all(&app.store);
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/{mine}"), &bob, &[], vec![]).await.status, 200);
    let fb = file_of(&app, "bob", &mine);
    assert!(fb.starts_with(dir(&app, "bob").join(".bin")), "{fb:?}");
    shift(&app, "ann", 24 * DAY);
    shift(&app, "bob", 24 * DAY);
    notes::purge_all(&app.store);
    assert_eq!(notes::purge_all(&app.store), (0, 0), "day 29 kept");
    shift(&app, "ann", DAY + 120);
    shift(&app, "bob", DAY + 120);
    assert_eq!(notes::purge_all(&app.store), (0, 4), "ann's three and the one in bob's Notes Bin");
    assert_eq!(ids_in(&fa), ["k"]);
    assert_eq!(ids_in(&fb), ["k"], "the binned notebook itself stays (25 days in the Bin)");
    unshift(&app, &["ann", "bob"]);
}

#[tokio::test]
async fn a_note_restored_just_before_the_purge_is_never_dropped() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"archived"},{"id":"b","text":"two"}]}"#).await;
    give(&app, &ip, &id, &ann, "edit").await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    assert_eq!(op(&app, &ip, &id, "b", "bin", &ann).await.status, 200);
    list(&app, &ip, &ann).await;
    shift(&app, "ann", 31 * DAY);
    assert_eq!(notes::purge_all(&app.store), (0, 0), "the jump pauses this pass");
    // Bob (an editor) restores note a on day 31, just before the next pass.
    assert_eq!(op(&app, &ip, &id, "a", "restore", &bob).await.status, 200);
    assert_eq!(notes::purge_all(&app.store), (0, 1), "only the still-binned note");
    let a = note(&app, &ip, &id, &ann, "a").await;
    assert_eq!((a["text"].as_str(), a["state"].as_str()), (Some("one"), Some("archived")), "{a}");
    assert_eq!(note(&app, &ip, &id, &ann, "b").await, Value::Null);
    unshift(&app, &["ann"]);
}

#[tokio::test]
async fn a_purge_that_fails_part_way_leaves_the_notebook_whole_and_tries_again() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"},{"id":"k","text":"keep"}]}"#).await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    list(&app, &ip, &ann).await;
    shift(&app, "ann", 31 * DAY);
    notes::purge_all(&app.store);
    let f = file_of(&app, "ann", &id);
    let before = std::fs::read(&f).unwrap();
    let d = dir(&app, "ann");
    notes::CRASH_BEFORE_RENAME.lock().unwrap().push(d.clone());
    assert_eq!(notes::purge_all(&app.store), (0, 0), "the write never landed");
    notes::CRASH_BEFORE_RENAME.lock().unwrap().retain(|x| *x != d);
    assert_eq!(std::fs::read(&f).unwrap(), before, "the old notebook is whole");
    let left: Vec<_> = std::fs::read_dir(d.join(".incoming")).map(|r| r.flatten().collect()).unwrap_or_default();
    assert!(left.is_empty(), "no half-written copy left: {left:?}");
    assert_eq!(notes::purge_all(&app.store), (0, 1), "the next pass finishes it");
    assert_eq!(ids_in(&f), ["k"]);
    unshift(&app, &["ann"]);
}

/// Card 148 M2: the purge repairs duplicate ids before it removes anything, so the ids a tab was shown
/// never shift: Delete forever on the recent "three" (the tab's fixed-2) hits "three", and one aimed at
/// the purged "two" (fixed-1) is a 404, never another note.
#[tokio::test]
async fn m2_a_purge_of_a_duplicate_id_file_never_shifts_ids() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"}]}"#).await;
    list(&app, &ip, &ann).await; // the Bin's clock has looked once
    let f = file_of(&app, "ann", &id);
    let now = store::now() as i64;
    let (old, recent) = (iso_at(now - 31 * DAY), iso_at(now));
    let bin = |text: &str, t: &str| json!({"id": "a", "text": text, "state": "binned", "binned": t, "deleted_by": "ann", "from_state": "active"});
    let book = json!({"format": 1, "notes": [{"id": "a", "text": "one"}, bin("two", &old), bin("three", &recent)]});
    std::fs::write(&f, serde_json::to_vec(&book).unwrap()).unwrap();
    // What the app shows (the shared rule on file order): a, fixed-1 = "two", fixed-2 = "three".
    let shown = starbase_design::note_ids::repair(&["a", "a", "a"]);
    assert_eq!(shown, [None, Some("fixed-1".to_string()), Some("fixed-2".to_string())], "the tab's view before the purge");
    shift(&app, "ann", 120);
    assert_eq!(notes::purge_all(&app.store), (0, 1), "only the 31-day-old note goes");
    assert_eq!(ids_in(&f), ["a", "fixed-2"], "stored with the ids the tab was shown");
    assert_eq!(op(&app, &ip, &id, "fixed-1", "forget", &ann).await.status, 404, "the purged one is gone, nothing else is hit");
    assert_eq!(note(&app, &ip, &id, &ann, "fixed-2").await["text"], "three", "still there after the stale forget");
    let g = op(&app, &ip, &id, "fixed-2", "forget", &ann).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(ids_in(&f), ["a"], "Delete forever on fixed-2 removed \"three\"");
    assert_eq!(note(&app, &ip, &id, &ann, "a").await["text"], "one");
    unshift(&app, &["ann"]);
}

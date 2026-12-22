//! Card 407 slice 2: which reasons and names of a person's own jobs are kept (driveview.rs).

use serde_json::json;

use super::{DriveView, UNSEEN_WHY};
use crate::tests::{cookie_of, owned, post};

/// A server with ann's drive, the server's owner not in it: (app, the drive's top folder).
async fn with_drive() -> (crate::Shared, String) {
    let (app, ip, boss) = owned().await;
    let r = post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword1"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    let r = post(&app, &ip, "/api/drives", &ann, json!({"name": "Team"})).await;
    let top = format!("+{}", r.json["id"].as_str().unwrap_or_else(|| panic!("{}", r.json)));
    (app, top)
}

/// A path from outside the files in use: any piece counts, but only one that is a drive's name.
#[tokio::test]
async fn a_drive_deeper_in_a_path_is_hidden_from_everyone_not_in_it() {
    let (app, top) = with_drive().await;
    let view = |who: &str, path: &str| DriveView::of(&app.store, who).hides_inside(path);
    for path in [top.clone(), format!("Old/{top}"), format!("Old/{top}/Plans"), format!("A/B/{top}/Plans")] {
        assert!(!view("ann", &path) && view("boss", &path) && view("", &path), "{path}");
    }
    for path in ["Old/+music", "Old/ann/Box", "Old/x+abc123/y", ""] {
        assert!(!view("boss", path), "no drive in it: {path:?}");
    }
}

#[tokio::test]
async fn a_drive_is_hidden_from_everyone_not_known_to_be_in_it() {
    let (app, top) = with_drive().await;
    let view = |who: &str, path: &str| DriveView::of(&app.store, who).hides(path);
    for path in [top.clone(), format!("{top}/Plans"), format!("{top}/Plans/a.csv")] {
        assert!(!view("ann", &path), "ann made the drive: {path}");
        for who in ["boss", "nobody", ""] {
            assert!(view(who, &path), "{who:?} is not in it: {path}");
        }
    }
    for path in ["", "boss", "ann/Box", "boss/+notes/x"] {
        assert!(!view("boss", path), "not in a drive: {path:?}");
    }
    // A drive that is gone, and one whose record can't be read: hidden from its Manager too.
    assert!(view("ann", "+0123456789abcdef/Plans"), "no such drive");
    std::fs::write(app.store.full(&top).join(crate::drives::RECORD), b"not json").unwrap();
    crate::sharing::bump_access_gen(&app.store.root);
    assert!(view("ann", &top), "an unreadable record: nobody is known to be in it");
}

#[tokio::test]
async fn a_drive_in_free_text_is_found_wherever_it_stands() {
    let (app, top) = with_drive().await;
    let boss = DriveView::of(&app.store, "boss");
    for text in [format!("gone about [\"/data/{top}\"]"), format!("{top}/x"), format!("é+{top} (1+1)")] {
        assert!(boss.named_in(&text), "{text}");
        assert!(!DriveView::of(&app.store, "ann").named_in(&text), "ann: {text}");
    }
    for text in ["", "1+1", "a+abc", "+", "inotify"] {
        assert!(!boss.named_in(text), "{text}");
    }
}

#[tokio::test]
async fn a_reason_is_kept_only_when_it_can_name_nothing_hidden() {
    let (app, top) = with_drive().await;
    let inside = format!("{top}/Plans");
    let (boss, ann) = (DriveView::of(&app.store, "boss"), DriveView::of(&app.store, "ann"));
    let named = json!("Something called \u{201c}x\u{201d} is there now.");
    let fixed = json!("You can only view that.");
    assert_eq!(boss.why(&named, &["boss/a", &inside], true), json!(UNSEEN_WHY), "one place is in the drive");
    assert_eq!(ann.why(&named, &["ann/a", &inside], true), named, "a member reads it");
    assert_eq!(boss.why(&named, &["boss/a"], true), named, "both places are the owner's own");
    assert_eq!(boss.why(&fixed, &[&inside], false), fixed, "a fixed sentence names nothing");
    assert_eq!(boss.why(&json!("could not list Plans/x"), &[&inside], true), json!(UNSEEN_WHY), "a path names too");
    assert_eq!(boss.why(&json!("\"Plans\" is gone"), &[&inside], true), json!(UNSEEN_WHY), "plain quotes name too");
    // Where the item was isn't known any more: hidden while there is a drive it may have been in.
    assert_eq!(boss.why(&named, &["boss/a"], false), json!(UNSEEN_WHY), "it may have been in the drive");
    assert_eq!(ann.why(&named, &["ann/a"], false), named, "no drive is hidden from ann");
    let (plain, _, _) = owned().await;
    assert_eq!(DriveView::of(&plain.store, "boss").why(&named, &[], false), named, "a server without drives");
}

#[tokio::test]
async fn an_item_in_a_hidden_drive_keeps_its_ids_only() {
    let (app, top) = with_drive().await;
    let row = json!({"id": "f1", "from": "boss/a.csv", "path": format!("{top}/Plans/a.csv"), "name": "a.csv", "transfer": "t1", "ok": true,
        "undo": {"id": "f1", "folder": "boss", "from": format!("{top}/Plans/a.csv"), "as": "a.csv"}});
    let mut hers = row.clone();
    DriveView::of(&app.store, "ann").job_row(&mut hers);
    assert_eq!(hers, row, "a member's row is not touched");
    let mut his = row.clone();
    DriveView::of(&app.store, "boss").job_row(&mut his);
    let want = json!({"id": "f1", "from": "", "path": "", "name": "", "transfer": "t1", "ok": true, "undo": {"id": "f1", "folder": "", "from": "", "as": ""}});
    assert_eq!(his, want);
    // Hidden only further in: still found.
    let mut deep = json!({"id": "f1", "name": "a.csv", "undo": {"folder": top}});
    DriveView::of(&app.store, "boss").job_row(&mut deep);
    assert_eq!(deep, json!({"id": "f1", "name": "", "undo": {"folder": ""}}));
}

/// Part 3a: the drive's part of a second copy of the files is judged like the drive itself, and a
/// folder in someone's own space that only looks like a drive's is theirs.
#[tokio::test]
async fn a_second_copy_is_hidden_in_a_persons_own_records_too() {
    let (app, top) = with_drive().await;
    let copy = format!("Old/{top}/Plans");
    let gone = "Old/+0123456789abcdef/Plans";
    let view = |who: &str, path: &str| DriveView::of(&app.store, who).hides(path);
    assert!(view("boss", &copy) && view("nobody", &copy) && !view("ann", &copy));
    assert!(view("boss", gone) && view("ann", gone), "a drive that is gone");
    assert!(!view("boss", "ann/+202612/Trip") && !view("ann", "ann/+202612/Trip"), "ann's own folder");
    let row = json!({"id": "f1", "name": "a.csv", "folder": copy});
    let shown = |who: &str| {
        let mut r = row.clone();
        DriveView::of(&app.store, who).job_row(&mut r);
        r
    };
    assert_eq!((shown("ann"), shown("boss")), (row.clone(), json!({"id": "f1", "name": "", "folder": ""})));
    let named = json!("Something called \u{201c}x\u{201d} is there now.");
    let why = |who: &str, places: &[&str], known: bool| DriveView::of(&app.store, who).why(&named, places, known);
    assert_eq!(why("boss", &["boss/a", &copy], true), json!(UNSEEN_WHY));
    assert_eq!(why("ann", &["ann/a"], false), named, "control: nothing is hidden from ann");
    // Only a second copy is left of a drive: an item whose place isn't known may have been in it.
    std::fs::create_dir_all(app.store.full(gone)).unwrap();
    app.store.rewalk_unlocked(app.lock).unwrap();
    assert!(app.store.folder_index().values().any(|p| p == gone), "it is in the folder list");
    assert_eq!(why("ann", &["ann/a"], false), json!(UNSEEN_WHY), "it may have been in there");
    assert_eq!(why("ann", &["ann/a"], true), named, "every place is known and ann's own");
}

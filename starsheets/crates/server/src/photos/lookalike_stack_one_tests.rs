//! Card 368 S8-1 (spec P13, E19, E20, E21, E25; James Q1 of 17 Dec: "Only one and only 1 is
//! kept. It must be made clear to the user."): the Look-alikes answer says, for every file of a
//! kept copy that is a stack of identical files, whether it is the ONE file the stack keeps
//! (`"one"`), an identical file of mine that would go to the Bin (`"goes"`) or a file that stays
//! whatever happens (`"stays"`: someone else's, a second name of one disk entry, one that can't
//! be binned). A copy binned by its tick, or still being read, says nothing (`null`). The one file
//! is the shared rule's `stack_keeper` and the file the giver plan writes. Nothing is written in
//! this slice (no Keep reads the list yet): every test ends on the files where they were.

use super::lookalike_fill_tests::share;
use super::lookalike_giver_followup_tests::still_reading;
use super::lookalike_giver_tests::{OLD, fresh, untouched, v3};
use super::lookalike_keep_moves_tests::ids_of;
use super::lookalike_v3_tests::{app_with, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

/// Each file of the copy whose first file is `name`, by id: what the answer says of it in the stack.
fn stack(p: &HashMap<String, Value>, name: &str) -> HashMap<String, Value> {
    p[name]["version"]["files"].as_array().into_iter().flatten().map(|f| (f["id"].as_str().unwrap_or("").to_string(), f["stack"].clone())).collect()
}

/// The answer's word for each of `paths` (by the ids in `ids`).
fn words(st: &HashMap<String, Value>, ids: &HashMap<String, String>, paths: &[&str]) -> Vec<Value> {
    paths.iter().map(|p| st.get(&ids[*p]).cloned().unwrap_or(json!("missing"))).collect()
}

/// The file's time, on the disk and in the index row the page reads (seconds since 1970).
fn age(app: &Shared, path: &str, secs: u64) {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
    std::fs::File::options().write(true).open(app.store.full(path)).unwrap().set_modified(t).unwrap();
    service(&app.store).unwrap().with_db(|ix| {
        let n = ix.conn().execute("UPDATE photos SET mtime_ns = ?2 WHERE path = ?1", rusqlite::params![path, secs as i64 * 1_000_000_000]).unwrap();
        assert_eq!(n, 1, "setup: {path} has an index row");
    });
}

pub(super) async fn star(app: &Shared, user: &str, id: &str) {
    let r = super::http::send(app, "POST", &format!("/api/files/{id}/star"), Some(user), &[], r#"{"on":true}"#).await;
    assert_eq!(r.status, 200, "setup: star {id}");
}

/// The stack `x` + `y` (identical) and b.jpg (a re-save holding the date): b is binned by
/// default, so the stack is the kept copy.
async fn stack_of_two(what: &str, x: &str, y: &str) -> (Shared, HashMap<String, String>) {
    let b = "ada/Tb/b.jpg";
    let (app, th) = app_with(what, &["ada"], &[(x, (80, 60)), (y, (80, 60)), (b, (72, 54))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(x, b, "saved"), (y, b, "saved")]);
    meta(&app, b, Some(OLD), None, None);
    {
        let ids = ids_of(&app);
        (app, ids)
    }
}

/// P13, the five steps, one row each: the file that stays is `stack_keeper`'s, every step decided
/// by the first difference, and it is the file the date of b.jpg arrives on. In rows 1-4 the
/// file that wins is the SECOND by path, so only its own step can choose it.
#[tokio::test]
async fn q1_the_one_file_is_stack_keepers_and_is_the_receiver() {
    /// One row: x older, star x, star y, x's folder read-only, which file stays (0 = x, 1 = y).
    struct Row {
        what: &'static str,
        x: &'static str,
        y: &'static str,
        flags: [bool; 4],
        stays: usize,
    }
    let row = |what, x, y, flags, stays| Row { what, x, y, flags, stays };
    let rows = [
        row("1 can take details", "ada/S8a1/a.jpg", "ada/S8b1/a.jpg", [true, true, false, true], 1),
        row("2 starred", "ada/S8a2/a.jpg", "ada/S8b2/a.jpg", [true, false, true, false], 1),
        row("3 sorted folder", "ada/S8a3 unsorted/a.jpg", "ada/S8b3/a.jpg", [true, false, false, false], 1),
        row("4 oldest", "ada/S8a4/a.jpg", "ada/S8b4/a.jpg", [false, false, false, false], 1),
        row("5 first by path", "ada/S8a5/a.jpg", "ada/S8b5/a.jpg", [false, false, false, false], 0),
    ];
    for (n, r) in rows.into_iter().enumerate() {
        let Row { what, x, y, flags: [x_older, star_x, star_y, ro], stays } = r;
        let (app, ids) = stack_of_two(&format!("lk-one-step{n}"), x, y).await;
        let (tx, ty) = match (n, x_older) {
            (4, _) => (1000, 1000),
            (_, true) => (1000, 2000),
            (_, false) => (2000, 1000),
        };
        age(&app, x, tx);
        age(&app, y, ty);
        if star_x {
            star(&app, "ada", &ids[x]).await;
        }
        if star_y {
            star(&app, "ada", &ids[y]).await;
        }
        if ro {
            super::edits::set_read_only(x.rsplit_once('/').unwrap().0);
        }
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default")), (json!("keep"), json!("bin")), "setup, {what}: {g}");
        let (one, other) = if stays == 0 { (x, y) } else { (y, x) };
        let plan = v3(&p, "a.jpg", "plan");
        assert_eq!(plan["keeper"], json!(ids[one]), "{what}: the one file: {plan}");
        assert_eq!(
            plan["added"].as_array().map(|a| a.iter().map(|g| g["field"].clone()).collect::<Vec<_>>()),
            Some(vec![json!("date")]),
            "{what}: b.jpg's date arrives on the one file: {plan}"
        );
        // The file that can't take details (row 1, a read-only folder) can't be binned either: it stays.
        let gone = if ro { "stays" } else { "goes" };
        assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[one, other]), vec![json!("one"), json!(gone)], "{what}: {g}");
        let goes: Vec<Value> = if ro { vec![] } else { vec![json!(ids[other])] };
        assert_eq!(plan["goes"], json!(goes), "{what}: {plan}");
        untouched(&app, &[x, y]);
    }
}

/// E25: two names of one disk entry are never marked going, also when neither is the one file.
/// Control: the same stack before the second name was made a link, where both go.
#[tokio::test]
async fn q1_two_names_for_one_disk_entry_are_never_binned() {
    let (x, z, w, b) = ("ada/H1/a.jpg", "ada/H2/a.jpg", "ada/H3/a.jpg", "ada/Tb/b.jpg");
    let (app, th) = app_with("lk-one-names", &["ada"], &[(x, (80, 60)), (z, (80, 60)), (w, (80, 60)), (b, (72, 54))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(x, b, "saved"), (z, b, "saved"), (w, b, "saved")]);
    let ids = ids_of(&app);
    // w.jpg is starred: the one file, so the two names are neither of them.
    star(&app, "ada", &ids[w]).await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[x, z, w]), vec![json!("goes"), json!("goes"), json!("one")], "control: {g}");
    // z becomes a second name of x's disk entry (same bytes, same index row).
    std::fs::remove_file(app.store.full(z)).unwrap();
    std::fs::hard_link(app.store.full(x), app.store.full(z)).unwrap();
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[x, z, w]), vec![json!("stays"), json!("stays"), json!("one")], "{g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["goes"], json!([]), "{g}");
    // The one file is a name of the entry itself: its second name stays, the other file goes.
    let r = super::http::send(&app, "POST", &format!("/api/files/{}/star", ids[w]), Some("ada"), &[], r#"{"on":false}"#).await;
    assert_eq!(r.status, 200);
    star(&app, "ada", &ids[x]).await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[x, z, w]), vec![json!("one"), json!("stays"), json!("goes")], "{g}");
    untouched(&app, &[x, z, w, b]);
}

/// P13 "moment photos too": a moment photo's own identical files are the same photo: it keeps one.
#[tokio::test]
async fn q1_a_moment_photos_stack_also_keeps_one_file() {
    let (a, b, m1, m2) = ("ada/T/a.jpg", "ada/T/b.jpg", "ada/M1/m.jpg", "ada/M2/m.jpg");
    let (app, th) = app_with("lk-one-moment", &["ada"], &[(a, (80, 60)), (b, (72, 54)), (m1, (64, 48)), (m2, (64, 48))]).await;
    super::hold_index_lag(&app.store.root);
    // Every pair of the three pictures is set, b and m included: a pair left out is checked by
    // the background reader, whose verdict ("saved", these are scaled copies) would make m an
    // ordinary copy on some runs (s368v-chain7: 5 of 10).
    pairs(&app, &th, &[(a, b, "saved"), (a, m1, "moment"), (a, m2, "moment"), (b, m1, "moment")]);
    let ids = ids_of(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "m.jpg", "moment"), json!(true), "setup: m.jpg is a moment photo: {g}");
    assert_eq!(words(&stack(&p, "m.jpg"), &ids, &[m1, m2]), vec![json!("one"), json!("goes")], "{g}");
    assert_eq!(v3(&p, "m.jpg", "plan")["goes"], json!([ids[m2]]), "{g}");
    untouched(&app, &[a, b, m1, m2]);
}

/// P13 / E7: a stack still being read keeps every file and says nothing; control: the same
/// stack read says one and goes.
#[tokio::test]
async fn q1_a_stack_still_being_read_is_untouched() {
    let (x, y) = ("ada/R1/a.jpg", "ada/R2/a.jpg");
    let (app, ids) = stack_of_two("lk-one-reading", x, y).await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[x, y]), vec![json!("one"), json!("goes")], "control: {g}");
    let thumb = service(&app.store)
        .unwrap()
        .with_db(|ix| ix.conn().query_row("SELECT COALESCE(thumb, hash) FROM photos WHERE path = ?1", [x], |r| r.get::<_, String>(0)).unwrap());
    still_reading(&app, &thumb);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[x, y]), vec![Value::Null, Value::Null], "{g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["goes"], json!([]), "{g}");
    untouched(&app, &[x, y]);
}

/// Three identical files: ada's two and Ben's, each folder shared with the other (View).
async fn with_bens_twin(what: &str, role: crate::sharing::Role) -> (Shared, HashMap<String, String>) {
    let (a1, a2, bn, b) = ("ada/A1/a.jpg", "ada/A2/a.jpg", "ben/B/a.jpg", "ada/Tb/b.jpg");
    let (app, th) = app_with(what, &["ada", "ben"], &[(a1, (80, 60)), (a2, (80, 60)), (bn, (80, 60)), (b, (72, 54))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(a1, b, "saved"), (a2, b, "saved"), (bn, b, "saved")]);
    for (folder, with) in [("ben/B", "ada"), ("ada/A1", "ben"), ("ada/A2", "ben"), ("ada/Tb", "ben")] {
        let id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == folder).unwrap().0;
        let s = crate::sharing::Share {
            people: vec![(with.into(), if folder == "ben/B" { role } else { crate::sharing::Role::View })],
            ..Default::default()
        };
        crate::sharing::set(&app.store, crate::sharing::Item::Folder(&id), &s).unwrap();
    }
    {
        let ids = ids_of(&app);
        (app, ids)
    }
}

/// E19 (page side), seen by ada and by Ben: Ben's identical file stays and is never the one file
/// in ada's view; in Ben's view his own file is the one file and ada's files stay.
#[tokio::test]
async fn q1_bens_file_in_the_stack_stays_and_ben_never_sees_adas_going() {
    let (a1, a2, bn) = ("ada/A1/a.jpg", "ada/A2/a.jpg", "ben/B/a.jpg");
    let (app, ids) = with_bens_twin("lk-one-ben", crate::sharing::Role::View).await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[a1, a2, bn]), vec![json!("one"), json!("goes"), json!("stays")], "ada: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["goes"], json!([ids[a2]]), "ada: {g}");
    let (g, p) = fresh(&app, "ben", "a.jpg").await;
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[a1, a2, bn]), vec![json!("stays"), json!("stays"), json!("one")], "ben: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["goes"], json!([]), "ben: {g}");
    untouched(&app, &[a1, a2, bn]);
}

/// E20 (page side): a file shared with ada that she may even edit and bin is not hers: it stays.
/// A stack of only Ben's files keeps every file and names no one file for ada.
#[tokio::test]
async fn q1_a_shared_file_stays_and_a_stack_of_only_bens_files_is_untouched() {
    let (a1, a2, bn) = ("ada/A1/a.jpg", "ada/A2/a.jpg", "ben/B/a.jpg");
    let (app, ids) = with_bens_twin("lk-one-shared", crate::sharing::Role::Edit).await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[a1, a2, bn]), vec![json!("one"), json!("goes"), json!("stays")], "{g}");
    untouched(&app, &[a1, a2, bn]);

    let (b1, b2, b) = ("ben/B1/a.jpg", "ben/B2/a.jpg", "ada/Tb/b.jpg");
    let (app, th) = app_with("lk-one-only-ben", &["ada", "ben"], &[(b1, (80, 60)), (b2, (80, 60)), (b, (72, 54))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(b1, b, "saved"), (b2, b, "saved")]);
    share(&app, "ben/B1", "ada", true);
    share(&app, "ben/B2", "ada", true);
    let ids = ids_of(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "default"), json!("hard"), "setup: Ben's copy: {g}");
    assert_eq!(words(&stack(&p, "a.jpg"), &ids, &[b1, b2]), vec![Value::Null, Value::Null], "{g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["goes"], json!([]), "{g}");
    untouched(&app, &[b1, b2]);
}

/// P7, page side: every file of every copy is marked, and the marks are the plan: exactly one
/// "one" per kept stack, "goes" exactly for the plan's list, nothing for a binned copy. Four
/// identical files, one of them in a read-only folder (can't be binned: stays).
#[tokio::test]
async fn q1_the_page_answer_marks_each_file_stays_or_goes() {
    let (f1, f2, f3, f4, b) = ("ada/P1/a.jpg", "ada/P2/a.jpg", "ada/P3/a.jpg", "ada/P4ro8/a.jpg", "ada/Tb/b.jpg");
    let (app, th) = app_with("lk-one-page", &["ada"], &[(f1, (80, 60)), (f2, (80, 60)), (f3, (80, 60)), (f4, (80, 60)), (b, (72, 54))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(f1, b, "saved"), (f2, b, "saved"), (f3, b, "saved"), (f4, b, "saved")]);
    super::edits::set_read_only("ada/P4ro8");
    let ids = ids_of(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let st = stack(&p, "a.jpg");
    assert_eq!(st.len(), 4, "every file is listed: {g}");
    assert_eq!(words(&st, &ids, &[f1, f2, f3, f4]), vec![json!("one"), json!("goes"), json!("goes"), json!("stays")], "{g}");
    let plan = v3(&p, "a.jpg", "plan");
    let mut goes: Vec<String> = st.iter().filter(|(_, w)| **w == json!("goes")).map(|(i, _)| i.clone()).collect();
    goes.sort();
    let mut want: Vec<String> = plan["goes"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    want.sort();
    assert_eq!(goes, want, "the marks are the plan: {plan}");
    assert_eq!(plan["keeper"], json!(ids[f1]), "{plan}");
    // The binned copy's file says nothing.
    assert_eq!(stack(&p, "b.jpg").get(&ids[b]), Some(&Value::Null), "{g}");
    untouched(&app, &[f1, f2, f3, f4, b]);
}

/// D5: the stamp covers the one file and the files that go, so a page made before either
/// changed is refused by Keep ("This group changed"), never half-new. Control: loading again
/// with nothing changed gives the same stamp.
#[tokio::test]
async fn q1_the_stamp_changes_when_the_one_file_or_the_going_files_change() {
    let (x, y) = ("ada/St1/a.jpg", "ada/St2/a.jpg");
    let (app, ids) = stack_of_two("lk-one-stamp", x, y).await;
    let (g0, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["keeper"], json!(ids[x]), "setup: {g0}");
    let (g1, _) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(g0["stamp"], g1["stamp"], "control: nothing changed");
    // y is starred: it becomes the one file (nothing else the page judged on changed).
    star(&app, "ada", &ids[y]).await;
    let (g2, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["keeper"], json!(ids[y]), "{g2}");
    assert_ne!(g1["stamp"], g2["stamp"], "the one file changed");
    // x becomes a second name of y: it no longer goes.
    std::fs::remove_file(app.store.full(x)).unwrap();
    std::fs::hard_link(app.store.full(y), app.store.full(x)).unwrap();
    let (g3, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["goes"], json!([]), "{g3}");
    assert_ne!(g2["stamp"], g3["stamp"], "the files that go changed");
    untouched(&app, &[x, y]);
}

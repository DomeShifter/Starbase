//! Card 368 S3b-B (spec P5, P5a, P14, E6, E14, E29, E30): what Keep WOULD do with dates, places
//! and cameras, as the Look-alikes answer previews it (`v3.plan` of every copy), through the real
//! HTTP route. Nothing is written in this slice: every test ends on files and details files
//! being exactly where they were.
//!
//! `v3.plan` of a copy: `keeper` (the one file of the copy that would be written, null when it
//! is binned by default or not mine), `added` (missing details that would arrive: field, the
//! copy and file they come from, and the date itself), `replaced` (the earlier date that would
//! replace its later one, with the date it has now), `typed` (its date stands in its details
//! file: never touched) and `goes` (identical files that would go: always empty in this slice).

use super::lookalike_keep_moves_tests::{EXIF, set_side};
use super::lookalike_v3_tests::{app_with, group, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

pub(super) const B: &str = "ada/T/b.jpg";
/// The original's date, and the date of a later re-save.
pub(super) const OLD: &str = "2013-05-16T10:00:00";
const NEW: &str = "2019-06-03T10:00:00";

/// ada's a.jpg in `dir_a` (the bigger picture: the best copy, kept by default) and b.jpg in
/// ada/T, a re-save of it (binned by default). Returns a.jpg's path.
async fn two(what: &str, dir_a: &str) -> (Shared, String) {
    let a = format!("{dir_a}/a.jpg");
    let (app, th) = app_with(what, &["ada"], &[(a.as_str(), (80, 60)), (B, (72, 54))]).await;
    // The tests write details files and index rows by hand: no reader may re-read behind them.
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(&a, B, "saved")]);
    (app, a)
}

/// The group holding `name` as `user` sees it now (never a cached answer).
pub(super) async fn fresh(app: &Shared, user: &str, name: &str) -> (Value, HashMap<String, Value>) {
    super::lookalike_cache::changed(&app.store.root);
    group(app, user, name).await
}

/// Which of `paths` are in any Look-alikes group `user` sees now (never a cached answer). Card
/// 345 S4 (James 19 Dec): a picture shared with someone by name is only in their Shared with me,
/// never in their Look-alikes. Callers read a positive control the same way.
pub(super) async fn held(app: &Shared, user: &str, paths: &[&str]) -> Vec<String> {
    super::lookalike_cache::changed(&app.store.root);
    let ids = super::lookalike_keep_moves_tests::ids_of(app);
    let g = super::lookalike_v3_tests::checked_lookalikes(app, user, "/api/photos/lookalikes").await;
    assert_eq!(g.status, 200, "{user}: {}", g.json);
    let groups = g.json["groups"].to_string();
    paths.iter().filter(|p| groups.contains(&format!("\"{}\"", ids[**p]))).map(|p| p.to_string()).collect()
}

pub(super) fn v3(p: &HashMap<String, Value>, name: &str, field: &str) -> Value {
    p[name]["v3"][field].clone()
}

/// One date on its way: from which copy (its first file here), the date, and the date it replaces.
pub(super) fn date_from(p: &HashMap<String, Value>, name: &str, value: &str, was: Option<&str>) -> Value {
    let mut j = json!({"field": "date", "from": p[name]["id"], "file": p[name]["id"], "value": value});
    if let Some(w) = was {
        j["was"] = json!(w);
    }
    j
}

/// Nothing was written: both pictures are where they were and neither has a details file.
pub(super) fn untouched(app: &Shared, paths: &[&str]) {
    for p in paths {
        assert!(app.store.full(p).is_file(), "{p} is gone");
        assert!(!app.store.full(&format!("{p}.xmp")).exists(), "a details file was written for {p}");
    }
}

/// Onepage "Decided for you" (17 Dec): a kept copy whose own date is a camera's unset clock, in
/// the future or unreadable counts as having no date: the earliest date of its look-alikes is
/// shown arriving on it (as a fill, never as a replace).
#[tokio::test]
async fn a_kept_copy_whose_date_is_no_date_is_shown_as_filled() {
    let (app, a) = two("lk-giver-fill", "ada/T").await;
    for (what, own) in [("an unset clock", "1970-01-01T00:00:00"), ("a future date", "2099-01-01T10:00:00"), ("unreadable text", "not a date at all")]
    {
        meta(&app, &a, Some(own), None, None);
        meta(&app, B, Some(OLD), None, None);
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default")), (json!("keep"), json!("bin")), "setup, {what}: {g}");
        let plan = v3(&p, "a.jpg", "plan");
        assert_eq!(plan["keeper"], p["a.jpg"]["id"], "{what}: {plan}");
        assert_eq!(plan["added"], json!([date_from(&p, "b.jpg", OLD, None)]), "{what}: the date of b.jpg fills it: {plan}");
        assert_eq!(plan["replaced"], Value::Null, "{what}: a fill, never a replace: {plan}");
        assert_eq!(plan["typed"], json!(false), "{what}: {plan}");
        // The binned copy receives nothing and keeps no file.
        assert_eq!(v3(&p, "b.jpg", "plan"), json!({"keeper": null, "goes": [], "added": [], "replaced": null, "typed": false}), "{what}: {g}");
    }
    // Positive control: the same read shows no arrival when the kept copy has the date itself.
    meta(&app, &a, Some(OLD), None, None);
    let (_, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([]), "{:?}", p["a.jpg"]["v3"]);
    untouched(&app, &[&a, B]);
}

/// P14 (James Q4): an earlier date on a copy going to the Bin is shown replacing the kept copy's
/// later one, with the date it has now. Never a later date, never one of the same day.
#[tokio::test]
async fn an_earlier_date_on_a_binned_copy_is_shown_replacing_the_kept_copys() {
    let (app, a) = two("lk-giver-swap", "ada/T").await;
    meta(&app, &a, Some(NEW), None, None);
    meta(&app, B, Some(OLD), None, None);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default")), (json!("keep"), json!("bin")), "setup: {g}");
    let plan = v3(&p, "a.jpg", "plan");
    assert_eq!(plan["replaced"], date_from(&p, "b.jpg", OLD, Some(NEW)), "{plan}");
    assert_eq!(plan["added"], json!([]), "a replace is not also a fill: {plan}");
    // A later date on the binned copy replaces nothing.
    meta(&app, &a, Some(OLD), None, None);
    meta(&app, B, Some(NEW), None, None);
    let (_, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(
        (v3(&p, "a.jpg", "plan")["replaced"].clone(), v3(&p, "a.jpg", "plan")["added"].clone()),
        (Value::Null, json!([])),
        "later: {:?}",
        p["a.jpg"]["v3"]
    );
    // The same day, an earlier time: not replaced (E31).
    meta(&app, &a, Some("2013-05-16T18:00:00"), None, None);
    meta(&app, B, Some(OLD), None, None);
    let (_, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], Value::Null, "same day: {:?}", p["a.jpg"]["v3"]);
    untouched(&app, &[&a, B]);
}

/// E30 + the onepage line "A date you typed yourself is still never touched": a date that
/// stands in the kept copy's details file is never replaced, and never filled over even when it
/// looks like an unset clock.
#[tokio::test]
async fn a_date_in_the_kept_copys_details_file_is_never_touched() {
    let (app, a) = two("lk-giver-typed", "ada/T").await;
    meta(&app, &a, Some(NEW), None, None);
    meta(&app, B, Some(OLD), None, None);
    // Positive control: read from the picture, the later date would be replaced.
    let (_, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], date_from(&p, "b.jpg", OLD, Some(NEW)), "control: {:?}", p["a.jpg"]["v3"]);
    assert_eq!(v3(&p, "a.jpg", "plan")["typed"], json!(false));
    // The same date, now in the details file.
    set_side(&app, &a, &[(EXIF, "exif", "DateTimeOriginal", NEW)]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default")), (json!("keep"), json!("bin")), "setup: {g}");
    let plan = v3(&p, "a.jpg", "plan");
    assert_eq!((plan["typed"].clone(), plan["replaced"].clone(), plan["added"].clone()), (json!(true), Value::Null, json!([])), "{plan}");
    // Even a typed date that looks like an unset clock stays.
    let unset = "1970-01-01T00:00:00";
    set_side(&app, &a, &[(EXIF, "exif", "DateTimeOriginal", unset)]);
    meta(&app, &a, Some(unset), None, None);
    let (_, p) = fresh(&app, "ada", "a.jpg").await;
    let plan = v3(&p, "a.jpg", "plan");
    assert_eq!((plan["typed"].clone(), plan["replaced"].clone(), plan["added"].clone()), (json!(true), Value::Null, json!([])), "{plan}");
    let side = std::fs::read_to_string(app.store.full(&format!("{a}.xmp"))).unwrap();
    assert!(side.contains(unset), "the details file changed: {side}");
    assert!(!app.store.full(&format!("{B}.xmp")).exists() && app.store.full(B).is_file());
}

/// E14 (James Q5), the read-only answer: the kept copy's folder can't be written, so the date
/// can't reach it: the copy holding the date is Keep by default, and the page shows no arrival.
#[tokio::test]
async fn a_date_that_cannot_reach_a_read_only_kept_copy_keeps_its_own_copy() {
    // Positive control: the same scene in a folder that takes a write: b.jpg is binned by
    // default and its date arrives on a.jpg.
    let (app, a) = two("lk-giver-rw", "ada/RW368o").await;
    meta(&app, &a, None, None, None);
    meta(&app, B, Some(OLD), None, None);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(
        (v3(&p, "b.jpg", "default"), v3(&p, "a.jpg", "plan")["added"].clone()),
        (json!("bin"), json!([date_from(&p, "b.jpg", OLD, None)])),
        "control: {g}"
    );
    untouched(&app, &[&a, B]);

    let ro = "ada/RO368oFill";
    let (app, a) = two("lk-giver-ro", ro).await;
    meta(&app, &a, None, None, None);
    meta(&app, B, Some(OLD), None, None);
    super::edits::set_read_only(ro);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(
        (v3(&p, "a.jpg", "default"), v3(&p, "a.jpg", "receiver")),
        (json!("keep"), Value::Null),
        "setup: a.jpg is kept and can't be written: {g}"
    );
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("keep"), json!("holds:date")), "{g}");
    assert_eq!(v3(&p, "b.jpg", "moves_to"), Value::Null, "{g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([]), "nothing is promised to a copy that can't be written: {g}");
    assert_eq!(v3(&p, "b.jpg", "plan")["keeper"], p["b.jpg"]["id"], "{g}");
    untouched(&app, &[&a, B]);
}

/// E14, "or hold a later date": the read-only kept copy has a later date, which the binned
/// copy's earlier one can't replace: the copy holding the earlier date is Keep by default.
/// (Control: `an_earlier_date_on_a_binned_copy_is_shown_replacing_the_kept_copys`.)
#[tokio::test]
async fn an_earlier_date_that_cannot_replace_a_read_only_kept_copys_keeps_its_own_copy() {
    let ro = "ada/RO368oSwap";
    let (app, a) = two("lk-giver-ro-swap", ro).await;
    meta(&app, &a, Some(NEW), None, None);
    meta(&app, B, Some(OLD), None, None);
    super::edits::set_read_only(ro);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "a.jpg", "receiver")), (json!("keep"), Value::Null), "setup: {g}");
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("keep"), json!("holds:date")), "{g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], Value::Null, "{g}");
    // A later date on the other copy is no reason to keep it: binned by default as before.
    meta(&app, &a, Some(OLD), None, None);
    meta(&app, B, Some(NEW), None, None);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("bin"), json!("lesser")), "{g}");
    untouched(&app, &[&a, B]);
}

/// E6: someone else's copy may give a date; it never receives one, its date is never replaced
/// and it is never the file written. Seen by ada, the server's owner: Ben's folder is not shared,
/// so it is in her library and Ben's copy is in her group. Ben's view: ada's folder is shared
/// with him by name, so her copies are in no group of his (card 345 S4, James 19 Dec).
#[tokio::test]
async fn someone_elses_copy_gives_a_date_and_is_never_changed() {
    let (ben, mine, lesser) = ("ben/starbase-mounts/T/a.jpg", "ada/M/b.jpg", "ada/M/c.jpg");
    let (app, th) = app_with("lk-giver-ben", &["ada", "ben"], &[(ben, (80, 60)), (mine, (64, 48)), (lesser, (56, 42))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(ben, mine, "saved"), (ben, lesser, "saved"), (mine, lesser, "saved")]);
    super::lookalike_fill_tests::share(&app, "ada/M", "ben", true);
    let none = json!({"keeper": null, "goes": [], "added": [], "replaced": null, "typed": false});
    // Ben's copy and ada's kept copy have the later date, ada's binned copy the earlier one:
    // only ada's kept copy is shown changing.
    meta(&app, ben, Some(NEW), None, None);
    meta(&app, mine, Some(NEW), None, None);
    meta(&app, lesser, Some(OLD), None, None);
    let (g, p) = fresh(&app, "ada", "b.jpg").await;
    let defaults = [v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default"), v3(&p, "c.jpg", "default")];
    assert_eq!(defaults, [json!("hard"), json!("keep"), json!("bin")], "setup: {g}");
    assert_eq!(v3(&p, "b.jpg", "plan")["replaced"], date_from(&p, "c.jpg", OLD, Some(NEW)), "control: ada's own copy is replaced: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan"), none, "Ben's copy: {g}");
    // Ben's copy lacks a date that ada's copies have: it receives nothing.
    meta(&app, ben, None, None, None);
    let (g, p) = fresh(&app, "ada", "b.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan"), none, "Ben's copy lacks a date: {g}");
    // Ben's copy has the only date: it fills ada's kept copy.
    meta(&app, ben, Some(OLD), None, None);
    meta(&app, mine, None, None, None);
    meta(&app, lesser, None, None, None);
    let (g, p) = fresh(&app, "ada", "b.jpg").await;
    assert_eq!(v3(&p, "b.jpg", "plan")["added"], json!([date_from(&p, "a.jpg", OLD, None)]), "Ben's copy gives: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan"), none, "{g}");
    // Ben's own view: ada's copies are shared with him by name, so they are in no group of his
    // (positive control: the same read as ada holds all three).
    assert_eq!(held(&app, "ada", &[ben, mine, lesser]).await.len(), 3, "control: ada's read sees the three copies");
    assert_eq!(held(&app, "ben", &[ben, mine, lesser]).await, Vec::<String>::new(), "ada's copies in Ben's Look-alikes");
    untouched(&app, &[ben, mine, lesser]);
}

//! Card 368 S3c: the three follow-ups of the data review of the giver preview (#1208), through
//! the real HTTP route. Nothing is written by the page: every test ends on files and details
//! files being exactly where they were.
//!
//! 1. A copy whose details are still being read gives nothing, receives nothing and is never the
//!    reason another copy is kept ("holds:...").
//! 2. A date that is no date (a camera's never-set clock, a date in the future, text that does
//!    not read) is never a reason to keep the copy that carries it.
//! 3. Working out the answer reads the details file of each copy's kept file once.

use super::lookalike_giver_tests::{B, OLD, date_from, fresh, untouched, v3};
use super::lookalike_v3_tests::{app_with, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

/// The plan of a copy that neither gives, receives nor keeps a file.
fn no_plan() -> Value {
    json!({"keeper": null, "goes": [], "added": [], "replaced": null, "typed": false})
}

/// ada's a.jpg in `dir_a` (the bigger picture: the best copy, kept by default) and b.jpg in
/// ada/T, a re-save of it (binned by default). Returns a.jpg's path and each file's thumbnail.
async fn two(what: &str, dir_a: &str) -> (Shared, String, HashMap<String, String>) {
    let a = format!("{dir_a}/a.jpg");
    let (app, th) = app_with(what, &["ada"], &[(a.as_str(), (80, 60)), (B, (72, 54))]).await;
    // The tests write index rows by hand: no reader may re-read behind them.
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(&a, B, "saved")]);
    (app, a, th)
}

/// The picture `thumb` is "still being read": its marks are not stored yet, as before the marks
/// worker has got to it. The worker is told it failed on it often enough to leave it alone, so
/// the state stays for the whole test. Returns the marks version to put back with [`read_again`].
pub(super) fn still_reading(app: &Shared, thumb: &str) -> Option<i64> {
    let svc = service(&app.store).unwrap();
    svc.marks_tries.lock().unwrap_or_else(|e| e.into_inner()).insert(thumb.to_string(), super::lookalike::MARKS_TRIES);
    svc.with_db(|ix| {
        let was: Option<i64> = ix.conn().query_row("SELECT marks_version FROM lookalike_shot WHERE thumb = ?1", [thumb], |r| r.get(0)).unwrap();
        assert!(was.is_some(), "setup: the picture's marks were stored");
        assert_eq!(ix.conn().execute("UPDATE lookalike_shot SET marks_version = NULL WHERE thumb = ?1", [thumb]).unwrap(), 1);
        was
    })
}

/// The picture `thumb` is read again: its marks version is back.
fn read_again(app: &Shared, thumb: &str, version: Option<i64>) {
    let svc = service(&app.store).unwrap();
    svc.with_db(|ix| {
        let q = "UPDATE lookalike_shot SET marks_version = ?2 WHERE thumb = ?1";
        assert_eq!(ix.conn().execute(q, rusqlite::params![thumb, version]).unwrap(), 1);
    });
}

/// E7 (data review of #1208, MUST): a copy whose details are still being read gives nothing:
/// its date is not shown arriving on the kept copy. Once it is read, the same answer shows it.
/// The other way round, a kept copy still being read receives nothing and is not the file
/// that would be written.
#[tokio::test]
async fn a_copy_still_being_read_gives_nothing_and_receives_nothing() {
    let (app, a, th) = two("s368p-reading", "ada/T").await;
    meta(&app, &a, None, None, None);
    meta(&app, B, Some(OLD), None, None);
    // Positive control: both read, b.jpg's date is shown arriving on a.jpg.
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default")), (json!("keep"), json!("bin")), "setup: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "b.jpg", OLD, None)]), "control: {g}");

    // b.jpg is still being read: it stays (never binned on a guess) and gives nothing.
    let was = still_reading(&app, &th[B]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "hard")), (json!("hard"), json!("reading")), "setup: b.jpg is still being read: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([]), "a copy still being read gave its date: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], Value::Null, "{g}");
    assert_eq!(v3(&p, "b.jpg", "plan"), no_plan(), "a copy still being read: {g}");
    assert_eq!(v3(&p, "b.jpg", "moves_to"), Value::Null, "{g}");

    // Read again: the same request shows the date arriving again (the state above was the cause).
    read_again(&app, &th[B], was);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "b.jpg", OLD, None)]), "read again: {g}");

    // The kept copy is the one still being read: it receives nothing and no file of it is written.
    let was = still_reading(&app, &th[&a]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "a.jpg", "hard")), (json!("hard"), json!("reading")), "setup: a.jpg is still being read: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan"), no_plan(), "a copy still being read received a date: {g}");
    read_again(&app, &th[&a], was);
    untouched(&app, &[&a, B]);
}

/// E7 + E14: a copy still being read is never a reason to keep another copy, and is itself never
/// kept "because it holds a date": nothing is decided from details that are not read yet.
/// (Control: read, its date can't reach the read-only kept copy and it is Keep, "holds:date".)
#[tokio::test]
async fn a_copy_still_being_read_holds_nothing() {
    let ro = "ada/RO368pReading";
    let (app, a, th) = two("s368p-reading-ro", ro).await;
    meta(&app, &a, None, None, None);
    meta(&app, B, Some(OLD), None, None);
    super::edits::set_read_only(ro);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("keep"), json!("holds:date")), "control: {g}");

    still_reading(&app, &th[B]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("hard"), json!("hard")), "{g}");
    assert_eq!(v3(&p, "b.jpg", "hard"), json!("reading"), "{g}");
    assert_eq!((v3(&p, "a.jpg", "plan")["added"].clone(), v3(&p, "b.jpg", "plan")), (json!([]), no_plan()), "{g}");
    untouched(&app, &[&a, B]);
}

/// Data review of #1208 (SHOULD): the kept copy can't be written, and the copy going to the Bin
/// carries a date that is no date (a camera's never-set clock, a date in the future, text that
/// does not read). Such a date is never given, so it is no reason to keep its copy: binned by
/// default as a lesser copy, never "holds:date".
/// (Control: with a real date the same copy is Keep by default, "holds:date".)
#[tokio::test]
async fn a_date_that_is_no_date_is_no_reason_to_keep_its_copy() {
    let ro = "ada/RO368pJunk";
    let (app, a, _) = two("s368p-junk-ro", ro).await;
    super::edits::set_read_only(ro);
    meta(&app, &a, None, None, None);
    meta(&app, B, Some(OLD), None, None);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(
        (v3(&p, "a.jpg", "default"), v3(&p, "a.jpg", "receiver")),
        (json!("keep"), Value::Null),
        "setup: a.jpg is kept and can't be written: {g}"
    );
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("keep"), json!("holds:date")), "control: {g}");
    for (what, junk) in
        [("an unset clock", "1970-01-01T00:00:00"), ("a future date", "2099-01-01T10:00:00"), ("unreadable text", "not a date at all")]
    {
        meta(&app, B, Some(junk), None, None);
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("bin"), json!("lesser")), "{what}: {g}");
        assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([]), "{what}: {g}");
    }
    // A place beside the junk date is still held: only the date stopped counting.
    meta(&app, B, Some("1970-01-01T00:00:00"), Some((52.5, -2.5)), None);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("keep"), json!("holds:place")), "{g}");
    untouched(&app, &[&a, B]);
}

/// Data review of #1208 (SHOULD, cost): working out the answer reads the details file of each
/// copy's kept file ONCE: the one read says both whether the file can take details and whether
/// its date stands in its details file. (Before: twice, once for each question.)
#[tokio::test]
async fn the_kept_files_details_file_is_read_once_per_answer() {
    let (app, a, _) = two("s368p-once", "ada/Once368p").await;
    meta(&app, &a, None, None, None);
    meta(&app, B, Some(OLD), None, None);
    let me = super::lookalike_keep::owner(&app.store.root, "ada");
    // A first answer, so that the one measured below is a plain re-work.
    fresh(&app, "ada", "a.jpg").await;
    // Each test has its own folder on disk, but the paths inside it repeat ("ada/T/b.jpg"):
    // the count is kept per library.
    let reads = |p: &str| super::edits::details_reads(&app.store.root, p);
    let (built, read_a, read_b) = (super::lookalike_cache::computes(&me), reads(&a), reads(B));
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let built = super::lookalike_cache::computes(&me) - built;
    assert!(built >= 1, "the answer was not worked out again: the count below would mean nothing");
    assert_eq!(v3(&p, "a.jpg", "plan")["keeper"], p["a.jpg"]["id"], "setup: a.jpg is the file that would be written: {g}");
    // Card 390 S3b: the first answer kept what it read ("no details file") in the index, so an
    // unchanged re-work reads neither details file.
    assert_eq!((reads(&a), reads(B)), (read_a, read_b), "an unchanged re-work read a details file again");
    // The rows now record another details file (as the walk does when one appears): each answer
    // reads each ONCE again.
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute("UPDATE photos SET side = '1-1' WHERE path IN (?1, ?2)", [a.as_str(), B]).unwrap());
    let (built, read_a, read_b) = (super::lookalike_cache::computes(&me), reads(&a), reads(B));
    fresh(&app, "ada", "a.jpg").await;
    let built = super::lookalike_cache::computes(&me) - built;
    assert!(built >= 1, "the answer was not worked out again: the count below would mean nothing");
    // The meter moves: the kept file was read at all.
    assert!(reads(&a) > read_a, "the count never moved: the meter is broken");
    assert_eq!((reads(&a) - read_a) as u64, built, "a.jpg's details file: reads in {built} working(s)-out");
    assert_eq!((reads(B) - read_b) as u64, built, "b.jpg's details file: reads in {built} working(s)-out");
    untouched(&app, &[&a, B]);
}

/// The one read keeps both answers it replaced, failing closed: a kept file whose details file
/// can't be read (here: a link where the details file should be, never followed) can't take
/// details (no receiver, nothing shown arriving) AND its date counts as typed (never touched).
/// The date that can't reach it keeps its own copy. (Control: the same scene before the link.)
#[tokio::test]
async fn a_details_file_that_cannot_be_read_takes_nothing_and_counts_as_typed() {
    let (app, a, _) = two("s368p-unreadable", "ada/Link368p").await;
    meta(&app, &a, None, None, None);
    meta(&app, B, Some(OLD), None, None);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "receiver"), p["a.jpg"]["id"], "control: a.jpg can take details: {g}");
    let plan = v3(&p, "a.jpg", "plan");
    assert_eq!((plan["added"].clone(), plan["typed"].clone()), (json!([date_from(&p, "b.jpg", OLD, None)]), json!(false)), "control: {g}");

    let side = app.store.full(&format!("{a}.xmp"));
    std::os::unix::fs::symlink(app.store.full(B), &side).unwrap();
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    // The whole copy stays as "its details could not be checked": no receiver, no file written.
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "a.jpg", "hard")), (json!("hard"), json!("unchecked")), "{g}");
    assert_eq!(v3(&p, "a.jpg", "receiver"), Value::Null, "a file whose details file can't be read was promised details: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan"), json!({"keeper": null, "goes": [], "added": [], "replaced": null, "typed": true}), "{g}");
    // The copy holding the date is not sent to the Bin on the strength of a.jpg.
    assert_ne!(v3(&p, "b.jpg", "default"), json!("bin"), "{g}");
    // Nothing was written: the link is still a link, and both pictures are there.
    assert!(side.symlink_metadata().unwrap().file_type().is_symlink(), "the link was replaced");
    assert!(app.store.full(&a).is_file() && app.store.full(B).is_file());
    untouched(&app, &[B]);
}

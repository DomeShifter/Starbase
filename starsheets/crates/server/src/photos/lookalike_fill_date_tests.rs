//! Card 368 S4a-4 (spec E2 and its Time row: "The file's saved date is never used as date
//! taken"): the Look-alikes page and a filling Keep (`"fill": 2`) read a copy's date from ONE
//! source, its real taken date. The photos index also holds the date a picture was last SAVED
//! (EXIF DateTime) when it records no taken date; the page used to show that as the copy's
//! date while Keep, reading the disk, saw none, so every Keep of such a group was refused with
//! "This group changed". Every test goes through the real HTTP route, with the index rows as
//! the reader left them.

use super::lookalike_fill_tests::{date_of, id, keep_fill};
use super::lookalike_giver_tests::{OLD, date_from, fresh, v3};
use super::lookalike_keep_moves_tests::{EXIF, binned, set_side, side_of};
use super::lookalike_v3_tests::{app_with_bytes, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

pub(super) const A: &str = "ada/T/a.jpg";
pub(super) const B: &str = "ada/T/b.jpg";
/// When the kept copy was last saved, as EXIF writes it and as the index stores it.
pub(super) const SAVED_EXIF: &str = "2019:06:03 10:00:00";
pub(super) const SAVED: &str = "2019-06-03T10:00:00";
/// The lesser copy's real taken date, as EXIF writes it (`OLD`).
pub(super) const OLD_EXIF: &str = "2013:05:16 10:00:00";

/// `jpeg` with an EXIF block that holds ONLY the saved date (DateTime): no taken date.
pub(super) fn saved_only(jpeg: &[u8], date: &str) -> Vec<u8> {
    assert_eq!(date.len(), 19, "an EXIF date");
    let mut tiff = vec![b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x32, 0, 2, 0, 0, 0, 20, 0, 0, 0, 26, 0, 0, 0, 0];
    tiff.extend(date.as_bytes());
    tiff.push(0);
    with_exif(jpeg, &tiff)
}

/// `jpeg` with a real taken date (and the camera `exif_block` names).
pub(super) fn taken(jpeg: &[u8], date: &str) -> Vec<u8> {
    with_exif(jpeg, &exif_block(1, date, None))
}

pub(super) fn in_index(app: &Shared, path: &str) -> Option<String> {
    service(&app.store).unwrap().with_db(|ix| ix.conn().query_row("SELECT taken FROM photos WHERE path = ?1", [path], |r| r.get(0)).unwrap())
}

/// a.jpg (the bigger picture: kept by default) and b.jpg (its re-save: binned by default), both
/// ada's, read by the real reader; no reader re-reads behind the test.
pub(super) async fn two(what: &str, a: Vec<u8>, b: Vec<u8>) -> Shared {
    let (app, th) = app_with_bytes(what, &["ada"], &[(A, a), (B, b)], None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(A, B, "saved")]);
    app
}

/// The date the page shows for the copy `name` (its `v3.details.date`).
pub(super) fn page_date(p: &HashMap<String, Value>, name: &str) -> Value {
    v3(p, name, "details")["date"].clone()
}

/// The dates the page shows arriving on the copy `name` (`v3.plan.added`, its date rows only:
/// `exif_block` also names a camera, which arrives as it always did).
pub(super) fn dates_added(p: &HashMap<String, Value>, name: &str) -> Vec<Value> {
    let added = v3(p, name, "plan")["added"].clone();
    added.as_array().expect("a plan").iter().filter(|a| a["field"] == "date").cloned().collect()
}

/// The MUST of the #1215 review. The kept copy records only when it was saved; the lesser
/// copy records nothing. The page shows no date for the kept copy and Keep, reading the disk,
/// agrees: the group is kept, never "This group changed". No date is written anywhere.
#[tokio::test]
async fn a_saved_date_is_not_a_date_taken_and_keep_agrees_with_the_page() {
    let app = two("lk-date-agree", saved_only(&jpeg(&halves(80, 60)), SAVED_EXIF), jpeg(&halves(72, 54))).await;
    assert_eq!(in_index(&app, A).as_deref(), Some(SAVED), "setup: the index holds the saved date as its date");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(page_date(&p, "a.jpg"), Value::Null, "the saved date is not shown as the date taken: {g}");
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "a.jpg", "plan")["added"].clone()), (json!("bin"), json!([])), "{g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "the page and Keep read the same date: {}", r.json);
    assert_eq!(side_of(&app, A), None, "nothing arrived, so nothing was written");
}

/// A kept copy that records only its saved date HAS no date: the lesser copy's real taken
/// date arrives on it, on the page and in Keep alike, and that is the date written.
#[tokio::test]
async fn a_kept_copy_with_only_a_saved_date_is_filled_with_the_real_date() {
    let app = two("lk-date-fill", saved_only(&jpeg(&halves(80, 60)), SAVED_EXIF), taken(&jpeg(&halves(72, 54)), OLD_EXIF)).await;
    let own = in_index(&app, B).unwrap_or_default();
    assert!(own.starts_with(OLD), "setup: the reader read b.jpg's taken date: {own}");
    assert_eq!(in_index(&app, A).as_deref(), Some(SAVED), "setup: the index holds a.jpg's saved date");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(dates_added(&p, "a.jpg"), vec![date_from(&p, "b.jpg", &own, None)], "the real date is shown arriving: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], Value::Null, "a saved date is not a date to replace: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, A), Some(own), "exactly the date the page showed is written");
}

/// A copy that records only its saved date gives nothing: the kept copy stays without a date
/// (spec E2: "No copy records a date"), and Keep agrees.
#[tokio::test]
async fn a_saved_date_is_never_given_to_a_kept_copy() {
    let app = two("lk-date-nogive", jpeg(&halves(80, 60)), saved_only(&jpeg(&halves(72, 54)), SAVED_EXIF)).await;
    assert_eq!(in_index(&app, B).as_deref(), Some(SAVED), "setup: the index holds b.jpg's saved date");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((page_date(&p, "b.jpg"), v3(&p, "a.jpg", "plan")["added"].clone()), (Value::Null, json!([])), "{g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(side_of(&app, A), None, "a saved date was written as the date taken");
}

/// A date typed for the kept copy (it stands in its details file) is never touched, also when
/// it looks wrong (here: in the future) and the picture itself records only a saved date. The
/// lesser copy's real date does not arrive, on the page or in Keep.
#[tokio::test]
async fn a_typed_date_is_never_replaced_on_a_copy_with_a_saved_date() {
    const TYPED: &str = "2099-01-01T09:00:00";
    let app = two("lk-date-typed", saved_only(&jpeg(&halves(80, 60)), SAVED_EXIF), taken(&jpeg(&halves(72, 54)), OLD_EXIF)).await;
    set_side(&app, A, &[(EXIF, "exif", "DateTimeOriginal", TYPED)]);
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute("UPDATE photos SET taken = ?2 WHERE path = ?1", [A, TYPED]).unwrap());
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let plan = v3(&p, "a.jpg", "plan");
    assert_eq!((dates_added(&p, "a.jpg"), plan["replaced"].clone()), (vec![], Value::Null), "no date arrives on a typed date: {g}");
    assert_eq!(page_date(&p, "a.jpg"), json!(TYPED), "the typed date is the copy's date: {g}");
    assert_eq!(v3(&p, "b.jpg", "default"), json!("bin"), "setup: b.jpg goes by default: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, A).as_deref(), Some(TYPED), "the typed date was touched: {}", r.json);
    // Control: the same scene without the typed date takes the real date (the test above).
}

/// What the page knows about a file's own date is kept per file and read again when the file
/// changes: a.jpg first records a real taken date, then is saved again with only a saved date
/// of the same day and time. The page stops showing it as taken. An unchanged file is not
/// read again for the next answer.
#[tokio::test]
async fn a_files_date_is_read_once_and_again_when_the_file_changes() {
    let app = two("lk-date-cache", taken(&jpeg(&halves(80, 60)), OLD_EXIF), jpeg(&halves(72, 54))).await;
    let own = in_index(&app, A).unwrap_or_default();
    assert!(own.starts_with(OLD), "setup: {own}");
    let reads = || super::real_taken::reads(&app.store.root, A);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(page_date(&p, "a.jpg"), json!(own), "a real taken date is shown: {g}");
    let first = reads();
    assert!(first >= 1, "setup: the page read a.jpg's own date");
    let (_, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((page_date(&p, "a.jpg"), reads()), (json!(own), first), "an unchanged file is not read again");
    // Saved again: the same moment, now only as its saved date. The index row as the reader
    // would leave it (same date text, the new size and time).
    let bytes = saved_only(&jpeg(&halves(80, 60)), OLD_EXIF);
    std::fs::write(app.store.full(A), &bytes).unwrap();
    service(&app.store).unwrap().with_db(|ix| {
        let q = "UPDATE photos SET size = ?2, mtime_ns = mtime_ns + 1, taken = ?3 WHERE path = ?1";
        assert_eq!(ix.conn().execute(q, rusqlite::params![A, bytes.len() as i64, OLD]).unwrap(), 1);
    });
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(page_date(&p, "a.jpg"), Value::Null, "the changed file was read again: {g}");
    assert_eq!(reads(), first + 1, "one more read, of the changed file");
}

/// A copy whose picture can't be opened when the page is worked out gives nothing and takes
/// nothing (not known is never "it records a date"). Control: readable, its date arrives.
#[tokio::test]
async fn a_copy_that_cant_be_read_gives_no_date() {
    let app = two("lk-date-blind", jpeg(&halves(80, 60)), taken(&jpeg(&halves(72, 54)), OLD_EXIF)).await;
    let own = in_index(&app, B).unwrap_or_default();
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(dates_added(&p, "a.jpg"), vec![date_from(&p, "b.jpg", &own, None)], "control: the date arrives: {g}");
    let kept = std::fs::read(app.store.full(B)).unwrap();
    std::fs::remove_file(app.store.full(B)).unwrap();
    // A new file at the path, so nothing kept from the read above answers for it.
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute("UPDATE photos SET mtime_ns = mtime_ns + 1 WHERE path = ?1", [B]).unwrap());
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([]), "a copy that can't be read gave its date or its camera: {g}");
    std::fs::write(app.store.full(B), kept).unwrap();
}

/// The cost of the date read for the pictures of the groups of a 100,000 picture library with
/// 3% of it in groups: 3,000 files of 300 KB each (hard links to one file, so the disk is not
/// measured, only the opening, the header read and the EXIF read), first with nothing kept
/// (cold), then again (warm: nothing is read). The lead's budget (18 Dec): cold under 2 s, warm
/// under 50 ms. Measured 18 Dec on the build box (test build): cold 113 ms, warm 0.39 ms.
/// A timing test: run by hand only.
#[tokio::test]
#[ignore]
async fn measure_the_date_read_of_3000_group_files() {
    const N: usize = 3000;
    let app = two("lk-date-measure", saved_only(&jpeg(&halves(80, 60)), SAVED_EXIF), jpeg(&halves(72, 54))).await;
    let row = service(&app.store).unwrap().rows("", true).into_iter().find(|r| r.path == A).expect("a.jpg's row");
    let mut big = saved_only(&jpeg(&halves(80, 60)), SAVED_EXIF);
    big.resize(300 << 10, 0);
    std::fs::write(app.store.full("ada/T/big.jpg"), &big).unwrap();
    let rows: Vec<_> = (0..N)
        .map(|i| {
            let path = format!("ada/T/m{i}.jpg");
            std::fs::hard_link(app.store.full("ada/T/big.jpg"), app.store.full(&path)).unwrap();
            // The row as the index holds it: the file's own size and time (card 368 S4a-5: an
            // answer is kept only for the file the row describes).
            let m = std::fs::metadata(app.store.full(&path)).unwrap();
            let mtime_ns = std::os::unix::fs::MetadataExt::mtime(&m) * 1_000_000_000 + std::os::unix::fs::MetadataExt::mtime_nsec(&m);
            super::index::Row { path, size: m.len(), mtime_ns, ..row.clone() }
        })
        .collect();
    let run = || {
        let t = std::time::Instant::now();
        let n = rows.iter().filter(|r| super::real_taken::saved_only(&app.store, r) == Some(true)).count();
        (n, t.elapsed())
    };
    let (cold_n, cold) = run();
    let mut warm: Vec<std::time::Duration> = (0..12).map(|_| run().1).collect();
    warm.sort();
    assert_eq!((cold_n, super::real_taken::reads(&app.store.root, "ada/T/m0.jpg")), (N, 1), "every file read once, each a saved date");
    println!("MEASURE {N} files of 300 KB: cold {cold:?}; warm median {:?} (min {:?}, max {:?}, 12 runs)", warm[6], warm[0], warm[11]);
    assert!(cold.as_millis() < 2000 && warm[6].as_millis() < 50, "over the budget: cold {cold:?}, warm {:?}", warm[6]);
}

//! Card 368 S4a-1, the freshness half (spec M9, D2): a filling Keep (`"fill": 2`) writes only
//! what the page showed. The server works the plan out again from the disk under the person's
//! Keep lock and refuses the WHOLE Keep with "This group changed" (nothing written, nothing
//! binned) when a copy's details are not what the page showed, or when its own arrivals differ
//! from the list the app sent. Every refusal test also runs the same scene unbroken (the
//! positive control: the same reads see the date arrive). Through the real HTTP route.
//! (Givers that go away, a copy still being read and sixty copies are slice S4a-2.)

use super::http::send;
use super::lookalike_fill_tests::{NEW, date_of, fill_body, four_held, give, id, keep_fill, shown};
use super::lookalike_giver_tests::{OLD, date_from, fresh, v3};
use super::lookalike_keep_moves_tests::{EXIF, KEEP, binned, set_side, side_of};
use super::lookalike_v3_tests::{app_with_bytes, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const CHANGED: &str = "This group changed";

/// The Keep was refused whole: the group's own words, and no file in `kept` has a details file.
pub(super) fn refused_whole(app: &Shared, r: &super::http::Got, kept: &[&str], still_there: &[&str], what: &str) {
    assert_eq!(r.status, 409, "{what}: {}", r.json);
    assert!(r.json["error"].as_str().unwrap_or("").contains(CHANGED), "{what}: {}", r.json);
    for k in kept {
        assert_eq!(side_of(app, k), None, "{what}: {k} was written by a refused Keep");
    }
    for f in still_there {
        assert!(app.store.full(f).is_file(), "{what}: {f} was binned by a refused Keep");
    }
    // Card 368 S4a-3 (carried from the S4a-2 review): it left nothing to undo and nothing in
    // the Bin. Every scene calls this before any Keep of its library went through, so there is
    // no record at all; `p5_exact_group_fills...` shows the same two reads see a Keep that did.
    assert_eq!(undo_records(app), 0, "{what}: a refused Keep left an undo record");
    let bin = bin_text(app);
    for f in kept.iter().chain(still_there) {
        assert!(!bin.contains(&format!("\"{f}\"")), "{what}: {f} is in the Bin's records after a refused Keep: {bin}");
    }
}

/// How many Keeps can be undone in this library, whoever made them: the records of every
/// `keep-undo-*.json`. A records folder or file that can't be read fails the test, it never
/// counts as "none".
pub(super) fn undo_records(app: &Shared) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir(app.store.meta()).expect("the library's records folder") {
        let p = e.expect("an entry of the records folder").path();
        let name = p.file_name().and_then(|f| f.to_str()).unwrap_or_default().to_string();
        if name.starts_with("keep-undo-") && name.ends_with(".json") {
            let v: Value = serde_json::from_slice(&std::fs::read(&p).expect("an undo file")).expect("an undo file is JSON");
            n += v["records"].as_array().expect("an undo file lists its records").len();
        }
    }
    n
}

/// The Bin's records as saved (every space), as text: a binned file's own path stands in it.
pub(super) fn bin_text(app: &Shared) -> String {
    Value::Object(app.store.test_bin_records()).to_string()
}

/// M9: the page was made before b.jpg's date was read (the index has none), so it showed
/// nothing arriving. The picture itself records a date: Keep reads it from the disk, sees more
/// than the page showed and refuses. Control: once the page shows the date, the same Keep fills.
#[tokio::test]
async fn p5_a_file_read_after_the_page_loaded_refuses_the_keep() {
    let (a, b) = ("ada/T/a.jpg", "ada/T/b.jpg");
    let dated = with_exif(&jpeg(&halves(72, 54)), &exif_block(1, "2013:05:16 10:00:00", None));
    let (app, th) = app_with_bytes("lk-fresh-late", &["ada"], &[(a, jpeg(&halves(80, 60))), (b, dated)], None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(a, b, "saved")]);
    // What the reader stored for b.jpg (its date, and the camera the same EXIF names), then
    // the index as it was before b.jpg was read: none of it.
    type Read = (Option<String>, Option<String>, Option<String>);
    let set = |v: &Read| {
        service(&app.store).unwrap().with_db(|ix| {
            let q = "UPDATE photos SET taken = ?2, make = ?3, model = ?4 WHERE path = ?1";
            assert_eq!(ix.conn().execute(q, rusqlite::params![b, v.0, v.1, v.2]).unwrap(), 1);
        });
    };
    let read: Read = service(&app.store).unwrap().with_db(|ix| {
        ix.conn().query_row("SELECT taken, make, model FROM photos WHERE path = ?1", [b], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
    });
    // The date as the reader stored it (with the time zone it gives a picture's own date).
    let own = read.0.clone().unwrap_or_default();
    assert!(own.starts_with(OLD), "setup: the reader read b.jpg's own date: {own}");
    set(&(None, None, None));
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "a.jpg", "plan")["added"].clone()), (json!("bin"), json!([])), "setup: nothing shown: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    refused_whole(&app, &r, &[a], &[a, b], "a date the page never showed");
    // Control: the page has read b.jpg and shows its date arriving.
    set(&read);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let added = v3(&p, "a.jpg", "plan")["added"].clone();
    assert!(added.as_array().is_some_and(|l| l.contains(&date_from(&p, "b.jpg", &own, None))), "control setup: the date is shown: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "control: {}", r.json);
    assert_eq!(date_of(&app, a), Some(own), "control: the shown date is written");
}

/// M9: a detail the page never showed refuses the Keep also when nothing would be written:
/// both kept copies have a date of their own, and b.jpg's details file holds a date the index
/// (so the page) does not know. Binning b.jpg would bin a date he never saw. Control: once the
/// page knows the date, the same Keep goes through.
#[tokio::test]
async fn p5_a_detail_the_page_never_showed_refuses_even_when_nothing_would_arrive() {
    let app = four_held("lk-fresh-unseen").await;
    give(&app, "ada/T/a.jpg", NEW);
    give(&app, "ada/T/c.jpg", NEW);
    set_side(&app, "ada/T/b.jpg", &[(EXIF, "exif", "DateTimeOriginal", OLD)]);
    let kept = (side_of(&app, "ada/T/a.jpg"), side_of(&app, "ada/T/c.jpg"));
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(shown(&g), Vec::<Value>::new(), "setup: nothing is shown arriving: {g}");
    let (b, d) = (id(&p, "b.jpg"), id(&p, "d.jpg"));
    let r = keep_fill(&app, "ada", &g, &[&b, &d]).await;
    refused_whole(&app, &r, &[], &["ada/T/b.jpg", "ada/T/d.jpg"], "a date the page never showed, nothing to write");
    assert_eq!((side_of(&app, "ada/T/a.jpg"), side_of(&app, "ada/T/c.jpg")), kept, "the kept copies' details files are untouched");
    meta(&app, "ada/T/b.jpg", Some(OLD), None, None);
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(shown(&g), Vec::<Value>::new(), "control setup: still nothing arrives: {g}");
    let r = keep_fill(&app, "ada", &g, &[&b, &d]).await;
    assert_eq!(r.status, 200, "control: {}", r.json);
    assert!(binned(&r.json).contains(&b), "control: b.jpg is binned once the page knows its date: {}", r.json);
}

/// M9: the page showed b.jpg giving one date (the index's) while its details file holds
/// another: the value Keep would write is not the value shown, so the Keep is refused. Control:
/// once the page shows the date that is on the disk, the same Keep writes it.
#[tokio::test]
async fn p5_a_date_the_page_showed_differently_refuses_the_keep() {
    let app = four_held("lk-fresh-value").await;
    give(&app, "ada/T/b.jpg", OLD);
    meta(&app, "ada/T/b.jpg", Some(NEW), None, None);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "b.jpg", NEW, None)]), "setup: the page shows the index's date: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    refused_whole(&app, &r, &["ada/T/a.jpg", "ada/T/c.jpg"], &["ada/T/b.jpg", "ada/T/d.jpg"], "another date than the page showed");
    meta(&app, "ada/T/b.jpg", Some(OLD), None, None);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!(r.status, 200, "control: {}", r.json);
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(OLD), "control: the date shown is the date written");
}

/// D2: the app's list of the arrivals it showed must equal the server's own, or the Keep is
/// refused: an empty list, the wrong giver, the wrong receiver, one arrival too many. Control:
/// the right list goes through.
#[tokio::test]
async fn p5_the_apps_shown_arrivals_must_match_or_it_is_refused() {
    let app = four_held("lk-fresh-shown").await;
    give(&app, "ada/T/b.jpg", OLD);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let [a, b, c, d] = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"].map(|n| id(&p, n));
    let right = shown(&g);
    assert_eq!(right.len(), 2, "setup: the date arrives on a.jpg and on c.jpg: {g}");
    let arrival = |to: &str, field: &str, from: &str| json!({"to": to, "field": field, "from": from});
    let wrong: Vec<(&str, Vec<Value>)> = vec![
        ("nothing shown", vec![]),
        ("one arrival missing", vec![arrival(&a, "date", &b)]),
        ("the wrong giver", vec![arrival(&a, "date", &d), arrival(&c, "date", &b)]),
        ("the wrong receiver", vec![arrival(&a, "date", &b), arrival(&d, "date", &b)]),
        ("the wrong detail", vec![arrival(&a, "place", &b), arrival(&c, "date", &b)]),
        ("one arrival too many", [right.clone(), vec![arrival(&a, "camera", &b)]].concat()),
        ("one arrival twice", [right.clone(), right[..1].to_vec()].concat()),
    ];
    for (what, list) in &wrong {
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &fill_body(&g, &[&b, &d], list)).await;
        refused_whole(&app, &r, &["ada/T/a.jpg", "ada/T/c.jpg"], &["ada/T/b.jpg", "ada/T/d.jpg"], what);
    }
    // A body with the flag and no list at all is refused too, and so is a list that is no list.
    for (what, list) in
        [("no shown list", Value::Null), ("a shown list that is no list", json!("all")), ("an entry that is no arrival", json!([7, 8]))]
    {
        let mut body = json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": [b, d], "chosen": [], "fill": 2});
        if !list.is_null() {
            body["shown"] = list;
        }
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await;
        refused_whole(&app, &r, &["ada/T/a.jpg", "ada/T/c.jpg"], &["ada/T/b.jpg", "ada/T/d.jpg"], what);
    }
    // Control: the right list (a refusal changed nothing, so the page's stamp still holds).
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &fill_body(&g, &[&b, &d], &right)).await;
    assert_eq!((r.status, binned(&r.json).len()), (200, 2), "control: {}", r.json);
    assert_eq!((date_of(&app, "ada/T/a.jpg").as_deref(), date_of(&app, "ada/T/c.jpg").as_deref()), (Some(OLD), Some(OLD)), "control");
}

/// Lead, 18 Dec (open point 1): a `fill` the server does not know is never carried out as less
/// than the page showed. 3 (replace, slice S9) and anything else that is not "today's Keep" or
/// 2 is refused whole. Control: the same body with 2 fills.
#[tokio::test]
async fn p5_a_fill_the_server_does_not_know_is_refused() {
    let app = four_held("lk-fresh-fill3").await;
    give(&app, "ada/T/b.jpg", OLD);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let (b, d) = (id(&p, "b.jpg"), id(&p, "d.jpg"));
    for flag in [json!(3), json!(4), json!("2"), json!(2.5), json!([2]), json!({"fill": 2})] {
        let mut body: Value = serde_json::from_str(&fill_body(&g, &[&b, &d], &shown(&g))).unwrap();
        body["fill"] = flag.clone();
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await;
        refused_whole(&app, &r, &["ada/T/a.jpg", "ada/T/c.jpg"], &["ada/T/b.jpg", "ada/T/d.jpg"], &format!("fill: {flag}"));
    }
    let r = keep_fill(&app, "ada", &g, &[&b, &d]).await;
    assert_eq!((r.status, binned(&r.json).len()), (200, 2), "control: {}", r.json);
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(OLD), "control: fill 2 fills");
}

/// D2, checklist class 4: a value in the body is never written: every value comes from the
/// server's own read of the giver at Keep time.
#[tokio::test]
async fn p5_values_in_the_body_are_never_written() {
    let app = four_held("lk-fresh-values").await;
    give(&app, "ada/T/b.jpg", OLD);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let forged = "1999-09-09T09:09:09";
    let list: Vec<Value> = shown(&g)
        .into_iter()
        .map(|mut s| {
            (s["value"], s["date"], s["taken"]) = (json!(forged), json!(forged), json!(forged));
            s
        })
        .collect();
    let mut body: Value = serde_json::from_str(&fill_body(&g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")], &list)).unwrap();
    (body["value"], body["date"], body["details"]) = (json!(forged), json!(forged), json!({"date": forged, "taken": forged}));
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    for kept in ["ada/T/a.jpg", "ada/T/c.jpg"] {
        assert_eq!(date_of(&app, kept).as_deref(), Some(OLD), "{kept}: the date the server read from b.jpg");
        let side = String::from_utf8_lossy(&side_of(&app, kept).unwrap()).to_string();
        assert!(!side.contains(forged), "{kept}: a value from the body was written: {side}");
    }
}

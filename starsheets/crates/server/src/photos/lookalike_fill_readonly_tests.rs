//! Card 368 S10 (order step 6, "the read-only case"; spec S4b, E14, P12, M13; James Q5 of
//! 17 Dec, word for word: "Keep that copy"): a copy whose date can reach no kept copy, because
//! the kept copy's folder is read-only, is Keep by default (the page answer, S3b-B). Keep
//! honours that default; he may still tick it for the Bin (`chosen`), and then its date goes to
//! the Bin with it, but only when the page warned him: a filling Keep's request carries
//! `"lost"`, the list of `{"from": copy id, "field": "date" | "place" | "camera"}` the page
//! showed going to the Bin with the ticked copies. The server works it out again from the disk
//! (the same shared rule the page uses) and refuses the whole Keep on any difference, so a
//! detail is never binned without a warning. The reply names what went (`"lost"`).
//!
//! Also the #1260 MUST: an Exact copies group with `"fill": 3`. Every test goes through the real
//! HTTP route.

use super::http::{Got, send};
use super::lookalike_fill_date_tests::{B, OLD_EXIF, in_index, taken};
use super::lookalike_fill_fresh_tests::{bin_text, refused_whole, undo_records};
use super::lookalike_fill_tests::{LESSER, MINE, date_of, give, id, keep_fill, shown, undo, with_ben};
use super::lookalike_giver_tests::{OLD, fresh, untouched, v3};
use super::lookalike_keep_moves_tests::{KEEP, binned, side_of};
use super::lookalike_v3_tests::{app_with_bytes, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const NEW_EXIF: &str = "2019:06:03 10:00:00";

/// ada's a.jpg in `ro` (the bigger picture: kept by default; `a` its bytes) and b.jpg in ada/T
/// (its re-save; `b` its bytes); then `ro` is made read-only. Returns a.jpg's path.
async fn ro_scene(what: &str, ro: &str, a: Vec<u8>, b: Vec<u8>) -> (Shared, String) {
    let pa = format!("{ro}/a.jpg");
    let (app, th) = app_with_bytes(what, &["ada"], &[(pa.as_str(), a), (B, b)], None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(pa.as_str(), B, "saved")]);
    super::edits::set_read_only(ro);
    (app, pa)
}

/// The kept copy in the read-only folder has no date; b.jpg holds the only one.
async fn no_date_case(what: &str, ro: &str) -> (Shared, String, Value, HashMap<String, Value>) {
    let (app, a) = ro_scene(what, ro, jpeg(&halves(80, 60)), taken(&jpeg(&halves(72, 54)), OLD_EXIF)).await;
    assert!(in_index(&app, B).unwrap_or_default().starts_with(OLD), "setup: b.jpg's date was read");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "a.jpg", "receiver")), (json!("keep"), Value::Null), "setup: {g}");
    // b.jpg's picture records the camera too (as `taken` writes it), which a.jpg lacks.
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("keep"), json!("holds:date+camera")), "setup: {g}");
    (app, a, g, p)
}

/// A `"fill": 3` Keep: `bin` ticked and `chosen` (he ticked them by hand), the arrivals the page
/// drew (`shown`) and, when `Some`, the details it warned go to the Bin (`lost`).
async fn keep3(app: &Shared, g: &Value, bin: &[&str], chosen: &[&str], shown: &[Value], lost: Option<&[Value]>) -> Got {
    let mut body = json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": chosen, "fill": 3, "shown": shown});
    if let Some(l) = lost {
        body["lost"] = json!(l);
    }
    send(app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await
}

fn lost_date(p: &HashMap<String, Value>, name: &str) -> Value {
    json!({"from": id(p, name), "field": "date"})
}

/// What b.jpg of `no_date_case` takes to the Bin: its date and its camera, in that order.
fn lost_b(p: &HashMap<String, Value>) -> Vec<Value> {
    vec![lost_date(p, "b.jpg"), json!({"from": id(p, "b.jpg"), "field": "camera"})]
}

/// E14 (James Q5): the copy holding the date stays when the page's default ticks are sent, also
/// when an old page sends it in `bin` without his own tick (`chosen`): "kept by default".
#[tokio::test]
async fn e14_a_date_that_can_reach_no_kept_copy_is_not_lost() {
    let (app, a, g, p) = no_date_case("lk-ro-default", "ada/RO368zDef").await;
    let b = id(&p, "b.jpg");
    let r = keep3(&app, &g, &[&b], &[], &[], None).await;
    assert_eq!(r.status, 409, "nothing may go: {}", r.json);
    let why: Vec<&str> = r.json["skipped"].as_array().into_iter().flatten().filter_map(|s| s["why"].as_str()).collect();
    assert_eq!(why, vec![super::lookalike_keep::KEPT_BY_DEFAULT], "{}", r.json);
    untouched(&app, &[&a, B]);
    assert_eq!(undo_records(&app), 0, "nothing to undo");
}

/// E14 + P12 + D2: he ticks the copy anyway. It goes only when the page warned that its date
/// goes with it, exactly: no warning, or a warning about another detail, refuses the whole
/// Keep. With the warning it goes, nothing is written, the reply names what went, and Undo
/// brings it back.
#[tokio::test]
async fn e14_ticked_anyway_goes_only_with_the_warning_and_the_reply_names_it() {
    let (app, a, g, p) = no_date_case("lk-ro-ticked", "ada/RO368zTick").await;
    let b = id(&p, "b.jpg");
    let r = keep3(&app, &g, &[&b], &[&b], &[], None).await;
    refused_whole(&app, &r, &[&a], &[&a, B], "no warning sent");
    let r = keep3(&app, &g, &[&b], &[&b], &[], Some(&[])).await;
    refused_whole(&app, &r, &[&a], &[&a, B], "an empty warning");
    let place = json!({"from": b, "field": "place"});
    let r = keep3(&app, &g, &[&b], &[&b], &[], Some(&[place])).await;
    refused_whole(&app, &r, &[&a], &[&a, B], "a warning about another detail");
    let r = keep3(&app, &g, &[&b], &[&b], &[], Some(&[lost_date(&p, "b.jpg")])).await;
    refused_whole(&app, &r, &[&a], &[&a, B], "a warning about the date only");
    let twice: Vec<Value> = lost_b(&p).into_iter().chain([lost_date(&p, "b.jpg")]).collect();
    let r = keep3(&app, &g, &[&b], &[&b], &[], Some(&twice)).await;
    refused_whole(&app, &r, &[&a], &[&a, B], "the warning twice");
    let r = keep3(&app, &g, &[&b], &[&b], &[], Some(&[json!("date")])).await;
    refused_whole(&app, &r, &[&a], &[&a, B], "a warning that is not a list of details");
    let r = keep3(&app, &g, &[&b], &[&b], &[], Some(&lost_b(&p))).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![b.clone()]), "{}", r.json);
    assert_eq!(r.json["lost"], json!(lost_b(&p)), "the reply names what went to the Bin: {}", r.json);
    assert!(!app.store.full(B).exists(), "b.jpg went to the Bin");
    assert_eq!(side_of(&app, &a), None, "the read-only kept copy was written");
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(app.store.full(B).is_file(), "Undo brings b.jpg back");
}

/// E14, "or hold a later date" (P14): the read-only kept copy's later date can't be replaced,
/// so the earlier date of the copy he ticks anyway goes to the Bin: the page must warn, and the
/// kept copy is never written. Without the warning, refused whole.
#[tokio::test]
async fn e14_an_earlier_date_that_cannot_be_written_needs_the_warning() {
    let ro = "ada/RO368zSwap";
    let (app, a) = ro_scene("lk-ro-swap", ro, taken(&jpeg(&halves(80, 60)), NEW_EXIF), taken(&jpeg(&halves(72, 54)), OLD_EXIF)).await;
    let a_bytes = std::fs::read(app.store.full(&a)).unwrap();
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "b.jpg", "default_reason")), (json!("keep"), json!("holds:date")), "setup: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], Value::Null, "setup: nothing is shown replacing: {g}");
    let b = id(&p, "b.jpg");
    let r = keep3(&app, &g, &[&b], &[&b], &[], None).await;
    refused_whole(&app, &r, &[&a], &[&a, B], "no warning about the earlier date");
    let r = keep3(&app, &g, &[&b], &[&b], &[], Some(&[lost_date(&p, "b.jpg")])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![b]), "{}", r.json);
    assert_eq!(r.json["lost"], json!([lost_date(&p, "b.jpg")]), "{}", r.json);
    assert_eq!((side_of(&app, &a), std::fs::read(app.store.full(&a)).unwrap()), (None, a_bytes), "the kept copy is untouched");
}

/// E14: someone else's kept copy lacking a date never triggers it. Ben's copy has no date, ada's
/// kept copy neither, ada's binned copy has one: it is binned by default and its date reaches
/// ada's kept copy, so nothing is lost: a Keep without a warning goes through and the reply
/// names nothing; a page that warned of a loss that isn't one is refused (the list must match
/// both ways).
#[tokio::test]
async fn e14_bens_kept_copy_lacking_a_date_does_not_trigger_it() {
    let (app, _ben) = with_ben("lk-ro-ben", "ben/starbase-mounts/RO368z").await;
    give(&app, LESSER, OLD);
    let (g, p) = fresh(&app, "ada", "b.jpg").await;
    let defaults = [v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default"), v3(&p, "c.jpg", "default")];
    assert_eq!(defaults, [json!("hard"), json!("keep"), json!("bin")], "setup: {g}");
    let c = id(&p, "c.jpg");
    let r = keep3(&app, &g, &[&c], &[], &shown(&g), Some(&[lost_date(&p, "c.jpg")])).await;
    refused_whole(&app, &r, &[MINE], &[MINE, LESSER], "a warning about a date that is not lost");
    // A warning that is not a list is never read as "warned of nothing", even when nothing is lost.
    let body = json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": [c], "chosen": [], "fill": 3, "shown": shown(&g), "lost": {}});
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await;
    refused_whole(&app, &r, &[MINE], &[MINE, LESSER], "a warning that is not a list");
    let r = keep_fill(&app, "ada", &g, &[&c]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![c]), "{}", r.json);
    assert_eq!(r.json["lost"], json!([]), "{}", r.json);
    assert_eq!(date_of(&app, MINE).as_deref(), Some(OLD), "the date reached ada's kept copy");
}

/// The #1260 MUST: Exact copies with `"fill": 3`. Two identical files record 2019 in the
/// picture; B's details file records 2013. He bins B: the earlier date replaces A's (P14, the
/// same path as Look-alikes), only when the app shows that replace; Undo puts A back.
#[tokio::test]
async fn exact_copies_fill_3_replaces_only_as_shown_and_undo_puts_it_back() {
    let bytes = taken(&jpeg(&halves(60, 40)), NEW_EXIF);
    let (pa, pb) = ("ada/XA/p.jpg", "ada/XB/p.jpg");
    let (app, _) = app_with_bytes("fill3-exact", &["ada"], &[(pa, bytes.clone()), (pb, bytes.clone())], None).await;
    super::hold_index_lag(&app.store.root);
    let index: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let (ia, ib) = (index[pa].clone(), index[pb].clone());
    let was = in_index(&app, pa).unwrap_or_default();
    assert!(was.starts_with("2019-06-03"), "setup: A's own date was read: {was}");
    give(&app, pb, OLD);
    let g = super::lookalike_fill_exact_tests::exact_of(&app, &ia).await.expect("an Exact copies group");
    let send3 = |shown: Value| {
        let body = json!({"exact": {"key": g["key"], "stamp": g["stamp"]}, "bin": [ib], "chosen": [ib], "fill": 3, "shown": shown});
        let app = app.clone();
        async move { send(&app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await }
    };
    let r = send3(json!([])).await;
    refused_whole(&app, &r, &[pa], &[pa, pb], "the replace not shown");
    let r = send3(json!([{"to": ia, "field": "date", "from": ib, "replace": true, "was": was}])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![ib.clone()]), "{}", r.json);
    assert_eq!(date_of(&app, pa).as_deref(), Some(OLD), "the earlier date replaced A's");
    assert_eq!(std::fs::read(app.store.full(pa)).unwrap(), bytes, "the picture file is never written");
    assert!(bin_text(&app).contains(&format!("\"{pb}\"")), "B is in the Bin");
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!(side_of(&app, pa), None, "Undo takes the replaced date out again");
    assert!(app.store.full(pb).is_file(), "Undo brings B back");
}

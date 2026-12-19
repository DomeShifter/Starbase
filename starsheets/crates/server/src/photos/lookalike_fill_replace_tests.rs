//! Card 368 S9 (spec P14, D6, E4, E23, E28-E34; James Q4 of 17 Dec, word for word: "Let's work
//! under the assumption that the earliest date is the most likely to be the correct date and
//! keep that."): a filling Keep whose request carries `"fill": 3` also REPLACES a kept copy's
//! later date with the earlier date of a copy of mine that this Keep bins. Only the date; only
//! from a file that really goes; never a typed date; never the same day. `"fill": 2` and the old
//! body never replace. Every test goes through the real HTTP route.
//!
//! The request: `"shown"` lists each replace the page drew as `{"to": receiver file id, "field":
//! "date", "from": giver copy id, "replace": true, "was": the kept copy's date it showed}`. The
//! server works the replace out from the disk and refuses the whole Keep on any difference.

use super::http::{Got, get, send};
use super::lookalike_fill_date_tests::{A, B, in_index, taken, two};
use super::lookalike_fill_fresh_tests::refused_whole;
use super::lookalike_fill_tests::{NEW, date_of, give, id, keep_fill, shown, undo};
use super::lookalike_giver_tests::{OLD, date_from, fresh, v3};
use super::lookalike_keep_moves_tests::{EXIF, KEEP, binned, body, ids_of, set_side, side_of};
use super::lookalike_v3_tests::{app_with_bytes, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

/// The kept copy's own later date and the binned copy's earlier one, as EXIF writes them.
const NEW_EXIF: &str = "2019:06:03 10:00:00";
const OLD_EXIF: &str = "2013:05:16 10:00:00";

/// Every arrival AND every replace the page shows under its default ticks: the list a Keep with
/// `"fill": 3` sends back.
pub(super) fn shown3(g: &Value) -> Vec<Value> {
    let mut out = shown(g);
    for p in g["photos"].as_array().into_iter().flatten() {
        let plan = &p["v3"]["plan"];
        let r = &plan["replaced"];
        if !r.is_null() {
            out.push(json!({"to": plan["keeper"], "field": r["field"], "from": r["from"], "replace": true, "was": r["was"]}));
        }
    }
    out
}

pub(super) fn body3(g: &Value, bin: &[&str], shown: &[Value], fill: u64) -> String {
    json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": [], "fill": fill, "shown": shown}).to_string()
}

pub(super) async fn keep3(app: &Shared, g: &Value, bin: &[&str]) -> Got {
    send(app, "POST", KEEP, Some("ada"), &[], &body3(g, bin, &shown3(g), 3)).await
}

/// a.jpg (kept by default) records `a_date` in the picture itself, b.jpg (its re-save, binned by
/// default) records `b_date`; no details files.
async fn dated(what: &str, a_date: &str, b_date: &str) -> Shared {
    two(what, taken(&jpeg(&halves(80, 60)), a_date), taken(&jpeg(&halves(72, 54)), b_date)).await
}

/// James's case: a.jpg dated 2019 is kept, b.jpg dated 2013 goes. The page shows the replace.
async fn his_case(what: &str) -> (Shared, Value, HashMap<String, Value>, String, String) {
    let app = dated(what, NEW_EXIF, OLD_EXIF).await;
    let (old, new) = (in_index(&app, B).unwrap_or_default(), in_index(&app, A).unwrap_or_default());
    assert!(old.starts_with(OLD) && new.starts_with(NEW), "setup: the reader read both dates: {old} {new}");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default")), (json!("keep"), json!("bin")), "setup: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], date_from(&p, "b.jpg", &old, Some(&new)), "setup: the page shows the replace: {g}");
    (app, g, p, old, new)
}

/// Q4, E33, the Info "was" line, the toast, Undo: the binned copy's earlier date replaces the
/// kept copy's later one; the photo moves to May 2013; Undo puts the details file back byte for
/// byte and the photo back in June 2019.
#[tokio::test]
async fn q4_an_earlier_date_on_a_binned_copy_replaces_the_kept_copys() {
    let (app, g, p, old, new) = his_case("lk-q4-swap").await;
    let before = side_of(&app, A);
    let r = keep3(&app, &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, A), Some(old.clone()), "the earlier date replaced the kept copy's");
    assert!(in_index(&app, A).unwrap_or_default().starts_with(OLD), "the photo moves to May 2013 in Photos");
    let say = r.json["say"].as_str().unwrap_or("");
    assert!(say.contains("Date changed on 1 file.") && !say.contains("Moved"), "the toast says it, and not as a date moved: {}", r.json);
    let info = get(&app, &format!("/api/photos/info/{}", id(&p, "a.jpg")), Some("ada"), &[]).await;
    assert_eq!(info.json["details_added"]["date"]["was"], json!(new), "Info says what it was: {}", info.json);
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!(side_of(&app, A), before, "Undo puts the details file back byte for byte");
    assert!(app.store.full(B).is_file(), "Undo brings b.jpg back");
    assert!(in_index(&app, A).unwrap_or_default().starts_with(NEW), "the photo is back in June 2019");
}

/// M1: `"fill": 2` and the old body never replace a date, in the same scene where `"fill": 3`
/// does (the test above is the positive control of this read).
#[tokio::test]
async fn fill_2_and_the_old_body_never_replace_a_date() {
    let (app, g, p, _, _) = his_case("lk-q4-fill2").await;
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "fill 2: {}", r.json);
    assert_eq!(side_of(&app, A), None, "fill 2 replaced a date");
    assert_eq!(undo(&app, "ada", &r.json).await.status, 200);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id(&p, "b.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "old body: {}", r.json);
    assert_eq!(side_of(&app, A), None, "the old body replaced a date");
}

/// P14 limits through the route: a later date and a date of the same day never replace; the
/// page shows no replace and a `"fill": 3` Keep writes nothing.
#[tokio::test]
async fn q4_a_later_date_or_the_same_day_never_replaces() {
    for (n, (a, b)) in [(OLD_EXIF, NEW_EXIF), ("2013:05:16 18:00:00", OLD_EXIF)].into_iter().enumerate() {
        let app = dated(&format!("lk-q4-limit{n}"), a, b).await;
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], Value::Null, "{a} kept, {b} binned: {g}");
        let r = keep3(&app, &g, &[&id(&p, "b.jpg")]).await;
        assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{a} kept, {b} binned: {}", r.json);
        assert_eq!(side_of(&app, A), None, "{a} kept, {b} binned: a date was written");
    }
}

/// E30: a date in the kept copy's details file counts as typed and is never replaced.
#[tokio::test]
async fn q4_a_typed_date_is_not_replaced() {
    let app = dated("lk-q4-typed", NEW_EXIF, OLD_EXIF).await;
    give(&app, A, NEW);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let plan = v3(&p, "a.jpg", "plan");
    assert_eq!((plan["replaced"].clone(), plan["typed"].clone()), (Value::Null, json!(true)), "{g}");
    let before = side_of(&app, A);
    let r = keep3(&app, &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(side_of(&app, A), before, "a typed date was touched");
}

/// D6, D2, checklist class 4: the replace the app says it showed must be exactly the one the
/// server works out from the disk: left out, another old date, sent with `"fill": 2`, or from
/// another copy, the whole Keep is refused and nothing is written or binned. Control: the right
/// list replaces.
#[tokio::test]
async fn q4_the_shown_replace_must_match() {
    let (app, g, p, _, new) = his_case("lk-q4-shown").await;
    let b = id(&p, "b.jpg");
    let with = shown3(&g);
    let forged = |k: &str, v: Value| -> Vec<Value> {
        with.iter()
            .cloned()
            .map(|mut s| {
                if s["replace"] == json!(true) {
                    s[k] = v.clone();
                }
                s
            })
            .collect()
    };
    assert!(with.iter().any(|s| s["replace"] == json!(true) && s["was"] == json!(new)), "setup: {with:?}");
    let cases: Vec<(&str, Vec<Value>, u64)> = vec![
        ("the replace left out", shown(&g), 3),
        ("another old date", forged("was", json!("2019-06-03T10:00:01")), 3),
        ("no old date", forged("was", Value::Null), 3),
        ("from another copy", forged("from", json!(id(&p, "a.jpg"))), 3),
        ("a replace sent with fill 2", with.clone(), 2),
    ];
    for (what, list, fill) in cases {
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &body3(&g, &[&b], &list, fill)).await;
        refused_whole(&app, &r, &[A], &[A, B], what);
    }
    let r = keep3(&app, &g, &[&b]).await;
    assert_eq!(r.status, 200, "control: {}", r.json);
    assert!(date_of(&app, A).unwrap_or_default().starts_with(OLD), "control: the right list replaces");
}

/// D6: the kept copy's date changed in another tab after the page loaded: the Keep is refused
/// and the date he set is left as he set it; nothing is binned.
#[tokio::test]
async fn q4_the_old_date_changed_in_another_tab_refuses_the_keep() {
    let (app, g, p, _, _) = his_case("lk-q4-tab").await;
    let mine = "2018-01-02T03:04:05";
    set_side(&app, A, &[(EXIF, "exif", "DateTimeOriginal", mine)]);
    let r = keep3(&app, &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert_eq!(date_of(&app, A).as_deref(), Some(mine), "the date set in the other tab was overwritten");
    assert!(app.store.full(B).is_file(), "b.jpg was binned by a refused Keep");
}

/// Partial failure: the write of the kept copy's details file fails: nothing is binned and the
/// kept copy still has its own date.
#[tokio::test]
async fn q4_the_write_fails_then_nothing_is_binned_and_the_old_date_is_there() {
    let (app, g, p, _, _) = his_case("lk-q4-fail").await;
    keep_merge::fail_write(&app.store.full(A).to_string_lossy());
    let r = keep3(&app, &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(app.store.full(B).is_file(), "b.jpg was binned after a failed write");
    assert_eq!(side_of(&app, A), None, "a details file was left behind");
    assert!(in_index(&app, A).unwrap_or_default().starts_with(NEW), "the kept copy lost its own date");
}

/// E34: Undo after he changed that date again by hand: his date is left, Undo says "left".
#[tokio::test]
async fn q4_undo_leaves_a_date_he_changed_since_and_says_left() {
    let (app, g, p, _, _) = his_case("lk-q4-left").await;
    let r = keep3(&app, &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let mine = "2001-02-03T04:05:06";
    set_side(&app, A, &[(EXIF, "exif", "DateTimeOriginal", mine)]);
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!(date_of(&app, A).as_deref(), Some(mine), "Undo wrote over a date he set since");
    assert!(u.json["say"].as_str().unwrap_or("").contains("left"), "{}", u.json);
}

/// E23 + P14 "only from a file that really goes": a kept stack x + y (identical pictures dated
/// 2019) whose identical file that goes records 2013 in its details file. With `"one": 1` the
/// identical file goes and its earlier date replaces the one file's. Without it that file stays,
/// so its date replaces nothing: the page showed a replace this Keep can't do, and the whole Keep
/// is refused.
#[tokio::test]
async fn q4_an_identical_copys_earlier_date_replaces_the_one_files_only_when_it_goes() {
    for with_one in [false, true] {
        let (x, y, b) = ("ada/S1/a.jpg", "ada/S2/a.jpg", "ada/Sb/b.jpg");
        let pic = taken(&jpeg(&halves(80, 60)), NEW_EXIF);
        let (app, th) =
            app_with_bytes(&format!("lk-q4-stack{with_one}"), &["ada"], &[(x, pic.clone()), (y, pic), (b, jpeg(&halves(72, 54)))], None).await;
        super::hold_index_lag(&app.store.root);
        pairs(&app, &th, &[(x, b, "saved"), (y, b, "saved")]);
        let paths: HashMap<String, String> = ids_of(&app).into_iter().map(|(p, i)| (i, p)).collect();
        let (_, p) = fresh(&app, "ada", "a.jpg").await;
        let plan = v3(&p, "a.jpg", "plan");
        let one = paths[plan["keeper"].as_str().expect("setup: a one file")].clone();
        let other = paths[plan["goes"][0].as_str().expect("setup: an identical file goes")].clone();
        give(&app, &other, OLD);
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        let plan = v3(&p, "a.jpg", "plan");
        assert_eq!(plan["replaced"]["value"], json!(OLD), "setup ({with_one}): the page shows the identical file's date replacing: {g}");
        let bid = id(&p, "b.jpg");
        let mut req: Value = serde_json::from_str(&body3(&g, &[&bid], &shown3(&g), 3)).unwrap();
        if with_one {
            req["one"] = json!(1);
            req["goes"] = plan["goes"].clone();
        }
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &req.to_string()).await;
        if with_one {
            assert_eq!(r.status, 200, "{}", r.json);
            assert_eq!(date_of(&app, &one).as_deref(), Some(OLD), "the identical file's earlier date replaced the one file's");
            assert!(!app.store.full(&other).is_file(), "the identical file went");
        } else {
            refused_whole(&app, &r, &[&one], &[&one, &other, b], "a replace from an identical file that stays");
        }
    }
}

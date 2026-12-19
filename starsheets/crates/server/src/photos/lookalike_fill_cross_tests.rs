//! Card 368 S12-B (James 19 Dec, "Date taken only": Keep copies the group's earliest date the
//! photo was TAKEN onto every version's kept copy; file save times on disk are never changed):
//! with `"fill": 3` a kept copy's later date is replaced by the earlier date of a KEPT copy of
//! another version too, not only of a copy that goes to the Bin. Every test goes through the
//! real HTTP route; the dates sit in the pictures themselves (a date in a details file counts as
//! typed and is never replaced).

use super::http::send;
use super::lookalike_fill_date_tests::{in_index, taken};
use super::lookalike_fill_fresh_tests::refused_whole;
use super::lookalike_fill_replace_tests::{body3, keep3};
use super::lookalike_fill_tests::{NEW, date_of, id, share, undo};
use super::lookalike_giver_tests::{OLD, date_from, fresh, held, v3};
use super::lookalike_keep_moves_tests::{KEEP, binned, side_of};
use super::lookalike_v3_tests::{app_with_bytes, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const A: &str = "ada/T/a.jpg";
const B: &str = "ada/T/b.jpg";
const C: &str = "ada/T/c.jpg";
const D: &str = "ada/T/d.jpg";
const OLD_EXIF: &str = "2013:05:16 10:00:00";
const NEW_EXIF: &str = "2019:06:03 10:00:00";

/// A picture `w` x `h`, with `date` taken in the picture itself (and the camera `taken` names).
fn pic(w: u32, h: u32, date: Option<&str>) -> Vec<u8> {
    let j = jpeg(&halves(w, h));
    date.map_or(j.clone(), |d| taken(&j, d))
}

/// Version 1 = a.jpg (best, kept by default) + b.jpg (its re-save, binned); version 2 = c.jpg
/// (a's colours changed: best, kept) + d.jpg (its re-save, binned). a and c carry `a` and `c`,
/// the re-saves no date. No reader re-reads behind the test.
async fn versions(what: &str, a: &str, c: &str) -> (Shared, Value, HashMap<String, Value>) {
    let files = [(A, pic(80, 60, Some(a))), (B, pic(72, 54, None)), (C, pic(64, 48, Some(c))), (D, pic(56, 42, None))];
    let (app, th) = app_with_bytes(what, &["ada"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(A, B, "saved"), (A, C, "colours"), (A, D, "colours"), (B, C, "colours"), (B, D, "colours"), (C, D, "saved")]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let defaults = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"].map(|n| v3(&p, n, "default"));
    assert_eq!(defaults, [json!("keep"), json!("bin"), json!("keep"), json!("bin")], "setup: which copy is kept is unchanged: {g}");
    assert_ne!(v3(&p, "a.jpg", "version"), v3(&p, "c.jpg", "version"), "setup: two versions: {g}");
    (app, g, p)
}

fn bins(p: &HashMap<String, Value>) -> [String; 2] {
    [id(p, "b.jpg"), id(p, "d.jpg")]
}

/// Version 1's kept copy has the earlier date: Version 2's kept copy gets it (Info keeps the
/// date it was, the toast says Date changed), Version 1's copy is not touched, no picture file
/// and no file time is written; Undo puts Version 2's old date back and touches nothing else.
#[tokio::test]
async fn s12_version_1s_earlier_date_replaces_version_2s() {
    let (app, g, p) = versions("lk-s12-v1", OLD_EXIF, NEW_EXIF).await;
    let (old, new) = (in_index(&app, A).unwrap_or_default(), in_index(&app, C).unwrap_or_default());
    assert!(old.starts_with(OLD) && new.starts_with(NEW), "setup: {old} {new}");
    assert_eq!(v3(&p, "c.jpg", "plan")["replaced"], date_from(&p, "a.jpg", &old, Some(&new)), "the page shows it: {g}");
    assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], Value::Null, "one winner: {g}");
    let pictures: Vec<(Vec<u8>, std::time::SystemTime)> = [A, C]
        .iter()
        .map(|f| (std::fs::read(app.store.full(f)).unwrap(), std::fs::metadata(app.store.full(f)).unwrap().modified().unwrap()))
        .collect();
    let [b, d] = bins(&p);
    let r = keep3(&app, &g, &[&b, &d]).await;
    assert_eq!((r.status, binned(&r.json).len()), (200, 2), "{}", r.json);
    assert_eq!(date_of(&app, C), Some(old.clone()), "Version 2's kept copy gets Version 1's date");
    assert_eq!(side_of(&app, A), None, "Version 1's kept copy is never written");
    assert!(in_index(&app, C).unwrap_or_default().starts_with(OLD), "the photo moves to May 2013 in Photos");
    let after: Vec<(Vec<u8>, std::time::SystemTime)> = [A, C]
        .iter()
        .map(|f| (std::fs::read(app.store.full(f)).unwrap(), std::fs::metadata(app.store.full(f)).unwrap().modified().unwrap()))
        .collect();
    assert_eq!(after, pictures, "the pictures and their file times are never written");
    assert!(r.json["say"].as_str().unwrap_or("").contains("Date changed on 1 file."), "{}", r.json);
    let info = get_info(&app, &id(&p, "c.jpg")).await;
    assert_eq!(info["details_added"]["date"]["was"], json!(new), "Info says what it was: {info}");
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!((side_of(&app, C), side_of(&app, A)), (None, None), "Undo takes the date out again, and only it");
    assert!(in_index(&app, C).unwrap_or_default().starts_with(NEW), "the photo is back in June 2019");
    assert!(app.store.full(B).is_file() && app.store.full(D).is_file(), "Undo brings the binned copies back");
}

async fn get_info(app: &Shared, id: &str) -> Value {
    super::http::get(app, &format!("/api/photos/info/{id}"), Some("ada"), &[]).await.json
}

/// The other way round: Version 2's own date is earlier, so Version 1's kept copy gets it.
#[tokio::test]
async fn s12_version_2s_earlier_date_replaces_version_1s() {
    let (app, g, p) = versions("lk-s12-v2", NEW_EXIF, OLD_EXIF).await;
    let old = in_index(&app, C).unwrap_or_default();
    assert_eq!(v3(&p, "c.jpg", "plan")["replaced"], Value::Null, "one winner: {g}");
    let [b, d] = bins(&p);
    let r = keep3(&app, &g, &[&b, &d]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(date_of(&app, A), Some(old), "Version 1's kept copy gets Version 2's date");
    assert_eq!(side_of(&app, C), None, "Version 2's kept copy is never written");
}

/// A kept copy of the SAME version never gives a replacing date: b.jpg kept beside a.jpg with an
/// earlier date replaces nothing on a.jpg (it does on c.jpg, the other version: the control).
/// A page that showed the same-version replace is refused whole.
#[tokio::test]
async fn s12_a_kept_copy_of_the_same_version_never_replaces() {
    let files = [(A, pic(80, 60, Some(NEW_EXIF))), (B, pic(72, 54, Some(OLD_EXIF))), (C, pic(64, 48, Some(NEW_EXIF))), (D, pic(56, 42, None))];
    let (app, th) = app_with_bytes("lk-s12-same", &["ada"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(A, B, "saved"), (A, C, "colours"), (A, D, "colours"), (B, C, "colours"), (B, D, "colours"), (C, D, "saved")]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let old = in_index(&app, B).unwrap_or_default();
    let (keeper_a, keeper_c) = (v3(&p, "a.jpg", "plan")["keeper"].clone(), v3(&p, "c.jpg", "plan")["keeper"].clone());
    let was = in_index(&app, A).unwrap_or_default();
    // Keep b.jpg too: only d.jpg goes. What the page shows for those ticks: c.jpg's date from b.
    let d = id(&p, "d.jpg");
    let to_c = json!({"to": keeper_c, "field": "date", "from": id(&p, "b.jpg"), "replace": true, "was": was});
    let to_a = json!({"to": keeper_a, "field": "date", "from": id(&p, "b.jpg"), "replace": true, "was": was});
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body3(&g, &[&d], &[to_c.clone(), to_a], 3)).await;
    refused_whole(&app, &r, &[A, C], &[B, D], "a replace from a kept copy of the same version");
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body3(&g, &[&d], &[to_c], 3)).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![d]), "{}", r.json);
    assert_eq!(date_of(&app, C), Some(old), "control: the other version's kept copy gets b's date");
    assert_eq!(side_of(&app, A), None, "a.jpg keeps its own date: b.jpg is of its own version");
}

/// The giver's date changed on the disk after the page read it: Keep is refused whole, nothing
/// written and nothing binned.
#[tokio::test]
async fn s12_a_givers_date_changed_on_disk_refuses_the_keep() {
    // Also a rewrite of the same size in the same clock tick: only Keep's own read of the
    // giver's date sees it.
    for (n, same_tick) in [false, true].into_iter().enumerate() {
        let (app, g, p) = versions(&format!("lk-s12-disk{n}"), OLD_EXIF, NEW_EXIF).await;
        let full = app.store.full(A);
        let (size, when) = std::fs::metadata(&full).map(|m| (m.len(), m.modified().unwrap())).unwrap();
        let other = pic(80, 60, Some("2011:02:03 10:00:00"));
        assert_eq!(other.len() as u64, size, "setup: the same size");
        std::fs::write(&full, other).unwrap();
        if same_tick {
            std::fs::File::options().write(true).open(&full).unwrap().set_modified(when).unwrap();
        }
        let [b, d] = bins(&p);
        let r = keep3(&app, &g, &[&b, &d]).await;
        refused_whole(&app, &r, &[A, C], &[B, D], &format!("the giver's date changed (same tick: {same_tick})"));
    }
}

/// Data review of b74cbff3, MUST 1: someone else's kept copy of another version never gives
/// its date (it stays in Ben's file, which Ben can delete) and never receives one; Ben's copy
/// is never written.
///
/// Card 345 S4 (James 19 Dec): a folder shared with ada BY NAME leaves her Look-alikes, so the
/// scene is built the way Ben's file can still sit in her group: ada owns the server and Ben's
/// folder is shared with nobody (in her library, still Ben's file: `theirs()`). Afterwards Ben
/// shares it with her by name: his copy leaves her Look-alikes altogether (control: it was in
/// them just before).
#[tokio::test]
async fn s12_someone_elses_kept_copy_never_gives_or_gets() {
    const BEN: &str = "ben/T/c.jpg";
    for (n, (mine, his)) in [(NEW_EXIF, OLD_EXIF), (OLD_EXIF, NEW_EXIF)].into_iter().enumerate() {
        let files = [(A, pic(80, 60, Some(mine))), (B, pic(72, 54, None)), (BEN, pic(64, 48, Some(his)))];
        let (app, th) = app_with_bytes(&format!("lk-s12-ben{n}"), &["ada", "ben"], &files, None).await;
        super::hold_index_lag(&app.store.root);
        pairs(&app, &th, &[(A, B, "saved"), (A, BEN, "colours"), (B, BEN, "colours")]);
        let ben_before = (std::fs::read(app.store.full(BEN)).unwrap(), side_of(&app, BEN));
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        assert_eq!(v3(&p, "c.jpg", "default"), json!("hard"), "setup: Ben's copy stays: {g}");
        assert_eq!(v3(&p, "c.jpg", "plan")["keeper"], Value::Null, "Ben's copy never receives: {g}");
        let b = id(&p, "b.jpg");
        let r = keep3(&app, &g, &[&b]).await;
        assert_eq!((r.status, binned(&r.json)), (200, vec![b]), "{n}: {}", r.json);
        assert_eq!(v3(&p, "a.jpg", "plan")["replaced"], Value::Null, "{n}: the page shows no date of Ben's: {g}");
        assert_eq!(side_of(&app, A), None, "{n}: my own date stays");
        assert_eq!((std::fs::read(app.store.full(BEN)).unwrap(), side_of(&app, BEN)), ben_before, "{n}: Ben's copy is never written");
        assert_eq!(held(&app, "ada", &[A, BEN]).await, vec![A.to_string(), BEN.to_string()], "{n}: control: both in her group");
        share(&app, "ben/T", "ada", true);
        assert_eq!(held(&app, "ada", &[A, BEN]).await, Vec::<String>::new(), "{n}: shared by name, Ben's copy leaves her Look-alikes");
        assert_eq!((std::fs::read(app.store.full(BEN)).unwrap(), side_of(&app, BEN)), ben_before, "{n}: Ben's copy is still never written");
    }
}

/// Data review of b74cbff3, MUST 1, through the route (the rule itself: design crate
/// `s12_a_date_only_in_someone_elses_file_never_silences_the_lost_flag`): ada's read-only kept
/// copy K (2019) and her lesser copy L (2016) that would go to the Bin; Ben's copy of another
/// version, dated 2013, stays. A date that is only in Ben's file never silences L's warning: L
/// is kept by default as on main, a Keep ticking L without the warning is refused whole, with it
/// L goes and nothing is written. Control: the same scene with my OWN copy of that version: L's
/// date survives there, so L goes to the Bin by default. Ben's folder is shared with nobody and
/// ada owns the server (card 345 S4: shared by name it would not be in her group at all).
#[tokio::test]
async fn s12_a_date_only_in_someone_elses_file_never_silences_the_warning() {
    for (n, other) in ["ben/T/c.jpg", "ada/T/c.jpg"].into_iter().enumerate() {
        let (ro, l) = (format!("ada/RO368zS12w{n}"), "ada/T/l.jpg");
        let k = format!("{ro}/a.jpg");
        let files = [(k.as_str(), pic(80, 60, Some(NEW_EXIF))), (l, pic(72, 54, Some("2016:04:02 10:00:00"))), (other, pic(64, 48, Some(OLD_EXIF)))];
        let (app, th) = app_with_bytes(&format!("lk-s12-warn{n}"), &["ada", "ben"], &files, None).await;
        super::hold_index_lag(&app.store.root);
        pairs(&app, &th, &[(k.as_str(), l, "saved"), (k.as_str(), other, "colours"), (l, other, "colours")]);
        super::edits::set_read_only(&ro);
        let other_before = (std::fs::read(app.store.full(other)).unwrap(), side_of(&app, other));
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        assert_eq!(v3(&p, "a.jpg", "default"), json!("keep"), "{n} setup: {g}");
        assert_ne!(v3(&p, "a.jpg", "version"), v3(&p, "c.jpg", "version"), "{n} setup: two versions: {g}");
        let lid = id(&p, "l.jpg");
        let body = |lost: Option<Value>| {
            let mut b = json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": [lid], "chosen": [lid], "fill": 3, "shown": []});
            if let Some(x) = lost {
                b["lost"] = x;
            }
            b.to_string()
        };
        if n == 1 {
            assert_eq!(v3(&p, "l.jpg", "default"), json!("bin"), "control: my own earlier date stays, L is not flagged: {g}");
            assert_eq!(v3(&p, "c.jpg", "default"), json!("keep"), "control: {g}");
            continue;
        }
        assert_eq!(v3(&p, "c.jpg", "default"), json!("hard"), "setup: Ben's copy stays: {g}");
        assert_eq!((v3(&p, "l.jpg", "default"), v3(&p, "l.jpg", "default_reason")), (json!("keep"), json!("holds:date")), "L is warned: {g}");
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(None)).await;
        refused_whole(&app, &r, &[&k, other], &[&k, l, other], "L ticked without the warning");
        let lost = json!([{"from": lid, "field": "date"}]);
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(Some(lost.clone()))).await;
        assert_eq!((r.status, binned(&r.json)), (200, vec![lid.clone()]), "{}", r.json);
        assert_eq!(r.json["lost"], lost, "the reply names what went: {}", r.json);
        assert_eq!(side_of(&app, &k), None, "the read-only kept copy is never written");
        assert_eq!((std::fs::read(app.store.full(other)).unwrap(), side_of(&app, other)), other_before, "Ben's copy is never written");
    }
}

/// `"fill": 2` never replaces from a kept copy (the S9 switch): the first test is the control.
#[tokio::test]
async fn s12_fill_2_never_replaces_from_a_kept_copy() {
    let (app, g, p) = versions("lk-s12-fill2", OLD_EXIF, NEW_EXIF).await;
    let [b, d] = bins(&p);
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body3(&g, &[&b, &d], &super::lookalike_fill_tests::shown(&g), 2)).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(side_of(&app, C), None, "fill 2 replaced a date");
}

/// Data review of b74cbff3, MUST 2: a.jpg and b.jpg are marked "Not duplicates"; c.jpg links to
/// both and is the best copy (the largest: a group is the pictures linked to its best copy), so
/// all three are one group of three versions, all kept. a.jpg's earlier date never
/// reaches b.jpg (a picture James said is different), not on the page and not with `"fill": 3`;
/// c.jpg, unmarked, still gets it (the control). d.jpg is a's re-save that goes to the Bin.
#[tokio::test]
async fn s12_no_date_crosses_a_not_duplicates_mark() {
    let files = [(A, pic(80, 60, Some(OLD_EXIF))), (B, pic(72, 54, Some(NEW_EXIF))), (C, pic(96, 72, Some(NEW_EXIF))), (D, pic(56, 42, None))];
    let (app, th) = app_with_bytes("lk-s12-apart", &["ada"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(A, B, "colours"), (A, C, "colours"), (B, C, "colours"), (A, D, "saved"), (B, D, "colours"), (C, D, "colours")]);
    let m =
        send(&app, "POST", "/api/photos/lookalikes/dismiss", Some("ada"), &[], &json!({"pairs": [[th[A].clone(), th[B].clone()]]}).to_string()).await;
    assert_eq!(m.status, 200, "{}", m.json);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert!(["a.jpg", "b.jpg", "c.jpg", "d.jpg"].iter().all(|n| p.contains_key(*n)), "setup: one group of four: {g}");
    let versions: std::collections::HashSet<String> = ["a.jpg", "b.jpg", "c.jpg"].iter().map(|n| v3(&p, n, "version").to_string()).collect();
    assert_eq!(versions.len(), 3, "setup: three versions: {g}");
    assert_eq!(["a.jpg", "b.jpg", "c.jpg"].map(|n| v3(&p, n, "default")), [json!("keep"), json!("keep"), json!("keep")], "setup: all kept: {g}");
    let old = in_index(&app, A).unwrap_or_default();
    assert_eq!(v3(&p, "b.jpg", "plan")["replaced"], Value::Null, "the page shows no date crossing the mark: {g}");
    assert_eq!(v3(&p, "c.jpg", "plan")["replaced"]["from"], p["a.jpg"]["id"], "control: c.jpg gets a's date: {g}");
    let d = id(&p, "d.jpg");
    let r = keep3(&app, &g, &[&d]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![d]), "{}", r.json);
    assert_eq!(side_of(&app, B), None, "b.jpg keeps its own date");
    assert_eq!(date_of(&app, C), Some(old), "control: c.jpg gets a.jpg's date");
}

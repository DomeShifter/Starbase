//! Card 319 v3 S4: the v3 Keep body (`bin` + `chosen`) through the real HTTP route: what may be
//! binned, never the last copy, the per-person lock against two tabs, the current answer, and
//! Undo / Bin -> Restore giving the same files back.

use super::http::{get, send};
use super::lookalike_v3_tests::{app_with, group, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const KEEP: &str = "/api/photos/duplicates/keep";

/// James's group (11 Dec): A best, B bin (re-save of A), C keep (colours changed), D bin.
async fn james(what: &str) -> (Shared, HashMap<String, String>, HashMap<String, String>) {
    let f = [("ada/T/a.jpg", (80, 60)), ("ada/T/b.jpg", (72, 54)), ("ada/T/c.jpg", (64, 48)), ("ada/T/d.jpg", (56, 42))];
    let (app, th) = app_with(what, &["ada"], &f).await;
    let all = [
        ("ada/T/a.jpg", "ada/T/b.jpg", "saved"),
        ("ada/T/a.jpg", "ada/T/c.jpg", "colours"),
        ("ada/T/a.jpg", "ada/T/d.jpg", "colours"),
        ("ada/T/b.jpg", "ada/T/c.jpg", "colours"),
        ("ada/T/b.jpg", "ada/T/d.jpg", "colours"),
        ("ada/T/c.jpg", "ada/T/d.jpg", "saved"),
    ];
    for p in ["ada/T/a.jpg", "ada/T/b.jpg"] {
        meta(&app, p, Some("2024-05-01T10:00:00"), None, Some("Canon"));
    }
    pairs(&app, &th, &all);
    let ids = ids_of(&app);
    (app, th, ids)
}

/// Every file's id by its path (the store's own index).
fn ids_of(app: &Shared) -> HashMap<String, String> {
    app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect()
}

fn there(app: &Shared, path: &str) -> bool {
    app.store.full(path).is_file()
}

fn body(g: &Value, bin: &[&str], chosen: &[&str]) -> String {
    json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": chosen}).to_string()
}

async fn keep(app: &Shared, who: &str, b: String) -> super::http::Got {
    send(app, "POST", KEEP, Some(who), &[], &b).await
}

fn binned(r: &Value) -> Vec<String> {
    let mut v: Vec<String> = r["binned"].as_array().into_iter().flatten().filter_map(|b| b["id"].as_str().map(str::to_string)).collect();
    v.sort();
    v
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Default bins go; Undo brings them back with the same ids; Bin -> Restore does too.
#[tokio::test]
async fn v3_keep_bins_the_default_bins_and_undo_restores_them() {
    let (app, _, ids) = james("lk-v3-keep").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = keep(&app, "ada", body(&g, &[&id("b.jpg"), &id("d.jpg")], &[])).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let mut want = vec![id("b.jpg"), id("d.jpg")];
    want.sort();
    assert_eq!(binned(&r.json), want, "{}", r.json);
    assert!(there(&app, "ada/T/a.jpg") && there(&app, "ada/T/c.jpg"));
    assert!(!there(&app, "ada/T/b.jpg") && !there(&app, "ada/T/d.jpg"));
    // Undo (RS): the same files, the same ids.
    let u =
        send(&app, "POST", "/api/photos/duplicates/undo", Some("ada"), &[], &json!({"keep": id("a.jpg"), "binned": r.json["binned"]}).to_string())
            .await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(there(&app, "ada/T/b.jpg") && there(&app, "ada/T/d.jpg"), "Undo put them back");
    assert_eq!(ids_of(&app), ids, "Undo gives the same ids");
    // Bin -> Restore (RS).
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = keep(&app, "ada", body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!(binned(&r.json), vec![id("b.jpg")], "{}", r.json);
    let b = &r.json["binned"][0];
    let uri = format!("/api/bin/restore?space=ada&name={}&expect={}&exact=1", enc(b["bin"].as_str().unwrap()), enc(b["original"].as_str().unwrap()));
    let back = send(&app, "POST", &uri, Some("ada"), &[], "{}").await;
    assert_eq!(back.status, 200, "{}", back.json);
    assert_eq!(ids_of(&app), ids, "Restore gives the same ids");
}

/// Rule 7 (M2): binning every copy is refused with 409 and nothing is binned.
#[tokio::test]
async fn v3_keep_never_bins_the_last_copy() {
    let (app, _, ids) = james("lk-v3-last").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let all = [id("a.jpg"), id("b.jpg"), id("c.jpg"), id("d.jpg")];
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    let r = keep(&app, "ada", body(&g, &all, &[&id("a.jpg"), &id("c.jpg")])).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(r.json["error"].as_str().unwrap_or("").contains("at least one copy"), "{}", r.json);
    for n in ["a", "b", "c", "d"] {
        assert!(there(&app, &format!("ada/T/{n}.jpg")), "{n} was binned");
    }
}

/// A default-keep copy goes only when the person chose it (`chosen`).
#[tokio::test]
async fn v3_default_keep_needs_chosen() {
    let (app, _, ids) = james("lk-v3-chosen").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = keep(&app, "ada", body(&g, &[&id("c.jpg")], &[])).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(there(&app, "ada/T/c.jpg"), "C binned without being chosen");
    let r = keep(&app, "ada", body(&g, &[&id("c.jpg")], &[&id("c.jpg")])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("c.jpg")]), "{}", r.json);
}

/// M3: two tabs with the same stamp. Tab 1 bins A (keeping B, C), tab 2 bins C and D (keeping A): the
/// second is refused, so the group keeps a copy.
#[tokio::test]
async fn v3_two_tabs_never_empty_a_group() {
    let (app, _, ids) = james("lk-v3-tabs").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let one = keep(&app, "ada", body(&g, &[&id("a.jpg")], &[&id("a.jpg")]));
    let r1 = one.await;
    assert_eq!(r1.status, 200, "{}", r1.json);
    let r2 = keep(&app, "ada", body(&g, &[&id("c.jpg"), &id("d.jpg")], &[&id("c.jpg")])).await;
    assert_eq!(r2.status, 409, "{}", r2.json);
    assert!(there(&app, "ada/T/c.jpg") && there(&app, "ada/T/d.jpg"), "tab 2 binned the last copies");
}

/// A stamp the current answer no longer gives (a late date read was seen since) and a
/// "Not duplicates" mark made after the page loaded: 409, nothing binned. Starred: not ready.
#[tokio::test]
async fn v3_stale_answer_marks_and_moves_are_refused() {
    let (app, th, ids) = james("lk-v3-stale").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (old, _) = group(&app, "ada", "a.jpg").await;
    meta(&app, "ada/T/d.jpg", Some("2024-05-01T10:00:00"), None, None);
    let (new, _) = group(&app, "ada", "a.jpg").await;
    assert_ne!(old["stamp"], new["stamp"]);
    let r = keep(&app, "ada", body(&old, &[&id("b.jpg")], &[])).await;
    assert_eq!(r.status, 409, "stale stamp: {}", r.json);
    assert!(there(&app, "ada/T/b.jpg"));
    // Not duplicates on A-B after the page loaded.
    let (ta, tb) = (th["ada/T/a.jpg"].clone(), th["ada/T/b.jpg"].clone());
    let m = send(&app, "POST", "/api/photos/lookalikes/dismiss", Some("ada"), &[], &json!({"pairs": [[ta, tb]]}).to_string()).await;
    assert_eq!(m.status, 200, "{}", m.json);
    let r = keep(&app, "ada", body(&new, &[&id("b.jpg")], &[])).await;
    assert_eq!(r.status, 409, "marked Not duplicates since: {}", r.json);
    assert!(there(&app, "ada/T/b.jpg"));
    let m = send(
        &app,
        "POST",
        "/api/photos/lookalikes/undismiss",
        Some("ada"),
        &[],
        &json!({"pairs": [[th["ada/T/a.jpg"], th["ada/T/b.jpg"]]]}).to_string(),
    )
    .await;
    assert_eq!(m.status, 200, "{}", m.json);
    // S5b lifted S4's "not ready": a starred copy goes and its star moves to the kept copy.
    let star = send(&app, "POST", &format!("/api/files/{}/star", id("b.jpg")), Some("ada"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = keep(&app, "ada", body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("b.jpg")]), "{}", r.json);
    assert!(!there(&app, "ada/T/b.jpg"));
}

/// Rule 11: a moment photo stays unless chosen; chosen with a direct final moment pair it goes.
#[tokio::test]
async fn v3_moment_photo_only_when_chosen() {
    let f = [("ada/M/a.jpg", (80, 60)), ("ada/M/b.jpg", (72, 54)), ("ada/M/m.jpg", (64, 48))];
    let (app, th) = app_with("lk-v3-moment", &["ada"], &f).await;
    pairs(&app, &th, &[("ada/M/a.jpg", "ada/M/b.jpg", "saved"), ("ada/M/a.jpg", "ada/M/m.jpg", "moment")]);
    let ids = ids_of(&app);
    let id = |n: &str| ids[&format!("ada/M/{n}")].clone();
    let (g, p) = group(&app, "ada", "a.jpg").await;
    assert_eq!(p["m.jpg"]["v3"]["default"], json!("moment"), "{g}");
    // A moment pair makes both ends separate photos (A and M); B is the version's best.
    let r = keep(&app, "ada", body(&g, &[&id("m.jpg")], &[])).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(there(&app, "ada/M/m.jpg"), "an unchosen moment photo was binned");
    let r = keep(&app, "ada", body(&g, &[&id("m.jpg")], &[&id("m.jpg")])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("m.jpg")]), "{}", r.json);
}

/// U2: Ben's copy in ada's group is never binned, and never counts as ada's last copy; Ben (not
/// the owner) bins only his own files and can't name ada's.
#[tokio::test]
async fn v3_keep_second_user() {
    let f =
        [("ben/starbase-mounts/T/a.jpg", (80, 60)), ("ada/M/b.jpg", (64, 48)), ("ada/M/c.jpg", (56, 42)), ("ben/starbase-mounts/T/e.jpg", (40, 30))];
    let (app, th) = app_with("lk-v3-ben", &["ada", "ben"], &f).await;
    let names = ["ben/starbase-mounts/T/a.jpg", "ada/M/b.jpg", "ada/M/c.jpg", "ben/starbase-mounts/T/e.jpg"];
    let mut all = Vec::new();
    for (i, x) in names.iter().enumerate() {
        for y in &names[i + 1..] {
            all.push((*x, *y, "saved"));
        }
    }
    pairs(&app, &th, &all);
    let ids = ids_of(&app);
    let id = |p: &str| ids[p].clone();
    // Ben bins e and names ada's b: refused, nothing binned.
    let (bg, _) = group(&app, "ben", "a.jpg").await;
    let r = keep(&app, "ben", body(&bg, &[&id("ben/starbase-mounts/T/e.jpg"), &id("ada/M/b.jpg")], &[])).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(there(&app, "ben/starbase-mounts/T/e.jpg") && there(&app, "ada/M/b.jpg"));
    // ada: binning both of hers leaves only Ben's: refused.
    let (g, _) = group(&app, "ada", "b.jpg").await;
    let r = keep(&app, "ada", body(&g, &[&id("ada/M/b.jpg"), &id("ada/M/c.jpg")], &[&id("ada/M/b.jpg")])).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(there(&app, "ada/M/b.jpg") && there(&app, "ada/M/c.jpg"));
    // ada ticks Ben's a and her c: only c goes, Ben's stays.
    let r = keep(&app, "ada", body(&g, &[&id("ben/starbase-mounts/T/a.jpg"), &id("ada/M/c.jpg")], &[&id("ben/starbase-mounts/T/a.jpg")])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("ada/M/c.jpg")]), "{}", r.json);
    assert!(there(&app, "ben/starbase-mounts/T/a.jpg") && there(&app, "ben/starbase-mounts/T/e.jpg"), "Ben's files untouched");
    // Ben bins his e (his a stays).
    let (bg, _) = group(&app, "ben", "a.jpg").await;
    let r = keep(&app, "ben", body(&bg, &[&id("ben/starbase-mounts/T/e.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("ben/starbase-mounts/T/e.jpg")]), "{}", r.json);
    assert!(there(&app, "ada/M/b.jpg") && there(&app, "ben/starbase-mounts/T/a.jpg"));
    let _ = get(&app, "/api/photos/lookalikes", Some("ben"), &[]).await;
}

/// Review r885 (card 177 tri-state): the "not ready" guard reads stars and albums with readers
/// that turn a read error into "none". A NAS blip on the person's starred list must refuse the
/// Keep (unknown), never bin the starred copy as if it had no star.
#[tokio::test]
async fn r885_v3_star_list_read_error_refuses() {
    let (app, _, ids) = james("lk-v3-r885-star").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let star = send(&app, "POST", &format!("/api/files/{}/star", id("b.jpg")), Some("ada"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    let (g, _) = group(&app, "ada", "a.jpg").await;
    // The starred list can't be read now (a read error, not "missing").
    let prefs = app.store.meta().join("people").join("ada.json");
    assert!(prefs.is_file(), "the star was saved at {}", prefs.display());
    std::fs::remove_file(&prefs).unwrap();
    std::fs::create_dir_all(&prefs).unwrap();
    let r = keep(&app, "ada", body(&g, &[&id("b.jpg")], &[])).await;
    assert!(there(&app, "ada/T/b.jpg"), "the starred copy was binned on an unreadable star list: {} {}", r.status, r.json);
    assert_eq!(r.status, 409, "{}", r.json);
}

/// Review r885 M2: a copy with Starbase edits AND a rating in its sidecar. The guard asked
/// `keep_reason`, which answers "edited" first, so the rating was never seen and the rated copy
/// was binned. The rating must hold it whatever else the sidecar has.
#[tokio::test]
async fn r885_v3_edited_and_rated_copy_refuses() {
    let (app, _, ids) = james("lk-v3-r885-rated").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    // B's sidecar now holds a quarter turn and a 3-star rating (made in another tab).
    const RATED: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="3"/></rdf:RDF></x:xmpmeta>"#;
    let e: starbase_photo_edit::Edits = serde_json::from_str(r#"{"rot90": 1}"#).unwrap();
    let geo = super::sidecar::Geo { width: 72, height: 54, orientation: 1 };
    let super::sidecar::Merged::Write(x) = super::sidecar::merge(Some(RATED.as_bytes()), Some(&e), &geo).unwrap() else { panic!("no write") };
    assert_eq!(super::dups_keep::edited_or_rated(&x), Some(super::dups_keep::EDITED), "fixture: edited (which hid the rating)");
    assert!(String::from_utf8_lossy(&x).contains(r#"xmp:Rating="3""#), "fixture keeps the rating");
    std::fs::write(app.store.full("ada/T/b.jpg.xmp"), x).unwrap();
    let r = keep(&app, "ada", body(&g, &[&id("b.jpg")], &[])).await;
    // S5: the rating is never lost: refused (nothing binned), or moved onto the kept copy a.
    let moved = std::fs::read(app.store.full("ada/T/a.jpg.xmp"))
        .ok()
        .and_then(|b| super::sidecar::simple_value(&b, "http://ns.adobe.com/xap/1.0/", "Rating"));
    match r.status {
        409 => assert!(there(&app, "ada/T/b.jpg"), "{}", r.json),
        200 => assert_eq!(moved.as_deref(), Some("3"), "the edited + rated copy was binned without its rating: {}", r.json),
        s => panic!("{s} {}", r.json),
    }
}

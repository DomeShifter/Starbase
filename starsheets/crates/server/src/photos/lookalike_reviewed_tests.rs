//! Card 368 SK (spec M6, M7): the "reviewed" mark of a Look-alikes group is held by its FILES,
//! not by which copy is the best. Through the real HTTP routes: a reviewed group stays hidden
//! when its best copy changes (a place filled in), shows again when a new file joins, when two
//! reviewed groups merge, and after Undo; another person's marks hide nothing.

use super::dups_keep::{KeptBy, kept_by, write_kept};
use super::http::send;
use super::lookalike_keep_moves_tests::ids_of;
use super::lookalike_route_tests::indexed;
use super::lookalike_v3_tests::{app_with, app_with_bytes, group, meta, only_pairs, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const KEEPALL: &str = "/api/photos/lookalikes/keepall";
const A: &str = "ada/T/a.jpg";
const B: &str = "ada/T/b.jpg";
pub(super) const PLACE: Option<(f64, f64)> = Some((51.5, -0.1));

/// Two pictures of the same size that are not the same picture data: nothing before "Has the
/// place" tells them apart, so a place on one of them decides the best copy.
/// Both files are 1,200 bytes (card 368 S3a: a file 2% bigger would decide before the place).
fn twins() -> [Vec<u8>; 2] {
    twins_of(1200, 1200)
}

/// [`twins`] with a.jpg `a_len` bytes and b.jpg `b_len` bytes long.
pub(super) fn twins_of(a_len: usize, b_len: usize) -> [Vec<u8>; 2] {
    let mut b = halves(80, 60);
    for x in 60..76 {
        for y in 40..56 {
            b.put_pixel(x, y, image::Rgb([0, 200, 0]));
        }
    }
    [padded(jpeg(&halves(80, 60)), a_len), padded(jpeg(&b), b_len)]
}

/// A JPEG made exactly `len` bytes long by a comment block (after its first header block): the
/// picture, its size in pixels and its save quality are untouched.
pub(super) fn padded(mut jpeg: Vec<u8>, len: usize) -> Vec<u8> {
    let add = len
        .checked_sub(jpeg.len())
        .filter(|n| (4..60_000).contains(n))
        .unwrap_or_else(|| panic!("a {} byte JPEG can't be made {len} bytes", jpeg.len()));
    let at = if jpeg[2..4] == [0xFF, 0xE0] { 4 + usize::from(u16::from_be_bytes([jpeg[4], jpeg[5]])) } else { 2 };
    let mut block = vec![0xFF, 0xFE];
    block.extend(((add - 2) as u16).to_be_bytes());
    block.resize(add, b' ');
    jpeg.splice(at..at, block);
    assert_eq!(jpeg.len(), len);
    jpeg
}

/// ada's library: a.jpg and b.jpg, one Look-alikes group.
async fn two(what: &str, users: &[&str]) -> Shared {
    let [a, b] = twins();
    let (app, th) = app_with_bytes(what, users, &[(A, a), (B, b)], None).await;
    only_pairs(&app, &th, &[(A, B, "saved")]).await;
    app
}

/// The group holding `name` as ada's page lists it now (Null: not listed) and its photos by name.
pub(super) async fn listed(app: &Shared, name: &str) -> (Value, HashMap<String, Value>) {
    super::lookalike_cache::changed(&app.store.root);
    group(app, "ada", name).await
}

pub(super) async fn keep_all(app: &Shared, g: &Value) {
    let k = send(app, "POST", KEEPALL, Some("ada"), &[], &json!({"key": g["key"], "stamp": g["stamp"]}).to_string()).await;
    assert_eq!((k.status, k.json["binned"].clone()), (200, json!(0)), "Keep all refused: {}", k.json);
}

pub(super) async fn undo(app: &Shared, key: &Value) {
    let k = send(app, "POST", KEEPALL, Some("ada"), &[], &json!({"key": key, "on": false}).to_string()).await;
    assert_eq!(k.status, 200, "Undo refused: {}", k.json);
}

fn marks(app: &Shared, user: &str) -> usize {
    service(&app.store).unwrap().with_db(|ix| kept_by(ix, user, KeptBy::Lookalike).unwrap()).values().map(|s| s.len()).sum()
}

pub(super) fn best_of(p: &HashMap<String, Value>) -> String {
    let best: Vec<&String> = p.iter().filter(|(_, v)| v["best"] == true).map(|(n, _)| n).collect();
    assert_eq!(best.len(), 1, "one best copy: {p:?}");
    best[0].clone()
}

/// a.jpg has the place and is the best; ada reviews the group; then b.jpg has the place instead.
/// Returns the reviewed group as the page sent it.
async fn reviewed_then_best_changes(app: &Shared) -> Value {
    meta(app, A, None, PLACE, None);
    let (g, p) = listed(app, "a.jpg").await;
    assert_eq!((best_of(&p).as_str(), g["files_n"].clone()), ("a.jpg", json!(2)), "{g}");
    keep_all(app, &g).await;
    assert!(listed(app, "a.jpg").await.0.is_null(), "Keep all did not hide the group");
    meta(app, A, None, None, None);
    meta(app, B, None, PLACE, None);
    g
}

/// The best copy really changed: once the group shows again, b.jpg is the best under a new key.
async fn assert_best_is_now_b(app: &Shared, before: &Value) {
    let (g, p) = listed(app, "a.jpg").await;
    assert!(!g.is_null(), "the group does not show");
    assert_eq!(best_of(&p), "b.jpg", "{g}");
    assert_ne!(g["key"], before["key"], "the test never changed the group's key: {g}");
}

/// M6: the mark is held by the files, so a new best copy (a new group key) does not show it again.
#[tokio::test]
async fn a_reviewed_group_stays_hidden_when_its_best_changes() {
    let app = two("lk-reviewed-best", &["ada"]).await;
    let g = reviewed_then_best_changes(&app).await;
    assert!(listed(&app, "a.jpg").await.0.is_null(), "a reviewed group showed again because its best copy changed");
    assert!(app.store.full(A).exists() && app.store.full(B).exists());
    // Positive control: without the mark the same read lists it, with b.jpg the best.
    undo(&app, &g["key"]).await;
    assert_best_is_now_b(&app, &g).await;
}

/// M7: neither copy has a place when ada reviews the group; a place then filled in on the copy
/// that was not the best makes it the best. The group stays hidden.
#[tokio::test]
async fn keep_all_that_fills_a_place_stays_hidden() {
    let app = two("lk-reviewed-fill", &["ada"]).await;
    let (g, p) = listed(&app, "a.jpg").await;
    let was = best_of(&p);
    let other = if was == "a.jpg" { "b.jpg" } else { "a.jpg" };
    keep_all(&app, &g).await;
    assert!(listed(&app, "a.jpg").await.0.is_null(), "Keep all did not hide the group");
    meta(&app, &format!("ada/T/{other}"), None, PLACE, None);
    assert!(listed(&app, "a.jpg").await.0.is_null(), "filling a place showed the reviewed group again");
    // Positive control: the place did change the best copy and the key.
    undo(&app, &g["key"]).await;
    let (g2, p2) = listed(&app, "a.jpg").await;
    assert!(!g2.is_null(), "Undo did not show the group again");
    assert_eq!(best_of(&p2), other, "{g2}");
    assert_ne!(g2["key"], g["key"], "{g2}");
}

/// Nothing loosened: a new file in a reviewed group (even after its best changed) shows it again.
#[tokio::test]
async fn a_new_copy_still_shows_it_again() {
    let app = two("lk-reviewed-new", &["ada"]).await;
    reviewed_then_best_changes(&app).await;
    assert!(listed(&app, "a.jpg").await.0.is_null(), "a reviewed group showed again because its best copy changed");
    let before = marks(&app, "ada");
    std::fs::write(app.store.full("ada/T/a2.jpg"), std::fs::read(app.store.full(A)).unwrap()).unwrap();
    service(&app.store).unwrap().full_scan();
    indexed(&app, "ada", "ada/T", 3).await;
    let (g, p) = listed(&app, "a.jpg").await;
    assert!(!g.is_null(), "a group with a NEW file stayed hidden");
    assert_eq!(g["files_n"], json!(3), "{g}");
    assert!(p.contains_key("b.jpg"), "{g}");
    assert_eq!(marks(&app, "ada"), before, "a page load wrote or dropped marks");
}

/// No over-hiding: two reviewed groups that become one group show again, because no single mark
/// holds all four files (the marks are never added together).
#[tokio::test]
async fn two_reviewed_groups_that_merge_show_again() {
    let f = [(A, (80, 60)), (B, (72, 54)), ("ada/T/c.jpg", (64, 48)), ("ada/T/d.jpg", (56, 42))];
    let (app, th) = app_with("lk-reviewed-merge", &["ada"], &f).await;
    only_pairs(&app, &th, &[(A, B, "saved"), ("ada/T/c.jpg", "ada/T/d.jpg", "saved")]).await;
    let (g1, _) = listed(&app, "a.jpg").await;
    let (g2, _) = listed(&app, "c.jpg").await;
    assert_eq!((g1["files_n"].clone(), g2["files_n"].clone()), (json!(2), json!(2)), "{g1} {g2}");
    assert_ne!(g1["key"], g2["key"]);
    keep_all(&app, &g1).await;
    let (g2, _) = listed(&app, "c.jpg").await;
    keep_all(&app, &g2).await;
    assert!(listed(&app, "a.jpg").await.0.is_null() && listed(&app, "c.jpg").await.0.is_null(), "Keep all did not hide both groups");
    assert_eq!(marks(&app, "ada"), 4);
    // A group is a star around its best copy: a.jpg now pairs with every other file.
    pairs(&app, &th, &[(A, "ada/T/c.jpg", "saved"), (A, "ada/T/d.jpg", "saved")]);
    let (g, p) = listed(&app, "a.jpg").await;
    assert!(!g.is_null(), "two reviewed groups that merged stayed hidden");
    assert_eq!((g["files_n"].clone(), p.len()), (json!(4), 4), "{g}");
}

/// No over-hiding: ben's marks that hold every one of ada's files (under any key) hide nothing
/// of ada's. The same rows written as ada's do hide it (the read sees such a mark).
#[tokio::test]
async fn bens_marks_never_hide_adas_group() {
    let app = two("lk-reviewed-ben", &["ada", "ben"]).await;
    let (g, _) = listed(&app, "a.jpg").await;
    let ids = ids_of(&app);
    let files = vec![ids[A].clone(), ids[B].clone()];
    let own_key = g["key"].as_str().unwrap().to_string();
    let seed = |user: &str, key: &str, on: bool| {
        service(&app.store).unwrap().with_db(|ix| write_kept(ix, user, KeptBy::Lookalike, key, &files, on).unwrap());
    };
    for key in ["feedfacefeedface", own_key.as_str()] {
        seed("ben", key, true);
    }
    assert_eq!(marks(&app, "ben"), 4);
    assert!(!listed(&app, "a.jpg").await.0.is_null(), "ben's marks hid ada's group");
    // Positive control: one such mark of ada's own, under a key that is not the group's, hides it.
    seed("ada", "feedfacefeedface", true);
    assert!(listed(&app, "a.jpg").await.0.is_null(), "ada's own mark that holds every file did not hide the group");
    seed("ada", "feedfacefeedface", false);
    assert!(!listed(&app, "a.jpg").await.0.is_null());
    assert_eq!(marks(&app, "ben"), 4, "ada's Undo touched ben's marks");
}

/// Undo sends the key the group had when it was reviewed: it still finds the mark after the best
/// copy (and so the group's key) changed, removes only that mark, and the group shows again.
#[tokio::test]
async fn undo_still_shows_it_after_the_best_changed() {
    let app = two("lk-reviewed-undo", &["ada"]).await;
    let g = reviewed_then_best_changes(&app).await;
    assert_eq!(marks(&app, "ada"), 2);
    assert!(listed(&app, "a.jpg").await.0.is_null(), "a reviewed group showed again because its best copy changed");
    undo(&app, &g["key"]).await;
    assert_eq!(marks(&app, "ada"), 0, "Undo left marks behind");
    assert_best_is_now_b(&app, &g).await;
}

fn mark(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}

/// The rule itself: ONE mark must hold every file, under any key; nothing to check is never hidden.
#[test]
fn one_mark_must_hold_every_file() {
    use super::dups_keep::Reviewed;
    let kept: HashMap<String, HashSet<String>> = [("k1".to_string(), mark(&["a", "b"])), ("k2".to_string(), mark(&["b", "c", "d"]))].into();
    let r = Reviewed::of(&kept);
    assert!(r.hides(&["a", "b"]) && r.hides(&["b", "a"]) && r.hides(&["c", "d", "b"]));
    // A file of the mark that left the group (binned, deleted): the files left were all reviewed.
    assert!(r.hides(&["c", "d"]) && r.hides(&["d", "c"]));
    // A new file; files spread over two marks (never added together), in either order.
    assert!(!r.hides(&["a", "b", "new"]) && !r.hides(&["new", "a", "b"]));
    assert!(!r.hides(&["a", "b", "c"]) && !r.hides(&["c", "b", "a"]) && !r.hides(&["a", "c"]));
    // No file ids (a group that could not be read): shown.
    assert!(!r.hides(&[]));
    assert!(!Reviewed::of(&HashMap::new()).hides(&["a", "b"]) && !Reviewed::of(&HashMap::new()).hides(&[]));
}

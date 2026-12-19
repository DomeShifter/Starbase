//! Card 368 S4a-3 on the Exact copies page (spec 3c, S1, E9, E18): Keep there is the same path,
//! so with `"fill": 2` a kept exact copy's missing date is filled from the other copies, kept
//! or binned; a date in a kept copy's details file (typed) is never touched. Through the real
//! HTTP routes.
//!
//! E18, as the code is: a HEIC picture or a video is never hashed, so it is never on this
//! page; a picture that was hashed and then could not be decoded (a broken JPEG) is, as a copy
//! "still being read". Such a copy stays (as today), gives nothing and takes nothing.

use super::http::{get, send};
use super::index::State;
use super::lookalike_fill_fresh_tests::{bin_text, refused_whole, undo_records};
use super::lookalike_fill_tests::{NEW, date_of, give};
use super::lookalike_giver_tests::OLD;
use super::lookalike_keep_moves_tests::{KEEP, binned, side_of};
use super::lookalike_v3_tests::app_with_bytes;
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const DIRS: [&str; 3] = ["A", "B", "C"];

/// The Exact copies group holding file `id`, as ada sees it now (None: no such group).
pub(super) async fn exact_of(app: &Shared, id: &str) -> Option<Value> {
    super::lookalike_cache::changed(&app.store.root);
    let g = get(app, "/api/photos/duplicates", Some("ada"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let has = |g: &&Value| g["photos"].as_array().into_iter().flatten().any(|p| p["id"] == id);
    g.json["groups"].as_array().expect("the Exact copies answer lists its groups").iter().find(has).cloned()
}

async fn exact(app: &Shared, id: &str) -> Value {
    exact_of(app, id).await.unwrap_or_else(|| panic!("no Exact copies group with {id}"))
}

fn ids(app: &Shared) -> HashMap<String, String> {
    app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect()
}

/// A Keep of Exact copies group `g`: `bin` are his ticks (all sent as chosen); `fill` adds the
/// flag and the arrivals the page drew.
async fn keep(app: &Shared, g: &Value, bin: &[String], fill: Option<&[Value]>) -> super::http::Got {
    let mut body = json!({"exact": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": bin});
    if let Some(shown) = fill {
        body["fill"] = json!(2);
        body["shown"] = json!(shown);
    }
    send(app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await
}

/// Spec 3c (S1, E9): three identical files. B (kept) has the earlier date in its details file,
/// C (binned) a later one, A (kept) none: A takes B's date, the earliest, from a copy that
/// stays, and B, whose date is typed, is byte-identical afterwards. A list of arrivals that is
/// not the server's own is refused whole first (D2 holds on this page too).
#[tokio::test]
async fn p5_exact_group_fills_the_kept_copy_and_one_with_a_typed_date_keeps_it() {
    let bytes = jpeg(&halves(60, 40));
    let path = |d: &str| format!("ada/{d}/p.jpg");
    let paths: Vec<String> = DIRS.map(path).to_vec();
    let files: Vec<(&str, Vec<u8>)> = paths.iter().map(|p| (p.as_str(), bytes.clone())).collect();
    let (app, _) = app_with_bytes("fill-exact", &["ada"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    let index = ids(&app);
    let id = |d: &str| index[&path(d)].clone();
    give(&app, &path("B"), OLD);
    give(&app, &path("C"), NEW);
    let b_before = side_of(&app, &path("B"));
    let g = exact(&app, &id("A")).await;
    // His ticks: only C goes. What the page shows for them: B's date arrives on A.
    let r = keep(&app, &g, &[id("C")], Some(&[])).await;
    let (pa, pb, pc) = (path("A"), path("B"), path("C"));
    refused_whole(&app, &r, &[pa.as_str()], &[pa.as_str(), pb.as_str(), pc.as_str()], "nothing shown arriving");
    let shown = [json!({"to": id("A"), "field": "date", "from": id("B")})];
    let r = keep(&app, &g, &[id("C")], Some(&shown)).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("C")]), "{}", r.json);
    assert_eq!(date_of(&app, &path("A")).as_deref(), Some(OLD), "the kept copy without a date takes the earliest one, from a copy that stays");
    assert_eq!(side_of(&app, &path("B")), b_before, "a date in a kept copy's details file is never touched");
    for d in ["A", "B"] {
        assert_eq!(std::fs::read(app.store.full(&path(d))).unwrap(), bytes, "{d}: the picture file is never written");
    }
    // The reads `refused_whole` trusts do see a Keep that went through.
    assert_eq!(undo_records(&app), 1, "control: this Keep can be undone");
    assert!(bin_text(&app).contains(&format!("\"{}\"", path("C"))), "control: C is in the Bin's records: {}", bin_text(&app));
}

/// S7 on this page, and the S4a-2 review's carried check: sixty identical files, he keeps
/// thirty and bins thirty, one of the binned has the only date. Every kept copy gets it in its
/// own details file; or (one write fails) none does, nothing is binned, and the undo record
/// written before the first write is taken away again.
#[tokio::test]
async fn exact_sixty_copies_fill_whole_or_a_failed_write_leaves_nothing_and_no_undo_record() {
    let bytes = jpeg(&halves(64, 48));
    let path = |i: usize| format!("ada/D{i:02}/p.jpg");
    for fail in [false, true] {
        let paths: Vec<String> = (0..60).map(path).collect();
        let files: Vec<(&str, Vec<u8>)> = paths.iter().map(|p| (p.as_str(), bytes.clone())).collect();
        let (app, _) = app_with_bytes(if fail { "fill-exact-sixty-fail" } else { "fill-exact-sixty" }, &["ada"], &files, None).await;
        super::hold_index_lag(&app.store.root);
        let index = ids(&app);
        let id = |i: usize| index[&path(i)].clone();
        give(&app, &path(59), OLD);
        if fail {
            keep_merge::fail_write(&app.store.full(&path(17)).to_string_lossy());
        }
        let g = exact(&app, &id(0)).await;
        assert_eq!(g["photos"].as_array().map(Vec::len), Some(60), "setup: one group of sixty: {g}");
        let bin: Vec<String> = (30..60).map(id).collect();
        let shown: Vec<Value> = (0..30).map(|i| json!({"to": id(i), "field": "date", "from": id(59)})).collect();
        let r = keep(&app, &g, &bin, Some(&shown)).await;
        let dated = (0..30).filter(|&i| date_of(&app, &path(i)).as_deref() == Some(OLD)).count();
        let left = (30..60).filter(|&i| app.store.full(&path(i)).is_file()).count();
        if fail {
            assert_eq!((r.status, dated, left), (409, 0, 30), "refused whole: no copy written, none binned: {}", r.json);
            assert!(r.json["error"].as_str().unwrap_or("").contains("Couldn't add the details"), "{}", r.json);
            assert!((0..30).all(|i| side_of(&app, &path(i)).is_none()), "a details file was left behind");
            assert_eq!(undo_records(&app), 0, "the failed Keep's undo record is dropped");
            assert!(!bin_text(&app).contains("/p.jpg\""), "nothing in the Bin's records: {}", bin_text(&app));
        } else {
            assert_eq!((r.status, dated, left), (200, 30, 0), "whole: every kept copy has the date: {}", r.json);
            assert_eq!(binned(&r.json).len(), 30, "{}", r.json);
            assert_eq!(undo_records(&app), 1, "control: the same read sees the record of a Keep that went through");
            assert!(bin_text(&app).contains(&format!("\"{}\"", path(59))), "control: the same read sees a binned copy");
        }
    }
}

/// Writes `files` into the library after it was set up and waits until the index holds each
/// of them in a state `done` accepts.
async fn add_files(app: &Shared, files: &[(&str, &[u8])], done: impl Fn(&super::index::Row) -> bool) {
    for (p, bytes) in files {
        std::fs::create_dir_all(app.store.full(p).parent().unwrap()).unwrap();
        std::fs::write(app.store.full(p), bytes).unwrap();
    }
    let svc = service(&app.store).unwrap();
    let t = Instant::now();
    loop {
        rescan(&svc);
        if files.iter().all(|(p, _)| svc.row(p).is_some_and(|r| done(&r))) {
            break;
        }
        let rows: Vec<_> = files.iter().map(|(p, _)| svc.row(p).map(|r| (r.state, r.hash))).collect();
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed as expected: {rows:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    super::testkit::settle_async(&svc).await;
}

/// E18, first half: two identical HEIC pictures and two identical videos are in the library
/// (the index holds them) but are never hashed, so the Exact copies page does not list them
/// and no Keep there can name them. Control: the same answer lists the two identical JPEGs
/// beside them; a filling Keep of that group leaves the HEIC and video files as they were.
#[tokio::test]
async fn e18_identical_heic_pictures_and_videos_are_not_on_exact_copies() {
    let bytes = jpeg(&halves(60, 40));
    let (j1, j2) = ("ada/E/one.jpg", "ada/F/one.jpg");
    let (app, _) = app_with_bytes("fill-exact-heic", &["ada"], &[(j1, bytes.clone()), (j2, bytes)], None).await;
    let other: [(&str, &[u8]); 4] = [
        ("ada/E/two.heic", b"not decoded here: a HEIC picture"),
        ("ada/F/two.heic", b"not decoded here: a HEIC picture"),
        ("ada/E/film.mp4", b"not decoded here: a video"),
        ("ada/F/film.mp4", b"not decoded here: a video"),
    ];
    add_files(&app, &other, |_| true).await;
    super::hold_index_lag(&app.store.root);
    let svc = service(&app.store).unwrap();
    let index = ids(&app);
    for (p, _) in &other {
        let r = svc.row(p).unwrap();
        assert_eq!((r.state, r.hash), (State::Unsupported, None), "{p}: listed in the library, never hashed");
        assert!(index.contains_key(*p), "{p}: a file of ada's library");
        assert_eq!(exact_of(&app, &index[*p]).await, None, "{p}: not on the Exact copies page");
    }
    give(&app, j2, OLD);
    let g = exact(&app, &index[j1]).await;
    assert_eq!(g["photos"].as_array().map(Vec::len), Some(2), "control: the two JPEGs are a group of two: {g}");
    let shown = [json!({"to": index[j1], "field": "date", "from": index[j2]})];
    let r = keep(&app, &g, &[index[j2].clone()], Some(&shown)).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![index[j2].clone()]), "control: {}", r.json);
    assert_eq!(date_of(&app, j1).as_deref(), Some(OLD), "control: the kept JPEG takes the binned one's date");
    for (p, bytes) in &other {
        assert_eq!(std::fs::read(app.store.full(p)).unwrap(), *bytes, "{p}: untouched");
        assert_eq!(side_of(&app, p), None, "{p}: no details file was made for it");
    }
}

/// E18, second half: two identical pictures Photos hashed but cannot decode (a broken JPEG)
/// ARE an Exact copies group, each a copy "still being read". Keep leaves a ticked one where it
/// is, with and without the flag: today's answer both times (409 "Nothing was binned: 1 copy
/// left: kept: reading.", given before any detail is looked at), and nothing is written.
#[tokio::test]
async fn e18_two_broken_pictures_are_a_group_and_keep_leaves_both() {
    let (ok, x, y) = ("ada/G/fine.jpg", "ada/G/broken.jpg", "ada/H/broken.jpg");
    let (app, _) = app_with_bytes("fill-exact-broken", &["ada"], &[(ok, jpeg(&halves(60, 40)))], None).await;
    let broken: &[u8] = b"\xFF\xD8\xFF\xE0 this was a picture once";
    add_files(&app, &[(x, broken), (y, broken)], |r| r.state == State::Failed && r.hash.is_some()).await;
    super::hold_index_lag(&app.store.root);
    let index = ids(&app);
    give(&app, y, OLD);
    let y_before = side_of(&app, y);
    let mut answers = Vec::new();
    for fill in [false, true] {
        let g = exact(&app, &index[x]).await;
        let photos = g["photos"].as_array().unwrap();
        assert_eq!(photos.len(), 2, "the two broken pictures are a group: {g}");
        for p in photos {
            assert_eq!((&p["v3"]["hard"], &p["v3"]["default"]), (&json!("reading"), &json!("hard")), "each stays, as still being read: {g}");
        }
        let none: &[Value] = &[];
        let r = keep(&app, &g, &[index[y].clone()], fill.then_some(none)).await;
        let said = r.json["error"].as_str().unwrap_or_default();
        assert_eq!((r.status, said), (409, "Nothing was binned: 1 copy left: kept: reading."), "fill {fill}: Keep answers as today: {}", r.json);
        assert_eq!(binned(&r.json), Vec::<String>::new(), "fill {fill}: {}", r.json);
        let why: Vec<&str> =
            r.json["skipped"].as_array().into_iter().flatten().filter(|s| s["id"] == json!(index[y])).filter_map(|s| s["why"].as_str()).collect();
        assert_eq!(why, vec!["kept: reading"], "fill {fill}: the ticked copy stays and the answer says why: {}", r.json);
        answers.push((r.status, r.json["skipped"].clone(), r.json["binned"].clone()));
        assert!(app.store.full(x).is_file() && app.store.full(y).is_file(), "fill {fill}: both files are where they were");
        assert_eq!(side_of(&app, x), None, "fill {fill}: the copy that can't be decoded takes nothing");
        assert_eq!(side_of(&app, y), y_before, "fill {fill}: the giver-to-be is untouched");
    }
    assert_eq!(answers[0], answers[1], "the flag changes nothing for a group Photos cannot decode");
    assert_eq!(undo_records(&app), 0, "nothing was written, so there is nothing to undo");
}

/// E18 where it can matter: a group of broken pictures never gets as far as its details (the
/// test above), so here one copy of three identical good pictures is one the index holds as
/// "could not be decoded" (hashed, state failed). B has the only date, A is kept without one, C
/// goes. Control (B read as usual): B's date arrives on A. B not decodable: the page shows it
/// as "reading", it gives nothing, A takes nothing, C is binned as today, B is untouched.
#[tokio::test]
async fn e18_a_copy_photos_cannot_decode_stays_gives_nothing_and_takes_nothing() {
    let bytes = jpeg(&halves(60, 40));
    let path = |d: &str| format!("ada/{d}/q.jpg");
    for undecodable in [false, true] {
        let paths: Vec<String> = DIRS.map(path).to_vec();
        let files: Vec<(&str, Vec<u8>)> = paths.iter().map(|p| (p.as_str(), bytes.clone())).collect();
        let (app, _) = app_with_bytes(if undecodable { "fill-exact-mixed-failed" } else { "fill-exact-mixed" }, &["ada"], &files, None).await;
        super::hold_index_lag(&app.store.root);
        let index = ids(&app);
        let id = |d: &str| index[&path(d)].clone();
        give(&app, &path("B"), OLD);
        if undecodable {
            let failed = State::Failed as i64;
            let n = service(&app.store)
                .unwrap()
                .with_db(|ix| ix.conn().execute("UPDATE photos SET state = ?2 WHERE path = ?1", rusqlite::params![path("B"), failed]));
            assert_eq!(n.unwrap(), 1, "setup: B is held as not decodable");
        }
        let b_before = side_of(&app, &path("B"));
        let g = exact(&app, &id("A")).await;
        let hard = g["photos"].as_array().unwrap().iter().find(|p| p["id"] == json!(id("B"))).map(|p| p["v3"]["hard"].clone());
        assert_eq!(hard, Some(if undecodable { json!("reading") } else { Value::Null }), "setup: how the page shows B: {g}");
        let shown = if undecodable { vec![] } else { vec![json!({"to": id("A"), "field": "date", "from": id("B")})] };
        let r = keep(&app, &g, &[id("C")], Some(&shown)).await;
        assert_eq!((r.status, binned(&r.json)), (200, vec![id("C")]), "undecodable {undecodable}: C is binned as today: {}", r.json);
        let want = if undecodable { None } else { Some(OLD) };
        assert_eq!(date_of(&app, &path("A")).as_deref(), want, "undecodable {undecodable}: what A took from B");
        assert_eq!(side_of(&app, &path("B")), b_before, "undecodable {undecodable}: B's details file is untouched");
        assert!(app.store.full(&path("B")).is_file(), "undecodable {undecodable}: B stays");
    }
}

/// Carried from the #1230 review (card 368 S4a-4): a KEPT copy Photos could not decode takes
/// nothing. A has the only date, B is kept without one, C goes. Control (B read as usual): A's
/// date arrives on B. B not decodable: nothing arrives on it and it gets no details file.
#[tokio::test]
async fn e18_a_kept_copy_photos_cannot_decode_takes_nothing() {
    let bytes = jpeg(&halves(60, 40));
    let path = |d: &str| format!("ada/{d}/k.jpg");
    for undecodable in [false, true] {
        let paths: Vec<String> = DIRS.map(path).to_vec();
        let files: Vec<(&str, Vec<u8>)> = paths.iter().map(|p| (p.as_str(), bytes.clone())).collect();
        let (app, _) = app_with_bytes(if undecodable { "fill-exact-kept-failed" } else { "fill-exact-kept" }, &["ada"], &files, None).await;
        super::hold_index_lag(&app.store.root);
        let index = ids(&app);
        let id = |d: &str| index[&path(d)].clone();
        give(&app, &path("A"), OLD);
        if undecodable {
            let failed = State::Failed as i64;
            let n = service(&app.store)
                .unwrap()
                .with_db(|ix| ix.conn().execute("UPDATE photos SET state = ?2 WHERE path = ?1", rusqlite::params![path("B"), failed]));
            assert_eq!(n.unwrap(), 1, "setup: B is held as not decodable");
        }
        let g = exact(&app, &id("A")).await;
        let shown = if undecodable { vec![] } else { vec![json!({"to": id("B"), "field": "date", "from": id("A")})] };
        let r = keep(&app, &g, &[id("C")], Some(&shown)).await;
        assert_eq!((r.status, binned(&r.json)), (200, vec![id("C")]), "undecodable {undecodable}: C is binned as today: {}", r.json);
        let want = if undecodable { None } else { Some(OLD) };
        assert_eq!(date_of(&app, &path("B")).as_deref(), want, "undecodable {undecodable}: what the kept copy B took");
        if undecodable {
            assert_eq!(side_of(&app, &path("B")), None, "a copy that could not be decoded got a details file");
        }
    }
}

/// Carried from the #1230 review (card 368 S4a-4): the flag on Exact copies with a second
/// person. Ben's copy (in his own folder, shared with nobody: ada owns the server, so it is in
/// her library; card 345 S4, James 19 Dec: shared with her by name it would not be) has the
/// only date; ada keeps A and bins C. A takes the date; Ben's picture and its details file are
/// never changed or binned, and neither the answer nor A's details file names Ben's folder.
#[tokio::test]
async fn p5_exact_someone_elses_copy_only_gives_and_is_never_changed() {
    use super::lookalike_fill_tests::SECRET;
    let bytes = jpeg(&halves(60, 40));
    let ben_dir = format!("ben/{SECRET}");
    let (ben, a, c) = (format!("{ben_dir}/s.jpg"), "ada/A/s.jpg".to_string(), "ada/C/s.jpg".to_string());
    let files = [(ben.as_str(), bytes.clone()), (a.as_str(), bytes.clone()), (c.as_str(), bytes.clone())];
    let (app, _) = app_with_bytes("fill-exact-ben", &["ada", "ben"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    let index = ids(&app);
    give(&app, &ben, OLD);
    let ben_before = (std::fs::read(app.store.full(&ben)).unwrap(), side_of(&app, &ben));
    let g = exact(&app, &index[&a]).await;
    assert!(g["photos"].as_array().unwrap().iter().any(|p| p["id"] == json!(index[&ben])), "setup: Ben's copy is in ada's group: {g}");
    // The arrivals must be the server's own: an empty list is refused whole (positive control
    // for the flag: the same Keep with the right list goes through).
    let r = keep(&app, &g, std::slice::from_ref(&index[&c]), Some(&[])).await;
    refused_whole(&app, &r, &[&a], &[&a, &c, &ben], "a list that leaves out Ben's date");
    let shown = [json!({"to": index[&a], "field": "date", "from": index[&ben]})];
    let r = keep(&app, &g, std::slice::from_ref(&index[&c]), Some(&shown)).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![index[&c].clone()]), "{}", r.json);
    assert_eq!(date_of(&app, &a).as_deref(), Some(OLD), "ada's kept copy took the date of Ben's");
    assert_eq!((std::fs::read(app.store.full(&ben)).unwrap(), side_of(&app, &ben)), ben_before, "Ben's copy or its details file changed");
    let said = format!("{}{}", r.json, side_of(&app, &a).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default());
    assert!(!said.contains(SECRET), "Ben's folder is named: {said}");
}

/// Card 368 S4a-4 on this page: identical pictures that record only when they were SAVED
/// (the index holds that as their date). B has a real date in its details file. A, kept, has
/// no date of its own, so B's date arrives on it; the saved date is never a date taken.
#[tokio::test]
async fn exact_a_saved_date_is_no_date_and_the_real_one_arrives() {
    let bytes = super::lookalike_fill_date_tests::saved_only(&jpeg(&halves(60, 40)), "2019:06:03 10:00:00");
    let path = |d: &str| format!("ada/{d}/d.jpg");
    let paths: Vec<String> = DIRS.map(path).to_vec();
    let files: Vec<(&str, Vec<u8>)> = paths.iter().map(|p| (p.as_str(), bytes.clone())).collect();
    let (app, _) = app_with_bytes("fill-exact-saved", &["ada"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    let index = ids(&app);
    let id = |d: &str| index[&path(d)].clone();
    let in_index: Option<String> = service(&app.store)
        .unwrap()
        .with_db(|ix| ix.conn().query_row("SELECT taken FROM photos WHERE path = ?1", [path("A")], |r| r.get(0)).unwrap());
    assert_eq!(in_index.as_deref(), Some(NEW), "setup: the index holds A's saved date as its date");
    give(&app, &path("B"), OLD);
    let g = exact(&app, &id("A")).await;
    let r = keep(&app, &g, &[id("C")], Some(&[json!({"to": id("A"), "field": "date", "from": id("B")})])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("C")]), "the page and Keep read the same date: {}", r.json);
    assert_eq!(date_of(&app, &path("A")).as_deref(), Some(OLD), "the real date arrived on the copy with only a saved date");
}

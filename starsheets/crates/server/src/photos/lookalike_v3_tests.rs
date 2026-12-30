//! Card 319 v3 S3: the Look-alikes answer's versions, version best copies and default Keep/Bin
//! (spec v3 rules 2-4 and 6), through the real route; the old fields stay as they were.

use super::best_copy::{V3In, v3_columns};
use super::http::{get, send};
use super::lookalike_keep::{ColSnap, GroupSnap, stamp};
use super::*;
use crate::{Shared, auth};
use serde_json::json;
use starbase_design::lookalike_rule::{Bucket, Details, Hard, Why};
use starbase_design::lookalike_versions::Pair;

fn col(key: &str, pos: usize, hard: Option<Hard>) -> V3In {
    let mine = !matches!(hard, Some(Hard::NotMine | Hard::Shared));
    V3In { key: key.into(), pos, moment: false, alone: false, hard, details: Details::default(), mine, has: Details::default(), moment_photo: false }
}

/// S2 data review (must): another person's copy ranked first never becomes the version best
/// over my copies, so one of mine is kept by default (else every copy of mine defaults to Bin
/// and Keep refuses).
#[test]
fn a_hard_copy_ranked_first_never_takes_my_keep() {
    let cols = [col("ben/a.jpg", 0, Some(Hard::NotMine)), col("me/b.jpg", 1, None), col("me/c.jpg", 2, None)];
    let edges = [(0, 1, Pair::Saved), (0, 2, Pair::Saved), (1, 2, Pair::Saved)];
    let out = v3_columns(&cols, &edges);
    assert_eq!((out[1].bucket, out[1].why), (Bucket::Keep, Why::Best), "my best copy is kept: {out:?}");
    assert_eq!(out[2].bucket, Bucket::Bin, "{out:?}");
    assert_eq!(out[2].best, 1, "{out:?}");
    assert_eq!(out[0].bucket, Bucket::Hard, "{out:?}");
    // Still reading (mine) is Hard too: the next copy of mine is the best.
    let cols = [col("me/a.jpg", 0, Some(Hard::Reading)), col("me/b.jpg", 1, None)];
    let out = v3_columns(&cols, &[(0, 1, Pair::Saved)]);
    assert_eq!((out[1].bucket, out[1].why), (Bucket::Keep, Why::Best), "{out:?}");
}

/// The stamp covers every column's v3 answer: a default that changes changes the stamp.
#[test]
fn the_stamp_covers_the_v3_defaults() {
    let c = |default: &'static str, reason: &str| ColSnap {
        id: "d".into(),
        files: vec!["d".into()],
        version: 1,
        version_best: "c".into(),
        default,
        reason: reason.into(),
        hard: None,
        moves_to: None,
        arriving: vec![],
        has: Details::default(),
        gives: Details::default(),
        receiver: Some("d".into()),
        moment: false,
        one: None,
        goes: vec![],
    };
    let g = |v3: Vec<ColSnap>| GroupSnap { key: "k".into(), best: "a".into(), versions: vec![], files: vec![], v3, marks: vec![], fill: vec![] };
    assert_ne!(stamp("u", &g(vec![c("bin", "lesser")])), stamp("u", &g(vec![c("keep", "moves:date")])));
    assert_ne!(stamp("u", &g(vec![c("bin", "lesser")])), stamp("u", &g(vec![])));
    // S5b: the new fields too. A page made under the old rule 4 (D kept, "adds the date") never
    // matches the new answer (D binned, its date moving to C), so its Keep gets 409.
    let base = stamp("u", &g(vec![c("bin", "moves:date")]));
    let with = |f: &dyn Fn(&mut ColSnap)| {
        let mut x = c("bin", "moves:date");
        f(&mut x);
        stamp("u", &g(vec![x]))
    };
    assert_ne!(with(&|x| x.moves_to = Some("c".into())), base, "moves_to");
    assert_ne!(with(&|x| x.arriving = vec![("date", "e".into())]), base, "arriving");
    assert_ne!(with(&|x| x.has.date = true), base, "has");
    // Review r906 L3: the receiver, what it gives and the moment flag.
    assert_ne!(with(&|x| x.receiver = None), base, "receiver");
    assert_ne!(with(&|x| x.gives.place = true), base, "gives");
    assert_ne!(with(&|x| x.moment = true), base, "moment");
    // Card 368 S8-1: the one file of a stack and the files that go.
    assert_ne!(with(&|x| x.one = Some("d".into())), base, "one");
    assert_ne!(with(&|x| x.goes = vec!["e".into()]), base, "goes");
    assert_ne!(with(&|x| x.arriving = vec![("place", "e".into())]), with(&|x| x.arriving = vec![("date", "e".into())]), "which field");
}

fn with_details(key: &str, pos: usize, date: bool, place: bool, camera: bool) -> V3In {
    V3In { details: Details { date, place, camera }, has: Details { date, place, camera }, ..col(key, pos, None) }
}

/// S5b rule 4 (James 2026-12-11 21:21) table: a lesser copy whose date/place/camera the kept copy
/// lacks is binned by default, its details arrive on the kept copy (rule 8 order: each from the
/// highest-ranked binned copy that has it); a different value is binned with nothing arriving.
#[test]
fn rule4_bins_lesser_copies_and_lists_what_arrives() {
    use super::best_copy::v3_answer;
    use starbase_design::lookalike_arrive::{Arrival, Field};
    let saved = |n: usize| -> Vec<(usize, usize, Pair)> { (0..n).flat_map(|a| (a + 1..n).map(move |b| (a, b, Pair::Saved))).collect() };
    // The best (a) lacks a date and a place: b gives the date, c the place (its date ties with
    // b's and loses on rank), d brings nothing new.
    let cols = [
        with_details("a", 0, false, false, true),
        with_details("b", 1, true, false, false),
        with_details("c", 2, true, true, false),
        with_details("d", 3, false, false, true),
    ];
    let v = v3_answer(&cols, &saved(4));
    let row = |k: usize| (v.out[k].bucket, v.out[k].why, v.out[k].moves_to);
    let d = |date, place, camera| Details { date, place, camera };
    assert_eq!(row(0), (Bucket::Keep, Why::Best, None), "{v:?}");
    assert_eq!(row(1), (Bucket::Bin, Why::Moves(d(true, false, false)), Some(0)), "{v:?}");
    assert_eq!(row(2), (Bucket::Bin, Why::Moves(d(false, true, false)), Some(0)), "{v:?}");
    assert_eq!(row(3), (Bucket::Bin, Why::Lesser, None), "{v:?}");
    assert_eq!(v.arriving[0], vec![Arrival { field: Field::Date, from: 1 }, Arrival { field: Field::Place, from: 2 }], "{v:?}");
    assert!(v.arriving[1..].iter().all(Vec::is_empty), "{v:?}");
    assert_eq!(super::best_copy::why_id(v.out[1].why), "moves:date");
    // A different date on the lesser copy is not "lacking": binned, nothing arrives.
    let cols = [with_details("a", 0, true, false, false), with_details("b", 1, true, false, false)];
    let v = v3_answer(&cols, &saved(2));
    assert_eq!((v.out[1].bucket, v.out[1].why, v.out[1].moves_to), (Bucket::Bin, Why::Lesser, None), "{v:?}");
    assert!(v.arriving.iter().all(Vec::is_empty), "{v:?}");
    // Two versions: each lesser copy's date goes to its own version's best.
    let cols = [
        with_details("a", 0, false, false, false),
        with_details("b", 1, true, false, false),
        with_details("c", 2, false, false, false),
        with_details("e", 3, true, false, false),
    ];
    let edges =
        [(0, 1, Pair::Saved), (2, 3, Pair::Saved), (0, 2, Pair::Colours), (0, 3, Pair::Colours), (1, 2, Pair::Colours), (1, 3, Pair::Colours)];
    let v = v3_answer(&cols, &edges);
    assert_eq!((v.out[1].moves_to, v.out[3].moves_to), (Some(0), Some(2)), "{v:?}");
    assert_eq!((v.arriving[0].len(), v.arriving[2].len()), (1, 1), "{v:?}");
}

pub(super) async fn app_with(what: &str, users: &[&str], files: &[(&str, (u32, u32))]) -> (Shared, HashMap<String, String>) {
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(p, (w, h))| (*p, jpeg(&halves(*w, *h)))).collect();
    app_with_bytes(what, users, &files, None).await
}

/// `app_with` over given file bytes; `mtime` (when given) is set on every file before indexing.
pub(super) async fn app_with_bytes(
    what: &str,
    users: &[&str],
    files: &[(&str, Vec<u8>)],
    mtime: Option<std::time::SystemTime>,
) -> (Shared, HashMap<String, String>) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for u in users {
        auth::add(&s, u, u, &format!("{u}password")).unwrap();
        std::fs::create_dir_all(s.full(u)).unwrap();
    }
    for (p, bytes) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), bytes).unwrap();
        if let Some(t) = mtime {
            std::fs::File::options().write(true).open(s.full(p)).unwrap().set_modified(t).unwrap();
        }
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for u in users {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={u}"), Some(u), &[], "").await.status, 200);
    }
    // A file under `<somebody>/starbase-mounts/<name>` is theirs and in the first account's library too.
    let paths: Vec<String> = files.iter().map(|(p, _)| p.to_string()).collect();
    super::given_folder::hand_out(&app, Some(users[0]), &paths).await;
    let t = Instant::now();
    let thumbs = loop {
        settle_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes", Some(users[0]), &[]).await;
        let m: HashMap<String, String> =
            service(&app.store).unwrap().rows("", true).iter().filter_map(|r| Some((r.path.clone(), r.thumb_key()?.to_string()))).collect();
        // Every picture read AND nothing left to read or scan: a read still under way (a second
        // queueing by the first full scan) would write its own date/camera over a test's `meta`.
        let svc = service(&app.store).unwrap();
        if m.len() == files.len() {
            super::testkit::settle_async(&svc).await;
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    // Card 335: `settle` does not wait for the look-alike worker, and while one pair of a picture waits for
    // its check (with anybody's picture, seen or not) that picture is a version of its own: kept.
    super::lookalike_cache_tests::worker_done(&app).await;
    (app, thumbs)
}

pub(super) fn settle_marks(app: &Shared) {
    if let Some(svc) = service(&app.store) {
        for _ in 0..20 {
            if svc.backfill_marks(1000) == 0 {
                break;
            }
        }
    }
}

/// Records final pairs (as the worker does, at the current check version), over any the worker
/// wrote itself.
///
/// Card 335 J: each picture's marks are stored BEFORE its pair exists, and right after the pairs
/// are written nothing in them is left for the marks worker to read: a worker that reads a
/// picture late would write its own (empty) marks over what a test put in the index.
pub(super) fn pairs(app: &Shared, thumbs: &HashMap<String, String>, list: &[(&str, &str, &str)]) {
    service(&app.store).unwrap().with_db(|ix| {
        let mut done = std::collections::HashSet::new();
        for (x, y, _) in list {
            for path in [x, y] {
                if done.insert(thumbs[*path].clone()) {
                    let bytes = std::fs::read(app.store.full(path)).unwrap();
                    store_marks(ix, &thumbs[*path], path, &bytes);
                }
            }
        }
        for (x, y, why) in list {
            let (ta, tb) = (thumbs[*x].clone(), thumbs[*y].clone());
            let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
            ix.conn()
                .execute(
                    "INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, ?3, 1, ?4, 0)",
                    rusqlite::params![ta, tb, super::lookalike::CHECK_VERSION, why],
                )
                .unwrap();
        }
        let ts: Vec<&str> = list.iter().flat_map(|(x, y, _)| [thumbs[*x].as_str(), thumbs[*y].as_str()]).collect();
        assert!(left_to_read(ix, &ts).is_empty(), "the marks worker still has pictures to read");
    });
    settle_marks(app);
}

/// Stores a file's marks as the marks worker would after reading `bytes` (the whole file).
pub(super) fn store_marks(ix: &super::index::Index, thumb: &str, path: &str, bytes: &[u8]) {
    let m = super::copy_marks::copy_marks(bytes);
    super::lookalike::marks_save(ix, thumb, &m, super::copy_marks::edited_name(path), true).unwrap();
}

/// Which of `thumbs` the marks worker would still read (confirmed pair, marks missing or old).
pub(super) fn left_to_read(ix: &super::index::Index, thumbs: &[&str]) -> Vec<String> {
    let stale = super::lookalike::marks_stale(ix, 100_000).unwrap();
    stale.into_iter().map(|(t, _, _)| t).filter(|t| thumbs.contains(&t.as_str())).collect()
}

/// Writes the people a file's own XMP would name into the index's marks of `path`, once the
/// marks worker has nothing left to read for it (else its late save would erase them).
pub(super) fn tag_people(app: &Shared, thumbs: &HashMap<String, String>, path: &str, names: &[&str]) {
    service(&app.store).unwrap().with_db(|ix| {
        let t = &thumbs[path];
        assert!(left_to_read(ix, &[t.as_str()]).is_empty(), "{path}: the marks worker would read it late and erase the names");
        let q = "UPDATE lookalike_shot SET people = ?2 WHERE thumb = ?1";
        assert_eq!(ix.conn().execute(q, rusqlite::params![t, json!(names).to_string()]).unwrap(), 1);
    });
}

/// Card 185: `list` as the library's whole set of pairs, once the look-alike worker is done.
/// `app_with`'s pictures are one picture at different sizes, so the worker rightly finds pairs
/// between every two of them, in any folder; when it got there before the test read the page
/// (under load, about half of the full `photos::` runs), those pairs joined groups the test keeps
/// apart (r906 M2). Waits for the worker's own readiness (every picture sketched and searched, no
/// pair waiting for its check: it has nothing left to do, so it writes no pair after this).
pub(super) async fn only_pairs(app: &Shared, thumbs: &HashMap<String, String>, list: &[(&str, &str, &str)]) {
    let t = Instant::now();
    loop {
        let idle = service(&app.store).unwrap().with_db(|ix| {
            let [sketched, pictures, waiting, _] = super::lookalike::counts(ix).unwrap();
            let unsearched: i64 = ix.conn().query_row("SELECT COUNT(*) FROM lookalike_hash WHERE searched = 0", [], |r| r.get(0)).unwrap();
            sketched == pictures && unsearched == 0 && waiting == 0
        });
        if idle {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "the look-alike worker never finished");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // The worker's own pairs go: only `list` decides the groups.
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute("DELETE FROM lookalike_pair", []).unwrap());
    pairs(app, thumbs, list);
}

/// The index's date, place and camera of one file (as read from its EXIF or sidecar).
pub(super) fn meta(app: &Shared, path: &str, taken: Option<&str>, place: Option<(f64, f64)>, make: Option<&str>) {
    service(&app.store).unwrap().with_db(|ix| {
        ix.conn()
            .execute(
                "UPDATE photos SET taken = ?2, lat = ?3, lon = ?4, make = ?5 WHERE path = ?1",
                rusqlite::params![path, taken, place.map(|p| p.0), place.map(|p| p.1), make],
            )
            .unwrap();
    });
}

/// The Look-alikes answer once checking has read every picture the person sees
/// (`checking.done == total`): before that the groups are legitimately empty (card 335 J, an
/// unstamped-Keep test read `done 1 of 2` and found no group).
pub(super) async fn checked_lookalikes(app: &Shared, user: &str, url: &str) -> super::http::Got {
    let t = Instant::now();
    loop {
        let g = get(app, url, Some(user), &[]).await;
        let c = &g.json["checking"];
        if g.status != 200 || (c["done"].is_u64() && c["done"] == c["total"]) {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "checking never finished: {}", g.json);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The group holding `name`, as `user` sees it, and each photo by name.
pub(super) async fn group(app: &Shared, user: &str, name: &str) -> (serde_json::Value, HashMap<String, serde_json::Value>) {
    let g = checked_lookalikes(app, user, "/api/photos/lookalikes").await;
    assert_eq!(g.status, 200, "{}", g.json);
    let has = |g: &&serde_json::Value| g["photos"].as_array().into_iter().flatten().any(|p| p["name"] == name);
    let g0 = g.json["groups"].as_array().into_iter().flatten().find(has).cloned().unwrap_or(serde_json::Value::Null);
    let by: HashMap<String, serde_json::Value> =
        g0["photos"].as_array().into_iter().flatten().map(|p| (p["name"].as_str().unwrap_or("").to_string(), p.clone())).collect();
    (g0, by)
}

/// Card 335: `app_with` hands over a library whose look-alike worker is done: with a pair still waiting,
/// `lookalike_fill_gone_tests::s2_a_giver_turned_to_view_only...` failed now and then.
#[tokio::test]
async fn app_with_leaves_the_look_alike_worker_nothing_to_do() {
    for n in 0..3 {
        let f = [("zoe/Z/z.jpg", (40, 30)), ("ben/T/a.jpg", (80, 60)), ("ben/T/e.jpg", (72, 54))];
        let (app, _) = app_with(&format!("lookalike-idle-{n}"), &["zoe", "ben"], &f).await;
        let svc = service(&app.store).unwrap();
        assert!(!svc.lookalike_step(), "round {n}: the worker still had something to do");
        let count = |sql: &str| svc.with_db(|ix| ix.conn().query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap());
        assert!(count("SELECT COUNT(*) FROM lookalike_pair") > 0, "control: these pictures do look alike, and the worker found it");
    }
}

/// A close check that began while its pair waited, and ends after the pair got its answer, leaves
/// that answer: the background worker, still walking a list of pairs a test had finished meanwhile,
/// wrote its own labels over the pairs r906 M2 had just set.
#[tokio::test]
async fn a_late_close_check_leaves_a_finished_pair_alone() {
    use super::lookalike::{CHECK_VERSION, Pending, SAME, TIER_SKETCH};
    let (app, th) = app_with("lookalike-late-check", &["ada"], &[("ada/T/a.jpg", (80, 60)), ("ada/T/b.jpg", (72, 54))]).await;
    let svc = service(&app.store).unwrap();
    let (a, b) = (th["ada/T/a.jpg"].clone(), th["ada/T/b.jpg"].clone());
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    let row = || -> (i64, i64, String) {
        let q = "SELECT verdict, version, COALESCE(reason, '') FROM lookalike_pair WHERE a = ?1 AND b = ?2";
        svc.with_db(|ix| ix.conn().query_row(q, [&a, &b], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap())
    };
    let late = Pending { a: a.clone(), b: b.clone(), turn: 0, tier: TIER_SKETCH, flat: false };
    let set = [("ada/T/a.jpg", "ada/T/b.jpg", "colours")];
    // The search doesn't list these two by itself: the test does.
    pairs(&app, &th, &set);
    // Control: on a waiting pair the same check writes its answer, and it is not "colours".
    svc.with_db(|ix| ix.conn().execute("UPDATE lookalike_pair SET verdict = 0, reason = NULL WHERE a = ?1 AND b = ?2", [&a, &b]).unwrap());
    assert!(svc.check_pair(&late), "both thumbnails are kept");
    let own = row();
    assert!(own.0 == SAME && own.1 == CHECK_VERSION && own.2 != "colours", "{own:?}");
    pairs(&app, &th, &set);
    assert!(svc.check_pair(&late));
    assert_eq!(row(), (SAME, CHECK_VERSION, "colours".to_string()), "the late check wrote over the finished pair");
}

/// James's group (11 Dec): A and B look the same, C is A with its colours changed and D is a
/// re-save of C. A and B have a date and camera, C and D none. A keep, B bin, C keep, D bin.
/// Then: a star never keeps a copy; a late date read on D keeps D ("adds the date") and changes
/// the stamp; a place only B has keeps B. 20 loads give the same versions and stamp.
#[tokio::test]
async fn v3_versions_and_defaults_for_james_group() {
    let f = [("ada/T/a.jpg", (80, 60)), ("ada/T/b.jpg", (72, 54)), ("ada/T/c.jpg", (64, 48)), ("ada/T/d.jpg", (56, 42))];
    let (app, th) = app_with("lookalike-v3", &["ada"], &f).await;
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
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, p) = group(&app, "ada", "a.jpg").await;
    let v = |n: &str, k: &str| p.get(n).map(|x| x["v3"][k].clone()).unwrap_or_default();
    let row = |n: &str| (v(n, "version"), v(n, "version_best"), v(n, "default"), v(n, "default_reason"), v(n, "hard"));
    assert_eq!(row("a.jpg"), (json!(0), json!(id("a.jpg")), json!("keep"), json!("best"), json!(null)), "{g}");
    assert_eq!(row("b.jpg"), (json!(0), json!(id("a.jpg")), json!("bin"), json!("lesser"), json!(null)), "{g}");
    assert_eq!(row("c.jpg"), (json!(1), json!(id("c.jpg")), json!("keep"), json!("best"), json!(null)), "{g}");
    assert_eq!(row("d.jpg"), (json!(1), json!(id("c.jpg")), json!("bin"), json!("lesser"), json!(null)), "{g}");
    // The old fields are unchanged: the live page still ticks by the old rule (C and D changed).
    assert_eq!(
        (p["b.jpg"]["ticked"].clone(), p["c.jpg"]["ticked"].clone(), p["d.jpg"]["ticked"].clone()),
        (json!(true), json!(false), json!(false)),
        "{g}"
    );
    // A star never keeps a copy (it moves on Keep, rule 8).
    let star = send(&app, "POST", &format!("/api/files/{}/star", id("b.jpg")), Some("ada"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    let (g, p) = group(&app, "ada", "a.jpg").await;
    let v = |n: &str, k: &str| p.get(n).map(|x| x["v3"][k].clone()).unwrap_or_default();
    assert_eq!(v("b.jpg", "default"), json!("bin"), "starred lesser copy: {g}");
    // 20 loads: the same versions and stamp.
    let shape = |g: &serde_json::Value| {
        let mut s: Vec<String> = g["photos"].as_array().into_iter().flatten().map(|p| format!("{} {}", p["name"], p["v3"])).collect();
        s.sort();
        (s, g["stamp"].clone())
    };
    let first = shape(&g);
    for _ in 0..20 {
        pairs(&app, &th, &all);
        assert_eq!(shape(&group(&app, "ada", "a.jpg").await.0), first);
    }
    // A late date read on D: D now records a date its version's best (C) has not.
    meta(&app, "ada/T/d.jpg", Some("2024-05-01T10:00:00"), None, None);
    let (g2, p) = group(&app, "ada", "a.jpg").await;
    let v = |n: &str, k: &str| p.get(n).map(|x| x["v3"][k].clone()).unwrap_or_default();
    // S5b rule 4 (James 11 Dec 21:21): D is binned by default and its date moves to C.
    assert_eq!((v("d.jpg", "default"), v("d.jpg", "default_reason")), (json!("bin"), json!("moves:date")), "{g2}");
    assert_eq!(v("d.jpg", "moves_to"), json!(id("c.jpg")), "{g2}");
    assert_eq!(v("c.jpg", "arriving"), json!([{"field": "date", "from": id("d.jpg")}]), "{g2}");
    assert_eq!(v("d.jpg", "has"), json!({"date": true, "place": false, "camera": false}), "{g2}");
    assert_eq!((v("c.jpg", "mine"), v("a.jpg", "arriving")), (json!(true), json!([])), "{g2}");
    assert_ne!(g2["stamp"], g["stamp"], "a changed default changes the stamp");
    // A place only B has: B binned, its place moves to A; a different date moves nothing.
    meta(&app, "ada/T/b.jpg", Some("2020-01-01T00:00:00"), Some((51.5, -0.1)), Some("Canon"));
    let (g3, p) = group(&app, "ada", "a.jpg").await;
    let v = |n: &str, k: &str| p.get(n).map(|x| x["v3"][k].clone()).unwrap_or_default();
    assert_eq!((v("b.jpg", "default"), v("b.jpg", "default_reason")), (json!("bin"), json!("moves:place")), "{g3}");
    assert_eq!(v("a.jpg", "arriving"), json!([{"field": "place", "from": id("b.jpg")}]), "{g3}");
    assert_ne!(g3["stamp"], g2["stamp"], "{g3}");
}

/// Ben's copy in ada's group (ada owns the server and sees it): a Hard keep, never a version's
/// best over ada's own copies, so one of ada's copies is kept. Ben's own answer names nothing
/// of ada's.
#[tokio::test]
async fn v3_another_persons_copy_is_hard_and_mine_keeps_one() {
    let f =
        [("ben/starbase-mounts/T/a.jpg", (80, 60)), ("ada/M/b.jpg", (64, 48)), ("ada/M/c.jpg", (56, 42)), ("ben/starbase-mounts/T/e.jpg", (40, 30))];
    let (app, th) = app_with("lookalike-v3-ben", &["ada", "ben"], &f).await;
    let all = [
        ("ben/starbase-mounts/T/a.jpg", "ada/M/b.jpg", "saved"),
        ("ben/starbase-mounts/T/a.jpg", "ada/M/c.jpg", "saved"),
        ("ada/M/b.jpg", "ada/M/c.jpg", "saved"),
        ("ben/starbase-mounts/T/a.jpg", "ben/starbase-mounts/T/e.jpg", "saved"),
        ("ada/M/b.jpg", "ben/starbase-mounts/T/e.jpg", "saved"),
        ("ada/M/c.jpg", "ben/starbase-mounts/T/e.jpg", "saved"),
    ];
    pairs(&app, &th, &all);
    let (g, p) = group(&app, "ada", "b.jpg").await;
    let v = |n: &str, k: &str| p.get(n).map(|x| x["v3"][k].clone()).unwrap_or_default();
    assert_eq!((v("a.jpg", "default"), v("a.jpg", "hard")), (json!("hard"), json!("not_mine")), "{g}");
    assert_eq!((v("b.jpg", "default"), v("b.jpg", "default_reason")), (json!("keep"), json!("best")), "{g}");
    assert_eq!(v("c.jpg", "default"), json!("bin"), "{g}");
    let keeps = ["b.jpg", "c.jpg"].iter().filter(|n| v(n, "default") == json!("keep")).count();
    assert_eq!(keeps, 1, "one of ada's own copies is kept by default: {g}");
    // Ben's own answer: his two copies, nothing of ada's.
    let b = get(&app, "/api/photos/lookalikes", Some("ben"), &[]).await;
    assert_eq!(b.status, 200, "{}", b.json);
    let text = b.json.to_string();
    assert!(!text.contains("ada/") && !text.contains("b.jpg") && !text.contains("c.jpg"), "{text}");
    let (bg, bp) = group(&app, "ben", "a.jpg").await;
    let bv = |n: &str, k: &str| bp.get(n).map(|x| x["v3"][k].clone()).unwrap_or_default();
    assert_eq!((bv("a.jpg", "default"), bv("e.jpg", "default")), (json!("keep"), json!("bin")), "{bg}");
}

/// REVIEW r878 (adversarial): a pair the person marked "Not duplicates" must never make one
/// copy a lesser copy of the other. C is the group's best (colours changed from A and B), A and
/// B are a "saved" pair that ada marked Not duplicates: B must not default to Bin against A.
#[tokio::test]
async fn review_r878_not_duplicates_pair_never_defaults_to_bin() {
    let f = [("ada/N/c.jpg", (80, 60)), ("ada/N/a.jpg", (72, 54)), ("ada/N/b.jpg", (64, 48))];
    let (app, th) = app_with("lookalike-v3-r878", &["ada"], &f).await;
    let all = [("ada/N/c.jpg", "ada/N/a.jpg", "colours"), ("ada/N/c.jpg", "ada/N/b.jpg", "colours"), ("ada/N/a.jpg", "ada/N/b.jpg", "saved")];
    pairs(&app, &th, &all);
    let (ta, tb) = (th["ada/N/a.jpg"].clone(), th["ada/N/b.jpg"].clone());
    let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
    service(&app.store).unwrap().with_db(|ix| {
        ix.conn().execute("INSERT INTO lookalike_dismissed(user, a, b) VALUES ('ada', ?1, ?2)", rusqlite::params![ta, tb]).unwrap();
    });
    let (g, p) = group(&app, "ada", "c.jpg").await;
    assert!(p.contains_key("a.jpg") && p.contains_key("b.jpg"), "both still in C's group: {g}");
    let v = |n: &str, k: &str| p.get(n).map(|x| x["v3"][k].clone()).unwrap_or_default();
    assert_eq!(v("a.jpg", "default"), json!("keep"), "{g}");
    assert_eq!(v("b.jpg", "default"), json!("keep"), "a Not duplicates pair made B a lesser copy of A: {g}");
}

/// Two files of one shot (same folder and name, another extension, like a RAW and its JPEG) are
/// one stack, never look-alikes: joined to C's group through C, neither becomes a lesser copy of
/// the other, so neither defaults to Bin against the other.
#[tokio::test]
async fn v3_same_shot_pair_never_defaults_to_bin() {
    let f = [("ada/S/c.jpg", (80, 60)), ("ada/S/a.jpg", (72, 54)), ("ada/S/a.jpeg", (64, 48))];
    let (app, th) = app_with("lookalike-v3-stem", &["ada"], &f).await;
    let all = [("ada/S/c.jpg", "ada/S/a.jpg", "colours"), ("ada/S/c.jpg", "ada/S/a.jpeg", "colours"), ("ada/S/a.jpg", "ada/S/a.jpeg", "saved")];
    pairs(&app, &th, &all);
    let (g, p) = group(&app, "ada", "c.jpg").await;
    assert!(p.contains_key("a.jpg") && p.contains_key("a.jpeg"), "both still in C's group: {g}");
    let v = |n: &str| p.get(n).map(|x| x["v3"]["default"].clone()).unwrap_or_default();
    assert_eq!(v("a.jpg"), json!("keep"), "{g}");
    assert_eq!(v("a.jpeg"), json!("keep"), "one file of a shot became a lesser copy of the other: {g}");
}

/// Card 368 (SH review SHOULD): what a version's best copy lacks is what its RECEIVER file lacks
/// (`has`), not what some other file of its stack records (`details`). A lesser copy with a date
/// therefore adds it even when another file of the best copy's stack has one.
#[test]
fn the_best_copy_lacks_what_its_receiver_file_lacks_not_what_its_stack_records() {
    let date = Details { date: true, ..Details::default() };
    let mut best = col("me/a.jpg", 0, None);
    best.details = date; // a second file of the stack records the date; the receiver does not
    let mut other = col("me/b.jpg", 1, None);
    (other.details, other.has) = (date, date);
    let out = v3_columns(&[best.clone(), other.clone()], &[(0, 1, Pair::Saved)]);
    assert_eq!((out[1].bucket, out[1].why), (Bucket::Bin, Why::Moves(date)), "{out:?}");
    // Positive control: once the receiver itself records the date, nothing is added.
    best.has = date;
    let out = v3_columns(&[best, other], &[(0, 1, Pair::Saved)]);
    assert_eq!((out[1].bucket, out[1].why), (Bucket::Bin, Why::Lesser), "{out:?}");
}

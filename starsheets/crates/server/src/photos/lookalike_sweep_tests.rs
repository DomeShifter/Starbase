//! Card 319 follow-up (card 332 AR A3/A4): the user's Look-alikes choices ("Keep all" `r:` marks
//! and "Not duplicates" pairs) are never swept off an incomplete picture of the library: not by a
//! page load while pictures are being read again, not by the scan's clean-up while the look-alike
//! sketches are being remade. Marks of pictures really deleted still go once everything is read.

use super::dups_keep::{KeptBy, kept_by};
use super::http::{get, send};
use super::lookalike_route::dismissed;
use super::lookalike_route_tests::{group_with, indexed, saved_pair, stamp_of};
use super::*;
use crate::{Shared, auth};
use serde_json::json;
use std::collections::{HashMap, HashSet};

const USER: &str = "swpusr";

/// Six pictures of `USER` in `<USER>/Ls`: a+b, c+d, e+f are look-alike groups (saved pairs).
async fn library(name: &str) -> (Shared, HashMap<String, String>) {
    let root = tmp(name);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, USER, USER, "swpusrpassword").unwrap();
    for (n, (w, h)) in [("a", (80, 60)), ("b", (60, 40)), ("c", (50, 70)), ("d", (30, 50)), ("e", (90, 30)), ("f", (40, 90))] {
        let p = format!("{USER}/Ls/{n}.jpg");
        std::fs::create_dir_all(s.full(&p).parent().unwrap()).unwrap();
        std::fs::write(s.full(&p), jpeg(&halves(w, h))).unwrap();
    }
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    let folder = format!("{USER}/Ls");
    assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={folder}"), Some(USER), &[], "").await.status, 200);
    let t = indexed(&app, USER, &folder, 6).await;
    // Files edited/deleted below: the watcher is held so only the test's own scans run.
    hold_index_lag(&app.store.root);
    for (x, y) in [("a", "b"), ("c", "d"), ("e", "f")] {
        saved_pair(&app, &t[&format!("{x}.jpg")], &t[&format!("{y}.jpg")]);
    }
    (app, t)
}

/// "Keep all" on the group with `name` (through the route): how many marks it wrote.
async fn keep_all(app: &Shared, name: &str) -> usize {
    let g = group_with(app, USER, &format!("{USER}/Ls"), name).await;
    let k = send(app, "POST", "/api/photos/lookalikes/keepall", Some(USER), &[], &stamp_of(&g).to_string()).await;
    assert_eq!(k.status, 200, "Keep all refused: {}", k.json);
    g["files_n"].as_u64().unwrap() as usize
}

/// "Not duplicates" on the group with `name` (through the route).
async fn not_dups(app: &Shared, name: &str) {
    let g = group_with(app, USER, &format!("{USER}/Ls"), name).await;
    let body = json!({"pairs": g["pairs"]}).to_string();
    assert_eq!(send(app, "POST", "/api/photos/lookalikes/dismiss", Some(USER), &[], &body).await.status, 200);
}

fn kept(app: &Shared) -> usize {
    service(&app.store).unwrap().with_db(|ix| kept_by(ix, USER, KeptBy::Lookalike).unwrap()).values().map(|s| s.len()).sum()
}

fn apart(app: &Shared) -> HashSet<(String, String)> {
    service(&app.store).unwrap().with_db(|ix| dismissed(ix, USER).unwrap())
}

/// A: a page load while every picture waits to be read again (a restore or remount gave them new
/// modified times, so their hashes are blank) must not take the "Keep all" marks; nor may the
/// scan's sweep at that moment.
#[tokio::test]
async fn keep_all_marks_survive_a_page_load_mid_rescan() {
    let (app, _t) = library("lookalike-sweep-rescan").await;
    let n = keep_all(&app, "a.jpg").await;
    assert!(n >= 2, "{n}");
    assert_eq!(kept(&app), n);
    let svc = service(&app.store).unwrap();
    let swept = svc.with_db(|ix| {
        ix.conn().execute("UPDATE photos SET state = 0, hash = NULL", []).unwrap();
        super::dups_keep::sweep_gone(ix).unwrap()
    });
    assert_eq!(swept, 0, "the scan's sweep took marks while pictures waited to be read");
    super::lookalike_cache::changed(&app.store.root);
    for _ in 0..2 {
        let g = get(&app, &format!("/api/photos/lookalikes?folder={USER}/Ls"), Some(USER), &[]).await;
        assert!(g.status == 200 || g.status == 503, "{} {}", g.status, g.json);
    }
    assert_eq!(kept(&app), n, "a Look-alikes page load deleted Keep all marks mid-rescan");
}

/// B: "Not duplicates" marks survive the scan's clean-up while the look-alike sketches are gone
/// (an index rebuild or a new sketch version remakes them in the background).
#[tokio::test]
async fn not_duplicates_marks_survive_an_emptied_sketch_table() {
    let (app, _t) = library("lookalike-sweep-rebuild").await;
    not_dups(&app, "c.jpg").await;
    not_dups(&app, "e.jpg").await;
    let before = apart(&app);
    assert!(before.len() >= 2, "{before:?}");
    let svc = service(&app.store).unwrap();
    // One locked step: the background sketch worker cannot refill the table in between.
    svc.with_db(|ix| {
        ix.conn().execute("DELETE FROM lookalike_hash", []).unwrap();
        super::lookalike_route::sweep(ix).unwrap();
    });
    assert_eq!(apart(&app), before, "the sweep wiped Not duplicates marks after the sketches were emptied");
    // Half remade: still not complete, still nothing swept.
    while svc.lookalike_step() {}
    let one = svc.with_db(|ix| ix.conn().query_row("SELECT thumb FROM lookalike_hash LIMIT 1", [], |r| r.get::<_, String>(0)).unwrap());
    svc.with_db(|ix| {
        ix.conn().execute("DELETE FROM lookalike_hash WHERE thumb <> ?1", [&one]).unwrap();
        super::lookalike_route::sweep(ix).unwrap();
    });
    assert_eq!(apart(&app), before, "the sweep wiped Not duplicates marks off a partial sketch table");
    // Every sketch back, then every picture waits to be read again (its thumbnail blank for now):
    // the thumbnail clean-up drops their sketches, and still no mark goes.
    while svc.lookalike_step() {}
    svc.with_db(|ix| {
        ix.conn().execute("UPDATE photos SET state = 0, hash = NULL, thumb = NULL", []).unwrap();
        super::lookalike::sweep(ix).unwrap();
        super::lookalike_route::sweep(ix).unwrap();
    });
    assert_eq!(apart(&app), before, "the sweep wiped Not duplicates marks while pictures waited to be read");
}

/// Marks of pictures really deleted are still swept by the scan once every picture is read and
/// sketched; the marks of pictures still there stay.
#[tokio::test]
async fn marks_of_deleted_pictures_go_once_the_library_is_complete() {
    let (app, _t) = library("lookalike-sweep-gone").await;
    let n = keep_all(&app, "a.jpg").await;
    not_dups(&app, "c.jpg").await;
    let n_ef = keep_all(&app, "e.jpg").await;
    assert_eq!(kept(&app), n + n_ef);
    let before = apart(&app);
    let svc = service(&app.store).unwrap();
    while svc.lookalike_step() {}
    for f in ["a", "b", "c", "d"] {
        std::fs::remove_file(app.store.full(&format!("{USER}/Ls/{f}.jpg"))).unwrap();
    }
    svc.full_scan();
    while svc.lookalike_step() {}
    svc.full_scan();
    assert_eq!(kept(&app), n_ef, "the scan kept the deleted group's Keep all marks or dropped the live one's");
    let left = apart(&app);
    let gone_pairs: Vec<_> = left.iter().filter(|(a, _)| !a.starts_with("x:") && !a.starts_with("r:")).collect();
    assert!(gone_pairs.is_empty(), "Not duplicates marks of deleted pictures stayed: {gone_pairs:?}");
    assert_eq!(left.len(), n_ef, "before {before:?}, after {left:?}");
}

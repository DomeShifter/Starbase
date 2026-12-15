//! Card 312: `api/photos?counts=1` (the folder tree's numbers) counts the rows the list shows: a RAW
//! file stacked on its JPEG is one row, so it is counted once, not twice. Through the router.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

fn ids(g: &Got) -> Vec<String> {
    g.json["photos"].as_array().map_or(vec![], |a| a.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect())
}

/// Ann's Trip folder: p1..p3.jpg and p2.cr2 (stacks under p2.jpg); Other: o1.jpg.
async fn app_with_pictures(what: &str) -> (Shared, PathBuf) {
    app_with_pictures_with(what, false).await
}

/// Same, but the test needs the real file watcher (it writes files and waits for the library to notice).
async fn app_with_pictures_watched(what: &str) -> (Shared, PathBuf) {
    app_with_pictures_with(what, true).await
}

async fn app_with_pictures_with(what: &str, watch: bool) -> (Shared, PathBuf) {
    let root = tmp(what);
    if watch {
        super::watcher_for(&root);
    }
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    };
    for i in 1..=3 {
        put(&format!("ann/Trip/p{i}.jpg"), &jpeg(&halves(40 + i, 20)));
    }
    put("ann/Trip/p2.cr2", b"raw");
    put("ann/Other/o1.jpg", &jpeg(&halves(70, 20)));
    s.synced_index().unwrap();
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
    for f in ["ann/Trip", "ann/Other"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some("ann"), &[], "").await.status, 200);
    }
    (app, root)
}

#[tokio::test]
async fn counts_count_a_raw_stacked_on_its_jpeg_once() {
    let (app, root) = app_with_pictures("counts-raw").await;
    let t = Instant::now();
    let full = loop {
        let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
        let rows = g.json["photos"].as_array().cloned().unwrap_or_default();
        if ids(&g).len() == 4 && g.json["waiting"] == 0 && rows.iter().all(|p| p["state"] != "pending") {
            break g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    // The list: Trip p1, p2 (+ p2.cr2 in its stack), p3; Other o1.
    let mut by_folder: HashMap<String, u64> = HashMap::new();
    for p in full.json["photos"].as_array().unwrap() {
        *by_folder.entry(p["folder"].as_str().unwrap().to_string()).or_default() += 1;
    }
    assert_eq!(by_folder["ann/Trip"], 3, "{}", full.json);
    let c = get(&app, "/api/photos?counts=1", Some("ann"), &[]).await;
    assert_eq!(c.status, 200, "{}", c.json);
    assert_eq!(c.json["folders"], json!(by_folder), "the tree's numbers equal the list's rows: {}", c.json);
    assert_eq!(c.json["total"], 4, "{}", c.json);
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

/// One poll of `counts=1` and one full list at the same stamp (retried while pictures still land):
/// the tree's numbers must equal the list's rows in every state.
async fn assert_counts_match_list(app: &Shared, what: &str) {
    for _ in 0..200 {
        let c = get(app, "/api/photos?counts=1", Some("ann"), &[]).await;
        let full = get(app, "/api/photos?all=1", Some("ann"), &[]).await;
        if c.json["gen"] != full.json["gen"] {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        }
        let mut by_folder: HashMap<String, u64> = HashMap::new();
        for p in full.json["photos"].as_array().unwrap() {
            *by_folder.entry(p["folder"].as_str().unwrap().to_string()).or_default() += 1;
        }
        let fav = full.json["photos"].as_array().unwrap().iter().filter(|p| p["starred"] == true).count();
        assert_eq!(c.json["folders"], json!(by_folder), "{what}: folders {}", c.json);
        assert_eq!(c.json["total"], ids(&full).len(), "{what}: total {}", c.json);
        assert_eq!(c.json["favourites"], fav, "{what}: favourites {}", c.json);
        return;
    }
    panic!("{what}: counts and list never shared a stamp");
}

#[tokio::test]
async fn a_counts_poll_does_not_build_the_list() {
    let (app, root) = app_with_pictures_watched("counts-nolist").await;
    // Preparing: pictures are still being read.
    assert_counts_match_list(&app, "preparing").await;
    let t = Instant::now();
    loop {
        let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
        let rows = g.json["photos"].as_array().cloned().unwrap_or_default();
        if ids(&g).len() == 4 && g.json["waiting"] == 0 && rows.iter().all(|p| p["state"] != "pending") {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_counts_match_list(&app, "done").await;
    let svc = service(&app.store).unwrap();
    let before = super::library::lists_written(&svc, "ann");
    assert!(before > 0, "the full list was asked for above");
    for _ in 0..5 {
        let c = get(&app, "/api/photos?counts=1", Some("ann"), &[]).await;
        assert_eq!(c.status, 200, "{}", c.json);
        assert_eq!(c.json["total"], 4, "{}", c.json);
    }
    assert_eq!(super::library::lists_written(&svc, "ann"), before, "counts=1 wrote the list out as JSON");
    // After an add and after a delete the numbers follow (and the stamp moves, so the kept tally is not stale).
    let put = |p: &str, b: &[u8]| std::fs::write(app.store.full(p), b).unwrap();
    put("ann/Other/o2.jpg", &jpeg(&halves(90, 20)));
    app.store.synced_index().unwrap();
    let t = Instant::now();
    loop {
        let c = get(&app, "/api/photos?counts=1", Some("ann"), &[]).await;
        if c.json["total"] == 5 && c.json["waiting"] == 0 {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "add never counted: {}", c.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_counts_match_list(&app, "after add").await;
    std::fs::remove_file(app.store.full("ann/Trip/p1.jpg")).unwrap();
    app.store.synced_index().unwrap();
    let t = Instant::now();
    loop {
        let c = get(&app, "/api/photos?counts=1", Some("ann"), &[]).await;
        if c.json["total"] == 4 {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "delete never counted: {}", c.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_counts_match_list(&app, "after delete").await;
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

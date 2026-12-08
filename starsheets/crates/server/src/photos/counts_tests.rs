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
    let root = tmp(what);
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

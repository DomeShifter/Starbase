//! Card 312 S3: `first=N` on the library and folder listings (`api/photos?all=1&first=N`,
//! `api/photos?folder=…&first=N`), through the router. The page is the same reply cut AFTER the
//! permission filter and the RAW+JPEG stacking, plus `total`; it never shows more than the full
//! reply to the same person, never splits a stack, and never counts what the person can't see.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

fn ids(g: &Got) -> Vec<String> {
    g.json["photos"].as_array().map_or(vec![], |a| a.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect())
}

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

/// Ann's Trip folder: p01..p08.jpg and p04.cr2 (stacks under p04.jpg); Bob has a folder of his own
/// that he shares with nobody; Carol has nothing.
async fn app_with_pictures(what: &str) -> (Shared, PathBuf, HashMap<String, String>) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob"), ("carol", "Carol")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    };
    for i in 1..=8 {
        put(&format!("ann/Trip/p{i:02}.jpg"), &jpeg(&halves(40 + i, 20)));
    }
    put("ann/Trip/p04.cr2", b"raw");
    put("ann/Other/o1.jpg", &jpeg(&halves(70, 20)));
    put("bob/Priv/b1.jpg", &jpeg(&halves(71, 20)));
    put("bob/Priv/b2.jpg", &jpeg(&halves(72, 20)));
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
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
    for (who, f) in [("ann", "ann/Trip"), ("ann", "ann/Other"), ("bob", "bob/Priv")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(who), &[], "").await.status, 200);
    }
    (app, root, ids)
}

/// Waits until `who`'s full library has `n` rows, all read.
async fn settled(app: &Shared, who: &str, n: usize) -> Got {
    let t = Instant::now();
    loop {
        let g = get(app, "/api/photos?all=1", Some(who), &[]).await;
        if ids(&g).len() == n && g.json["waiting"] == 0 && g.json["photos"].as_array().unwrap().iter().all(|p| p["state"] != "pending") {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The reply rows with their stacks, so a split stack shows.
fn shape(g: &Got) -> Vec<(String, Vec<String>)> {
    g.json["photos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let st = p["stack"].as_array().map_or(vec![], |s| s.iter().map(|f| f["id"].as_str().unwrap().to_string()).collect());
            (p["id"].as_str().unwrap().to_string(), st)
        })
        .collect()
}

#[tokio::test]
async fn first_n_is_the_same_start_of_the_same_list_in_the_library_and_a_folder() {
    let (app, root, _) = app_with_pictures("first-same").await;
    // 8 pictures after stacking (p04.cr2 rides on p04.jpg).
    settled(&app, "ann", 9).await;
    let t = Instant::now();
    while get(&app, "/api/photos?folder=ann/Trip&sub=1", Some("ann"), &[]).await.json["photos"].as_array().map(Vec::len) != Some(8) {
        assert!(t.elapsed() < Duration::from_secs(60), "folder never listed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let svc = service(&app.store).unwrap();
    for base in ["/api/photos?all=1", "/api/photos?folder=ann/Trip"] {
        for order in ["", "&sort=name", "&sort=modified", "&desc=1", "&sort=name&desc=1", "&sort=modified&desc=1"] {
            let full = get(&app, &format!("{base}{order}"), Some("ann"), &[]).await;
            assert_eq!(full.status, 200, "{base}{order}");
            let want = shape(&full);
            assert!(want.len() >= 8, "{base}{order}: {}", full.json);
            assert!(full.json.get("total").is_none() && full.json.get("partial").is_none(), "no `first`: nothing new in the reply");
            for n in [1usize, 2, 3, 4, 5, 7, want.len() - 1, want.len(), want.len() + 1, 200, 500] {
                let g = get(&app, &format!("{base}{order}&first={n}"), Some("ann"), &[]).await;
                assert_eq!(g.status, 200, "{base}{order} first={n}: {}", g.json);
                let cut = n.min(want.len());
                assert_eq!(shape(&g), want[..cut], "{base}{order} first={n}: same rows, same order, same stacks");
                assert_eq!(g.json["total"], want.len(), "{base}{order} first={n}");
                assert_eq!(g.json["partial"] == true, n < want.len(), "{base}{order} first={n}");
            }
        }
    }
    svc.stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_stack_is_never_split_at_the_cut() {
    let (app, root, ids_by_path) = app_with_pictures("first-stack").await;
    settled(&app, "ann", 9).await;
    let (jpg, raw) = (&ids_by_path["ann/Trip/p04.jpg"], &ids_by_path["ann/Trip/p04.cr2"]);
    let full = get(&app, "/api/photos?all=1&sort=name", Some("ann"), &[]).await;
    let at = ids(&full).iter().position(|i| i == jpg).unwrap();
    // The cut right after the JPEG: the RAW rides on it; the RAW is never a row of its own.
    let g = get(&app, &format!("/api/photos?all=1&sort=name&first={}", at + 1), Some("ann"), &[]).await;
    let rows = shape(&g);
    assert_eq!(rows.last().unwrap(), &(jpg.clone(), vec![raw.clone()]), "{}", g.json);
    assert!(!ids(&g).contains(raw), "{}", g.json);
    // A cut just before the JPEG has neither of the two.
    let g = get(&app, &format!("/api/photos?all=1&sort=name&first={at}"), Some("ann"), &[]).await;
    assert!(!g.json.to_string().contains(raw.as_str()) && !ids(&g).contains(jpg), "{}", g.json);
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn total_counts_only_what_the_person_sees_and_first_never_widens_it() {
    let (app, root, ids_by_path) = app_with_pictures("first-total").await;
    settled(&app, "ann", 9).await;
    settled(&app, "bob", 2).await;
    // Ann moves p07 to Locked (closed): hidden from her list and from `total`. Bob's two
    // unshared pictures are not hers: never counted.
    let p7 = &ids_by_path["ann/Trip/p07.jpg"];
    assert_eq!(post(&app, "/api/photos/locked/add", "ann", json!({"files": [p7]})).await.json["changed"], 1);
    let full = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(ids(&full).len(), 8, "p07 gone, p04 stacked: {}", full.json);
    for n in [1, 3, 200] {
        let g = get(&app, &format!("/api/photos?all=1&first={n}"), Some("ann"), &[]).await;
        assert_eq!(g.json["total"], 8, "first={n}: Locked closed and Bob's folder are not counted: {}", g.json);
        assert!(!g.json.to_string().contains(p7.as_str()), "first={n}");
        assert!(ids(&g).iter().all(|i| ids(&full).contains(i)), "first never widens");
        let g = get(&app, &format!("/api/photos?folder=ann/Trip&first={n}"), Some("ann"), &[]).await;
        assert_eq!(g.json["total"], 7, "first={n}: {}", g.json);
        assert!(!g.json.to_string().contains(p7.as_str()), "first={n}");
    }
    // Nobody sees more through `first`: Carol (no share) has an empty library and no folder of Ann's;
    // the answers equal the ones without `first`.
    let g = get(&app, "/api/photos?all=1&first=500", Some("carol"), &[]).await;
    assert_eq!((ids(&g).len(), g.json["total"].clone()), (0, json!(0)), "{}", g.json);
    for uri in ["/api/photos?folder=ann/Trip", "/api/photos?folder=bob/Priv"] {
        let plain = get(&app, uri, Some("carol"), &[]).await;
        let cut = get(&app, &format!("{uri}&first=500"), Some("carol"), &[]).await;
        assert_eq!((cut.status, cut.json.clone()), (plain.status, plain.json.clone()), "{uri}");
        assert_ne!(plain.status, 200, "{uri}");
    }
    assert_eq!(get(&app, "/api/photos?all=1&first=5", None, &[]).await.status, 401, "signed in only");
    // Bob sees his two, never Ann's: total says 2.
    let g = get(&app, "/api/photos?all=1&first=1", Some("bob"), &[]).await;
    assert_eq!((ids(&g).len(), g.json["total"].clone()), (1, json!(2)), "{}", g.json);
    // The counts for the tree equal what the full reply shows, folder by folder.
    let c = get(&app, "/api/photos?counts=1", Some("ann"), &[]).await;
    let mut by_folder: HashMap<String, u64> = HashMap::new();
    for p in full.json["photos"].as_array().unwrap() {
        *by_folder.entry(p["folder"].as_str().unwrap().to_string()).or_default() += 1;
    }
    assert_eq!(c.json["folders"], json!(by_folder), "{}", c.json);
    assert_eq!(c.json["total"], 8, "{}", c.json);
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_bad_first_is_refused() {
    let (app, root, _) = app_with_pictures("first-bad").await;
    for bad in ["0", "-1", "x", "", "1.5", "501", "100000"] {
        for base in ["/api/photos?all=1", "/api/photos?folder=ann/Trip"] {
            let g = get(&app, &format!("{base}&first={bad}"), Some("ann"), &[]).await;
            assert_eq!(g.status, 400, "{base} first={bad:?}: {}", g.json);
        }
    }
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

/// A person given a shared folder: `first` and `total` cover only what they can see there, the same
/// rows as the reply without `first`, and nothing of the owner's other folders (card 312 review #9).
#[tokio::test]
async fn a_person_given_a_shared_folder_gets_total_for_what_they_can_see() {
    use crate::sharing::{self, Item};
    let (app, root, _) = app_with_pictures("first-shared").await;
    settled(&app, "ann", 9).await;
    let other = app.store.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Other").unwrap().0.clone();
    sharing::update(&app.store, Item::Folder(&other), "ann/Other", &json!({"people": {"carol": "view"}}), sharing::Role::Owner).unwrap();
    let t = Instant::now();
    let plain = loop {
        let g = get(&app, "/api/photos?all=1", Some("carol"), &[]).await;
        if g.status == 200 && g.json.to_string().contains("o1.jpg") {
            break g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "shared picture never listed: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let n = ids(&plain).len();
    assert!(n >= 1, "{}", plain.json);
    for first in [1, 200] {
        let g = get(&app, &format!("/api/photos?all=1&first={first}"), Some("carol"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        assert_eq!(g.json["total"], n, "total is what she sees, not Ann's whole library: {}", g.json);
        assert_eq!(ids(&g), ids(&plain)[..first.min(n)], "first={first}");
        let text = g.json.to_string();
        for hidden in ["ann/Trip", "p01.jpg", "p04.cr2", "bob/Priv", "b1.jpg"] {
            assert!(!text.contains(hidden), "first={first} leaks {hidden}: {text}");
        }
        for p in g.json["photos"].as_array().unwrap() {
            assert!(!p["folder"].as_str().unwrap_or("").starts_with("ann/Trip"), "{p}");
        }
    }
    // Her own pictures were never the owner's: the owner's total is unchanged by the share.
    let a = get(&app, "/api/photos?all=1&first=1", Some("ann"), &[]).await;
    assert_eq!(a.json["total"], 9, "{}", a.json);
    service(&app.store).unwrap().stop();
    let _ = std::fs::remove_dir_all(&root);
}

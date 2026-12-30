//! Card 364 slice 3: `/api/files` on a big library. Kept answers past their few seconds go at
//! every put (not only at 256 entries); one store builds one whole-tree list at a time (the kept
//! list's turn is per person); a person's marks on rows give the very bytes they gave on values.

use super::tests::{ask, rig};
use super::*;
use crate::store::{self, Reply};
use serde_json::{Value, json};

fn unique(name: &str) -> String {
    format!("{name}-{}", store::random_hex(6))
}

#[test]
fn answers_past_their_few_seconds_go_at_every_put() {
    let (old, fresh, other) = (unique("old"), unique("fresh"), unique("other"));
    let g = start();
    {
        let mut c = CACHE.lock().unwrap();
        let long_ago = Instant::now().checked_sub(TTL + Duration::from_secs(1)).unwrap();
        c.insert(old.clone(), (g, long_ago, Bytes::from_static(b"[old]")));
        c.insert(fresh.clone(), (g, Instant::now(), Bytes::from_static(b"[fresh]")));
        assert!(c.len() < MAX_ENTRIES, "the 256-entry sweep must not be what drops it");
    }
    put(other.clone(), g, Bytes::from_static(b"[other]"));
    let c = CACHE.lock().unwrap();
    // Positive control: the same read sees an entry that is still within its few seconds.
    assert!(c.contains_key(&fresh), "an answer within its few seconds stays");
    assert!(c.contains_key(&other), "the answer just put is kept");
    assert!(!c.contains_key(&old), "an answer past its few seconds goes at the next put");
}

/// Two people ask for the whole list at once: their builds take turns (never two 100k lists at
/// once); both get a correct list.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_people_build_the_whole_tree_one_at_a_time() {
    let files: Vec<String> = (0..40).map(|i| format!("ann/F{}/f-{i}.txt", i % 4)).collect();
    let (dir, app, ann) = rig("starsheets-s364c-turns", &files.iter().map(String::as_str).collect::<Vec<_>>());
    crate::auth::add(&app.store, "bob", "Bob", "bobpassword").unwrap();
    let bob = crate::auth::new_session(&app.store, "bob").unwrap();
    TEST_BUILDS.lock().unwrap().insert(app.store.root.clone(), (0, 0, 300));
    let tasks: Vec<_> = [ann.clone(), bob.clone(), ann, bob]
        .into_iter()
        .map(|t| {
            let app = app.clone();
            tokio::spawn(async move { ask(&app, &t, "GET", "/api/files", Vec::new()).await })
        })
        .collect();
    let mut codes = Vec::new();
    for t in tasks {
        codes.push(t.await.unwrap().0);
    }
    let (running, most, _) = TEST_BUILDS.lock().unwrap().remove(&app.store.root).unwrap();
    assert_eq!(codes, [200, 200, 200, 200]);
    assert_eq!(running, 0, "every build let go of its turn");
    assert_eq!(most, 1, "one whole-tree build at a time (0 = the builds never took the turn)");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A save of file `id` as the app makes it: a PUT needs If-Match (here `*`, any version).
async fn save(app: &crate::Shared, token: &str, id: &str, body: Vec<u8>) -> (u16, Bytes) {
    use axum::http::header;
    use tower::ServiceExt;
    let mut req = axum::http::Request::builder()
        .method("PUT")
        .uri(format!("/api/files/{id}"))
        .header(header::HOST, "192.168.1.5:8080")
        .header(header::ORIGIN, "http://192.168.1.5:8080")
        .header(header::IF_MATCH, "*")
        .header(header::COOKIE, format!("{}={token}", crate::COOKIE))
        .body(axum::body::Body::from(body))
        .unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, 8, 7].into(), 50000)));
    let resp = crate::router(app.clone()).oneshot(req).await.unwrap();
    let status = resp.status().as_u16();
    (status, axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap())
}

fn id_of(b: &Bytes, name: &str) -> String {
    let v: Value = serde_json::from_slice(b).unwrap();
    v["files"].as_array().unwrap().iter().find(|f| f["name"] == json!(name)).unwrap()["id"].as_str().unwrap().to_string()
}

/// The same list marked for a person as rows (the new full list) and as values (the folder
/// listing's way, the old full list's way) gives the same bytes: owner, role, star, sharing,
/// who changed it, when it was opened. For the owner and for someone who sees one shared folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn marked_rows_give_the_same_bytes_as_marked_values() {
    let (dir, app, ann) = rig("starsheets-s364c-marks", &["ann/Work/a.txt", "ann/Work/b.txt", "ann/Own/c.txt", "ann/Notes/Book.notes"]);
    std::fs::write(app.store.full("ann/Notes/Book.notes"), br#"{"format":1,"notes":[{},{}]}"#).unwrap();
    crate::auth::add(&app.store, "bob", "Bob", "bobpassword").unwrap();
    let (_, list) = ask(&app, &ann, "GET", "/api/files", Vec::new()).await;
    let (a, c) = (id_of(&list, "a.txt"), id_of(&list, "c.txt"));
    let ok = |r: (u16, Bytes)| assert!(r.0 < 300, "{} {}", r.0, String::from_utf8_lossy(&r.1));
    ok(ask(&app, &ann, "POST", &format!("/api/files/{a}/star"), serde_json::to_vec(&json!({"on": true})).unwrap()).await);
    ok(save(&app, &ann, &c, b"a,b\n".to_vec()).await);
    // A .txt is not a sheet or document: a plain GET of it is a download (preview.rs `download`,
    // which never counts as opened); the app opens it through its preview, which does.
    ok(ask(&app, &ann, "GET", &format!("/api/files/{a}/preview"), Vec::new()).await);
    let ann_user = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    assert!(crate::spaces::opened(&app.store, &ann_user).contains_key(&a), "the preview records ann's open of a.txt");
    let share = serde_json::to_vec(&json!({"people": {"bob": "view"}})).unwrap();
    ok(ask(&app, &ann, "POST", "/api/folders/sharing?path=ann%2FWork", share).await);
    for who in ["ann", "bob"] {
        let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == who).unwrap();
        let build = || app.store.list_rows(app.store.list_snapshot(&mut app.store.load_index()).unwrap());
        let p = ["files".to_string()];
        let rows = match crate::after_files(&app, &me, "GET", &p, Ok(Reply::List(Box::new(build()), 200))) {
            Ok(Reply::List(list, 200)) => list.to_bytes(),
            _ => panic!("{who}: the full list stays rows"),
        };
        let values = match crate::after_files(&app, &me, "GET", &p, Ok(Reply::Json(build().to_value(), 200))) {
            Ok(Reply::Json(v, 200)) => serde_json::to_vec(&v).unwrap(),
            _ => panic!("{who}: a value stays a value"),
        };
        // Positive controls: the marks really are in the rows.
        let v: Value = serde_json::from_slice(&rows).unwrap();
        let files = v["files"].as_array().unwrap();
        let row = |n: &str| files.iter().find(|f| f["name"] == json!(n)).cloned();
        if who == "ann" {
            assert_eq!(files.len(), 4, "ann sees all her files: {v}");
            let a = row("a.txt").unwrap();
            assert_eq!((a["starred"].clone(), a["owner"].clone(), a["role"].clone()), (json!(true), json!("ann"), json!("owner")), "{a}");
            assert!(a.get("opened").is_some(), "opened: {a}");
            assert!(row("c.txt").unwrap().get("changed_by").is_some(), "changed_by: {v}");
            assert_eq!(row("Book.notes").unwrap()["notes"], json!(2));
        } else {
            let mut names: Vec<&str> = files.iter().filter_map(|f| f["name"].as_str()).collect();
            names.sort();
            assert_eq!(names, ["a.txt", "b.txt"], "bob sees only the shared folder's files");
            assert_eq!(row("a.txt").unwrap()["starred"], json!(false), "ann's star is hers");
        }
        assert!(v.get("people").is_some() && v.get("space").is_some(), "the person's own fields: {v}");
        assert_eq!(String::from_utf8_lossy(&rows), String::from_utf8_lossy(&values), "{who}: rows and values must give the same bytes");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// That files are left out because the disk is full (card 547) reaches everybody, on both ways a
/// list is answered.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everybody_reads_that_the_disk_is_full() {
    let (dir, app, _ann) = rig("starsheets-s547-full", &["ann/a.txt"]);
    crate::auth::add(&app.store, "bob", "Bob", "bobpassword").unwrap();
    let p = ["files".to_string()];
    for who in ["ann", "bob"] {
        let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == who).unwrap();
        for full in [true, false] {
            let build = || {
                let mut list = app.store.list_rows(app.store.list_snapshot(&mut app.store.load_index()).unwrap());
                if full {
                    list.rest.insert(crate::store::DISK_FULL.into(), json!(true));
                }
                list
            };
            let wanted = full.then_some(json!(true));
            match crate::after_files(&app, &me, "GET", &p, Ok(Reply::List(Box::new(build()), 200))) {
                Ok(Reply::List(list, 200)) => assert_eq!(list.rest.get("disk_full").cloned(), wanted, "{who}, the whole list"),
                _ => panic!("{who}: no list"),
            }
            match crate::after_files(&app, &me, "GET", &p, Ok(Reply::Json(build().to_value(), 200))) {
                Ok(Reply::Json(v, 200)) => assert_eq!(v.get("disk_full").cloned(), wanted, "{who}, one folder"),
                _ => panic!("{who}: no list"),
            }
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

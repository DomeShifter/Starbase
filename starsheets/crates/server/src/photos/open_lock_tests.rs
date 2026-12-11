//! Card 312 S2b: what Photos asks for as it opens (People, the background count, Events,
//! Places, Albums) answers without the store lock; a share removed counts on the very next
//! answer, also when it lands while those answers are being worked out; and the lock log names
//! the route and the code that held the lock.

use super::http::{get, send};
use super::preview_lock_tests::{hold_lock, server};
use super::*;
use crate::Shared;

const OPEN: [&str; 6] =
    ["/api/photos/people", "/api/photos/background", "/api/photos/events", "/api/photos/places", "/api/photos/places?all=1", "/api/photos/albums"];

#[tokio::test(flavor = "multi_thread")]
async fn photos_open_routes_answer_while_the_store_lock_is_held() {
    let (app, _) = server("s2b-lock").await;
    for url in OPEN {
        let g = get(&app, url, Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{url} answers first: {}", g.json);
    }
    let holder = hold_lock(&app, 2);
    for url in OPEN {
        let t = Instant::now();
        let g = get(&app, url, Some("ann"), &[]).await;
        let ms = t.elapsed().as_millis();
        eprintln!("card312-s2b {url}: {ms} ms while the store lock is held");
        assert_eq!(g.status, 200, "{url}: {}", g.json);
        assert!(ms < 100, "{url} waited {ms} ms behind the store lock");
    }
    holder.join().unwrap();
}

/// Bob's album holds Ann's picture while her folder is shared with him.
async fn share(app: &Shared, role: &str) {
    let body = format!(r#"{{"people": {{"bob": "{role}"}}}}"#);
    let g = send(app, "POST", "/api/folders/sharing?path=ann%2FTrip", Some("ann"), &[], &body).await;
    assert_eq!(g.status, 200, "share {role}: {}", g.json);
}

async fn bobs_album_files(app: &Shared) -> Vec<Value> {
    let g = get(app, "/api/photos/albums", Some("bob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    g.json["albums"].as_array().unwrap().iter().flat_map(|a| a["files"].as_array().cloned().unwrap_or_default()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_removed_counts_on_the_next_answer_even_mid_build() {
    let (app, ids) = server("s2b-revoke").await;
    let pic = ids["ann/Trip/a.jpg"].clone();
    share(&app, "view").await;
    let g = send(&app, "POST", "/api/photos/albums", Some("bob"), &[], &json!({"name": "Bob's", "files": [pic]}).to_string()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    // Each round: answers being worked out (off the lock) while the share goes; whatever they
    // saw, the first answer after the removal must not show the picture (a view built before
    // the change is never kept).
    for round in 0..8 {
        assert_eq!(bobs_album_files(&app).await, vec![json!(pic)], "round {round}: shown while shared");
        let asks: Vec<_> = (0..4)
            .map(|_| {
                let app = app.clone();
                tokio::spawn(async move {
                    for url in ["/api/photos/albums", "/api/photos/people", "/api/photos/places"] {
                        let _ = get(&app, url, Some("bob"), &[]).await;
                    }
                })
            })
            .collect();
        share(&app, "remove").await;
        assert_eq!(bobs_album_files(&app).await, Vec::<Value>::new(), "round {round}: gone at once after the share ended");
        for a in asks {
            a.await.unwrap();
        }
        assert_eq!(bobs_album_files(&app).await, Vec::<Value>::new(), "round {round}: still gone after the racing answers");
        share(&app, "view").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lock_log_names_the_photos_route_and_the_code_that_held_it() {
    let (app, _) = server("s2b-label").await;
    assert_eq!(get(&app, "/api/photos/faces", Some("ann"), &[]).await.status, 200);
    let lines = crate::lockstat::TEST_LINES.lock().unwrap().clone();
    let line = lines.iter().find(|l| l.starts_with("req GET /api/photos/faces ")).unwrap_or_else(|| panic!("no faces line: {lines:?}"));
    assert!(line.contains(" at=photos/people.rs:"), "names the code: {line}");
}

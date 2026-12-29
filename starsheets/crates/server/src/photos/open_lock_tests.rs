//! Card 312 S2b: what Photos asks for as it opens (People, the background count, Events,
//! Places, Albums) answers without the store lock; a share removed counts on the very next
//! answer, also when it lands while those answers are being worked out; and the lock log names
//! the route and the code that held the lock.

use super::http::get;
use super::preview_lock_tests::{HOLD_SECS, hold_lock, server};
use super::*;
use crate::{Shared, auth};

const OPEN: [&str; 6] =
    ["/api/photos/people", "/api/photos/background", "/api/photos/events", "/api/photos/places", "/api/photos/places?all=1", "/api/photos/albums"];

#[tokio::test(flavor = "multi_thread")]
async fn photos_open_routes_answer_while_the_store_lock_is_held() {
    let (app, _) = server("s2b-lock").await;
    for url in OPEN {
        let g = get(&app, url, Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{url} answers first: {}", g.json);
    }
    let holder = hold_lock(&app, HOLD_SECS);
    for url in OPEN {
        let t = Instant::now();
        let g = get(&app, url, Some("ann"), &[]).await;
        let ms = t.elapsed().as_millis();
        eprintln!("card312-s2b {url}: {ms} ms while the store lock is held");
        assert!(holder.still_held(), "{url} waited {ms} ms behind the store lock (answered only once it was let go)");
        assert_eq!(g.status, 200, "{url}: {}", g.json);
    }
    holder.release();
}

/// `method url` through the router, signed in with `token` (one sign-in each, made up front:
/// many sign-ins at once race on the sessions file, which is not what this tests): (status, JSON).
async fn as_token(app: &Shared, method: &str, url: &str, token: &str, body: &str) -> (u16, Value) {
    use axum::http::header;
    use tower::ServiceExt;
    let mut req = axum::http::Request::builder()
        .method(method)
        .uri(url)
        .header(header::HOST, "192.168.1.5:8080")
        .header(header::ORIGIN, "http://192.168.1.5:8080")
        .header(header::COOKIE, format!("{}={token}", crate::COOKIE))
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, 8, 6].into(), 50000)));
    let resp = crate::router(app.clone()).oneshot(req).await.unwrap();
    let status = resp.status().as_u16();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Ann shares (or stops sharing) her Trip folder with Bob.
async fn share(app: &Shared, ann: &str, role: &str) {
    let body = format!(r#"{{"people": {{"bob": "{role}"}}}}"#);
    let (status, json) = as_token(app, "POST", "/api/folders/sharing?path=ann%2FTrip", ann, &body).await;
    assert_eq!(status, 200, "share {role}: {json}");
}

async fn bobs_album_files(app: &Shared, bob: &str) -> Vec<Value> {
    let (status, json) = as_token(app, "GET", "/api/photos/albums", bob, "").await;
    assert_eq!(status, 200, "{json}");
    json["albums"].as_array().unwrap().iter().flat_map(|a| a["files"].as_array().cloned().unwrap_or_default()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_removed_counts_on_the_next_answer_even_mid_build() {
    let (app, ids) = server("s2b-revoke").await;
    let pic = ids["ann/Trip/a.jpg"].clone();
    let (ann, bob) = (auth::new_session(&app.store, "ann").unwrap(), auth::new_session(&app.store, "bob").unwrap());
    let (ann, bob) = (ann.as_str(), bob.as_str());
    share(&app, ann, "view").await;
    let (status, json) = as_token(&app, "POST", "/api/photos/albums", bob, &json!({"name": "Bob's", "files": [pic]}).to_string()).await;
    assert_eq!(status, 200, "{json}");
    // Each round: answers being worked out (off the lock) while the share goes; whatever they
    // saw, the first answer after the removal must not show the picture (a view built before
    // the change is never kept).
    for round in 0..8 {
        assert_eq!(bobs_album_files(&app, bob).await, vec![json!(pic)], "round {round}: shown while shared");
        let asks: Vec<_> = (0..4)
            .map(|_| {
                let (app, bob) = (app.clone(), bob.to_string());
                tokio::spawn(async move {
                    for url in ["/api/photos/albums", "/api/photos/people", "/api/photos/places"] {
                        let _ = as_token(&app, "GET", url, &bob, "").await;
                    }
                })
            })
            .collect();
        share(&app, ann, "remove").await;
        assert_eq!(bobs_album_files(&app, bob).await, Vec::<Value>::new(), "round {round}: gone at once after the share ended");
        for a in asks {
            a.await.unwrap();
        }
        assert_eq!(bobs_album_files(&app, bob).await, Vec::<Value>::new(), "round {round}: still gone after the racing answers");
        share(&app, ann, "view").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lock_log_names_the_photos_route_and_the_code_that_held_it() {
    // The log is one per process, and other tests' requests get the same name.
    if !crate::testapp::alone(module_path!(), "the_lock_log_names_the_photos_route_and_the_code_that_held_it") {
        return;
    }
    let (app, _) = server("s2b-label").await;
    assert_eq!(get(&app, "/api/photos/faces", Some("ann"), &[]).await.status, 200);
    let lines = crate::lockstat::TEST_LINES.lock().unwrap().clone();
    let line = lines.iter().find(|l| l.starts_with("req GET /api/photos/faces ")).unwrap_or_else(|| panic!("no faces line: {lines:?}"));
    assert!(line.contains(" at=photos/people.rs:"), "names the code: {line}");
}

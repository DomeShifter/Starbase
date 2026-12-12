//! Card 312 S3: previews (Photos thumbnails and Drive tiles) answer without the store lock, a
//! share removed counts on the very next preview, and twenty tiles asked for at once draw once.

use super::http::{get, send};
use super::*;
use crate::{Shared, auth};
use axum::http::header;

/// A server of its own: its own store lock (so holding it stalls no other test), Ann's pictures
/// in ann/Trip with Photos on, and a small sheet in ann/Docs. The ids by path.
pub(super) async fn server(what: &str) -> (Shared, HashMap<String, String>) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, b) in [("ann/Trip/a.jpg", jpeg(&halves(60, 40))), ("ann/Docs/t.csv", b"a,b\n1,2\n".to_vec()), ("ann/Docs/u.csv", b"c,d\n3,4\n".to_vec())]
    {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    s.synced_folders().unwrap();
    let ids = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let lock: &'static crate::lockstat::TimedMutex = Box::leak(Box::new(crate::lockstat::TimedMutex::new()));
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root,
        lock,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Trip", Some("ann"), &[], "").await.status, 200);
    (app, ids)
}

/// The picture's thumbnail URL with its `v`, once Photos has made it.
async fn made(app: &Shared, id: &str) -> String {
    let t = Instant::now();
    loop {
        let g = get(app, &format!("/api/photos/thumb/{id}/256"), Some("ann"), &[]).await;
        if g.status == 200 {
            let v = g.headers[header::ETAG].to_str().unwrap().trim_matches('"').trim_end_matches("-256").to_string();
            return format!("/api/photos/thumb/{id}/256?v={v}");
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never made: {} {}", g.status, g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The store lock held on a thread of its own (as a long walk or save would), until
/// [`Held::release`] or `secs` pass.
pub(super) struct Held {
    thread: std::thread::JoinHandle<()>,
    release: std::sync::mpsc::Sender<()>,
}

impl Held {
    /// The lock is still held. A route that answers while this is true did not wait for the
    /// lock: one that waited could only answer once the holder let go (card 185: a fixed
    /// "under 100 ms" bound failed 10 of 20 runs on main when ten test runs shared the box,
    /// because a route doing its own work took 115-180 ms, never because it waited).
    pub(super) fn still_held(&self) -> bool {
        !self.thread.is_finished()
    }

    pub(super) fn release(self) {
        let _ = self.release.send(());
        self.thread.join().unwrap();
    }
}

/// Holds `app`'s store lock for at most `secs` (released early by [`Held::release`]); returns
/// once it is held.
pub(super) fn hold_lock(app: &Shared, secs: u64) -> Held {
    let lock = app.lock;
    let (tx, rx) = std::sync::mpsc::channel();
    let (release, until) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
        tx.send(()).unwrap();
        let _ = until.recv_timeout(Duration::from_secs(secs));
    });
    rx.recv().unwrap();
    Held { thread, release }
}

/// How long the lock tests hold the store lock at most: far longer than any route takes on a
/// loaded box, so a route that waits for the lock is caught by [`Held::still_held`].
pub(super) const HOLD_SECS: u64 = 30;

#[tokio::test(flavor = "multi_thread")]
async fn previews_answer_while_the_store_lock_is_held() {
    let (app, ids) = server("s3-lock").await;
    let (pic, tile) = (made(&app, &ids["ann/Trip/a.jpg"]).await, format!("/api/files/{}/thumb", ids["ann/Docs/t.csv"]));
    assert_eq!(get(&app, &tile, Some("ann"), &[]).await.status, 200, "the tile is drawn once first");
    let holder = hold_lock(&app, HOLD_SECS);
    for url in [&pic, &tile] {
        let t = Instant::now();
        let g = get(&app, url, Some("ann"), &[]).await;
        let ms = t.elapsed().as_millis();
        eprintln!("card312-s3 preview {url}: {ms} ms while the store lock is held");
        assert!(holder.still_held(), "{url} waited {ms} ms behind the store lock (answered only once it was let go)");
        assert_eq!(g.status, 200, "{url}: {}", g.json);
    }
    holder.release();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_removed_stops_previews_at_once() {
    let (app, ids) = server("s3-revoke").await;
    let pic = made(&app, &ids["ann/Trip/a.jpg"]).await;
    let tile = format!("/api/files/{}/thumb", ids["ann/Docs/t.csv"]);
    let share = |role: &str| format!(r#"{{"people": {{"bob": "{role}"}}}}"#);
    for f in ["ann%2FTrip", "ann%2FDocs"] {
        let g = send(&app, "POST", &format!("/api/folders/sharing?path={f}"), Some("ann"), &[], &share("view")).await;
        assert_eq!(g.status, 200, "{}", g.json);
    }
    let mut tags = Vec::new();
    for url in [&pic, &tile] {
        let g = get(&app, url, Some("bob"), &[]).await;
        assert_eq!(g.status, 200, "bob sees {url} while shared: {}", g.json);
        let cache = g.headers[header::CACHE_CONTROL].to_str().unwrap().to_string();
        assert!(cache.starts_with("private") && !cache.contains("public"), "{url}: never a shared cache: {cache}");
        tags.push(g.headers[header::ETAG].to_str().unwrap().to_string());
    }
    for f in ["ann%2FTrip", "ann%2FDocs"] {
        let g = send(&app, "POST", &format!("/api/folders/sharing?path={f}"), Some("ann"), &[], &share("remove")).await;
        assert_eq!(g.status, 200, "{}", g.json);
    }
    for (url, etag) in [&pic, &tile].into_iter().zip(&tags) {
        // Even a browser that kept the picture and asks "still this one?" is turned away.
        let g = get(&app, url, Some("bob"), &[(header::IF_NONE_MATCH, etag.as_str())]).await;
        assert!(matches!(g.status, 403 | 404), "{url} after the share ended: {} {}", g.status, g.json);
        assert!(g.bytes.is_empty() || g.json.is_object(), "{url}: no picture bytes after the share ended");
    }
    assert_eq!(get(&app, &pic, Some("ann"), &[]).await.status, 200, "Ann still sees her own");
}

#[tokio::test(flavor = "multi_thread")]
async fn twenty_tiles_asked_at_once_are_drawn_once() {
    let (app, ids) = server("s3-dedupe").await;
    let id = ids["ann/Docs/u.csv"].clone();
    let url = format!("/api/files/{id}/thumb");
    // One sign-in for all twenty (making twenty sessions at once is not what this tests).
    let token = auth::new_session(&app.store, "ann").unwrap();
    let asks: Vec<_> = (0..20)
        .map(|_| {
            let (app, url, token) = (app.clone(), url.clone(), token.clone());
            tokio::spawn(async move { tile_as(&app, &url, &token).await })
        })
        .collect();
    let mut ok = 0;
    for a in asks {
        let (status, bytes) = a.await.unwrap();
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
        assert!(bytes.starts_with(b"\x89PNG"), "a picture");
        ok += 1;
    }
    let draws = crate::TILE_DRAWS.lock().unwrap().get(&id).copied().unwrap_or(0);
    assert_eq!((ok, draws), (20, 1), "20 answers, one drawing");
}

/// GET `url` signed in with `token`: (status, body).
async fn tile_as(app: &Shared, url: &str, token: &str) -> (u16, Vec<u8>) {
    use tower::ServiceExt;
    let mut req = axum::http::Request::builder()
        .uri(url)
        .header(header::HOST, "192.168.1.5:8080")
        .header(header::COOKIE, format!("{}={token}", crate::COOKIE))
        .body(axum::body::Body::empty())
        .unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, 8, 6].into(), 50000)));
    let resp = crate::router(app.clone()).oneshot(req).await.unwrap();
    let status = resp.status().as_u16();
    (status, axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec())
}

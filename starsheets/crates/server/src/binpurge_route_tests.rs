//! Card 148 step 0: the owner's /api/bin-purge through the real router (its `blocking()` wrapper
//! already holds the store lock).
use super::*;
use tower::ServiceExt;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_through_the_route_finishes_and_the_store_still_works() {
    let dir = std::env::temp_dir().join(format!("starsheets-binpurge-{}", store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let s = store::Store { root: dir.clone(), keep: 2, spaces: true };
    std::fs::create_dir_all(s.meta()).unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let token = auth::new_session(&s, "ann").unwrap();
    let app: Shared = Arc::new(App {
        store: s,
        base: dir.clone(),
        lock: &store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    let ask = |method: &'static str, uri: &'static str| {
        let mut req = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "192.168.1.5:8080")
            .header(header::ORIGIN, "http://192.168.1.5:8080")
            .header(header::COOKIE, format!("{}={token}", COOKIE))
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, 8, 7].into(), 50000)));
        let app = app.clone();
        async move {
            let Ok(resp) = tokio::time::timeout(Duration::from_secs(20), router(app).oneshot(req)).await else {
                // A deadlocked route keeps the store lock (and the runtime) forever: stop the run.
                eprintln!("{method} {uri} never finished: the store lock is held twice (deadlock)");
                std::process::exit(1);
            };
            let resp = resp.unwrap();
            let status = resp.status().as_u16();
            let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
        }
    };
    let (st, v) = ask("POST", "/api/bin-purge").await;
    assert_eq!(st, 200, "{v}");
    assert!(v.get("paused").is_none() && v.get("last_run").is_some(), "{v}");
    // The next store call still works (the lock was let go).
    let (st, v) = ask("GET", "/api/bin-purge").await;
    assert_eq!(st, 200, "{v}");
    let now_s = store::now() as i64;
    let t = v.get("now").and_then(Value::as_i64).expect("GET says the server's time");
    assert!((t - now_s).abs() < 60, "{t} vs {now_s}");
    let (st, _) = ask("GET", "/api/files").await;
    assert_eq!(st, 200);
    let _ = std::fs::remove_dir_all(&dir);
}

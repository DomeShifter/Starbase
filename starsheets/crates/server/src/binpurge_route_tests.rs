//! Card 148 step 0: the owner's /api/bin-purge through the real router (its `blocking()` wrapper
//! already holds the store lock).
use super::*;
use tower::ServiceExt;

/// A store with spaces, owner ann and plain user bob, and the app around it.
fn setup() -> (std::path::PathBuf, Shared, String, String) {
    let dir = crate::testapp::temp_folder("starsheets-binpurge");
    std::fs::create_dir_all(&dir).unwrap();
    let s = store::Store { root: dir.clone(), keep: 2, spaces: true };
    std::fs::create_dir_all(s.meta()).unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    let ann = auth::new_session(&s, "ann").unwrap();
    let bob = auth::new_session(&s, "bob").unwrap();
    let app: Shared = Arc::new(App::for_test(s).build());
    (dir, app, ann, bob)
}

/// One request through the real router as the session `token`; a route that never finishes
/// (the store lock held twice, or held by a hung disk job) stops the whole run.
async fn ask(app: &Shared, token: &str, method: &'static str, uri: &'static str) -> (u16, Value) {
    let mut req = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "192.168.1.5:8080")
        .header(header::ORIGIN, "http://192.168.1.5:8080")
        .header(header::COOKIE, format!("{}={token}", COOKIE))
        .body(Body::empty())
        .unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, 8, 7].into(), 50000)));
    let Ok(resp) = tokio::time::timeout(Duration::from_secs(120), router(app.clone()).oneshot(req)).await else {
        eprintln!("{method} {uri} never finished: the store lock is held twice or by a hung job");
        std::process::exit(1);
    };
    let resp = resp.unwrap();
    let status = resp.status().as_u16();
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
}

/// Makes the share hang; no clock gives up on it (card 384): only `lock_free_while_hung` does,
/// so the check below depends on events, never on how loaded the box is.
async fn hang_on(share_bin: &std::path::Path) {
    store::HANG_ENTERED.lock().unwrap().remove(share_bin);
    store::GAVE_UP.lock().unwrap().remove(share_bin);
    store::GIVE_UP_WHEN_TOLD.lock().unwrap().insert(share_bin.to_path_buf());
    store::HANGING.lock().unwrap().insert(share_bin.to_path_buf());
}

/// Once the listing is in the hang (an event): the store lock comes to another thread and the
/// server answers while the listing still can't give up; then the listing is told to give up.
/// A lock held around the listing never comes (it is let go only after the give-up): the 60 s
/// deadline in `lock_comes` turns that into a failed assert, after the listing is let go.
async fn lock_free_while_hung(app: &Shared, token: &str, share_bin: &std::path::Path) {
    let waited = std::time::Instant::now();
    while !store::HANG_ENTERED.lock().unwrap().contains(share_bin) {
        assert!(waited.elapsed() < Duration::from_secs(120), "never reached the hung share");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let free = tokio::task::spawn_blocking(|| store::lock_comes(&store::LOCK)).await.unwrap();
    if !free {
        store::GIVE_UP_WHEN_TOLD.lock().unwrap().remove(share_bin);
        panic!("the store lock never came while the listing was inside the hung share: it held the lock");
    }
    let (st, _) = ask(app, token, "GET", "/api/files").await;
    let gave_up_first = store::GAVE_UP.lock().unwrap().contains(share_bin);
    store::GIVE_UP_WHEN_TOLD.lock().unwrap().remove(share_bin);
    assert_eq!(st, 200);
    assert!(!gave_up_first, "the listing gave up on the share before the test told it to");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_through_the_route_finishes_and_the_store_still_works() {
    let (dir, app, token, _) = setup();
    let (st, v) = ask(&app, &token, "POST", "/api/bin-purge").await;
    assert_eq!(st, 200, "{v}");
    assert!(v.get("paused").is_none() && v.get("last_run").is_some(), "{v}");
    // The next store call still works (the lock was let go).
    let (st, v) = ask(&app, &token, "GET", "/api/bin-purge").await;
    assert_eq!(st, 200, "{v}");
    let now_s = store::now() as i64;
    let t = v.get("now").and_then(Value::as_i64).expect("GET says the server's time");
    assert!((t - now_s).abs() < 60, "{t} vs {now_s}");
    let (st, _) = ask(&app, &token, "GET", "/api/files").await;
    assert_eq!(st, 200);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_non_owner_gets_403_from_bin_purge() {
    let (dir, app, _, bob) = setup();
    let (st, _) = ask(&app, &bob, "GET", "/api/bin-purge").await;
    assert_eq!(st, 403);
    let (st, _) = ask(&app, &bob, "POST", "/api/bin-purge").await;
    assert_eq!(st, 403);
    assert!(!app.store.meta().join("bin-purge.json").exists(), "bob's POST resumed nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_hung_share_doesnt_block_requests_while_the_job_runs() {
    let (dir, app, token, _) = setup();
    let share_bin = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library").join(store::SHARE_BIN).join("ann");
    std::fs::create_dir_all(&share_bin).unwrap();
    std::fs::write(share_bin.join("old.txt"), b"o").unwrap();
    let t = store::now() as i64;
    assert!(app.store.purge_bins(t - 3600).first);
    hang_on(&share_bin).await;
    let a = app.clone();
    let job = std::thread::spawn(move || a.store.purge_bins(t));
    // The job is stuck on the share's listing; the lock is free and a normal request answers.
    lock_free_while_hung(&app, &token, &share_bin).await;
    let waited = std::time::Instant::now();
    while !job.is_finished() {
        assert!(waited.elapsed() < Duration::from_secs(120), "the job never gave up on the hung share although told to");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let run = job.join().unwrap();
    store::HANGING.lock().unwrap().remove(&share_bin);
    assert!(store::GAVE_UP.lock().unwrap().contains(&share_bin), "the job gave up on the share once told");
    assert!(run.purged.is_empty(), "{run:?}");
    assert!(run.failed.iter().any(|(w, why)| w.contains(store::SHARE_BIN) && why.contains("unavailable")), "{run:?}");
    assert!(share_bin.join("old.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_bin_page_lists_a_hung_share_without_holding_the_store_lock() {
    let (dir, app, token, _) = setup();
    let share_bin = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library").join(store::SHARE_BIN).join("ann");
    std::fs::create_dir_all(&share_bin).unwrap();
    std::fs::write(share_bin.join("nas.txt"), b"n").unwrap();
    std::fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    std::fs::write(dir.join("ann/.bin/own.txt"), b"o").unwrap();
    hang_on(&share_bin).await;
    let (a, tk) = (app.clone(), token.clone());
    let page = tokio::spawn(async move { ask(&a, &tk, "GET", "/api/bin").await });
    // The Bin page waits on the share; the store lock is free and other requests answer.
    lock_free_while_hung(&app, &token, &share_bin).await;
    // A deadline, so a told-branch that stopped working fails the run instead of hanging it.
    let (st, v) = tokio::time::timeout(Duration::from_secs(120), page)
        .await
        .expect("the Bin page never answered although the listing was told to give up")
        .unwrap();
    store::HANGING.lock().unwrap().remove(&share_bin);
    assert!(store::GAVE_UP.lock().unwrap().contains(&share_bin), "the page's listing gave up on the share once told");
    assert_eq!(st, 200, "{v}");
    let names: Vec<&str> = v.as_array().unwrap().iter().filter_map(|i| i["name"].as_str()).collect();
    assert_eq!(names, vec!["own.txt"], "the hung share is left out, the page still answers");
    assert!(share_bin.join("nas.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

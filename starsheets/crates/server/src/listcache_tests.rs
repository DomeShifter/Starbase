//! Card 273: the list cache keeps shared bytes, builds once for many at a time, and never hides a change.
use super::*;
use crate::store::{self, Store};
use axum::body::Body;
use std::sync::atomic::AtomicUsize;

fn unique(name: &str) -> String {
    format!("{name}-{}", store::random_hex(6))
}

#[test]
fn a_hit_shares_the_kept_bytes_without_copying() {
    let k = unique("share");
    let g = start();
    put(k.clone(), g, Bytes::from(vec![b'x'; 4096]));
    // get_since: other tests may bump the global count meanwhile.
    let (a, b) = (get_since(&k, g).unwrap(), get_since(&k, g).unwrap());
    assert_eq!(a.as_ptr(), b.as_ptr(), "both hits point at the same kept bytes");
}

#[test]
fn a_change_hides_the_answer_but_not_from_those_already_waiting() {
    let k = unique("stale");
    let came = start();
    put(k.clone(), came, Bytes::from_static(b"[1]"));
    changed();
    assert!(get(&k).is_none(), "after a change nobody new is given the old answer");
    assert_eq!(get_since(&k, came).as_deref(), Some(&b"[1]"[..]), "a request that came before the change may use it");
    // A newer answer is never replaced by an older one that finished later.
    let newer = start();
    put(k.clone(), newer, Bytes::from_static(b"[2]"));
    put(k.clone(), came, Bytes::from_static(b"[1]"));
    assert_eq!(get_since(&k, newer).as_deref(), Some(&b"[2]"[..]));
}

/// Twelve requests at once, as in the handler: look, take the turn, look again, else build.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn twelve_at_once_build_once() {
    let k = unique("once");
    let builds = Arc::new(AtomicUsize::new(0));
    let mut tasks = Vec::new();
    for _ in 0..12 {
        let (k, builds) = (k.clone(), builds.clone());
        tasks.push(tokio::spawn(async move {
            if let Some(b) = get_since(&k, 0) {
                return b;
            }
            let came = 0; // the shared change count is bumped by other tests: only the gate is tested here
            let _turn = turn(&k).await;
            if let Some(b) = get_since(&k, came) {
                return b;
            }
            let g = start();
            builds.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(100)).await;
            let b = Bytes::from_static(b"[\"list\"]");
            put(k.clone(), g, b.clone());
            b
        }));
    }
    for t in tasks {
        assert_eq!(&t.await.unwrap()[..], b"[\"list\"]");
    }
    assert_eq!(builds.load(Ordering::SeqCst), 1, "one build served all twelve");
    assert!(!TURNS.lock().unwrap().contains_key(&k), "the gate goes once nobody needs it");
}

/// Through the router: a hit is byte-identical to the first answer, twelve at once all get the
/// same bytes, and an upload, a move and a delete each show in the very next list.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_list_stays_right_through_upload_move_and_delete() {
    use axum::http::header;
    use tower::ServiceExt;
    let dir = std::env::temp_dir().join(unique("starsheets-listcache"));
    std::fs::create_dir_all(&dir).unwrap();
    let s = Store { root: dir.clone(), keep: 2, spaces: true };
    std::fs::create_dir_all(s.meta()).unwrap();
    crate::auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    for f in ["ann/One.txt", "ann/Two.txt", "ann/Sub/Three.txt"] {
        let full = s.full(f);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, "x").unwrap();
    }
    let token = crate::auth::new_session(&s, "ann").unwrap();
    let app: crate::Shared = Arc::new(crate::App {
        store: s,
        base: dir.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    let ask = |method: &str, uri: &str, body: &'static [u8]| {
        let mut req = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "192.168.1.5:8080")
            .header(header::ORIGIN, "http://192.168.1.5:8080")
            .header(header::COOKIE, format!("{}={token}", crate::COOKIE))
            .body(Body::from(body))
            .unwrap();
        req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, 8, 7].into(), 50000)));
        let app = app.clone();
        async move {
            let resp = crate::router(app).oneshot(req).await.unwrap();
            let status = resp.status().as_u16();
            (status, axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap())
        }
    };
    let names = |b: &Bytes| -> Vec<String> {
        let v: serde_json::Value = serde_json::from_slice(b).unwrap();
        let list = v.get("files").cloned().unwrap_or(v);
        list.as_array().unwrap().iter().filter_map(|f| Some(format!("{}/{}", f["folder"].as_str()?, f["name"].as_str()?))).collect()
    };
    let (st, first) = ask("GET", "/api/files", b"").await;
    assert_eq!(st, 200, "{}", String::from_utf8_lossy(&first));
    let (_, hit) = ask("GET", "/api/files", b"").await;
    assert_eq!(first, hit, "a kept answer is byte-identical to a worked-out one");
    let v: serde_json::Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(&first[..], &serde_json::to_vec(&v).unwrap()[..], "same bytes the server always sent");
    assert!(names(&first).iter().any(|p| p == "ann/Sub/Three.txt"), "{:?}", names(&first));
    // Twelve at once after a change: all the same, fresh answer.
    changed();
    let all = futures_join(12, || ask("GET", "/api/files", b"")).await;
    assert!(all.iter().all(|(st, b)| *st == 200 && *b == all[0].1));
    // An upload shows at once.
    let (st, up) = ask("POST", "/api/files?folder=ann&name=New.txt&as_is=1", b"hello").await;
    assert!(st == 200 || st == 201, "{st} {}", String::from_utf8_lossy(&up));
    let id = serde_json::from_slice::<serde_json::Value>(&up).unwrap()["id"].as_str().unwrap().to_string();
    let (_, l) = ask("GET", "/api/files", b"").await;
    assert!(names(&l).iter().any(|p| p == "ann/New.txt"), "upload shows: {:?}", names(&l));
    // A move shows at once.
    let uri: &'static str = Box::leak(format!("/api/files/{id}/move?folder=ann%2FSub").into_boxed_str());
    let (st, mv) = ask("POST", uri, b"").await;
    assert_eq!(st, 200, "{}", String::from_utf8_lossy(&mv));
    let (_, l) = ask("GET", "/api/files", b"").await;
    assert!(names(&l).iter().any(|p| p == "ann/Sub/New.txt") && !names(&l).iter().any(|p| p == "ann/New.txt"), "move shows: {:?}", names(&l));
    // A delete (to the bin) shows at once.
    let uri: &'static str = Box::leak(format!("/api/files/{id}").into_boxed_str());
    assert_eq!(ask("DELETE", uri, b"").await.0, 200);
    let (_, l) = ask("GET", "/api/files", b"").await;
    assert!(!names(&l).iter().any(|p| p.ends_with("/New.txt")), "delete shows: {:?}", names(&l));
    let _ = std::fs::remove_dir_all(&dir);
}

async fn futures_join<F, Fut>(n: usize, f: F) -> Vec<(u16, Bytes)>
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = (u16, Bytes)> + Send + 'static,
{
    let tasks: Vec<_> = (0..n).map(|_| tokio::spawn(f())).collect();
    let mut out = Vec::new();
    for t in tasks {
        out.push(t.await.unwrap());
    }
    out
}

/// A server folder with Ann's files, signed in as Ann (the same set-up as above, for the tests below).
fn rig(tag: &str, files: &[&str]) -> (std::path::PathBuf, crate::Shared, String) {
    let dir = std::env::temp_dir().join(unique(tag));
    std::fs::create_dir_all(&dir).unwrap();
    let s = Store { root: dir.clone(), keep: 2, spaces: true };
    std::fs::create_dir_all(s.meta()).unwrap();
    crate::auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    for f in files {
        let full = s.full(f);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, "x").unwrap();
    }
    let token = crate::auth::new_session(&s, "ann").unwrap();
    let app: crate::Shared = Arc::new(crate::App {
        store: s,
        base: dir.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    (dir, app, token)
}

async fn ask(app: &crate::Shared, token: &str, method: &str, uri: &str, body: Vec<u8>) -> (u16, Bytes) {
    use axum::http::header;
    use tower::ServiceExt;
    let mut req = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "192.168.1.5:8080")
        .header(header::ORIGIN, "http://192.168.1.5:8080")
        .header(header::COOKIE, format!("{}={token}", crate::COOKIE))
        .body(Body::from(body))
        .unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, 8, 7].into(), 50000)));
    let resp = crate::router(app.clone()).oneshot(req).await.unwrap();
    let status = resp.status().as_u16();
    (status, axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap())
}

fn list_names(b: &Bytes) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_slice(b).unwrap();
    let list = v.get("files").cloned().unwrap_or(v);
    list.as_array().unwrap().iter().filter_map(|f| Some(format!("{}/{}", f["folder"].as_str()?, f["name"].as_str()?))).collect()
}

/// Card 273 "twelve at once": twelve list requests through the router, all at once, are answered
/// from ONE serialized copy (the same bytes in memory), not twelve. Other tests in this binary may
/// bump the shared change count mid-way (that rightly forces a second build), so a round where
/// that happened is tried again; one clean round out of five proves the sharing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn twelve_list_requests_at_once_share_one_serialized_copy() {
    let files: Vec<String> = (0..400).map(|i| format!("ann/F{}/file-{i}.txt", i % 20)).collect();
    let (dir, app, token) = rig("starsheets-listcache12", &files.iter().map(String::as_str).collect::<Vec<_>>());
    let mut shared = false;
    let mut seen = Vec::new();
    for _ in 0..5 {
        changed(); // start cold: nobody has the answer yet
        let tasks: Vec<_> = (0..12)
            .map(|_| {
                let (app, token) = (app.clone(), token.clone());
                tokio::spawn(async move { ask(&app, &token, "GET", "/api/files", Vec::new()).await })
            })
            .collect();
        let mut out = Vec::new();
        for t in tasks {
            out.push(t.await.unwrap());
        }
        assert!(out.iter().all(|(st, b)| *st == 200 && *b == out[0].1), "all twelve get the same list");
        assert_eq!(list_names(&out[0].1).len(), 400);
        let copies: std::collections::HashSet<usize> = out.iter().map(|(_, b)| b.as_ptr() as usize).collect();
        seen.push(copies.len());
        if copies.len() == 1 {
            shared = true;
            break;
        }
    }
    assert!(shared, "twelve at once shared one copy in no round (copies per round: {seen:?})");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Card 273 "no stale list": a change made while list requests are in flight (one build under
/// way, others waiting for it) shows in the next list asked for after the change's reply,
/// round after round, and a request that came before the change never blocks one that came after.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_between_list_requests_is_always_seen() {
    let files: Vec<String> = (0..300).map(|i| format!("ann/D{}/old-{i}.txt", i % 10)).collect();
    let (dir, app, token) = rig("starsheets-listcache-stale", &files.iter().map(String::as_str).collect::<Vec<_>>());
    // Warm the cache, so a stale kept answer is there to be (wrongly) handed out.
    assert_eq!(ask(&app, &token, "GET", "/api/files", Vec::new()).await.0, 200);
    for round in 0..6 {
        let early: Vec<_> = (0..6)
            .map(|_| {
                let (app, token) = (app.clone(), token.clone());
                tokio::spawn(async move { ask(&app, &token, "GET", "/api/files", Vec::new()).await })
            })
            .collect();
        let uri = format!("/api/files?folder=ann&name=Round{round}.txt&as_is=1");
        let (st, up) = ask(&app, &token, "POST", &uri, b"hello".to_vec()).await;
        assert!(st == 200 || st == 201, "{st} {}", String::from_utf8_lossy(&up));
        let (st, after) = ask(&app, &token, "GET", "/api/files", Vec::new()).await;
        assert_eq!(st, 200);
        let names = list_names(&after);
        for r in 0..=round {
            assert!(names.iter().any(|p| *p == format!("ann/Round{r}.txt")), "round {round}: Round{r}.txt missing from the next list");
        }
        for t in early {
            assert_eq!(t.await.unwrap().0, 200);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Card 273 follow-up: a request that gives up while waiting for its turn leaves no gate behind.
#[tokio::test]
async fn a_waiter_that_gives_up_leaves_no_gate() {
    let k = unique("cancel");
    let t = turn(&k).await;
    let waiting = tokio::time::timeout(Duration::from_millis(50), turn(&k)).await;
    assert!(waiting.is_err(), "the second request is still waiting");
    drop(t);
    assert!(!TURNS.lock().unwrap().contains_key(&k), "the gate goes once nobody holds or waits for it");
}

/// Card 273 follow-up: a share removed while six lists are in flight. The other person's next
/// list (asked for after the change's reply) never shows the file.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_removed_while_lists_are_in_flight_is_gone_for_the_other_person() {
    let (dir, app, ann) = rig("starsheets-listcache-unshare", &[]);
    crate::auth::add(&app.store, "bob", "Bob", "bobpassword").unwrap();
    let bob = crate::auth::new_session(&app.store, "bob").unwrap();
    for round in 0..4 {
        let (st, up) = ask(&app, &ann, "POST", &format!("/api/files?folder=ann&name=Shared{round}.txt&as_is=1"), b"hello".to_vec()).await;
        assert!(st == 200 || st == 201, "{st} {}", String::from_utf8_lossy(&up));
        let id = serde_json::from_slice::<serde_json::Value>(&up).unwrap()["id"].as_str().unwrap().to_string();
        let share = |who: &'static str| {
            let body = serde_json::to_vec(&serde_json::json!({"people": {"bob": who}})).unwrap();
            let (app, ann, uri) = (app.clone(), ann.clone(), format!("/api/files/{id}/sharing"));
            async move { ask(&app, &ann, "POST", &uri, body).await }
        };
        let (st, b) = share("view").await;
        assert_eq!(st, 200, "{}", String::from_utf8_lossy(&b));
        let (_, seen) = ask(&app, &bob, "GET", "/api/files", Vec::new()).await;
        let want = format!("ann/Shared{round}.txt");
        assert!(list_names(&seen).contains(&want), "bob sees the shared file first: {:?}", list_names(&seen));
        let early: Vec<_> = (0..6)
            .map(|_| {
                let (app, bob) = (app.clone(), bob.clone());
                tokio::spawn(async move { ask(&app, &bob, "GET", "/api/files", Vec::new()).await })
            })
            .collect();
        let (st, b) = share("remove").await;
        assert_eq!(st, 200, "{}", String::from_utf8_lossy(&b));
        let (st, after) = ask(&app, &bob, "GET", "/api/files", Vec::new()).await;
        assert_eq!(st, 200);
        assert!(!list_names(&after).contains(&want), "round {round}: bob still sees the removed share: {:?}", list_names(&after));
        for t in early {
            assert_eq!(t.await.unwrap().0, 200);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Card 273 follow-up: the first build fails; the requests waiting for it still get a correct 200
/// (the next waiter tries again) and the failure is never kept as a list.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_first_build_still_gives_the_waiters_a_correct_list() {
    let files: Vec<String> = (0..50).map(|i| format!("ann/F{}/f-{i}.txt", i % 5)).collect();
    let (dir, app, token) = rig("starsheets-listcache-failfirst", &files.iter().map(String::as_str).collect::<Vec<_>>());
    let key = key(&app.store.root, "ann", "GET", &["files".to_string()], &HashMap::new()).unwrap();
    test_fault(&key, 1);
    let tasks: Vec<_> = (0..6)
        .map(|_| {
            let (app, token) = (app.clone(), token.clone());
            tokio::spawn(async move { ask(&app, &token, "GET", "/api/files", Vec::new()).await })
        })
        .collect();
    let mut out = Vec::new();
    for t in tasks {
        out.push(t.await.unwrap());
    }
    assert_eq!(out.iter().filter(|(st, _)| *st == 500).count(), 1, "only the failed build's own request gets the error");
    for (st, b) in out.iter().filter(|(st, _)| *st != 500) {
        assert_eq!(*st, 200);
        assert_eq!(list_names(b).len(), 50, "a correct, whole list");
    }
    let (st, later) = ask(&app, &token, "GET", "/api/files", Vec::new()).await;
    assert_eq!((st, list_names(&later).len()), (200, 50), "the failure was not kept as the list");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Card 273 follow-up: when builds keep failing, the waiting requests give up quickly instead of
/// each trying in turn (twelve tries of ~1 s on a big library): two tries at most.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn builds_that_keep_failing_are_not_retried_by_every_waiter() {
    let (dir, app, token) = rig("starsheets-listcache-failall", &["ann/One.txt"]);
    let key = key(&app.store.root, "ann", "GET", &["files".to_string()], &HashMap::new()).unwrap();
    test_fault(&key, 1000);
    let tasks: Vec<_> = (0..12)
        .map(|_| {
            let (app, token) = (app.clone(), token.clone());
            tokio::spawn(async move { ask(&app, &token, "GET", "/api/files", Vec::new()).await })
        })
        .collect();
    for t in tasks {
        let (st, _) = t.await.unwrap();
        assert!(st == 500 || st == 503, "an error, never a made-up list: {st}");
    }
    assert!(test_attempts(&key) <= 2, "twelve waiters tried {} builds", test_attempts(&key));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Card 273 follow-up: the holder lets go while a waiter is still queued, and only then does the
/// waiter give up: the gate must still be removed.
#[tokio::test]
async fn a_waiter_cancelled_after_the_holder_released_leaves_no_gate() {
    let k = unique("cancel-late");
    let t = turn(&k).await;
    let kk = k.clone();
    let waiter = tokio::spawn(async move {
        let _t = turn(&kk).await;
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(t);
    waiter.abort();
    let _ = waiter.await;
    assert!(!TURNS.lock().unwrap().contains_key(&k), "the gate goes once nobody holds or waits for it");
}

/// Card 273 follow-up: correct 404 answers are not build failures: the third identical request
/// still gets the 404, never a 503.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn correct_not_found_answers_never_turn_into_503() {
    let (dir, app, token) = rig("starsheets-listcache-404", &["ann/One.txt"]);
    for i in 0..4 {
        let (st, _) = ask(&app, &token, "GET", "/api/files?folder=nosuchfolder-m273b", Vec::new()).await;
        assert_eq!(st, 404, "request {i}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

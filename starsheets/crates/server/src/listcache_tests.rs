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
            if let Some(b) = get(&k) {
                return b;
            }
            let came = start();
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

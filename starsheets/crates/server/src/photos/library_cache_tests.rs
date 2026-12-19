//! Card 364 slice 2: the kept Photos list (library.rs) stops being rebuilt on a big library.
//! A list the size of a 100,000-picture library fits the cap, a person's own request never
//! throws their own list away, a second person's request leaves the first person's list, and a
//! failed index read is never kept as the current list.

use super::http::{get, send};
use super::*;
use crate::{Shared, auth};

const MB: usize = 1 << 20;

/// A library with `n` pictures in ann/Big (each a one-byte file: read as broken, still listed),
/// one in bob/Pics and one in cy/Pics, every folder turned on. Waits until ann's list holds all
/// `n` and nothing waits to be read, so later requests only refresh what is kept.
async fn big_library(n: usize) -> (Shared, Arc<Photos>) {
    let root = tmp("library-cache");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, name) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob"), ("cy", "Cy")] {
        auth::add(&s, u, name, &format!("{u}password")).unwrap();
    }
    std::fs::create_dir_all(s.full("ann/Big")).unwrap();
    for i in 0..n {
        std::fs::write(s.full(&format!("ann/Big/p{i}.jpg")), b"x").unwrap();
    }
    for p in ["bob/Pics/b.jpg", "cy/Pics/c.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(30, 20))).unwrap();
    }
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    // Bob's and Cy's folders first, so ann's rows do not start at the first id (a list read
    // that stopped after one batch would miss some of them).
    for (who, folder) in [("bob", "bob/Pics"), ("cy", "cy/Pics"), ("ann", "ann/Big")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={folder}"), Some(who), &[], "").await.status, 200);
    }
    let svc = service(&app.store).unwrap();
    let t = Instant::now();
    loop {
        let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        if g.json["photos"].as_array().map(Vec::len) == Some(n) && g.json["waiting"] == 0 {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60 + n as u64 / 500), "not listed: {} of {n}", g.json["photos"].as_array().map_or(0, Vec::len));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    (app, svc)
}

async fn list_len(app: &Shared, who: &str) -> usize {
    let g = get(app, "/api/photos?all=1", Some(who), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    g.json["photos"].as_array().unwrap().len()
}

/// Ann's list, counted at the size of a 100,000-picture list (`n` x `times`), is built once and
/// answers the next requests from what is kept.
async fn kept_list_is_not_rebuilt(n: usize, times: usize) {
    let (app, svc) = big_library(n).await;
    library::count_as(&svc, times);
    // This request applies the size; the list is kept at 100k size from here on.
    assert_eq!(list_len(&app, "ann").await, n);
    let built = library::builds(&svc, "ann");
    assert!(built >= 1, "positive control: the build counter sees ann's first build");
    for _ in 0..3 {
        assert_eq!(list_len(&app, "ann").await, n);
    }
    assert_eq!(library::builds(&svc, "ann"), built, "a 100k-size kept list was built again on the next request ({})", library::build_why(&svc, "ann"));
    println!("ANN-KEPT {}", library::build_why(&svc, "ann"));
    // A second person's request (their own list built) leaves ann's list kept.
    assert_eq!(list_len(&app, "bob").await, 1);
    assert!(library::builds(&svc, "bob") >= 1, "positive control: bob's list was built");
    assert_eq!(list_len(&app, "ann").await, n);
    assert_eq!(library::builds(&svc, "ann"), built, "bob's request threw ann's kept list away ({})", library::build_why(&svc, "ann"));
}

#[tokio::test]
async fn a_100k_size_kept_list_is_not_rebuilt_one_hundredth_scale() {
    kept_list_is_not_rebuilt(1_000, 100).await;
}

/// Full size (run by hand: `-- --ignored a_100k_kept_list_is_not_rebuilt_full_size`).
#[tokio::test]
#[ignore]
async fn a_100k_kept_list_is_not_rebuilt_full_size() {
    kept_list_is_not_rebuilt(100_000, 1).await;
}

#[test]
fn eviction_keeps_the_callers_list_and_lists_in_use() {
    // Over the cap on its own: the person asking keeps it (it is about to be used).
    assert_eq!(library::evict_case(&[("ann", 400 * MB, 0, false)], "ann"), ["ann"]);
    assert_eq!(library::evict_case(&[("ann", MB, 700, false)], "ann"), ["ann"], "the caller's own idle list is refreshed, not dropped");
    // Someone else's list in use (locked) is never thrown away, even over the cap.
    assert_eq!(library::evict_case(&[("ann", 400 * MB, 0, true), ("bob", MB, 0, false)], "bob"), ["ann", "bob"]);
    // One 100k-size list (~100 MB) and a small one fit together.
    assert_eq!(library::evict_case(&[("ann", 100 * MB, 5, false), ("bob", MB, 0, false)], "bob"), ["ann", "bob"]);
    // Positive controls: an idle list over the cap that is not the caller's goes, oldest first...
    assert_eq!(library::evict_case(&[("ann", 400 * MB, 5, false), ("bob", MB, 0, false)], "bob"), ["bob"]);
    assert_eq!(library::evict_case(&[("ann", 200 * MB, 9, false), ("bob", 200 * MB, 5, false), ("cy", MB, 0, false)], "cy"), ["bob", "cy"]);
    // ...and a list nobody asked for in over ten minutes goes too.
    assert_eq!(library::evict_case(&[("ann", MB, 700, false), ("bob", MB, 0, false)], "bob"), ["bob"]);
}

#[tokio::test]
async fn a_failed_index_read_is_not_kept_and_the_next_request_builds_again() {
    let (app, svc) = big_library(2).await;
    assert_eq!(library::builds(&svc, "cy"), 0, "cy has not asked for a list yet");
    library::fail_next_rows(&svc);
    assert_eq!(list_len(&app, "cy").await, 0, "the failed read answered with an empty list");
    assert_eq!(library::builds(&svc, "cy"), 1);
    // The next request does not answer from the failed read: it builds again and lists cy's picture.
    assert_eq!(list_len(&app, "cy").await, 1, "a failed read was kept as cy's list");
    assert_eq!(library::builds(&svc, "cy"), 2);
    assert_eq!(list_len(&app, "cy").await, 1);
    assert_eq!(library::builds(&svc, "cy"), 2, "positive control: a good list is kept");
}

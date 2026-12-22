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
/// `n`, bob's and cy's pictures are in the index too (each folder is read on its own, so ann's can
/// be done first) and nothing waits to be read, so later requests only refresh what is kept.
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
        let others = ["bob/Pics", "cy/Pics"].iter().all(|f| svc.rows(f, false).len() == 1);
        if others && g.json["photos"].as_array().map(Vec::len) == Some(n) && g.json["waiting"] == 0 {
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
    // Not in parallel with the store-lock timing test (library_unlocked_tests).
    let _turn = library::TIMED_TURN.lock().await;
    let (app, svc) = big_library(n).await;
    // While the scanner added the rows they reached the kept list as journal changes; throw it
    // away so the list below is one build over the whole index (every 1,000-row read of it).
    library::drop_kept(&svc);
    library::count_as(&svc, times);
    // This request applies the size; the list is kept at 100k size from here on.
    assert_eq!(list_len(&app, "ann").await, n);
    let built = library::builds(&svc, "ann");
    assert!(built >= 1, "positive control: the build counter sees ann's first build");
    for _ in 0..3 {
        assert_eq!(list_len(&app, "ann").await, n);
    }
    assert_eq!(
        library::builds(&svc, "ann"),
        built,
        "a 100k-size kept list was built again on the next request ({})",
        library::build_why(&svc, "ann")
    );
    // The fake counts as a 100k list (measured ~55-100 MB on a real one), not as something tiny or huge.
    let mb = library::kept_bytes(&svc, "ann").map(|b| b >> 20);
    assert!(mb.is_some_and(|m| (20..=300).contains(&m)), "ann's kept list is {mb:?} MB ({})", library::build_why(&svc, "ann"));
    // A second person's request (their own list built) leaves ann's list kept.
    assert_eq!(list_len(&app, "bob").await, 1);
    assert!(library::builds(&svc, "bob") >= 1, "positive control: bob's list was built");
    assert_eq!(list_len(&app, "ann").await, n);
    assert_eq!(library::builds(&svc, "ann"), built, "bob's request threw ann's kept list away ({})", library::build_why(&svc, "ann"));
}

#[tokio::test]
async fn a_100k_size_kept_list_is_not_rebuilt_one_hundredth_scale() {
    // 2,500 x 40 = a 100k-size list (1/40 scale; the name is kept for the chain's mutant spec).
    // 2,500 is over one 1,000-row read and not a multiple of it, so a build that stopped after
    // one batch would lose rows and fail the count.
    kept_list_is_not_rebuilt(2_500, 40).await;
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
    // Over the cap, the caller's list the OLDEST used: it is skipped and the next oldest
    // (someone else's) goes instead.
    assert_eq!(
        library::evict_case(&[("ann", 300 * MB, 9, false), ("bob", 300 * MB, 5, false), ("cy", MB, 0, false)], "ann"),
        ["ann", "cy"],
        "the caller's oldest list was evicted instead of bob's"
    );
    // (Sized over the 512 MB cap, so only the guard keeps it.)
    assert_eq!(library::evict_case(&[("ann", 600 * MB, 0, false)], "ann"), ["ann"]);
    assert_eq!(library::evict_case(&[("ann", MB, 700, false)], "ann"), ["ann"], "the caller's own idle list is refreshed, not dropped");
    // Someone else's list in use (locked) is never thrown away, even over the cap.
    assert_eq!(library::evict_case(&[("ann", 600 * MB, 0, true), ("bob", MB, 0, false)], "bob"), ["ann", "bob"]);
    // One 100k-size list (~100 MB) and a small one fit together.
    assert_eq!(library::evict_case(&[("ann", 100 * MB, 5, false), ("bob", MB, 0, false)], "bob"), ["ann", "bob"]);
    // Positive controls: an idle list over the cap that is not the caller's goes, oldest first...
    assert_eq!(library::evict_case(&[("ann", 600 * MB, 5, false), ("bob", MB, 0, false)], "bob"), ["bob"]);
    assert_eq!(library::evict_case(&[("ann", 300 * MB, 9, false), ("bob", 300 * MB, 5, false), ("cy", MB, 0, false)], "cy"), ["bob", "cy"]);
    // ...and a list nobody asked for in over ten minutes goes too.
    assert_eq!(library::evict_case(&[("ann", MB, 700, false), ("bob", MB, 0, false)], "bob"), ["bob"]);
}

/// The design target: 100k pictures, three people taking turns (~95 MB each, ~285 MB). The
/// third person's request keeps the other two lists, so a turn never forces a rebuild.
#[test]
fn three_people_with_100k_lists_taking_turns_keep_all_three() {
    let three = [("ann", 95 * MB, 9, false), ("bob", 95 * MB, 5, false), ("cy", 95 * MB, 0, false)];
    for me in ["ann", "bob", "cy"] {
        assert_eq!(library::evict_case(&three, me), ["ann", "bob", "cy"], "{me}'s turn evicted a list");
    }
}

/// Another library's lists (a test process runs many) do not count against this library's
/// cap; an idle one is still dropped.
#[test]
fn another_librarys_lists_do_not_push_this_librarys_out() {
    assert_eq!(
        library::evict_case(&[("other-x", 900 * MB, 9, false), ("ann", 100 * MB, 5, false), ("bob", MB, 0, false)], "bob"),
        ["ann", "bob", "other-x"]
    );
    // Positive control: an idle list of another library goes.
    assert_eq!(library::evict_case(&[("other-x", MB, 700, false), ("bob", MB, 0, false)], "bob"), ["bob"]);
}

#[tokio::test]
async fn a_failed_index_read_is_not_kept_and_the_next_request_builds_again() {
    let (app, svc) = big_library(2).await;
    assert_eq!(library::builds(&svc, "cy"), 0, "cy has not asked for a list yet");
    library::fail_next_rows(&svc);
    // Card 364 slice 4c-2: a failed read answers 503 with the usual error body, never an empty 200.
    let g = get(&app, "/api/photos?all=1", Some("cy"), &[]).await;
    assert_eq!(g.status, 503, "a failed index read answered {}: {}", g.status, g.json);
    assert!(g.json["error"].as_str().is_some_and(|m| !m.is_empty()), "no error message: {}", g.json);
    assert_eq!(library::builds(&svc, "cy"), 1);
    // The next request does not answer from the failed read: it builds again and lists cy's picture.
    assert_eq!(list_len(&app, "cy").await, 1, "a failed read was kept as cy's list");
    assert_eq!(library::builds(&svc, "cy"), 2);
    assert_eq!(list_len(&app, "cy").await, 1);
    assert_eq!(library::builds(&svc, "cy"), 2, "positive control: a good list is kept");
}

/// Card 364 slice 4c-2: every reply made from the kept list (timeline months, one month, Select
/// all's ids, the folder tree's counts) answers 503 on a failed index read, never an empty 200;
/// the same request answers 200 with rows when the read works (before and after).
#[tokio::test]
async fn every_kept_list_reply_answers_503_on_a_failed_index_read() {
    let (app, svc) = big_library(2).await;
    // cy's one month, as the timeline asks it.
    let m = get(&app, "/api/photos?all=1&months=1&tz=0", Some("cy"), &[]).await;
    let month = m.json["months"][0]["m"].as_str().unwrap_or_else(|| panic!("no month: {}", m.json)).to_string();
    let urls = [
        "/api/photos?all=1&months=1&tz=0".to_string(),
        format!("/api/photos?all=1&month={month}&tz=0"),
        "/api/photos?all=1&ids=1".to_string(),
        "/api/photos?counts=1".to_string(),
    ];
    for url in &urls {
        // Positive control: the read works, the reply has cy's picture in it.
        library::drop_kept(&svc);
        let g = get(&app, url, Some("cy"), &[]).await;
        assert_eq!(g.status, 200, "{url}: {}", g.json);
        let rows = |v: &serde_json::Value| v["total"].as_u64().or_else(|| v["photos"].as_array().map(|a| a.len() as u64)).unwrap_or(0);
        assert_eq!(rows(&g.json), 1, "{url}: positive control saw no rows: {}", g.json);
        // The read fails: 503 with the usual error body.
        library::drop_kept(&svc);
        library::fail_next_rows(&svc);
        let g = get(&app, url, Some("cy"), &[]).await;
        assert_eq!(g.status, 503, "{url}: a failed index read answered {}: {}", g.status, g.json);
        assert!(g.json["error"].as_str().is_some_and(|m| !m.is_empty()), "{url}: no error message: {}", g.json);
        // The next try reads again and answers with the rows.
        let g = get(&app, url, Some("cy"), &[]).await;
        assert_eq!(g.status, 200, "{url}: {}", g.json);
        assert_eq!(rows(&g.json), 1, "{url}: the failed read was kept: {}", g.json);
    }
}

/// Card 364 slice 4c-2: a kept list brought up to date reads the changed rows by id. A row
/// whose read FAILS is still there and must stay listed; a row really removed from the index goes.
#[tokio::test]
async fn a_failed_refresh_read_keeps_the_rows_a_removed_row_goes() {
    let (app, svc) = big_library(3).await;
    // Nothing here may be read again by the scanner mid-test.
    super::hold_index_lag(&app.store.root);
    let names = |v: &serde_json::Value| -> Vec<String> {
        let mut n: Vec<String> = v["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap_or_default().to_string()).collect();
        n.sort();
        n
    };
    let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(names(&g.json), ["p0.jpg", "p1.jpg", "p2.jpg"]);
    let built = library::builds(&svc, "ann");
    // Positive control: p0 really leaves the index; the refresh drops it.
    std::fs::remove_file(app.store.full("ann/Big/p0.jpg")).unwrap();
    svc.db().remove("ann/Big/p0.jpg").unwrap();
    let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(names(&g.json), ["p1.jpg", "p2.jpg"], "positive control: a removed row is dropped");
    assert_eq!(library::builds(&svc, "ann"), built, "positive control: the kept list was refreshed, not rebuilt");
    // p1 changed (noted in the journal) and its read fails: it is still in the index, so it stays.
    let p1 = svc.rows("ann/Big", false).into_iter().find(|r| r.path.ends_with("/p1.jpg")).unwrap();
    svc.journal().note_photo(p1.id);
    library::fail_next_by_id(&svc);
    let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(names(&g.json), ["p1.jpg", "p2.jpg"], "a row whose read failed was dropped as gone");
    // And the list after that still has it.
    let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
    assert_eq!(names(&g.json), ["p1.jpg", "p2.jpg"]);
}

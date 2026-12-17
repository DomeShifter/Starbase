//! Card 341 C1-16: a Look-alikes page costs the page, not the library. The page is compared byte
//! for byte with main's page (`page_scan`, which scans every group), over several pages of a
//! seeded library, for people who may open everything, some of it, or nothing.
//! Timing (not in the normal run): LOOKPAGE=20000,100000 cargo test --release -p starsheets-server
//! lookalike_page_timing -- --ignored --nocapture

use super::*;
use serde_json::json;

fn bytes(r: Response<Body>) -> (u16, Vec<u8>) {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let st = r.status().as_u16();
    (st, rt.block_on(axum::body::to_bytes(r.into_body(), usize::MAX)).unwrap().to_vec())
}

fn group(key: String, ids: &[String], free: u64) -> Value {
    let files: Vec<Value> = ids.iter().map(|i| json!({"id": i})).collect();
    json!({"key": key, "free": free, "photos": [{"version": {"files": files}}]})
}

/// `n` groups of 2-4 files from a pool of `n * 2` ids, from a fixed seed; a tenth of them are
/// "Not duplicates". Returns the answer and every id used.
fn seeded(n: usize, free: bool) -> Built {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut mk = |k: String| {
        let ids: Vec<String> = (0..2 + next() % 3).map(|_| format!("id{}", next() % (n as u64 * 2).max(1))).collect();
        group(k, &ids, next() % 5000)
    };
    let groups: Vec<Value> = (0..n).map(|i| mk(format!("g{i}"))).collect();
    let hidden: Vec<Value> = (0..n / 10).map(|i| mk(format!("h{i}"))).collect();
    let mut head = json!({"enabled": true, "hidden": hidden, "total": n, "rule": 7});
    if free {
        head["free"] = json!(1);
    }
    Built::new(&head, &groups)
}

fn set(f: impl Fn(usize) -> bool, n: usize) -> Arc<HashSet<String>> {
    Arc::new((0..n * 2).filter(|&i| f(i)).map(|i| format!("id{i}")).collect())
}

#[test]
fn every_page_is_byte_identical_to_mains() {
    for n in [0usize, 1, 99, 100, 101, 537] {
        for free in [true, false] {
            let b = seeded(n, free);
            // Everything, "Locked / not mine" (a third missing), and nothing.
            let views = [set(|_| true, n), set(|i| i % 3 != 0, n), set(|_| false, n)];
            for (vi, allowed) in views.iter().enumerate() {
                let mut pages = 0;
                for offset in (0..=n + 100).step_by(100).chain([n, n + 1]) {
                    let new = bytes(b.page(offset, false, allowed, false));
                    let old = bytes(b.page_scan(offset, false, allowed));
                    assert_eq!(new, old, "n={n} free={free} view={vi} offset={offset}");
                    pages += 1;
                }
                assert!(pages >= 2);
            }
            // Asked twice with the same view (the kept one) gives the same bytes again.
            let a = &views[1];
            assert_eq!(bytes(b.page(100, true, a, false)), bytes(b.page_scan(100, true, a)));
        }
    }
}

#[test]
fn the_last_page_is_partial_and_the_total_counts_every_group_not_the_page() {
    let b = seeded(537, true);
    let all = set(|_| true, 537);
    let (_, last) = bytes(b.page(500, false, &all, false));
    let j: Value = serde_json::from_slice(&last).unwrap();
    assert_eq!(j["groups"].as_array().unwrap().len(), 37, "{j}");
    assert_eq!(j["total"], 537);
    let (_, empty) = bytes(Built::new(&json!({"enabled": true, "hidden": [], "total": 0}), &[]).page(0, false, &set(|_| true, 0), false));
    let j: Value = serde_json::from_slice(&empty).unwrap();
    assert_eq!((j["groups"].clone(), j["total"].clone()), (json!([]), json!(0)));
}

/// Privacy: a group holding any file the person can't open (role, Locked/private) is never on a
/// page, in "Not duplicates", or in `total`/`free`; a changed view is never answered from the
/// view kept for the old one.
#[test]
fn a_group_with_a_file_they_cannot_open_never_appears_and_a_new_view_is_never_the_old_one() {
    let b = seeded(300, true);
    let wide = set(|_| true, 300);
    let narrow = set(|i| i % 2 == 0, 300);
    let page = |v: &Arc<HashSet<String>>| -> Value { serde_json::from_slice(&bytes(b.page(0, false, v, false)).1).unwrap() };
    let w = page(&wide);
    let n = page(&narrow);
    assert!(n["total"].as_u64() < w["total"].as_u64(), "{n}");
    for g in n["groups"].as_array().unwrap().iter().chain(n["hidden"].as_array().unwrap()) {
        for f in g["photos"][0]["version"]["files"].as_array().unwrap() {
            assert!(narrow.contains(f["id"].as_str().unwrap()), "leaked {f}");
        }
    }
    // Wide, narrow, then wide again: each answer matches main for that view.
    assert_eq!(page(&wide), w);
    assert_eq!(page(&narrow), n);
    // A new set with the same ids but a new Arc is worked out again (never trusted by content).
    let narrow2 = Arc::new(HashSet::clone(&narrow));
    assert_eq!(page(&narrow2), n);
}

#[test]
#[ignore = "timing, run by hand"]
fn lookalike_page_timing() {
    let sizes = std::env::var("LOOKPAGE").unwrap_or_else(|_| "20000,100000".into());
    for photos in sizes.split(',').filter_map(|s| s.parse::<usize>().ok()) {
        // One group per ~3 photos.
        let n = photos / 3;
        let b = seeded(n, true);
        let allowed = set(|i| i % 11 != 0, n);
        for (label, offset) in [("page1", 0), ("page5", 400)] {
            let t = std::time::Instant::now();
            let old = bytes(b.page_scan(offset, false, &allowed));
            let old_ms = t.elapsed().as_secs_f64() * 1e3;
            let t = std::time::Instant::now();
            let new = bytes(b.page(offset, false, &allowed, false));
            let first_ms = t.elapsed().as_secs_f64() * 1e3;
            let t = std::time::Instant::now();
            let again = bytes(b.page(offset, false, &allowed, false));
            let again_ms = t.elapsed().as_secs_f64() * 1e3;
            assert_eq!((&old, &old), (&new, &again));
            println!(
                "PERF photos={photos} groups={n} {label}: main {old_ms:.2} ms, new first (builds view) {first_ms:.2} ms, new next {again_ms:.3} ms"
            );
        }
    }
}

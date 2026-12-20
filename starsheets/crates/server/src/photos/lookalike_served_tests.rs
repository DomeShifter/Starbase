//! Card 390 slice 4a: the `served` line says which part of the generation moved since the kept
//! answer (`why=`), a walk is counted apart from a request, and a group the build gave no full id
//! list for is never shown (fail closed).

use super::*;
use serde_json::json;

#[test]
fn why_names_every_part_that_moved() {
    let k = Gen([SCHEMA, 1, 10, 2, 5, 3]);
    assert_eq!(why(None, &k), "empty", "nothing kept (a server start)");
    assert_eq!(why(Some(&k), &k), "none");
    assert_eq!(why(Some(&k), &Gen([SCHEMA, 1, 11, 2, 5, 3])), "looks");
    assert_eq!(why(Some(&k), &Gen([SCHEMA, 1, 10, 3, 5, 3])), "access");
    assert_eq!(why(Some(&k), &Gen([SCHEMA, 1, 10, 2, 6, 3])), "requests");
    assert_eq!(why(Some(&k), &Gen([SCHEMA, 1, 10, 2, 5, 4])), "walk");
    assert_eq!(why(Some(&k), &Gen([SCHEMA, 2, 10, 2, 5, 3])), "start");
    assert_eq!(why(Some(&k), &Gen([SCHEMA + 1, 2, 10, 2, 5, 3])), "start", "schema and server start are one word");
    assert_eq!(why(Some(&k), &Gen([SCHEMA, 1, 12, 2, 9, 3])), "looks+requests");
}

#[test]
fn the_served_line_holds_numbers_and_words_only() {
    assert_eq!(
        served_line(1234, true, "looks+walk", 100, 5, 1300),
        "lookalikes served waited_ms=1234 built=1 why=looks+walk offset=100 age_ms=5 total_ms=1300"
    );
    assert_eq!(served_line(0, false, "none", 0, 61000, 2), "lookalikes served waited_ms=0 built=0 why=none offset=0 age_ms=61000 total_ms=2");
}

/// Card 390 S4c: a kept answer's age counts from when it was worked out.
#[test]
fn a_kept_answer_knows_its_age() {
    let b = Built::new(&serde_json::json!({}), &[]);
    std::thread::sleep(Duration::from_millis(30));
    assert!(b.made.elapsed() >= Duration::from_millis(30));
}

/// The background walk and a finished request move different parts (each its own `why` word),
/// and both still date the kept answer (`newer` covers every count).
#[test]
fn a_walk_and_a_request_are_counted_apart() {
    let root = Path::new("/card390-s4a-counts");
    assert_eq!(counts(root), [0, 0]);
    changed(root);
    assert_eq!(counts(root), [1, 0]);
    walked(root);
    walked(root);
    assert_eq!(counts(root), [1, 2]);
    let before = Gen([SCHEMA, 1, 1, 1, 1, 0]);
    let after = Gen([SCHEMA, 1, 1, 1, 1, 2]);
    assert!(after.newer(&before) && !before.newer(&after), "a walk alone makes a newer generation");
}

fn group(stamp: Option<&str>, files: &[&str]) -> Value {
    let files: Vec<Value> = files.iter().map(|i| json!({"id": i})).collect();
    let mut g = json!({"key": "k", "free": 1, "photos": [{"version": {"files": files}}]});
    if let Some(s) = stamp {
        g["stamp"] = json!(s);
    }
    g
}

fn total(b: &Built, allowed: &[&str]) -> Value {
    let allowed: Arc<HashSet<String>> = Arc::new(allowed.iter().map(|s| s.to_string()).collect());
    let r = b.page(0, false, &allowed, false);
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let bytes = rt.block_on(axum::body::to_bytes(r.into_body(), usize::MAX)).unwrap();
    serde_json::from_slice::<Value>(&bytes).unwrap()["total"].clone()
}

/// The full id list counts, not only the files the JSON lists; a group without one is never shown.
#[test]
fn the_filter_uses_the_full_id_list_and_fails_closed_without_one() {
    let full: HashMap<String, Vec<String>> = [("s1".to_string(), vec!["a".to_string(), "b".to_string(), "z".to_string()])].into();
    let b = Built::with_ids(&json!({"enabled": true}), &[group(Some("s1"), &["a", "b"])], &full);
    assert_eq!(total(&b, &["a", "b", "z"]), json!(1), "control: shown with every file allowed");
    assert_eq!(total(&b, &["a", "b"]), json!(0), "z (not in the JSON) is checked too");
    let lone = Built::with_ids(&json!({"enabled": true}), &[group(None, &["a"]), group(Some("other"), &["a"])], &full);
    assert_eq!(total(&lone, &["a", "b", "z"]), json!(0), "no full id list: never shown");
}

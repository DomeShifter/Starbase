//! Card 319 S1b: the Keep-time stamp check (spec §4).

use super::lookalike_keep::{FileSnap, GroupSnap, remember, stamp, verify_keep};
use serde_json::json;

fn f(id: &str, bucket: &'static str, moment: bool) -> FileSnap {
    FileSnap {
        id: id.into(),
        path: format!("u/{id}.jpg"),
        size: 10,
        mtime_ns: 5,
        side: None,
        bucket,
        moment,
        check: None,
        why: Some(format!("why {id}")),
    }
}

#[test]
fn keep_checks_the_stamp_and_drops_stay_and_moment_files() {
    let user = "verify-test-user";
    let g = GroupSnap {
        key: "k1".into(),
        best: "a".into(),
        versions: vec!["a".into(), "b".into(), "s".into(), "m".into()],
        files: vec![f("a", "keep", false), f("b", "bin", false), f("b2", "bin", false), f("s", "stay", false), f("m", "keep", true)],
        v3: vec![],
        marks: vec![],
    };
    let st = stamp(user, &g);
    remember(user, std::collections::HashMap::from([(st.clone(), g.clone())]));
    let same = |_: &str| Some((10u64, 5i64));
    let body = |stamp: &str, others: serde_json::Value| json!({"keep": "a", "others": others, "lookalike": {"key": "k1", "stamp": stamp}});
    // The old app (no stamp): not checked here.
    assert!(verify_keep(user, &json!({"keep": "a", "others": ["b"]}), &same).is_none());
    // A stamp this server never gave (changed group, restart): 409, nothing binned.
    assert_eq!(verify_keep(user, &body("ffffffffffffffff", json!(["b"])), &same).unwrap().unwrap_err().status(), 409);
    // Exactly the bin bucket goes; stay and moment files are skipped.
    let (ok, skipped) = verify_keep(user, &body(&st, json!(["b", "b2", "s", "m"])), &same).unwrap().unwrap();
    assert_eq!(ok, vec!["b", "b2"]);
    assert_eq!(skipped.len(), 2, "{skipped:?}");
    // A moment photo the person chose goes too.
    let mut chosen = body(&st, json!(["b", "m"]));
    chosen["chosen"] = json!(["m"]);
    assert_eq!(verify_keep(user, &chosen, &same).unwrap().unwrap().0, vec!["b", "m"]);
    // A file not in the group, or one changed since the page was drawn: 409.
    assert!(verify_keep(user, &body(&st, json!(["zzz"])), &same).unwrap().is_err());
    let changed = |p: &str| Some((if p == "u/b.jpg" { 11u64 } else { 10 }, 5i64));
    assert!(verify_keep(user, &body(&st, json!(["b"])), &changed).unwrap().is_err(), "a changed file must refuse the whole group");
    // Another person cannot use this stamp.
    assert!(verify_keep("someone-else", &body(&st, json!(["b"])), &same).unwrap().is_err());
}

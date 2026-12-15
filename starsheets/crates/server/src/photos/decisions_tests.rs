use super::decisions::*;
use serde_json::json;
use std::path::PathBuf;

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("starbase-decisions-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn line(id: &str, k: &str, prev: &[&str], at: u64, v: serde_json::Value) -> Line {
    Line { id: id.into(), k: k.into(), prev: prev.iter().map(|s| s.to_string()).collect(), at, by: "u".into(), v }
}
fn open(p: &std::path::Path) -> (Decisions, Vec<Line>) {
    match Decisions::open(p).unwrap() {
        Opened::Ready(d, l) => (d, l),
        Opened::Newer(f) => panic!("newer {f}"),
    }
}

#[test]
fn decisions_t13_round_trip_and_reopen() {
    let p = dir().join("d.jsonl");
    let (mut d, l0) = open(&p);
    assert!(l0.is_empty());
    let a = line("a", "name:x:1", &[], 1, json!("Ann"));
    let b = line("b", "name:x:1", &["a"], 2, json!(null));
    assert_eq!(d.append(&[a.clone(), b.clone()]).unwrap(), 2);
    assert!(std::fs::read_to_string(&p).unwrap().starts_with("{\"format\":1}\n{"));
    let (d2, l) = open(&p);
    assert_eq!(l, vec![a, b]);
    assert!(d2.has("a") && d2.has("b") && !d2.has("c"));
    assert_eq!(d2.len(), 2);
}

#[test]
fn decisions_t13_id_set_dedupes() {
    let p = dir().join("d.jsonl");
    let (mut d, _) = open(&p);
    let a = line("a", "k", &[], 1, json!(1));
    assert_eq!(d.append(&[a.clone(), a.clone()]).unwrap(), 1);
    assert_eq!(d.append(std::slice::from_ref(&a)).unwrap(), 0);
    let (mut d2, _) = open(&p);
    assert_eq!(d2.append(&[a]).unwrap(), 0);
    assert_eq!(std::fs::read_to_string(&p).unwrap().lines().count(), 2);
}

#[test]
fn decisions_t13_torn_tail_is_skipped_and_next_append_survives() {
    let p = dir().join("d.jsonl");
    let (mut d, _) = open(&p);
    d.append(&[line("a", "k", &[], 1, json!(1))]).unwrap();
    let mut s = std::fs::read_to_string(&p).unwrap();
    s.push_str("\n{\"id\":\"half\",\"k\":\"k\",\"pr");
    std::fs::write(&p, s).unwrap();
    match read(&p).unwrap() {
        Read::Lines { lines, skipped } => assert_eq!((lines.len(), skipped), (1, 1)),
        o => panic!("{o:?}"),
    }
    let (mut d, _) = open(&p);
    d.append(&[line("b", "k", &["a"], 2, json!(2))]).unwrap();
    match read(&p).unwrap() {
        Read::Lines { lines, skipped } => assert_eq!((lines.len(), skipped), (2, 1)),
        o => panic!("{o:?}"),
    }
}

#[test]
fn decisions_t13_bad_format_is_an_error_and_untouched() {
    for first in ["not json", "{\"format\":0}", "{\"nope\":1}"] {
        let p = dir().join("d.jsonl");
        let body = format!("{first}\n{{\"id\":\"a\",\"k\":\"k\",\"at\":1,\"by\":\"u\"}}");
        std::fs::write(&p, &body).unwrap();
        assert!(read(&p).is_err(), "{first}");
        assert!(Decisions::open(&p).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body);
    }
}

#[test]
fn decisions_t13_missing_and_empty_file() {
    let p = dir().join("d.jsonl");
    assert_eq!(read(&p).unwrap(), Read::Missing);
    std::fs::write(&p, "").unwrap();
    assert_eq!(read(&p).unwrap(), Read::Missing);
    let (mut d, _) = open(&p);
    d.append(&[line("a", "k", &[], 1, json!(1))]).unwrap();
    assert!(std::fs::read_to_string(&p).unwrap().starts_with("{\"format\":1}"));
}

#[test]
fn decisions_t19_newer_format_not_read_not_written() {
    let p = dir().join("d.jsonl");
    let body = "{\"format\":2}\n{\"id\":\"a\",\"k\":\"k\",\"at\":1,\"by\":\"u\",\"x\":[1]}\n";
    std::fs::write(&p, body).unwrap();
    assert_eq!(read(&p).unwrap(), Read::Newer(2));
    assert!(matches!(Decisions::open(&p).unwrap(), Opened::Newer(2)));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), body);
}

#[test]
fn decisions_heads_fork_and_close() {
    let a = line("a", "k", &[], 1, json!(1));
    let b = line("b", "k", &["a"], 2, json!(2));
    let c = line("c", "k", &["a"], 2, json!(3));
    let h = heads(&[a.clone(), b.clone(), c.clone()]);
    assert_eq!(h["k"].id, "c");
    let d = line("d", "k", &["b", "c"], 3, json!(4));
    assert_eq!(heads(&[a, b, c, d])["k"].id, "d");
}

#[test]
fn decisions_heads_removal_is_a_head_with_null() {
    let a = line("a", "k", &[], 1, json!(1));
    let b = line("b", "k", &["a"], 2, json!(null));
    assert_eq!(heads(&[a, b])["k"].v, json!(null));
}

#[test]
fn decisions_reset_drops_cleared_heads_only() {
    let a = line("a", "name:x:1", &[], 1, json!("Ann"));
    let b = line("b", "name:x:2", &[], 1, json!("Bob"));
    let r = line("r", "reset:faces", &[], 5, json!({"clears": ["a", "b"]}));
    let later = line("c", "name:x:2", &["b"], 6, json!("Bobby"));
    let h = heads(&[a, b, r, later]);
    assert!(!h.contains_key("name:x:1"));
    assert_eq!(h["name:x:2"].id, "c");
    assert!(h.contains_key("reset:faces"));
}

#[test]
fn decisions_new_id_is_32_hex_and_unique() {
    let (a, b) = (new_id(), new_id());
    assert_eq!(a.len(), 32);
    assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
}

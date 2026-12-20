//! Card 364 slice 5: the kept full text is keyed by (stamp, sort, desc). Even if rows changed
//! without the kept text being dropped (it is dropped today; this guards a later change), a moved
//! stamp writes the list again: the old text is never sent for a new stamp.

use serde_json::json;

use super::*;

fn entry(tag: &str) -> Entry {
    let mut e = Entry::empty();
    for i in 0..3i64 {
        let v = json!({"id": format!("id{i}"), "name": format!("IMG_{i}{tag}.jpg"), "folder": "f", "media": "image/jpeg", "size": 1, "modified": i, "state": "ready", "v": i, "taken": format!("2020-01-0{}T00:00:00", i + 1), "starred": false});
        e.pics.insert(i, Pic::new(format!("f/IMG_{i}.jpg"), &v));
    }
    e
}

#[test]
fn a_moved_stamp_writes_the_list_again() {
    let mut e = entry("");
    let (a, n) = full_kept(&mut e, "taken", false);
    assert_eq!(n, 3);
    let (again, _) = full_kept(&mut e, "taken", false);
    assert_eq!(again.as_ptr(), a.as_ptr(), "same stamp and order: the same shared bytes, not a copy");
    // The rows change and the stamp moves, but nothing dropped the kept text.
    let fresh = entry("b");
    e.pics = fresh.pics;
    e.n += 1;
    let (b, _) = full_kept(&mut e, "taken", false);
    assert_ne!(a, b, "a new stamp is written again");
    assert!(std::str::from_utf8(&b).unwrap().contains("IMG_0b.jpg"), "{}", std::str::from_utf8(&b).unwrap());
    // Another order is its own text; the counted size holds exactly one text.
    let (c, _) = full_kept(&mut e, "taken", true);
    assert_ne!(c, b);
    e.measure();
    let one = e.bytes;
    e.forget_months();
    assert_eq!(e.bytes + c.len(), one, "the kept text was counted once and taken off when dropped");
    e.measure();
    assert_eq!(e.bytes + c.len(), one, "measuring counts the kept text");
}

#[test]
fn text_that_is_not_json_answers_an_empty_list() {
    assert_eq!(&json_or_empty("[{\"id\":".to_string())[..], b"[]");
    assert_eq!(&json_or_empty("[{\"id\":\"a\"}]".to_string())[..], b"[{\"id\":\"a\"}]", "positive control");
}

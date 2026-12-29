//! Card 346 step 1: the whole file list is not read again once per reply. At most one read is out
//! and one is queued, so the list is still fresh after the last change; changes that arrive
//! together make one read; a failed request asks for no list at all. Requests are counted at the
//! fake server, in the order the app sends and gets them.

use std::cell::Cell;
use std::rc::Rc;

use serde_json::json;

use super::Item;
use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

fn lists(s: &FakeServer) -> usize {
    s.sent(Method::Get, "api/files").len()
}

/// A Drive with `n` files in ada/X, as the server answers `GET api/files`.
fn server(n: usize) -> Rc<FakeServer> {
    let s = FakeServer::new();
    let rows: Vec<_> = (0..n)
        .map(|i| json!({"id": format!("f{i}"), "name": format!("File {i}.xlsx"), "folder": "ada/X", "size": 10, "modified": 1, "version": "1-1"}))
        .collect();
    s.on(Method::Get, "api/files", json!({"space": "ada", "files": rows, "folders": ["ada/X"]}));
    s
}

#[test]
fn starring_fifty_files_reads_no_list_and_no_storage_total() {
    let s = server(50);
    let mut d = Driver::at_folder(&s, "ada/X");
    let before = (lists(&s), s.sent(Method::Get, "api/usage").len());
    let items: Vec<Item> = (0..50).map(|i| Item::File(format!("f{i}"))).collect();
    let ctx = d.h.ctx.clone();
    d.home_mut().star(&ctx, &items, true);
    d.frames(6);
    assert_eq!(s.sent(Method::Post, "api/files/f49/star").len(), 1, "the last star was sent");
    assert_eq!(s.sent(Method::Post, "api/files/f0/star").len(), 1);
    assert_eq!((lists(&s), s.sent(Method::Get, "api/usage").len()), before, "the rows changed in place (was 1 or 2 list reads)");
}

#[test]
fn a_change_made_while_a_read_is_out_still_gets_its_own_read() {
    let s = server(1);
    let mut d = Driver::at_folder(&s, "ada/X");
    let held = Rc::new(Cell::new(true));
    let h = held.clone();
    s.on_fn(Method::Get, "api/files", move |_| if h.get() { Reply::Hold } else { Reply::Json(200, json!({"files": [], "folders": ["ada/X"]})) });
    let before = lists(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.home_mut().refresh(&ctx);
    d.home_mut().refresh(&ctx);
    assert_eq!(lists(&s) - before, 1, "one read out, the rest are one wish");
    held.set(false);
    s.answer_held("api/files", |_| Reply::Json(200, json!({"files": [], "folders": ["ada/X"]})));
    d.frames(4);
    assert_eq!(lists(&s) - before, 2, "the queued read ran when the first answer landed");
    d.frames(4);
    assert_eq!(lists(&s) - before, 2, "and nothing asks again after it");
    assert!(!d.home().loading);
}

#[test]
fn three_folder_changes_in_one_frame_make_one_read() {
    let s = server(1);
    let mut d = Driver::at_folder(&s, "ada/X");
    let before = lists(&s);
    let ctx = d.h.ctx.clone();
    for _ in 0..3 {
        d.home_mut().folder_message(&ctx, r#"{"changed":[1]}"#);
    }
    d.frames(4);
    assert_eq!(lists(&s) - before, 1, "one quiet read for three messages");
}

#[test]
fn a_folder_change_while_a_read_is_out_waits_for_it_and_reads_once_more() {
    let s = server(1);
    let mut d = Driver::at_folder(&s, "ada/X");
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    let before = lists(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().folder_message(&ctx, r#"{"changed":[1]}"#);
    d.frames(2);
    d.home_mut().folder_message(&ctx, r#"{"changed":[1]}"#);
    d.frames(2);
    assert_eq!(lists(&s) - before, 1, "the second change waits for the read that is out");
    s.on(Method::Get, "api/files", json!({"files": [], "folders": ["ada/X"]}));
    s.answer_held("api/files", |_| Reply::Json(200, json!({"files": [], "folders": ["ada/X"]})));
    d.frames(4);
    assert_eq!(lists(&s) - before, 2, "and then one more read shows what changed meanwhile");
}

#[test]
fn failed_requests_ask_for_no_list_again() {
    let s = server(3);
    let mut d = Driver::at_folder(&s, "ada/X");
    s.on_fn(Method::Post, "api/files/*", |_| Reply::Json(500, json!({"error": "no"})));
    let before = lists(&s);
    let items: Vec<Item> = (0..3).map(|i| Item::File(format!("f{i}"))).collect();
    let ctx = d.h.ctx.clone();
    d.home_mut().star(&ctx, &items, true);
    d.frames(6);
    assert_eq!(lists(&s) - before, 0, "no relist after failures");
    assert!(d.home().error.is_some(), "the error is shown");
}

fn shows(d: &Driver, name: &str) -> bool {
    d.home().files.iter().any(|f| f.name == name)
}

fn one_file(name: &str) -> serde_json::Value {
    json!({"space": "ada", "files": [{"id": "f0", "name": name, "folder": "ada/X", "size": 10, "modified": 1, "version": "1-1"}], "folders": ["ada/X"]})
}

#[test]
fn a_failed_list_read_ends_the_flight_and_runs_the_queued_read() {
    let s = server(1);
    let mut d = Driver::at_folder(&s, "ada/X");
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    let before = lists(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.home_mut().refresh(&ctx);
    assert_eq!(lists(&s) - before, 1);
    s.on(Method::Get, "api/files", one_file("After.xlsx"));
    s.answer_held("api/files", |_| Reply::Json(500, json!({"error": "no"})));
    d.frames(4);
    assert_eq!(lists(&s) - before, 2, "the read queued behind the failed one ran");
    assert!(shows(&d, "After.xlsx"), "and its answer is shown");
}

#[test]
fn a_failed_star_does_not_end_the_list_read_that_is_out() {
    let s = server(1);
    let mut d = Driver::at_folder(&s, "ada/X");
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    s.on_fn(Method::Post, "api/files/*", |_| Reply::Json(500, json!({"error": "no"})));
    let before = lists(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.home_mut().star(&ctx, &[Item::File("f0".into())], true);
    d.frames(3);
    d.home_mut().refresh(&ctx);
    d.home_mut().refresh(&ctx);
    d.frames(3);
    assert_eq!(lists(&s) - before, 1, "still one read out, not a second one beside it");
}

#[test]
fn a_list_read_that_never_answers_is_given_up_and_a_late_answer_is_dropped() {
    let s = server(1);
    let mut d = Driver::at_folder(&s, "ada/X");
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    let before = lists(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.home_mut().refresh(&ctx);
    d.frames(3);
    assert_eq!(lists(&s) - before, 1, "waiting for the read that is out");
    // 31 s pass with no answer.
    d.home_mut().list_flight.since -= 31_000.0;
    s.on(Method::Get, "api/files", one_file("Newer.xlsx"));
    d.frames(4);
    assert_eq!(lists(&s) - before, 2, "the read was given up and the next one went out");
    assert!(shows(&d, "Newer.xlsx"));
    s.answer_held("api/files", |_| Reply::Json(200, one_file("Older.xlsx")));
    d.frames(4);
    assert!(shows(&d, "Newer.xlsx"), "the late answer did not overwrite the newer list");
    assert_eq!(lists(&s) - before, 2, "and asked for nothing more");
}

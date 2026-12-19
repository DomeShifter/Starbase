//! Card 289: a page open while the server restarts gets its list by itself once the server
//! answers again, with one "Reconnecting…" bar meanwhile, and offers a reload after an update.
//! On the shared driver: the server is down until the test says it is up (not "for the first N
//! loads"), so a new start-up load does not change what these tests see.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

/// A Drive with one file, its build.json saying `commit` (it answers even while the rest is down,
/// as the static files do).
fn server(commit: &Rc<RefCell<String>>) -> Rc<FakeServer> {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [{"id": "f1", "name": "Budget.xlsx", "folder": "", "size": 10, "modified": 1, "version": "1-1"}], "folders": []}),
    );
    let c = commit.clone();
    s.on_fn(Method::Get, "build.json", move |_| Reply::Json(200, json!({"commit": *c.borrow()})));
    s.up_while_down("build.json");
    s
}

fn failed_lists(s: &FakeServer) -> usize {
    s.sent(Method::Get, "api/files").iter().filter(|r| r.failed).count()
}

#[test]
fn a_list_that_failed_while_the_server_was_down_comes_by_itself() {
    let s = server(&Rc::new(RefCell::new("aaa".into())));
    s.set_down();
    let mut d = Driver::new(&s);
    for _ in 0..3 {
        d.idle("first loads while down");
    }
    assert!(s.failed() >= 1, "the server was down");
    assert!(d.home().files.is_empty(), "no list yet");
    assert_eq!(d.count_text(starbase_design::reconnect::RECONNECTING), 1, "one Reconnecting… bar, however many loads failed");
    assert!(d.home().error.is_none(), "no red error for a load that is being retried: {:?}", d.home().error);
    // 1, 2, 4 s… while still down, then the server answers again.
    for t in [1.0, 3.0, 7.0] {
        d.at_time(t);
    }
    let failed = failed_lists(&s);
    assert!(failed >= 2, "the list was asked again while down ({failed} failed)");
    s.set_up();
    for t in [15.0, 30.0, 45.0] {
        d.at_time(t);
    }
    assert!(d.home().files.iter().any(|f| f.name == "Budget.xlsx"), "the list came once the server answered");
    assert_eq!(d.count_text(starbase_design::reconnect::RECONNECTING), 0, "the bar is gone");
    assert!(d.home().error.is_none(), "{:?}", d.home().error);
    assert!(s.writes().is_empty(), "loads only: nothing was written");
}

#[test]
fn retries_wait_1_2_4_seconds_one_probe_at_a_time() {
    let s = server(&Rc::new(RefCell::new("aaa".into())));
    s.set_down();
    let mut d = Driver::new(&s);
    for _ in 0..3 {
        d.idle("first loads while down");
    }
    let first = s.failed();
    for _ in 0..5 {
        d.idle("before 1 s");
    }
    assert_eq!(s.failed(), first, "nothing asked again before 1 s");
    d.at_time(1.0);
    assert_eq!(s.failed(), first + 1, "one probe after 1 s");
    d.at_time(2.5);
    assert_eq!(s.failed(), first + 1, "then it waits 2 s");
    d.at_time(3.0);
    assert_eq!(s.failed(), first + 2);
}

#[test]
fn a_newer_build_on_the_server_offers_a_reload() {
    let commit = Rc::new(RefCell::new(String::from("aaa")));
    let s = server(&commit);
    let mut d = Driver::new(&s);
    for _ in 0..3 {
        d.idle("first list");
    }
    assert_eq!(d.count_text(starbase_design::reconnect::UPDATED), 0, "same build: no offer");
    *commit.borrow_mut() = "bbb".into();
    d.at_time(starbase_design::reconnect::VERSION_EVERY + 1.0);
    assert_eq!(d.count_text(starbase_design::reconnect::UPDATED), 1, "the server was updated");
    d.h.get_by_label(starbase_design::reconnect::RELOAD);
}

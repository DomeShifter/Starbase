//! Card 518: a page opened while the server is starting or busy.
use std::cell::RefCell;
use std::future::ready;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::*;

const INFO: &str = r#"{"auth":true,"signed_in":true,"user":{"username":"ada"}}"#;

type Answer = Result<(u16, Vec<u8>), String>;

fn said(status: u16, body: &str) -> Answer {
    Ok((status, body.as_bytes().to_vec()))
}

/// Plays the answers in turn. Returns what the page got, how long it waited each time, and its line after each failure.
fn open(answers: Vec<Answer>) -> (Option<Json>, Vec<f64>, Vec<Option<String>>) {
    let (start, left) = (RefCell::new(Start::default()), RefCell::new(answers.into_iter()));
    let (waits, lines) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
    let ask = || {
        let next = left.borrow_mut().next();
        async {
            match next {
                Some(a) => a,
                None => std::future::pending().await,
            }
        }
    };
    let pause = |secs| {
        waits.borrow_mut().push(secs);
        ready(())
    };
    let got = {
        let page = pin!(until_answered(&start, ask, pause, || lines.borrow_mut().push(start.borrow().line())));
        match page.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(v) => Some(v),
            Poll::Pending => None,
        }
    };
    if got.is_some() {
        assert_eq!(start.borrow().line(), None, "nothing is left on the page");
    }
    (got, waits.into_inner(), lines.into_inner())
}

#[test]
fn start_asks_again_until_the_server_answers() {
    let (got, waits, lines) = open(vec![Err("no network".into()), said(503, "<html>busy</html>"), said(502, ""), said(504, ""), said(200, INFO)]);
    assert_eq!(got.expect("the page starts by itself")["user"]["username"], "ada");
    assert_eq!(waits, [1.0, 2.0, 4.0, 8.0], "each wait longer than the last");
    assert_eq!(lines[0], None, "one failure says nothing");
    for l in &lines[1..] {
        assert_eq!(l.as_deref(), Some("The server can't be reached right now. Trying again."));
    }
}

#[test]
fn only_the_servers_own_answer_starts_the_page() {
    // A network's sign-in page, another program's JSON, an answer cut short.
    for body in ["<html>Sign in to the Wi-Fi</html>", r#"{"ok":true}"#, "", &INFO[..20]] {
        let (got, waits, _) = open(vec![said(200, body)]);
        assert!(got.is_none() && waits == [1.0], "{body:?} is asked again");
    }
}

#[test]
fn the_line_has_the_servers_own_words() {
    let words = r#"{"error":"Starbase is starting"}"#;
    let (_, _, lines) = open(vec![said(503, words), said(503, words)]);
    assert_eq!(lines[1].as_deref(), Some("Starbase is starting. Trying again."));
    let start = Start { failures: 2, why: "Starbase is starting.".into() };
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 700.0)).build_ui(move |ui| start.ui(ui));
    h.run();
    h.get_by_label("Starbase is starting. Trying again.");
}

/// Asked again like the others, but nobody is told that the server is busy.
#[test]
fn the_line_is_true_when_something_else_answers() {
    for (status, body) in [(403, "<html>Forbidden</html>"), (404, "404 page not found"), (200, "<html>Sign in to the Wi-Fi</html>")] {
        let (_, waits, lines) = open(vec![said(status, body), said(status, body)]);
        assert_eq!(waits, [1.0, 2.0], "{status}");
        let line = lines[1].as_deref().unwrap_or_default();
        assert!(line.starts_with("Something other than Starbase answers") && line.ends_with("network. Trying again."), "{status}: {line}");
    }
    let refused = r#"{"error":"This address is not allowed"}"#;
    let (_, _, lines) = open(vec![said(403, refused), said(403, refused)]);
    assert_eq!(lines[1].as_deref(), Some("This address is not allowed. Trying again."));
}

//! Card 348 H3a: big moves are still asked for once and followed from their place in `BigMoves`.

use serde_json::json;

use super::bigmove::{BigAsk, BigStart};
use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

/// The server's list with one move still running.
fn running() -> serde_json::Value {
    json!([{"job": "b1", "kind": "move", "name": "Big", "to": "ada/Games", "state": "copying", "bytes": 10, "done": 1, "message": ""}])
}

#[test]
fn bigmove_left_running_is_asked_for_once_and_listed_once() {
    let s = FakeServer::new();
    s.on_fn(Method::Get, "api/transfers", |_| Reply::Hold);
    s.on_fn(Method::Get, "api/transfers/b1", |_| Reply::Hold);
    let mut d = Driver::drive(&s);
    assert_eq!(s.sent(Method::Get, "api/transfers").len(), 1, "asked once, though no answer came yet");
    assert_eq!(s.answer_held("api/transfers", |_| Reply::Json(200, running())), 1);
    d.frames(3);
    let jobs = &d.home().big.jobs;
    assert_eq!((jobs.len(), jobs[0].id.as_str(), jobs[0].reloaded), (1, "b1", true), "followed after the page load");
    // The same answer again does not add a second line for the same move.
    let ctx = d.h.ctx.clone();
    d.home_mut().big_reply(&ctx, BigAsk::Mine, Ok(running()));
    assert_eq!(d.home().big.jobs.len(), 1);
    d.frames(3);
    assert_eq!(s.sent(Method::Get, "api/transfers").len(), 1, "never asked again");
}

#[test]
fn bigmove_refused_first_ask_is_not_repeated() {
    let s = FakeServer::new();
    s.on_fn(Method::Get, "api/transfers", |_| Reply::Json(403, json!({"error": "no"})));
    let mut d = Driver::drive(&s);
    d.frames(6);
    assert_eq!(s.sent(Method::Get, "api/transfers").len(), 1);
    assert!(d.home().big.jobs.is_empty());
}

#[test]
fn bigmove_failure_note_stays_until_the_next_move_starts() {
    let s = FakeServer::new();
    let mut d = Driver::drive(&s);
    let ctx = d.h.ctx.clone();
    let start = BigStart { name: "Big".into(), to: "Games".into(), ..Default::default() };
    d.home_mut().big_started(&ctx, start.clone(), &json!({"job": "b1"}));
    // A late answer about another move changes nothing.
    d.home_mut().big_reply(&ctx, BigAsk::Status, Ok(json!({"job": "old", "state": "failed", "message": "x"})));
    assert_eq!(d.home().big.jobs[0].phase, "waiting");
    d.home_mut().big_reply(&ctx, BigAsk::Status, Ok(json!({"job": "b1", "state": "failed", "message": "Big keeps changing."})));
    d.frames(2);
    assert!(d.home().big.jobs.is_empty(), "the failed move leaves the bar");
    assert_eq!(d.home().big.message.as_ref().map(|m| m.1.name.as_str()), Some("Big"), "its note is up");
    d.home_mut().big_started(&ctx, start, &json!({"job": "b2"}));
    assert!(d.home().big.message.is_none(), "a new move takes the old note away");
}

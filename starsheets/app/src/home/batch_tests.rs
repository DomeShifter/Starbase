//! Card 348 H3b: a many-file job is still asked for once and followed from its place in `Batches`.

use serde_json::json;

use super::batch::{BatchAsk, Job};
use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

/// The server's list with one job still running.
fn running() -> serde_json::Value {
    json!([{"job": "j1", "op": "bin", "state": "running", "total": 30, "done": 4}])
}

#[test]
fn batch_job_left_running_is_asked_for_once_and_followed() {
    let s = FakeServer::new();
    s.on_fn(Method::Get, "api/files/batch", |_| Reply::Hold);
    s.on_fn(Method::Get, "api/files/batch/j1", |_| Reply::Hold);
    let mut d = Driver::drive(&s);
    assert_eq!(s.sent(Method::Get, "api/files/batch").len(), 1, "asked once, though no answer came yet");
    assert_eq!(s.answer_held("api/files/batch", |_| Reply::Json(200, running())), 1);
    d.frames(3);
    let job = d.home().batch.job.as_ref().expect("the running job is on the bar");
    assert_eq!((job.id.as_str(), job.reloaded, job.total, job.done), ("j1", true, 30, 4));
    d.frames(3);
    assert_eq!(s.sent(Method::Get, "api/files/batch").len(), 1, "never asked again");
}

#[test]
fn batch_refused_first_ask_is_not_repeated() {
    let s = FakeServer::new();
    s.on_fn(Method::Get, "api/files/batch", |_| Reply::Json(403, json!({"error": "no"})));
    let mut d = Driver::drive(&s);
    d.frames(6);
    assert_eq!(s.sent(Method::Get, "api/files/batch").len(), 1);
    assert!(d.home().batch.job.is_none());
}

#[test]
fn batch_late_answers_leave_the_job_on_the_bar_alone() {
    let s = FakeServer::new();
    let mut d = Driver::drive(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().batch.job = Some(Job { id: "j2".into(), op: "bin".into(), state: "running".into(), total: 20, ..Default::default() });
    d.home_mut().batch_reply(&ctx, BatchAsk::Status, Ok(json!({"job": "old", "state": "done", "total": 1, "done": 1})));
    d.home_mut().batch_reply(&ctx, BatchAsk::Mine, Ok(running()));
    let job = d.home().batch.job.as_ref().expect("still there");
    assert_eq!((job.id.as_str(), job.state.as_str(), job.total), ("j2", "running", 20));
    // The start was refused: the bar goes and the reason shows.
    d.home_mut().batch_reply(&ctx, BatchAsk::Started, Err("No room.".into()));
    assert!(d.home().batch.job.is_none());
    assert_eq!(d.home().error.as_deref(), Some("No room."));
}

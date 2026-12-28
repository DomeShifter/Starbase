//! Card 701: the files that did not arrive (missing.rs).

use egui_kittest::kittest::Queryable;

use super::*;

fn reply(code: u16, v: Json) -> Answer {
    Ok((code, v.to_string().into_bytes()))
}

fn harness(b: UploadBatch) -> egui_kittest::Harness<'static, UploadBatch> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 800.0))
        .with_accessibility_check(false)
        .build_ui_state(|ui, b: &mut UploadBatch| b.show(ui), b);
    super::super::driver::real_fonts(&h.ctx);
    h.run();
    h
}

/// A file of 10 bytes that goes in pieces of 4, its first piece sent (upload u1).
fn half_sent() -> (UploadBatch, usize) {
    let mut b = UploadBatch { listed: true, chunk: 4, ..Default::default() };
    b.add("ada/Films", "film.mkv".into(), (0..10).collect(), 111, false);
    let id = b.next_to_send(0.0)[0].id;
    b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 0, "size": 10})), 0.0);
    b.next_to_send(0.0);
    b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 4, "size": 10})), 0.0);
    (b, id)
}

fn deletes(b: &mut UploadBatch, now: f64) -> Vec<String> {
    b.next_to_send(now).into_iter().filter(|s| s.method == Method::Delete).map(|s| s.url).collect()
}

/// Its part on the server goes too, or the file would be back after a reload.
#[test]
fn clear_takes_a_failed_big_file_and_its_part_on_the_server() {
    let (mut b, id) = half_sent();
    b.next_to_send(1.0);
    b.answer(id, reply(507, serde_json::json!({"error": "not enough space on the server"})), 1.0);
    assert_eq!((b.failed(), b.holds_files()), (1, true));
    b.clear();
    assert_eq!((b.total(), b.holds_files()), (0, false));
    assert_eq!(deletes(&mut b, 2.0), ["api/files/uploads/u1"]);
}

/// "Tries again by itself" is true, also when that try is refused as well; the reason stays readable.
#[test]
fn a_parked_file_says_why_and_does_try_again() {
    let (mut b, id) = half_sent();
    let busy = || reply(429, serde_json::json!({"error": "too many unfinished uploads"}));
    let mut now = 1.0;
    for round in 0..2 {
        for _ in 0..TRIES {
            now += 10.0;
            assert_eq!(b.next_to_send(now).len(), 1, "round {round}: it is sent again");
            b.answer(id, busy(), now);
        }
        assert_eq!((b.resumable(), b.done()), (1, 0));
        let h = harness(std::mem::take(&mut b));
        h.get_by_label("Films/film.mkv");
        h.get_by_label("4 B of 10 B sent, tries again by itself (too many unfinished uploads)");
        assert!(h.query_by_label_contains("Uploaded 1").is_none());
        b = h_state(h);
        now += PARKED_RETRY;
    }
}

fn h_state(mut h: egui_kittest::Harness<'static, UploadBatch>) -> UploadBatch {
    std::mem::take(h.state_mut())
}

#[test]
fn cancel_names_every_file_it_drops() {
    let mut b = UploadBatch { listed: true, ..Default::default() };
    for i in 0..4 {
        b.add("ada/Trip", format!("p{i}.jpg"), vec![i; 10], 0, false);
    }
    let sending: Vec<usize> = b.next_to_send(0.0).iter().map(|s| s.id).collect();
    b.cancel();
    let h = harness(b);
    h.get_by_label("Left out (you cancelled before it was sent): Trip/p2.jpg, Trip/p3.jpg");
    // The two under way still end as they end: one is refused.
    let mut b = h_state(h);
    b.answer(sending[0], reply(201, serde_json::json!({"id": "f1"})), 1.0);
    b.answer(sending[1], reply(403, serde_json::json!({"error": "You can only view that."})), 2.0);
    let h = harness(b);
    h.get_by_label_contains("Uploaded 1 of 4");
    h.get_by_label("Trip/p1.jpg");
}

#[test]
fn cancel_beside_resume_names_the_files_too() {
    let (mut b, _) = half_sent();
    b.park_unfinished();
    b.cancel_waiting_to_resume();
    assert_eq!(b.refused.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["film.mkv"]);
    let h = harness(b);
    h.get_by_label("Left out (you cancelled before it was sent): Films/film.mkv");
}

/// Its request went out and the answer was lost: "before it was sent" would be untrue.
#[test]
fn a_cancel_says_when_the_file_may_be_there() {
    let lost = || Err("no connection".to_string());
    let list = || reply(200, serde_json::json!({"uploads": []}));
    // A small file, and one of which was never asked anything.
    let mut b = UploadBatch { listed: true, ..Default::default() };
    for n in ["a.jpg", "b.jpg", "c.jpg"] {
        b.add("ada/Trip", n.into(), vec![1; 10], 0, false);
    }
    let s = b.next_to_send(0.0);
    b.answer(s[0].id, lost(), 0.0);
    b.answer(s[1].id, reply(401, serde_json::json!({"error": "sign in"})), 0.0);
    b.cancel();
    let h = harness(b);
    h.get_by_label("Left out (you cancelled; it may be there already): Trip/a.jpg");
    h.get_by_label("Left out (you cancelled before it was sent): Trip/b.jpg, Trip/c.jpg");
    // The last piece can have finished a big file, an earlier one can't.
    for (sent, there) in [(4, false), (8, true)] {
        let (mut b, id) = half_sent();
        b.next_to_send(0.0);
        if sent == 8 {
            b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10})), 0.0);
            b.next_to_send(0.0);
        }
        b.answer(id, lost(), 0.0);
        b.next_to_send(1.0);
        b.answer(LIST, list(), 1.0);
        if there {
            // Asked again, the server still has it as unfinished: then it is not there.
            let mut c = half_sent().0;
            c.next_to_send(0.0);
            c.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10})), 0.0);
            c.next_to_send(0.0);
            c.answer(id, lost(), 0.0);
            c.next_to_send(1.0);
            c.answer(LIST, list(), 1.0);
            assert!(c.next_to_send(5.0)[0].url.starts_with("api/files/uploads?"));
            c.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10})), 5.0);
            c.cancel();
            assert_eq!(c.refused[0].why, "you cancelled before it was sent");
        }
        b.cancel();
        let want = if there { "you cancelled; it may be there already" } else { "you cancelled before it was sent" };
        assert_eq!(b.refused[0].why, want, "{sent} of 10 sent");
    }
}

/// Past the lines with a button of their own the names go on, by reason.
#[test]
fn a_very_long_list_still_names_every_file() {
    let mut b = UploadBatch { listed: true, ..Default::default() };
    for i in 0..260 {
        b.add("ada/Trip", format!("p{i:03}.jpg"), vec![1], 0, false);
    }
    while let Some(s) = b.next_to_send(0.0).first() {
        b.answer(s.id, reply(403, serde_json::json!({"error": "You can only view that."})), 0.0);
        for u in &mut b.items {
            if u.status == Status::Sending {
                u.status = Status::Waiting;
            }
        }
    }
    assert_eq!(b.failed(), 260);
    let h = harness(b);
    for i in 0..260 {
        assert!(h.query_all_by_label_contains(&format!("Trip/p{i:03}.jpg")).next().is_some(), "p{i:03}.jpg is named");
    }
}

/// Ten answers lost: the file failed, and can be there all the same. One the server refused is not.
#[test]
fn a_failed_file_says_when_it_may_be_there() {
    let mut b = UploadBatch { listed: true, ..Default::default() };
    b.add("ada/Trip", "a.jpg".into(), vec![1; 10], 0, false);
    b.add("ada/Trip", "b.jpg".into(), vec![2; 10], 0, false);
    for t in 0..400 {
        for s in b.next_to_send(f64::from(t)) {
            let a = if s.id == LIST {
                reply(200, serde_json::json!({"uploads": []}))
            } else if s.url.contains("a.jpg") {
                Err("no connection".to_string())
            } else {
                reply(403, serde_json::json!({"error": "You can only view that."}))
            };
            b.answer(s.id, a, f64::from(t));
        }
    }
    assert_eq!(b.failed(), 2);
    let h = harness(b);
    h.get_by_label("failed (no connection; it may be there already)");
    h.get_by_label("failed (You can only view that.)");
}

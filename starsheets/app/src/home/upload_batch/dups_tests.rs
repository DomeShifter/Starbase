//! Card 193 slice 5: files the person already has are skipped, and shown. Proof that "skip" only
//! ever means "the same bytes are already one of MY pictures" (the server's answer to
//! `POST api/photos/have`, which looks only in the caller's own space), that nothing is skipped
//! without the card, and that an error or an odd answer uploads everything.

use super::dups::sha256_hex;
use super::*;
use egui_kittest::kittest::Queryable;
use serde_json::json;

fn batch() -> UploadBatch {
    UploadBatch { listed: true, check: true, ..Default::default() }
}

fn ok_json(v: serde_json::Value) -> Answer {
    Ok((200, v.to_string().into_bytes()))
}

/// The server's answer: these (hash, size, name, folder) are already mine.
fn have(list: &[(&[u8], &str, &str)]) -> Answer {
    ok_json(
        json!({"have": list.iter().map(|(b, n, f)| json!({"sha256": sha256_hex(b), "size": b.len(), "name": n, "folder": f})).collect::<Vec<_>>()}),
    )
}

fn asked(s: &Send) -> Vec<(String, u64)> {
    assert_eq!((s.url.as_str(), matches!(s.method, Method::Post)), ("api/photos/have", true));
    let v: serde_json::Value = serde_json::from_slice(s.body.as_deref().unwrap()).unwrap();
    v.as_array().unwrap().iter().map(|e| (e["sha256"].as_str().unwrap().to_string(), e["size"].as_u64().unwrap())).collect()
}

fn uploads(b: &mut UploadBatch, now: f64) -> Vec<String> {
    b.next_to_send(now).into_iter().filter(|s| s.url.starts_with("api/files")).map(|s| s.url).collect()
}

/// A batch of (name, bytes) in one folder, past the hashing, with its one question out.
fn asked_batch(files: &[(&str, &[u8])]) -> (UploadBatch, usize) {
    let mut b = batch();
    for (n, bytes) in files {
        b.add("ann/Trip", n.to_string(), bytes.to_vec(), 0, true);
    }
    let sends = b.next_to_send(0.0);
    assert_eq!(sends.len(), 1, "only the question goes out first: {:?}", sends.iter().map(|s| s.url.clone()).collect::<Vec<_>>());
    (b, sends[0].id)
}

fn status_of(b: &UploadBatch, name: &str) -> Status {
    b.items.iter().find(|u| u.name == name).unwrap().status.clone()
}

#[test]
fn the_fingerprint_is_sha256_of_the_bytes() {
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
}

#[test]
fn nothing_is_sent_until_the_library_has_answered() {
    let mut b = batch();
    b.add("ann/Trip", "a.jpg".into(), b"abc".to_vec(), 0, true);
    b.add("ann/Trip", "b.jpg".into(), b"hello".to_vec(), 0, true);
    assert_eq!(b.items[0].status, Status::Checking);
    let sends = b.next_to_send(0.0);
    assert_eq!(sends.len(), 1);
    let q = asked(&sends[0]);
    assert_eq!(q, vec![(sha256_hex(b"abc"), 3), (sha256_hex(b"hello"), 5)]);
    assert!(b.busy(), "checking counts as busy: the bar does not say 'uploaded'");
    assert!(uploads(&mut b, 0.0).is_empty(), "no file leaves before the answer");
    // None are mine: everything goes, at the usual two at a time.
    b.answer(sends[0].id, have(&[]), 0.0);
    assert_eq!(uploads(&mut b, 0.0).len(), 2);
}

#[test]
fn only_the_same_content_in_my_own_library_is_a_duplicate() {
    let (mut b, q) = asked_batch(&[("same.jpg", b"abc"), ("renamed-copy.jpg", b"hello"), ("same-name-new-bytes.jpg", b"brand new")]);
    // The server names its own file "hello.jpg"; the file picked here has another name: still the
    // same bytes. A wrong-size entry, and a hash that was never asked, change nothing.
    let body = have(&[(b"hello", "hello.jpg", "Pets")]).unwrap().1;
    let mut v = serde_json::from_slice::<serde_json::Value>(&body).unwrap();
    v["have"].as_array_mut().unwrap().push(json!({"sha256": sha256_hex(b"abc"), "size": 4, "name": "x.jpg", "folder": ""}));
    v["have"].as_array_mut().unwrap().push(json!({"sha256": sha256_hex(b"not asked"), "size": 9, "name": "y.jpg", "folder": ""}));
    b.answer(q, ok_json(v), 0.0);
    assert_eq!(status_of(&b, "renamed-copy.jpg"), Status::Duplicate);
    assert_eq!(status_of(&b, "same.jpg"), Status::Waiting, "right hash, wrong size is not the same file");
    assert_eq!(status_of(&b, "same-name-new-bytes.jpg"), Status::Waiting);
    assert_eq!(b.items[1].have_at, Some(("hello.jpg".to_string(), "Pets".to_string())));
    let sent = uploads(&mut b, 0.0);
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|u| !u.contains("renamed-copy")), "a duplicate waits for the person: {sent:?}");
}

#[test]
fn an_error_or_an_odd_answer_uploads_everything() {
    for a in [Ok((500, b"{}".to_vec())), ok_json(json!({"have": "x"})), Ok((404, vec![]))] {
        let (mut b, q) = asked_batch(&[("a.jpg", b"abc"), ("b.jpg", b"hello")]);
        b.answer(q, a, 0.0);
        assert_eq!(b.items.iter().filter(|u| u.status == Status::Waiting).count(), 2);
        assert_eq!(b.items.iter().filter(|u| u.status == Status::Duplicate).count(), 0);
    }
}

/// A Wi-Fi sign-in page says nothing about copies: the question is asked again (else both copies would be sent).
#[test]
fn an_answer_that_is_not_the_servers_is_asked_again() {
    let (mut b, q) = asked_batch(&[("a.jpg", b"abc")]);
    b.answer(q, Ok((200, b"<html>Welcome to our hotel</html>".to_vec())), 0.0);
    assert_eq!((status_of(&b, "a.jpg"), b.paused()), (Status::Checking, true));
}

fn harness(b: UploadBatch) -> egui_kittest::Harness<'static, UploadBatch> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(700.0, 600.0))
        .with_accessibility_check(false)
        .build_ui_state(|ui, b: &mut UploadBatch| b.show(ui), b);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    theme::install(&h.ctx);
    h
}

fn two_known() -> UploadBatch {
    let (mut b, q) = asked_batch(&[("a.jpg", b"abc"), ("b.jpg", b"hello"), ("c.jpg", b"fresh")]);
    b.answer(q, have(&[(b"abc", "a-old.jpg", "Holidays/2024"), (b"hello", "b.jpg", "")]), 0.0);
    b
}

#[test]
fn the_card_names_them_and_skip_them_skips_only_those() {
    let mut h = harness(two_known());
    h.run();
    h.get_by_label("2 of these are already in your library");
    h.get_by_label_contains("a.jpg");
    h.get_by_label_contains("Holidays/2024");
    h.get_by_label("Upload anyway");
    // Nothing happens by itself.
    assert!(uploads(h.state_mut(), 0.0).len() == 1 && status_of(h.state(), "a.jpg") == Status::Duplicate);
    h.get_by_label("Skip them").click();
    h.run();
    assert_eq!((status_of(h.state(), "a.jpg"), status_of(h.state(), "b.jpg")), (Status::Skipped, Status::Skipped));
    assert_eq!(h.state().skipped(), 2);
    // Shown, not silent: the bar says so and the skipped files stay listed with where they are.
    h.get_by_label_contains("2 already here");
    h.get_by_label_contains("Skipped, already in your library");
    h.get_by_label_contains("a.jpg");
    assert!(h.query_by_label("Skip them").is_none(), "the question is answered");
    assert!(uploads(h.state_mut(), 1.0).iter().all(|u| !u.contains("a.jpg") && !u.contains("b.jpg")));
}

#[test]
fn upload_anyway_sends_them_all_and_never_overrides_the_server() {
    let mut h = harness(two_known());
    h.run();
    h.get_by_label("Upload anyway").click();
    h.run();
    assert_eq!(h.state().skipped(), 0);
    let mut b = std::mem::take(h.state_mut());
    let s = b.next_to_send(0.0);
    assert_eq!(s.len(), 2);
    // "Anyway" means the server's same-folder skip is off too (it saves under a free name,
    // never over the old file: the server's claim_name numbering).
    assert!(s.iter().all(|s| !s.url.contains("skip_dup")), "{:?}", s.iter().map(|s| &s.url).collect::<Vec<_>>());
}

#[test]
fn escape_or_walking_away_never_skips_or_uploads_a_duplicate() {
    let mut h = harness(two_known());
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(status_of(h.state(), "a.jpg"), Status::Duplicate);
    h.get_by_label("Skip them");
    // Clear keeps the unanswered ones; only Cancel stops them (an explicit act, nothing deleted).
    assert_eq!(h.state().resumable(), 0);
    h.state_mut().clear();
    assert_eq!(h.state().items.iter().filter(|u| u.status == Status::Duplicate).count(), 2);
    h.state_mut().cancel();
    assert!(h.state().items.iter().all(|u| u.status != Status::Duplicate));
}

#[test]
fn the_same_file_picked_twice_goes_once_and_comes_back_if_that_one_fails() {
    let mut b = batch();
    b.add("ann/Trip", "one.jpg".into(), b"abc".to_vec(), 0, true);
    b.add("ann/Trip", "one-copy.jpg".into(), b"abc".to_vec(), 0, true);
    let s = b.next_to_send(0.0);
    assert_eq!(asked(&s[0]).len(), 1, "one question for one file");
    assert_eq!(status_of(&b, "one-copy.jpg"), Status::Skipped);
    b.answer(s[0].id, have(&[]), 0.0);
    let up = b.next_to_send(0.0);
    assert_eq!(up.len(), 1);
    assert!(up[0].url.contains("name=one.jpg"));
    // That one fails for good: the copy is not lost, it goes now.
    for round in 0..3 {
        let t = 100.0 * round as f64;
        let s = if round == 0 { up.iter().map(|s| s.id).collect::<Vec<_>>() } else { b.next_to_send(t).iter().map(|s| s.id).collect() };
        b.answer(s[0], Ok((500, vec![])), t);
    }
    assert_eq!(b.failed(), 1);
    let again = b.next_to_send(1000.0);
    assert!(again.iter().any(|s| s.url.contains("name=one-copy.jpg")), "{:?}", again.iter().map(|s| &s.url).collect::<Vec<_>>());
}

#[test]
fn the_question_is_asked_in_lots_of_a_thousand() {
    let mut b = batch();
    for i in 0..2_500u32 {
        b.add("ann/Trip", format!("p{i}.jpg"), i.to_le_bytes().to_vec(), 0, true);
    }
    let asks: Vec<_> = b.next_to_send(0.0).into_iter().filter(|s| s.url == "api/photos/have").collect();
    assert_eq!(asks.iter().map(|s| asked(s).len()).collect::<Vec<_>>(), vec![1000, 1000, 500]);
}

#[test]
fn hashing_is_spread_over_frames() {
    let mut b = batch();
    for i in 0..3u8 {
        b.add("ann/Trip", format!("p{i}.bin"), vec![i; 100], 0, true);
    }
    b.hash_some(150);
    let hashed = b.items.iter().filter(|u| u.hash.is_some()).count();
    assert!((1..3).contains(&hashed), "a small budget stops part way: {hashed}");
    assert!(b.checking_pending());
    b.hash_some(10_000);
    assert!(b.items.iter().all(|u| u.hash.is_some()));
}

#[test]
fn a_file_waiting_to_resume_is_not_asked_about() {
    let mut b = UploadBatch { listed: true, chunk: 4, check: true, ..Default::default() };
    b.add("ann/Up", "big.bin".into(), (0..10u8).collect(), 5, false);
    let s = b.next_to_send(0.0);
    let q = s.iter().find(|s| s.url == "api/photos/have").unwrap().id;
    b.answer(q, have(&[]), 0.0);
    b.park_unfinished();
    (b.items[0].bytes, b.items[0].earlier) = (None, true);
    b.add("ann/Up", "big.bin".into(), (0..10u8).collect(), 5, false);
    assert_eq!(b.items.len(), 1);
    assert_eq!(b.items[0].status, Status::Waiting, "the same file picked again carries on, unchecked");
}

#[test]
fn an_answer_for_a_cancelled_file_changes_nothing() {
    let (mut b, q) = asked_batch(&[("a.jpg", b"abc")]);
    b.cancel();
    b.answer(q, have(&[(b"abc", "x.jpg", "")]), 0.0);
    assert_eq!(b.total(), 0);
}

//! Card 701: a break in the connection, an ended sign-in, a refusal, and what the page may say then.

use super::*;
use serde_json::json;

fn reply(code: u16, v: Json) -> Answer {
    Ok((code, v.to_string().into_bytes()))
}
fn saved() -> Answer {
    reply(201, json!({"id": "f1"}))
}
fn lost() -> Answer {
    Err("no connection".into())
}
fn none_waiting() -> Answer {
    reply(200, json!({"uploads": []}))
}

/// `n` files of one piece and, with `big`, one of three pieces.
fn batch(n: usize, big: bool) -> UploadBatch {
    let mut b = UploadBatch { listed: true, chunk: 4, tab: "t1".into(), ..Default::default() };
    for i in 0..n {
        b.add("ann/Trip", format!("p{i}.txt"), vec![i as u8; 3], 7, false);
    }
    if big {
        b.add("ann/Trip", "big.bin".into(), (0..10).collect(), 7, false);
    }
    b
}

fn urls(s: &[Send]) -> Vec<&str> {
    s.iter().map(|s| s.url.as_str()).collect()
}

fn query<'a>(url: &'a str, key: &str) -> &'a str {
    url.split(['?', '&']).find_map(|p| p.strip_prefix(key)?.strip_prefix('=')).unwrap_or("")
}

fn status(b: &UploadBatch, name: &str) -> Status {
    b.items.iter().find(|u| u.name == name).unwrap_or_else(|| panic!("no {name}")).status.clone()
}

#[test]
fn a_break_pauses_all_and_no_file_fails() {
    let mut b = batch(5, false);
    let first = b.next_to_send(0.0);
    let tokens: Vec<String> = first.iter().map(|s| query(&s.url, "once").to_string()).collect();
    b.answer(first[0].id, lost(), 1.0);
    b.answer(first[1].id, reply(502, json!({})), 1.0);
    // Down for an hour: only the list is asked for, one at a time.
    let mut t = 1.0;
    for _ in 0..240 {
        let s = b.next_to_send(t);
        assert_eq!(urls(&s), ["api/files/uploads?tab=t1"], "at {t}");
        assert!(b.next_to_send(t + 0.1).is_empty(), "one question at a time");
        b.answer(LIST, lost(), t + 0.2);
        assert!(b.next_to_send(t + 1.0).is_empty(), "not all the time");
        t += 15.5;
    }
    assert_eq!((b.failed(), b.held(), b.busy()), (0, 5, true));
    assert_eq!(b.next_to_send(t).len(), 1);
    b.answer(LIST, none_waiting(), t);
    let mut names = Vec::new();
    let mut again = Vec::new();
    for _ in 0..5 {
        t += 5.0;
        for s in b.next_to_send(t) {
            names.push(query(&s.url, "name").to_string());
            again.push(query(&s.url, "once").to_string());
            b.answer(s.id, saved(), t);
        }
    }
    names.sort();
    assert_eq!(names, ["p0.txt", "p1.txt", "p2.txt", "p3.txt", "p4.txt"]);
    assert_eq!(b.done(), 5);
    assert!(tokens.iter().all(|x| !x.is_empty() && again.contains(x)), "sent again under the same token: {tokens:?} {again:?}");
    again.sort();
    again.dedup();
    assert_eq!(again.len(), 5, "a token of its own each");
}

/// One file whose request never gets an answer (a proxy that cuts it) holds up nobody, and ends by name.
#[test]
fn a_file_that_always_breaks_does_not_stop_the_others() {
    let mut b = batch(30, false);
    let mut t = 0.0;
    for _ in 0..200 {
        t += 1.0;
        for s in b.next_to_send(t) {
            let a = if s.id == LIST {
                none_waiting()
            } else if s.url.contains("name=p0.txt") {
                lost()
            } else {
                saved()
            };
            b.answer(s.id, a, t);
        }
    }
    assert_eq!((b.done(), b.failed(), b.busy()), (29, 1, false));
    assert_eq!(status(&b, "p0.txt"), Status::Failed("no connection".into()));
}

/// The answer to the last piece is lost: the file is there, and is not sent a second time.
#[test]
fn a_big_file_whose_last_answer_was_lost_is_saved_once() {
    let mut b = batch(0, true);
    let s = b.next_to_send(0.0);
    let token = query(&s[0].url, "once").to_string();
    assert!(!token.is_empty(), "{}", s[0].url);
    b.answer(s[0].id, reply(200, json!({"upload": "u1", "offset": 8, "size": 10})), 0.0);
    let s = b.next_to_send(0.0);
    b.answer(s[0].id, lost(), 1.0);
    b.next_to_send(1.0);
    b.answer(LIST, none_waiting(), 1.0);
    let s = b.next_to_send(20.0);
    assert_eq!(query(&s[0].url, "once"), token);
    b.answer(s[0].id, reply(201, json!({"id": "f1"})), 20.0);
    assert_eq!((b.done(), b.busy()), (1, false));
}

#[test]
fn saved_needs_the_files_id() {
    let mut b = batch(1, false);
    for r in 0..3 {
        let t = 100.0 * f64::from(r);
        let s = b.next_to_send(t);
        b.answer(s[0].id, Ok((200, b"<html>Welcome to our hotel</html>".to_vec())), t);
        assert_eq!(b.done(), 0);
    }
    assert_eq!(status(&b, "p0.txt"), Status::Failed("the server's answer was not understood".into()));
}

#[test]
fn a_refusal_ends_in_the_servers_words() {
    // A big file was "waiting to resume" for ever.
    let mut b = batch(1, true);
    let mut t = 0.0;
    for _ in 0..20 {
        t += 40.0;
        for s in b.next_to_send(t) {
            let a = if s.id == LIST {
                none_waiting()
            } else if s.url.starts_with("api/files/uploads?") {
                reply(200, json!({"upload": "u1", "offset": 0, "size": 10}))
            } else {
                reply(400, json!({"error": "that name can't be used"}))
            };
            b.answer(s.id, a, t);
        }
    }
    for name in ["p0.txt", "big.bin"] {
        assert_eq!(status(&b, name), Status::Failed("that name can't be used".into()), "{name}");
    }
}

#[test]
fn too_large_is_said_in_the_servers_words_or_names_a_proxy() {
    for (body, words) in [
        (json!({"error": "over the limit here"}).to_string(), "over the limit here"),
        ("<html>413</html>".into(), "too large for the server, or for a proxy in front of it"),
    ] {
        let mut b = batch(1, false);
        let s = b.next_to_send(0.0);
        b.answer(s[0].id, Ok((413, body.into_bytes())), 0.0);
        assert_eq!(status(&b, "p0.txt"), Status::Failed(words.into()));
    }
}

#[test]
fn an_ended_sign_in_waits_and_goes_on_after_it() {
    for a in [reply(401, json!({"error": "sign in"})), reply(422, json!({"error": "You're signed in as Ben now.", "other_person": true}))] {
        let mut b = batch(3, false);
        b.signed_in(4);
        let s = b.next_to_send(0.0);
        b.answer(s[0].id, a.clone(), 1.0);
        b.answer(s[1].id, a, 1.0);
        for t in 1..200 {
            assert!(b.next_to_send(f64::from(t)).is_empty(), "nothing is sent signed out");
            b.signed_in(4);
        }
        assert_eq!((b.failed(), b.held()), (0, 3));
        assert!(b.waits_for_sign_in());
        b.signed_in(5);
        assert!(!b.waits_for_sign_in());
        assert_eq!(b.next_to_send(300.0).iter().filter(|s| s.url.starts_with("api/files?")).count(), 2);
    }
}

fn listed(uploads: &[(&str, &str)]) -> Answer {
    let l: Vec<Json> =
        uploads.iter().map(|(up, key)| json!({"upload": up, "key": key, "folder": "ann/Trip", "name": "old.bin", "size": 10, "offset": 4})).collect();
    reply(200, json!({"uploads": l}))
}

/// Just after a reload the old page's part is not in the list yet; two minutes later it is.
#[test]
fn the_list_is_asked_for_once_more() {
    let mut b = UploadBatch { tab: "t1".into(), ..Default::default() };
    assert_eq!(b.next_to_send(0.0).len(), 1);
    b.answer(LIST, listed(&[("gone", "ann/Trip/x.bin:10:7~t0.1")]), 0.0);
    assert_eq!(b.resumable(), 1);
    assert!(b.next_to_send(100.0).is_empty());
    assert_eq!(urls(&b.next_to_send(130.0)), ["api/files/uploads?tab=t1"]);
    b.answer(LIST, listed(&[("u1", "ann/Trip/old.bin:10:7~t0.2")]), 130.0);
    assert_eq!(b.items.iter().map(|u| u.upload.as_deref()).collect::<Vec<_>>(), [Some("u1")], "the finished one is no line any more");
    assert!(b.next_to_send(1000.0).is_empty(), "not again and again");
}

#[test]
fn a_late_list_brings_back_nothing_that_ended_here() {
    let mut b = batch(0, true);
    b.listed = false;
    let s = b.next_to_send(0.0);
    let file = s.iter().find(|s| s.id != LIST).unwrap().id;
    let key = b.items[0].server_key.clone();
    b.answer(file, reply(200, json!({"upload": "u1", "offset": 8, "size": 10})), 0.0);
    let s = b.next_to_send(0.0);
    b.answer(s[0].id, saved(), 0.0);
    b.answer(LIST, listed(&[("u1", &key)]), 1.0);
    assert_eq!((b.resumable(), b.done()), (0, 1));

    // Cancelled before the server had named its part: the part goes, it does not wait to resume.
    let mut b = batch(0, true);
    let s = b.next_to_send(0.0);
    let key = b.items[0].server_key.clone();
    b.answer(s[0].id, lost(), 0.5);
    b.next_to_send(0.5);
    b.cancel();
    b.answer(LIST, listed(&[("u2", &key)]), 1.0);
    assert_eq!(b.resumable(), 0);
    assert_eq!(urls(&b.next_to_send(2.0)), ["api/files/uploads/u2?tab=t1"]);
}

/// Drive and Photos both list the person's uploads. The line in the one must not offer to cancel what
/// the other is sending.
#[test]
fn the_other_screens_upload_is_no_line_here() {
    let mut drive = batch(0, true);
    let s = drive.next_to_send(0.0);
    drive.answer(s[0].id, reply(200, json!({"upload": "u1", "offset": 4, "size": 10})), 0.0);
    let key = drive.items[0].server_key.clone();
    let mut photos = UploadBatch { tab: "t2".into(), ..Default::default() };
    photos.next_to_send(0.0);
    photos.answer(LIST, listed(&[("u1", &key), ("u9", "ann/Trip/old.bin:10:7~t0.9")]), 0.0);
    assert_eq!(photos.resumable(), 2);
    photos.leave_to(&drive);
    assert_eq!(photos.items.iter().map(|u| u.upload.as_deref()).collect::<Vec<_>>(), [Some("u9")]);
    drive.leave_to(&photos);
    assert_eq!(drive.total(), 1);
}

#[test]
fn a_lost_question_about_copies_is_asked_again() {
    let mut b = batch(0, false);
    b.check = true;
    b.add("ann/Trip", "a.jpg".into(), b"abc".to_vec(), 7, true);
    let s = b.next_to_send(0.0);
    assert_eq!(urls(&s), ["api/photos/have"]);
    b.answer(s[0].id, lost(), 0.0);
    b.next_to_send(1.0);
    b.answer(LIST, none_waiting(), 1.0);
    let s = b.next_to_send(2.0);
    assert_eq!(urls(&s), ["api/photos/have"]);
    b.answer(s[0].id, reply(503, json!({"error": "Photos is not set up on this server"})), 2.0);
    assert_eq!(status(&b, "a.jpg"), Status::Waiting, "the server's own no is an answer");
}

/// The app on the computer writes into a folder: what goes wrong there is about the file.
#[test]
fn a_disk_error_is_no_lost_connection() {
    let mut b = UploadBatch { whole_only: true, ..batch(2, false) };
    let s = b.next_to_send(0.0);
    b.answer(s[0].id, Err("the disk is full".into()), 0.0);
    assert!(!b.paused());
}

#[test]
fn the_browser_is_not_asked_to_keep_uploads_going() {
    use crate::store::outlives_page;
    assert!(outlives_page("api/files/f9", 100) && outlives_page("api/photos/person", 100));
    assert!(!outlives_page("api/files/f9", 60_000));
    for url in ["api/files/uploads/u1?offset=0", "api/files?name=a.txt&folder=x&as_is=1&once=f1.t1", "api/photos/have"] {
        assert!(!outlives_page(url, 100), "{url}");
    }
}

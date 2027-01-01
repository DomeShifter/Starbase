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

/// Card 693: others upload for an hour and there is no place for these: refused, cut by a proxy or by the
/// browser, no file ends as failed, and the server isn't asked all the time. Then all are saved.
#[test]
fn a_busy_server_fails_no_file_however_long() {
    let mut b = batch(40, true);
    let (mut t, mut tries) = (0.0, 0);
    while t < 3600.0 {
        t += 1.0;
        for s in b.next_to_send(t) {
            let a = match s.id {
                LIST => reply(200, json!({"uploads": [], "busy": true})),
                _ => {
                    tries += 1;
                    match tries % 3 {
                        0 => lost(),
                        1 => reply(503, json!({"error": "The server is busy. Try again in a moment."})),
                        _ => reply(504, json!({})),
                    }
                }
            };
            b.answer(s.id, a, t);
        }
        assert_eq!(b.failed(), 0, "at {t}, after {tries} tries");
    }
    assert!((400..=1500).contains(&tries), "{tries} tries in an hour");
    for _ in 0..200 {
        t += 1.0;
        for s in b.next_to_send(t) {
            b.answer(s.id, if s.id == LIST { none_waiting() } else { saved() }, t);
        }
    }
    assert_eq!((b.done(), b.failed(), b.busy()), (41, 0, false));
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

/// The Wi-Fi's own sign-in page: 200, and not the server's.
fn hotel() -> Answer {
    Ok((200, b"<html>Welcome to our hotel</html>".to_vec()))
}

#[test]
fn saved_needs_the_files_id() {
    // The server's list does answer in between: after ten times the file is named.
    let mut b = batch(1, false);
    let mut asked = 0;
    for t in 0..400 {
        for s in b.next_to_send(f64::from(t)) {
            asked += u32::from(s.id != LIST);
            b.answer(s.id, if s.id == LIST { none_waiting() } else { hotel() }, f64::from(t));
            assert_eq!(b.done(), 0);
        }
    }
    assert_eq!((asked, status(&b, "p0.txt")), (BREAKS_IN_ALL, Status::Failed("the server's answer was not understood".into())));
    // Words of a server that say nothing about the file.
    let mut b = batch(1, false);
    for r in 0..3 {
        let t = 100.0 * f64::from(r);
        let s = b.next_to_send(t);
        b.answer(s[0].id, reply(200, json!({"ok": true})), t);
        assert_eq!(b.done(), 0);
    }
    assert_eq!(status(&b, "p0.txt"), Status::Failed("the server's answer was not understood".into()));
}
const BREAKS_IN_ALL: u32 = 10;

/// One rule for the list, a small file, a start and a piece: an answer that isn't the server's is none.
#[test]
fn a_sign_in_page_of_the_wifi_is_no_answer() {
    let mut b = batch(1, true);
    let s = b.next_to_send(0.0);
    b.answer(s.iter().find(|s| s.url.contains("name=big.bin")).unwrap().id, reply(200, json!({"upload": "u1", "offset": 0, "size": 10})), 0.0);
    b.answer(s.iter().find(|s| s.url.contains("name=p0.txt")).unwrap().id, hotel(), 0.0);
    let mut t = 0.0;
    for _ in 0..200 {
        t += 10.0;
        for s in b.next_to_send(t) {
            assert_eq!(s.id, LIST, "nothing is sent to a sign-in page: {}", s.url);
            b.answer(s.id, hotel(), t);
        }
    }
    assert_eq!((b.failed(), b.held(), b.pause_words()), (0, 2, " · waiting for the connection, goes on by itself"));
    for hotel in [hotel(), reply(511, json!({})), reply(522, json!({})), Ok((201, vec![])), Ok((200, b"[]".to_vec()))] {
        for piece in [false, true] {
            let mut b = batch(usize::from(!piece), piece);
            let mut s = b.next_to_send(0.0);
            if piece {
                b.answer(s[0].id, reply(200, json!({"upload": "u1", "offset": 0, "size": 10})), 0.0);
                s = b.next_to_send(0.0);
                assert!(s[0].url.contains("/u1?offset=0"));
            }
            b.answer(s[0].id, hotel.clone(), 0.0);
            assert!(b.paused() && b.failed() == 0, "piece {piece}: {hotel:?}");
        }
    }
}

/// Signed out with nothing of its own to send, the page asks for the list at times, not all the time.
#[test]
fn a_list_refused_signed_out_is_not_asked_for_all_the_time() {
    let mut b = UploadBatch { tab: "t1".into(), ..Default::default() };
    b.next_to_send(0.0);
    b.answer(LIST, listed(&[("u1", "ann/Trip/old.bin:10:7~t0.1")]), 0.0);
    b.link = pause::Link::Lost(0.0);
    let mut asked = 0;
    for tenth in 0..600 {
        let t = f64::from(tenth) / 10.0;
        for s in b.next_to_send(t) {
            asked += 1;
            b.answer(s.id, reply(401, json!({"error": "sign in"})), t);
        }
    }
    assert!((2..=5).contains(&asked), "{asked} times in a minute");
}

/// A cancelled upload's part is still to be deleted when the sign-in ends: it goes after signing in,
/// however often that takes.
#[test]
fn a_delete_waits_for_the_sign_in() {
    let out = || reply(401, json!({"error": "sign in"}));
    let mut b = UploadBatch { tab: "t1".into(), ..Default::default() };
    b.next_to_send(0.0);
    b.answer(LIST, listed(&[("u1", "ann/Trip/old.bin:10:7~t0.1")]), 0.0);
    b.cancel_waiting_to_resume();
    b.list_at = None;
    let mut t = 1.0;
    for n in 1..=8 {
        let s = b.next_to_send(t);
        assert_eq!(urls(&s), ["api/files/uploads/u1?tab=t1"], "after sign-in {n}");
        b.answer(s[0].id, out(), t);
        assert!(b.waits_for_sign_in() && b.next_to_send(t + 50.0).iter().all(|s| s.id == LIST));
        t += 100.0;
        b.signed_in(n);
    }
    assert!(!b.drop_failed);
    // The list says it first.
    b.link = pause::Link::Lost(0.0);
    b.next_to_send(t);
    b.answer(LIST, out(), t);
    assert!(b.waits_for_sign_in(), "the part that must go asks for the sign-in too");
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

/// What no later try changes is said at once; "not now" and "somebody else sends it" are tried again.
#[test]
fn a_small_file_or_a_start_is_refused_once() {
    for big in [false, true] {
        for code in 400..=451 {
            let mut b = batch(usize::from(!big), big);
            let s = b.next_to_send(0.0);
            b.answer(s[0].id, reply(code, json!({"error": "not like this"})), 0.0);
            let again = matches!(code, 401 | 408 | 409 | 422 | 423 | 425 | 429);
            let want = if again { Status::Waiting } else { Status::Failed("not like this".into()) };
            assert_eq!(b.items[0].status, want, "{code}, big {big}");
            assert!(b.items[0].bytes.is_some(), "Retry can send it");
        }
    }
}

/// A page of a proxy (no words of the server) may be a mood of that proxy: tried again, then named.
#[test]
fn a_proxys_own_refusal_is_tried_again() {
    let page = |code: u16| Ok((code, b"<html>Forbidden</html>".to_vec()));
    for (big, code) in [400, 403, 404, 405, 507].into_iter().flat_map(|c| [(false, c), (true, c)]) {
        let mut b = batch(usize::from(!big), big);
        let mut asked = 0;
        for t in 0..60 {
            for s in b.next_to_send(f64::from(t)) {
                asked += u32::from(s.id != LIST);
                b.answer(s.id, if s.id == LIST { none_waiting() } else { page(code) }, f64::from(t));
            }
            assert!(asked != 1 || b.failed() == 0, "{code}, big {big}: failed at the first");
            if b.resumable() == 1 {
                break; // "waiting to resume": it goes on by itself half a minute later
            }
        }
        assert_eq!(asked, 3, "{code}, big {big}");
        assert!(b.failed() == 1 || b.resumable() == 1, "{code}, big {big}: {:?}", b.items[0].status);
    }
    // The start passes and every piece gets the page: three times, not without end.
    for code in [403, 404, 410] {
        let mut b = batch(0, true);
        let mut pieces = 0;
        for t in 0..600 {
            for s in b.next_to_send(f64::from(t)) {
                pieces += u32::from(s.method == Method::Put);
                let start = reply(200, json!({"upload": "u1", "offset": 0, "size": 10}));
                b.answer(
                    s.id,
                    if s.id == LIST {
                        none_waiting()
                    } else if s.method == Method::Put {
                        page(code)
                    } else {
                        start
                    },
                    f64::from(t),
                );
            }
        }
        assert_eq!((pieces, status(&b, "big.bin")), (3, Status::Failed(format!("the server said {code}"))));
    }
}

/// A piece: the part may have gone, or a proxy was in a bad mood. Three times, then its reason stands.
#[test]
fn a_piece_is_refused_three_times() {
    for (code, times) in [(400, 3), (413, 1), (403, 1)] {
        let mut b = batch(0, true);
        let mut pieces = 0;
        for t in 0..600 {
            for s in b.next_to_send(f64::from(t)) {
                let a = if s.id == LIST {
                    none_waiting()
                } else if s.method == Method::Put {
                    pieces += 1;
                    reply(code, json!({"error": "not like this"}))
                } else {
                    reply(200, json!({"upload": "u1", "offset": 0, "size": 10}))
                };
                b.answer(s.id, a, f64::from(t));
            }
        }
        assert_eq!((pieces, status(&b, "big.bin")), (times, Status::Failed("not like this".into())), "{code}");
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

/// Card 556: a big file of this page that waits, whose bytes were given back (they can be read again).
fn waits_without_its_bytes(named: bool) -> UploadBatch {
    let mut b = batch(0, true);
    let s = b.next_to_send(0.0);
    if named {
        b.answer(s[0].id, reply(200, json!({"upload": "u1", "offset": 4, "size": 10})), 0.0);
    }
    b.park_unfinished();
    b.items[0].bytes = None;
    b
}

/// The list leaves a part out for two minutes after its page last sent some of it, so a file of this
/// page is never dropped because the list doesn't have it.
#[test]
fn a_file_of_this_page_without_its_bytes_stays_and_is_sent() {
    let mut b = waits_without_its_bytes(true);
    b.answer(LIST, none_waiting(), 1.0);
    assert_eq!((b.total(), b.resumable(), b.held()), (1, 1, 1), "still there, and closing the page asks");
    b.resume();
    assert!(!b.take_want_pick(), "it need not be picked again");
    b.items[0].bytes = Some(Rc::new((0..10).collect()));
    let s = b.next_to_send(2.0);
    assert_eq!((urls(&s), s[0].body.as_deref()), (vec!["api/files/uploads/u1?offset=4&tab=t1"], Some(&[4u8, 5, 6, 7][..])));
}

/// Nor is it taken for the upload of an earlier page that a file picked now carries on.
#[test]
fn a_file_of_this_page_without_its_bytes_is_no_upload_to_resume() {
    let mut b = waits_without_its_bytes(true);
    assert_eq!(b.expect_resumed("big.bin", 10, 7, false), None);
    let id = b.expect("ann/Trip", "big.bin", "big.bin", 10, 7, false);
    assert!(id.is_some() && id != Some(b.items[0].id) && b.total() == 2);
    let mut b = waits_without_its_bytes(true);
    b.add("ann/Trip", "big.bin".into(), (0..10).collect(), 8, false);
    assert_eq!((b.total(), b.drops.len()), (2, 0), "its part is not deleted for a file with another date");
}

/// Cancelled before the server had named its part: the part goes when the list names it.
#[test]
fn a_cancelled_file_without_its_bytes_takes_its_part_along() {
    let mut b = waits_without_its_bytes(false);
    let key = b.items[0].server_key.clone();
    b.cancel();
    b.answer(LIST, listed(&[("u2", &key)]), 1.0);
    assert_eq!((b.resumable(), urls(&b.next_to_send(2.0))), (0, vec!["api/files/uploads/u2?tab=t1"]));
}

/// The server fails while the bytes are not here: it goes on by itself later, it does not fail, and says so.
#[test]
fn a_file_without_its_bytes_waits_out_a_failing_server() {
    let mut b = batch(0, true);
    let mut t = 0.0;
    for _ in 0..TRIES {
        t += 100.0;
        let s = b.next_to_send(t);
        let bytes = b.items[0].bytes.take();
        b.answer(s[0].id, reply(500, json!({})), t);
        assert_eq!(b.failed(), 0);
        b.items[0].bytes = bytes;
    }
    b.items[0].bytes = None;
    assert_eq!((b.resumable(), b.held()), (1, 1));
    assert!(b.items[0].missing().is_some_and(|w| w.contains("tries again by itself")));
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
    assert!(outlives_page("api/files?name=a.xlsx&folder=x&once=copy.1a2b", 100), "a copy of what is open");
    assert!(!outlives_page("api/files/f9", 60_000));
    for url in ["api/files/uploads/u1?offset=0", "api/files?name=a.txt&folder=x&as_is=1&once=f1.t1", "api/photos/have"] {
        assert!(!outlives_page(url, 100), "{url}");
    }
}

/// A pretend server with the real one's rules (`store/once.rs`, `store/uploads.rs`).
#[derive(Default)]
struct Pretend {
    /// Every file made: name and bytes.
    files: Vec<(String, Vec<u8>)>,
    /// Token -> the file's id.
    kept: std::collections::HashMap<String, String>,
    /// Part id -> (key, token, name, size, bytes).
    parts: std::collections::BTreeMap<String, (String, String, String, usize, Vec<u8>)>,
    next: usize,
}

impl Pretend {
    fn made(&mut self, name: &str, bytes: Vec<u8>, token: &str) -> Answer {
        self.files.push((name.into(), bytes));
        let id = format!("f{}", self.files.len());
        self.kept.insert(token.into(), id.clone());
        reply(201, json!({"id": id}))
    }

    fn does(&mut self, s: &Send) -> Answer {
        let body = s.body.clone().unwrap_or_default();
        let (name, token) = (query(&s.url, "name").to_string(), query(&s.url, "once").to_string());
        if s.id == LIST {
            return none_waiting();
        }
        if let Some(id) = self.kept.get(&token).filter(|_| !token.is_empty()) {
            return reply(200, json!({"id": id}));
        }
        if s.url.starts_with("api/files?") {
            return self.made(&name, body, &token);
        }
        if s.url.starts_with("api/files/uploads?") {
            let (key, size) = (query(&s.url, "key").to_string(), query(&s.url, "size").parse().unwrap());
            if let Some((up, p)) = self.parts.iter().find(|(_, p)| p.0 == key) {
                return reply(200, json!({"upload": up, "offset": p.4.len(), "size": p.3}));
            }
            self.next += 1;
            let up = format!("u{}", self.next);
            self.parts.insert(up.clone(), (key, token, name, size, Vec::new()));
            return reply(200, json!({"upload": up, "offset": 0, "size": size}));
        }
        let up = s.url.trim_start_matches("api/files/uploads/").split('?').next().unwrap().to_string();
        if s.method == Method::Delete {
            self.parts.remove(&up);
            return reply(200, json!({}));
        }
        let at: usize = query(&s.url, "offset").parse().unwrap();
        let Some(p) = self.parts.get_mut(&up) else { return reply(404, json!({"error": "no such upload"})) };
        if at > p.4.len() {
            return reply(409, json!({"error": "a piece is missing", "offset": p.4.len()}));
        }
        let there = (p.4.len() - at).min(body.len());
        assert_eq!(p.4[at..at + there], body[..there], "the page sends other bytes for the same place");
        p.4.extend(&body[there..]);
        if p.4.len() < p.3 {
            return reply(200, json!({"upload": up, "offset": p.4.len(), "size": p.3}));
        }
        let (_, token, name, _, bytes) = self.parts.remove(&up).unwrap();
        self.made(&name, bytes, &token)
    }
}

/// The film is there, its answer was lost, and the server restarted: it knows the token no more and begins
/// a new part. A Cancel then must not say that the file was never sent.
#[test]
fn a_cancel_after_a_restart_of_the_server_says_it_may_be_there() {
    for lose_one_more in [false, true] {
        let mut server = Pretend::default();
        let mut b = batch(0, true);
        let (mut t, mut again) = (0.0, 0);
        while again < 2 {
            t += 1.0;
            assert!(t < 200.0, "stuck");
            for s in b.next_to_send(t) {
                let there = server.files.len();
                let mut a = server.does(&s);
                if server.files.len() > there {
                    a = lost();
                    server.kept.clear();
                } else if there == 1 && s.method == Method::Put {
                    again += 1;
                    if lose_one_more && again == 1 {
                        a = lost();
                    }
                }
                b.answer(s.id, a, t);
            }
        }
        b.cancel();
        assert_eq!(server.files.len(), 1);
        assert_eq!(b.refused[0].why, "you cancelled; it may be there already", "one more lost: {lose_one_more}");
    }
}

/// 300 bad evenings: answers lost before or after the work, late, in another order, from a proxy, a
/// hotel's page, an ended sign-in. No file is there twice or with other bytes, none is called saved
/// that isn't there, each other one has a reason, and Retry brings those too.
#[test]
fn whatever_the_connection_does_no_file_is_lost_or_doubled() {
    for seed in 1..=300u64 {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut dice = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) % n
        };
        let bad = 1 + dice(60);
        let mut b = batch(12, true);
        b.add("ann/Trip", "film.bin".into(), (0..33).rev().collect(), 7, false);
        let want: Vec<(String, Vec<u8>)> = b.items.iter().map(|u| (u.name.clone(), u.bytes.as_ref().unwrap().to_vec())).collect();
        let mut server = Pretend::default();
        let mut on_the_way: Vec<(f64, usize, Answer)> = Vec::new();
        let (mut t, mut back) = (0.0, 0);
        for step in 0..6000 {
            t += 0.5;
            let good = step >= 1200;
            for s in b.next_to_send(t) {
                let a = if good || dice(100) >= bad {
                    server.does(&s)
                } else {
                    match dice(7) {
                        0 => lost(),
                        1 | 2 => server.does(&s).and(lost()),
                        3 => server.does(&s).and(Ok((502, b"<html>Bad gateway</html>".to_vec()))),
                        4 => Ok((200, b"<html>Welcome to our hotel</html>".to_vec())),
                        5 => reply(401, json!({"error": "sign in"})),
                        _ => reply(429, json!({"error": "not so fast"})),
                    }
                };
                on_the_way.push((t + dice(40) as f64 / 10.0, s.id, a));
            }
            let (now, later): (Vec<_>, Vec<_>) = on_the_way.drain(..).partition(|w| w.0 <= t);
            on_the_way = later;
            for (_, id, a) in now {
                b.answer(id, a, t);
            }
            if b.waits_for_sign_in() && dice(10) == 0 {
                back += 1;
                b.signed_in(back);
            }
            // What is called saved is there, whole, at every moment.
            for u in b.items.iter().filter(|u| u.status == Status::Done) {
                let bytes = &want.iter().find(|w| w.0 == u.name).unwrap().1;
                assert!(server.files.iter().any(|f| f.0 == u.name && f.1 == *bytes), "seed {seed}: {} is called saved", u.name);
            }
            if step == 4000 {
                for u in &b.items {
                    let said = matches!(&u.status, Status::Failed(why) if !why.is_empty());
                    assert!(u.status == Status::Done || said, "seed {seed}: {} is {:?}", u.name, u.status);
                }
                let failed: Vec<usize> = b.items.iter().filter(|u| u.status != Status::Done).map(|u| u.id).collect();
                failed.into_iter().for_each(|id| b.retry(id));
            }
        }
        assert_eq!((b.done(), b.total(), b.busy()), (want.len(), want.len(), false), "seed {seed}");
        let (mut there, mut want) = (server.files, want);
        there.sort();
        want.sort();
        assert!(there == want, "seed {seed}: {:?}", there.iter().map(|f| &f.0).collect::<Vec<_>>());
        assert!(server.parts.is_empty(), "seed {seed}: a part is left behind");
    }
}

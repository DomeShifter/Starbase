//! The shared save loop, its words and the unsent-changes store (card 174 step 2a).

use super::*;

#[test]
fn one_save_at_a_time_and_only_the_newest_waiting_one_goes() {
    let mut l = SaveLoop::default();
    assert_eq!(l.queue(1), Some(1));
    assert_eq!(l.queue(2), None);
    assert_eq!(l.queue(3), None);
    assert!(l.unsaved());
    assert_eq!(l.answered(Ok(()), 0.0), After::Send(3));
    assert_eq!(l.answered(Ok(()), 0.0), After::Idle);
    assert_eq!(l.status(), &Status::Saved);
    assert!(!l.unsaved());
}

#[test]
fn offline_is_kept_and_tried_again_after_2_4_8_16_then_30_seconds() {
    let mut l = SaveLoop::default();
    let mut now = 0.0;
    let mut sent = l.queue(7).unwrap();
    for wait in [2.0, 4.0, 8.0, 16.0, 30.0, 30.0] {
        assert_eq!(l.answered(Err((sent, Reply::Offline("no network".into()))), now), After::Idle);
        assert_eq!(l.status(), &Status::Offline);
        assert!(l.unsaved(), "kept while offline");
        assert_eq!(l.retry_at(), Some(now + wait));
        assert_eq!(l.due(now + wait - 0.1), None);
        now += wait;
        sent = l.due(now).expect("tried again by itself");
    }
    assert_eq!(l.answered(Ok(()), now), After::Idle);
    assert_eq!(l.status(), &Status::Saved);
    // Back to the short wait after a success.
    l.queue(8);
    l.answered(Err((8, Reply::Failed("500".into()))), now);
    assert_eq!(l.retry_at(), Some(now + 2.0));
}

#[test]
fn a_newer_save_replaces_one_that_failed() {
    let mut l = SaveLoop::default();
    l.queue(1);
    l.answered(Err((1, Reply::Offline("x".into()))), 0.0);
    assert_eq!(l.queue(2), Some(2));
    assert_eq!(l.retry_at(), None);
    // A save waiting behind a failed one goes instead of the retry.
    l.queue(3);
    assert_eq!(l.answered(Err((2, Reply::Offline("x".into()))), 1.0), After::Send(3));
    assert_eq!(l.retry_at(), None);
}

#[test]
fn not_allowed_is_not_tried_again() {
    let mut l = SaveLoop::default();
    l.queue(1);
    l.answered(Err((1, Reply::NotAllowed("view only".into()))), 0.0);
    assert_eq!(l.status(), &Status::Failed("view only".into()));
    assert!(!l.unsaved());
}

#[test]
fn a_try_again_that_works_says_saved_whatever_failed_before() {
    for reply in [Reply::Failed("500".into()), Reply::SignedOut, Reply::Offline("down".into())] {
        let mut l = SaveLoop::default();
        l.queue(1);
        l.answered(Err((1, reply.clone())), 0.0);
        l.due(2.0).expect("its time");
        assert_eq!(l.status(), &Status::Saving, "on its way again after {reply:?}");
        // Failing once more says so again.
        l.answered(Err((1, Reply::Failed("still".into()))), 2.0);
        assert_eq!(l.status(), &Status::Failed("still".into()));
        l.due(6.0).expect("its time");
        l.answered(Ok(()), 6.0);
        assert_eq!(l.status(), &Status::Saved, "after {reply:?}");
        assert!(!l.unsaved());
    }
    // An outcome the app itself set during the save stays.
    let mut l = SaveLoop::default();
    l.queue(1);
    l.answered(Err((1, Reply::Failed("500".into()))), 0.0);
    l.due(2.0).expect("its time");
    l.set_status(Status::Failed("view only".into()));
    l.answered(Ok(()), 2.0);
    assert_eq!(l.status(), &Status::Failed("view only".into()));
}

/// The word Docs keeps itself beside its loop (`Link::save`, `run`, `send` and `took` in its
/// server.rs); it never reads [`SaveLoop::status`].
#[derive(Default)]
struct Docs {
    saves: SaveLoop<u32>,
    shown: Status,
}

impl Docs {
    fn run(&mut self, reply: &Reply, now: f64) {
        self.shown = Status::Saving;
        match reply {
            Reply::Saved => {}
            Reply::Offline(_) => self.shown = Status::Offline,
            Reply::Failed(why) => self.shown = Status::Failed(why.clone()),
            other => unreachable!("{other:?}"),
        }
        let result = if *reply == Reply::Saved { Ok(()) } else { Err((0, reply.clone())) };
        self.saves.answered(result, now);
        if self.shown == Status::Saving {
            self.shown = Status::Saved;
        }
    }
}

#[test]
fn the_loop_and_docs_say_the_same() {
    let (failed, offline) = (Reply::Failed("500".into()), Reply::Offline("down".into()));
    for tries in [
        vec![Reply::Saved],
        vec![failed.clone(), Reply::Saved],
        vec![offline.clone(), Reply::Saved],
        vec![failed.clone(), offline.clone(), failed, Reply::Saved],
        vec![offline.clone(), offline],
    ] {
        let (mut d, mut now) = (Docs::default(), 0.0);
        d.saves.queue(0);
        for (n, reply) in tries.iter().enumerate() {
            if n > 0 {
                now = d.saves.retry_at().expect("tried again");
                d.saves.due(now).expect("its time");
            }
            d.run(reply, now);
            assert_eq!(d.saves.status(), &d.shown, "{tries:?}, try {n}");
        }
    }
}

#[test]
fn answers_are_sorted_for_the_app() {
    assert_eq!(classify(Ok(200), ""), Reply::Saved);
    assert_eq!(classify(Ok(201), ""), Reply::Saved);
    assert_eq!(classify(Ok(409), ""), Reply::Changed);
    assert_eq!(classify(Ok(401), ""), Reply::SignedOut);
    assert_eq!(classify(Ok(403), "no"), Reply::NotAllowed("no".into()));
    assert_eq!(classify(Ok(503), "down"), Reply::Offline("down".into()));
    assert_eq!(classify(Ok(500), "boom"), Reply::Failed("boom".into()));
    assert_eq!(classify(Err("TypeError".into()), ""), Reply::Offline("TypeError".into()));
}

#[test]
fn unsent_words_say_when() {
    // Tue 2026-12-01 12:00 UTC.
    let tue = 1_796_126_400.0;
    let day = 86_400.0;
    assert_eq!(unsent_words(tue, tue + 3600.0, 0), "Unsent changes from earlier today found");
    assert_eq!(unsent_words(tue, tue + day, 0), "Unsent changes from yesterday found");
    assert_eq!(unsent_words(tue, tue + 3.0 * day, 0), "Unsent changes from Tuesday found");
    assert_eq!(unsent_words(tue, tue + 10.0 * day, 0), "Unsent changes from 1 Dec found");
    // 23:30 UTC on Tuesday is already Wednesday at UTC+1.
    assert_eq!(unsent_words(tue + 11.5 * 3600.0, tue + 4.0 * day, 60), "Unsent changes from Wednesday found");
}

#[test]
fn unsent_round_trips_and_goes_after_14_days() {
    let bytes = (0..=255u8).chain([1, 2]).collect();
    let mut u = Unsent { at: 1000.0, version: "\"v7\"".into(), name: "Plan.docx".into(), bytes, comments_only: true };
    // Card 495: made by somebody who could only comment, or (also when nothing says so) not.
    assert_eq!(Unsent::from_text(&u.to_text(), 1000.0), Some(u.clone()));
    u.comments_only = false;
    let text = u.to_text();
    assert!(text.starts_with("v1\n1000\n"), "as kept before the change: {text}");
    assert_eq!(Unsent::from_text(&text, 1000.0 + 13.0 * 86_400.0), Some(u.clone()));
    assert_eq!(Unsent::from_text(&text, 1000.0 + 15.0 * 86_400.0), None);
    assert_eq!(Unsent::from_text("rubbish", 1000.0), None);
    assert_ne!(unsent_key("docs", "ada", "f1"), unsent_key("docs", "bob", "f1"), "another person never finds them");
    assert!(unsent_key("docs", "ada", "f1").starts_with(UNSENT_PREFIX));
}

#[test]
fn base64_matches_the_standard() {
    assert_eq!(base64_encode(b""), "");
    assert_eq!(base64_encode(b"f"), "Zg==");
    assert_eq!(base64_encode(b"fo"), "Zm8=");
    assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64_decode("Zm8="), Some(b"fo".to_vec()));
    assert_eq!(base64_decode("@@"), None);
}

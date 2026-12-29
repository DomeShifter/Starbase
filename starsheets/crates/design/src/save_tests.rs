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

/// Card 546: what the bars say, word for word. Nothing is sent from a closed tab.
#[test]
fn s546_the_bars_say_when_and_what_is_kept() {
    use crate::unsent::Keeping;
    // Thu 2026-11-12 14:05:59 UTC.
    let at = 1_794_492_359.0;
    let day = 86_400.0;
    assert_eq!(unsent_words(at, at + 3600.0, 0), "Unsent changes found, up to today 14:05.");
    assert_eq!(unsent_words(at, at + day, 0), "Unsent changes found, up to yesterday 14:05.");
    // The next morning: less than a day later, but no longer today.
    assert_eq!(unsent_words(at, at + 20.0 * 3600.0, 0), "Unsent changes found, up to yesterday 14:05.");
    assert_eq!(unsent_words(at, at + 3.0 * day, 0), "Unsent changes found, up to 12 Nov 14:05.");
    // A clock that ran ahead: the date, never "today".
    assert_eq!(unsent_words(at, at - day, 0), "Unsent changes found, up to 12 Nov 14:05.");
    // Ten hours east it was past midnight already; west of UTC still the evening before.
    assert_eq!(unsent_words(at, at + day, 600), "Unsent changes found, up to yesterday 00:05.");
    assert_eq!(unsent_words(at, at + day, -900), "Unsent changes found, up to yesterday 23:05.");

    assert_eq!(offline_words(Keeping::All, at, 0), "Offline. Your changes are kept in this browser. Keep this tab open to send them.");
    // The hover card's first line says "Offline" already.
    assert_eq!(offline_detail(&offline_words(Keeping::Nothing, at, 0)), "Your changes are only in this tab. Keep it open until they're sent.");
    assert_eq!(crate::unsent::GONE, "Already sent or discarded in another tab.");
    let older = |now| offline_words(Keeping::UpTo(at), now, 0);
    assert_eq!(older(at + 60.0), "Offline. Changes up to 14:05 are kept in this browser, newer ones only in this tab. Keep it open.");
    assert_eq!(older(at + day), "Offline. Changes up to yesterday 14:05 are kept in this browser, newer ones only in this tab. Keep it open.");
    assert_eq!(offline_words(Keeping::Nothing, at, 0), "Offline. Your changes are only in this tab. Keep it open until they're sent.");
}

#[test]
fn unsent_round_trips() {
    let bytes = (0..=255u8).chain([1, 2]).collect();
    let mut u = Unsent { at: 1000.0, version: "\"v7\"".into(), name: "Plan.docx".into(), bytes, comments_only: true };
    // Card 495: made by somebody who could only comment, or (also when nothing says so) not.
    assert_eq!(Unsent::parse(&u.to_text()), Some(u.clone()));
    u.comments_only = false;
    let text = u.to_text();
    assert!(text.starts_with("v1\n1000\n"), "as kept before the change: {text}");
    assert_eq!(Unsent::parse(&text), Some(u.clone()));
    assert_eq!(Unsent::parse("rubbish"), None);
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

/// Card 349: the title row says that something other than Starbase answers, and sends the person to another tab.
/// What this browser does not keep is lost with this one, so that is said beside it; the rest is not.
#[test]
fn s349h_what_is_only_in_this_tab_is_said_beside_the_reason() {
    use crate::unsent::Keeping;
    let said = |keeping| beside_reason(&offline_words(keeping, 0.0, 0));
    assert_eq!(said(Keeping::All), None);
    assert_eq!(said(Keeping::Nothing).as_deref(), Some("Your changes are only in this tab. Keep it open until they're sent."));
    let part = said(Keeping::UpTo(0.0)).unwrap();
    assert!(part.starts_with("Changes up to") && part.contains("newer ones only in this tab"), "{part}");
}

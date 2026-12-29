//! What the shared queue adds to the loop (card 349). Docs' and Slides' own histories of it are in
//! their `saves_tests.rs` and `savequeue_tests.rs`.
#![allow(clippy::unwrap_used, reason = "tests")]

use crate::save::Reply;
use crate::save_queue::{Answer, Saves};
use crate::save_rules::Save;

fn save() -> Save {
    Save { bytes: b"a".to_vec(), base: "v1".into(), made: Default::default() }
}

/// Each app's waits, try after try; a save that got through starts them again.
#[test]
fn s349f_waits_are_the_apps_own() {
    for (mut s, waits) in [(Saves::default(), [2.0, 4.0, 8.0, 16.0, 30.0, 30.0]), (Saves::with_waits(&[15.0]), [15.0; 6])] {
        let mut now = 1_000.0;
        let mut sent = s.queue(save()).unwrap();
        for wait in waits {
            assert_eq!(s.answered(sent, Answer::TryAgain(Reply::Failed("disk full".into())), now), None);
            assert_eq!(s.due(now + wait - 0.1, false), None, "{wait}: not yet");
            now += wait;
            sent = s.due(now, false).unwrap();
        }
        assert_eq!(s.answered(sent, Answer::Stored("v2".into()), now), None);
        let sent = s.queue(save()).unwrap();
        s.answered(sent, Answer::TryAgain(Reply::Failed("disk full".into())), now);
        assert!(s.due(now + waits[0], false).is_some(), "the first wait again");
    }
}

/// However an app hands over "not allowed" (403), the work is kept, unsaved, and not sent again.
#[test]
fn s349f_not_allowed_is_never_dropped() {
    for answer in [Answer::Refused, Answer::TryAgain(Reply::NotAllowed("view only".into()))] {
        let mut s = Saves::default();
        let sent = s.queue(save()).unwrap();
        assert_eq!(s.answered(sent, answer.clone(), 1.0), None);
        assert_eq!(s.kept(), Some(&save()), "{answer:?}");
        assert!(s.unsaved() && s.refused() && !s.retrying(), "{answer:?}");
        assert_eq!(s.due(f64::INFINITY, false), None, "{answer:?}");
    }
}

/// Card 495: what was in the way is on the page now. Neither the refused save nor the one typed on top of it
/// is sent any more, or it would take that away again; the page's next save goes out at once.
#[test]
fn s495_joined_sends_nothing_old() {
    for waiting in [false, true] {
        let mut s = Saves::default();
        let sent = s.queue(save()).unwrap();
        if waiting {
            assert_eq!(s.queue(save()), None);
        }
        assert_eq!(s.answered(sent, Answer::Joined, 1.0), None);
        assert!(!s.unsaved() && !s.busy() && s.kept().is_none());
        assert_eq!(s.due(f64::INFINITY, false), None);
        let next = Save { bytes: b"b".to_vec(), base: "v2".into(), made: Default::default() };
        assert_eq!(s.queue(next.clone()), Some(next));
    }
}

/// Card 661: a save that was refused for good stays unsaved for ever; nobody is typing because of it.
#[test]
fn s661_a_refused_save_is_not_called_editing() {
    let mut s = Saves::default();
    assert!(!s.editing(false) && s.editing(true));
    let sent = s.queue(save()).unwrap();
    assert!(s.editing(false), "on its way");
    s.answered(sent, Answer::Refused, 1.0);
    assert!(s.unsaved() && !s.editing(false) && !s.editing(true));
    // Typed on: that is a new save.
    s.queue(save()).unwrap();
    assert!(s.editing(false));
}

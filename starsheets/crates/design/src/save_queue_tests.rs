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

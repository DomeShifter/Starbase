use crate::signin_again::{Next, TYPING_PAUSE_MS, box_may_open, next};

const ANN: Option<(&str, &str)> = Some(("ann", "Ann Lee"));
const BEN: Option<(&str, &str)> = Some(("ben", "Ben Hur"));

#[test]
fn signin_again_goes_on_only_as_the_same_person_and_never_reloads_over_unsaved_text() {
    assert_eq!(next(ANN, ANN, true), Next::GoOn);
    let Next::Say(words) = next(ANN, BEN, true) else { panic!("somebody else goes on") };
    assert_eq!(words, "You're signed in as Ben Hur now. This page belongs to Ann Lee: sign in as Ann Lee to save it.");
    // Two people may share a name: the username decides.
    assert!(matches!(next(ANN, Some(("ann2", "Ann Lee")), true), Next::Say(_)));
    // Nobody yet, or no answer from the server: the page waits.
    for (page, unsaved) in [(ANN, true), (ANN, false), (None, false)] {
        assert_eq!(next(page, None, unsaved), Next::Wait);
    }
    // Nothing to lose, or a page nobody was signed in on: started again, as before.
    for (page, now) in [(ANN, ANN), (ANN, BEN), (None, BEN)] {
        assert_eq!(next(page, now, false), Next::Reload);
    }
}

#[test]
fn signin_again_the_box_waits_for_a_pause_in_typing() {
    assert!(box_may_open(TYPING_PAUSE_MS, 0.0), "nothing typed lately");
    assert!(!box_may_open(10_100.0, 10_000.0), "in the middle of a word");
    assert!(box_may_open(10_000.0 + TYPING_PAUSE_MS, 10_000.0));
}

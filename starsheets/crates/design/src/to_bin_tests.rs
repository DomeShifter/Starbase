use super::*;

/// As the real server lists it for bob: one file shared by itself, one in a folder he may edit, one he may edit in a
/// folder he may only view, one of his own.
const LIST: &str = r#"{"files":[
 {"id":"alone","name":"A.xlsx","folder":"~c1","owner":"~c1","role":"edit"},
 {"id":"top","name":"T.xlsx","folder":"","role":"edit"},
 {"id":"together","name":"B.xlsx","folder":"~d1/Trips","role":"edit"},
 {"id":"mixed","name":"C.xlsx","folder":"~d2/Seen","role":"edit"},
 {"id":"linked","name":"L.xlsx","folder":"ann/starbase-mounts/nas","role":"edit"},
 {"id":"own","name":"D.xlsx","folder":"bob","role":"owner"}],
 "folder_info":{"~d1/Trips":{"role":"edit"},"~d2/Seen":{"role":"view"},"bob":{"role":"owner"},
 "ann/starbase-mounts/nas":{"role":"edit"}}}"#;

fn at(saves: Saves) -> Page<'static> {
    Page { id: "f", saves, ..Page::default() }
}

/// Nobody is asked and nothing is pressed.
fn quiet(w: Window) -> Confirm {
    assert!(!matches!(w, Window::Question(_)), "nobody is asked here");
    Confirm::Open
}

/// Chosen at 0 s for one's own file `f`.
fn started(limit: f64) -> ToBin {
    let b = ToBin::default();
    assert_eq!(b.start(0.0, at(Saves::Done), limit, true), None, "no list needed");
    b
}

fn bin(id: &str, number: u32) -> Do {
    Do::Bin { id: id.into(), number }
}

/// Everything saved, the question answered with `answer`: the question's sentence, and what came of it.
fn run(b: &ToBin, id: &str, answer: Confirm) -> (Option<&'static str>, Do) {
    let mut asked = None;
    for t in 0..6 {
        let act = b.step(f64::from(t) / 10.0, Page { id, ..Page::default() }, |w| match w {
            Window::Question([_, line, _]) => {
                asked = Some(line);
                answer
            }
            _ => Confirm::Open,
        });
        if act != Do::Nothing {
            return (asked, act);
        }
    }
    (asked, Do::Nothing)
}

#[test]
fn only_who_cannot_take_it_back_is_asked_first() {
    let only = Some("Only the owner can bring this file back.");
    let maybe = Some("You may not be able to bring this file back yourself.");
    for (id, asks) in [("alone", only), ("top", only), ("mixed", only), ("gone", maybe), ("linked", maybe), ("together", None), ("own", None)] {
        let b = ToBin::default();
        let page = Page { id, ..Page::default() };
        let n = b.start(0.0, page, 10.0, false).expect("the list is needed");
        b.looked(0.0, n, Some(LIST));
        assert_eq!(run(&b, id, Confirm::Yes), (asks, bin(id, 1)), "{id}");
    }
}

#[test]
fn an_unreadable_list_asks_and_no_accounts_does_not() {
    for (list, asks) in [(None, true), (Some("<html>"), true), (Some(r#"{"files":[{"id":"f","folder":""}]}"#), false)] {
        let b = ToBin::default();
        let n = b.start(0.0, at(Saves::Done), 10.0, false).unwrap();
        b.looked(0.0, n, list);
        let (asked, act) = run(&b, "f", Confirm::Yes);
        assert_eq!((asked.is_some(), act), (asks, bin("f", 1)), "{list:?}");
    }
}

/// The list never comes: asked after a few seconds. It comes after all, or for an earlier choice: nothing changes.
#[test]
fn a_list_that_does_not_come_asks_and_a_late_one_changes_nothing() {
    let b = ToBin::default();
    let first = b.start(0.0, at(Saves::Done), 10.0, false).unwrap();
    assert_eq!(b.step(4.0, at(Saves::Done), quiet), Do::Nothing);
    assert_eq!(b.step(5.5, at(Saves::Done), quiet), Do::Nothing);
    b.looked(6.0, first, Some(r#"{"files":[{"id":"f","folder":""}]}"#));
    assert_eq!(run(&b, "f", Confirm::Cancel), (Some("You may not be able to bring this file back yourself."), Do::Nothing), "still asked");
    let second = b.start(7.0, at(Saves::Done), 10.0, false).unwrap();
    b.looked(7.0, first, Some(r#"{"files":[{"id":"f","folder":""}]}"#));
    assert_eq!(b.0.borrow().step, Step::Looking, "the first choice's list");
    b.looked(7.0, second, None);
    assert_eq!(b.0.borrow().step, Step::Asking(Back::Unknown));
}

#[test]
fn cancel_bins_nothing_and_it_can_be_chosen_again() {
    let b = ToBin::default();
    let n = b.start(0.0, at(Saves::Done), 10.0, false).unwrap();
    b.looked(0.0, n, None);
    assert_eq!(run(&b, "f", Confirm::Cancel).1, Do::Nothing);
    assert!(!b.running());
    assert!(b.start(1.0, at(Saves::Done), 10.0, false).is_some(), "again");
    // The window that says it is saving has a Cancel too.
    let b = started(40.0);
    b.step(0.0, at(Saves::Coming), quiet);
    b.step(1.0, at(Saves::Coming), |_| Confirm::Cancel);
    assert_eq!(run(&b, "f", Confirm::Yes), (None, Do::Nothing));
}

#[test]
fn the_last_edits_are_saved_first_and_it_goes_once() {
    let b = started(10.0);
    let act = [Saves::Done, Saves::Coming, Saves::Coming, Saves::Done].map(|s| b.step(1.0, at(s), quiet));
    assert_eq!(act, [Do::Nothing, Do::Nothing, Do::Nothing, Do::Nothing], "an edit of the click itself shows a frame later");
    assert_eq!(b.start(1.0, at(Saves::Done), 10.0, false), None, "chosen twice");
    assert_eq!(b.step(1.0, at(Saves::Done), quiet), bin("f", 1));
    assert_eq!(b.start(1.0, at(Saves::Done), 10.0, false), None, "chosen again while it goes");
    assert_eq!(b.step(1.1, at(Saves::Done), quiet), Do::Nothing);
    assert_eq!(b.answered(1, Ok(())), Heard::Leave);
    assert!(b.running(), "nothing can be typed until the page is gone");
    // The browser asked before leaving, and Stay was pressed.
    assert_eq!(b.step(22.0, at(Saves::Done), quiet), Do::Stop(LATE_BUT_GONE));
}

/// Refused at once, or never saved: it stays, says which, and does not go later when saving works again.
#[test]
fn edits_that_cannot_be_saved_keep_the_file_here() {
    for (saves, at_s, limit, why) in [
        (Saves::Offline, 0.0, 10.0, OFFLINE),
        (Saves::SignedOut, 0.0, 10.0, SIGN_IN),
        (Saves::Failed, 0.0, 10.0, FAILED),
        (Saves::Coming, 10.5, FILE_LIMIT_S, TOO_LONG),
        (Saves::Coming, 40.5, LIVE_LIMIT_S, TOO_LONG),
        // A hidden tab drew nothing for minutes; meanwhile everything was saved.
        (Saves::Done, 300.0, LIVE_LIMIT_S, TOO_LONG),
    ] {
        let b = started(limit);
        assert_eq!(b.step(0.0, at(Saves::Done), quiet), Do::Nothing);
        assert_eq!(b.step(at_s, at(saves), quiet), Do::Stop(why), "{saves:?}");
        assert_eq!(run(&b, "f", Confirm::Yes), (None, Do::Nothing), "{saves:?}: not later either");
    }
    let b = started(LIVE_LIMIT_S);
    assert_eq!(b.step(35.0, at(Saves::Coming), quiet), Do::Nothing, "somebody else goes on typing for 30 s");
}

/// The file on the page is another one than at the click, a copy was made beside it, or a change was refused.
#[test]
fn another_file_a_copy_or_a_refusal_stops_it() {
    let (other, copied, refused) =
        (Page { id: "f (conflicted copy)", ..at(Saves::Done) }, Page { copies: 1, ..at(Saves::Done) }, Page { refused: 1, ..at(Saves::Done) });
    for (page, why) in [(other, COPIED), (copied, COPIED), (refused, REFUSED)] {
        let b = started(10.0);
        b.step(0.0, at(Saves::Done), quiet);
        assert_eq!(b.step(0.1, page, quiet), Do::Stop(why), "{page:?}");
        assert!(!b.running());
        // Also while the list is looked for and while the question is open.
        let b = ToBin::default();
        let n = b.start(0.0, at(Saves::Done), 10.0, false).unwrap();
        b.looked(0.0, n, None);
        assert_eq!(b.step(0.1, page, |_| Confirm::Yes), Do::Stop(why), "{page:?}");
        // Counted before the click is no matter here: Sheets itself refuses while such a message is unread.
        let b = ToBin::default();
        b.start(0.0, page, 10.0, true);
        b.step(0.0, page, quiet);
        assert_eq!(b.step(0.1, page, quiet), bin(page.id, 1));
    }
}

#[test]
fn a_refused_or_unanswered_bin_leaves_the_file_and_the_choice() {
    let gone = || {
        let b = started(10.0);
        b.step(0.0, at(Saves::Done), quiet);
        assert_eq!(b.step(0.0, at(Saves::Done), quiet), bin("f", 1));
        b
    };
    for (answer, says) in [("you can't move this file", "Not moved to the bin: you can't move this file"), (NO_ANSWER, NO_ANSWER), (SIGN_IN, SIGN_IN)]
    {
        let b = gone();
        assert_eq!(b.answered(1, Err(answer.into())), Heard::Say(says.into()));
        assert!(b.start(1.0, at(Saves::Done), 10.0, false).is_some(), "it can be chosen again");
    }
    // No answer at all, then a late one: after a second choice, or with nothing chosen.
    for again in [false, true] {
        let b = gone();
        assert_eq!(b.step(19.0, at(Saves::Done), quiet), Do::Nothing);
        assert_eq!(b.step(21.0, at(Saves::Done), quiet), Do::Stop(NO_ANSWER));
        if again {
            b.start(22.0, at(Saves::Done), 10.0, true);
        }
        assert_eq!(b.answered(1, Err("error 500".into())), Heard::Nothing);
        assert_eq!(b.answered(1, Ok(())), Heard::Say(LATE_BUT_GONE.into()), "the page stays: something may be typed again");
        assert_eq!(b.running(), again, "the second choice is untouched");
    }
}

/// Any order of clicks, saves, copies, refusals, answers and pauses: a file goes only when it is the one that was open
/// at the click, everything typed is in it, nobody waited too long, and once for each choice.
#[test]
fn whatever_happens_only_the_saved_file_of_the_click_goes() {
    let mut seed = 679_u64;
    let mut pick = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let (mut went, mut stopped) = (0, 0);
    for _ in 0..400 {
        let b = ToBin::default();
        let mut now = 0.0;
        let ids = ["f", "g"];
        let mut page = at(Saves::Done);
        // The click: number, page then, whether this person was asked, when saving can have begun.
        let mut click: Option<(u32, Page, f64)> = None;
        let (mut number, mut before, mut yes) = (0, Saves::Coming, true);
        for _ in 0..60 {
            now += [0.02, 0.02, 0.02, 0.1, 0.1, 1.0, 1.0, 12.0][pick(8) as usize];
            match pick(14) {
                0 => page.id = ids[pick(2) as usize],
                1 => page.copies += 1,
                2 => page.refused += 1,
                3 => page.saves = [Saves::Offline, Saves::Failed][pick(2) as usize],
                4 | 5 => page.saves = Saves::Coming,
                6 | 7 if !b.running() => {
                    let own = pick(2) == 0;
                    b.start(now, page, FILE_LIMIT_S, own);
                    number += 1;
                    (click, before, yes) = (Some((number, page, now)), Saves::Coming, own);
                }
                8 => b.looked(now, number.max(1) - pick(2) as u32 % number.max(1), [None, Some(LIST)][pick(2) as usize]),
                9 => {
                    let _ = b.answered(number, if pick(2) == 0 { Ok(()) } else { Err("no".into()) });
                }
                _ => page.saves = Saves::Done,
            }
            let act = b.step(now, page, |w| match (w, pick(8)) {
                (_, 0) => Confirm::Cancel,
                (Window::Question(_), 1..5) => {
                    yes = true;
                    if let Some(c) = &mut click {
                        c.2 = now;
                    }
                    Confirm::Yes
                }
                _ => Confirm::Open,
            });
            match act {
                Do::Bin { id, number: n } => {
                    let (of, then, since) = click.take().expect("one choice, one bin");
                    assert_eq!((n, id.as_str(), page.id), (of, then.id, then.id));
                    assert_eq!((page.copies, page.refused), (then.copies, then.refused));
                    assert_eq!((before, page.saves), (Saves::Done, Saves::Done));
                    assert!(yes && now - since <= FILE_LIMIT_S, "asked {yes}, {since} to {now}");
                    went += 1;
                }
                Do::Stop(_) => {
                    assert!(!b.running());
                    stopped += 1;
                }
                Do::Nothing => {}
            }
            before = page.saves;
        }
    }
    assert!(went > 50 && stopped > 50, "both happen: {went} {stopped}");
}

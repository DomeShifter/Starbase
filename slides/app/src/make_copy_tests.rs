//! Card 639: File > Make a copy. What was typed is saved first; only the file of the click is copied.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_design::menus;
use starbase_design::save_rules::Page as Shown;
use starbase_design::to_bin::{Page, Saves};
use starbase_design::ui::{Confirm, message_bar};

use crate::help_menu_tests::{Deck, ready, slides, steps};
use crate::make_copy::{Do, Heard, Made, MakeCopy, Window, answer, may};
use crate::menus_tests::{open_menu, row};
use crate::shell_tests::{State, harness_on_server};

fn page(id: &str, saves: Saves, copies: u32) -> Page<'_> {
    Page { id, saves, copies, refused: 0 }
}

fn open(_: Window) -> Confirm {
    Confirm::Open
}

fn started(viewer: bool) -> MakeCopy {
    let m = MakeCopy::default();
    m.start(0.0, page("f", Saves::Coming, 2), viewer);
    assert!(m.running());
    m
}

/// Runs frames of `saves` one after the other, 0.1 s apart, and gives what each asked for.
fn frames(m: &MakeCopy, from: f64, pages: &[Page]) -> Vec<Do> {
    pages.iter().enumerate().map(|(i, p)| m.step(from + i as f64 * 0.1, *p, open)).collect()
}

fn copy(number: u32) -> Do {
    Do::Copy { id: "f".into(), number }
}

fn stopped(m: &MakeCopy, got: &Do, words: &str) {
    let Do::Stop(why) = got else { panic!("not stopped: {got:?}") };
    assert!(why.starts_with("No copy made: ") && why.contains(words), "{why}");
    assert!(!m.running(), "the row can be used again");
}

fn made(id: Option<&str>, newer: bool) -> Result<Made, String> {
    Ok(Made { id: id.map(Into::into), name: "Copy of plan.pptx".into(), newer })
}

#[test]
fn the_copy_waits_until_everything_typed_is_saved_and_is_asked_for_once() {
    let m = started(false);
    let (coming, done) = (page("f", Saves::Coming, 2), page("f", Saves::Done, 2));
    // One quiet frame may lie between two saves.
    assert_eq!(frames(&m, 0.0, &[coming, done, coming, done]), vec![Do::Nothing; 4]);
    m.start(0.4, done, false);
    assert_eq!(frames(&m, 0.4, &[done, done, done]), vec![copy(1), Do::Nothing, Do::Nothing]);
    m.start(0.7, done, false);
    assert_eq!(frames(&m, 0.7, &[done, done]), vec![Do::Nothing; 2], "a second choice meanwhile makes no second copy");
}

/// A conflict opens the copy that keeps the person's words, or leaves it beside the file.
#[test]
fn words_saved_in_another_file_make_no_copy() {
    for other in [page("conflicted", Saves::Coming, 2), page("conflicted", Saves::Done, 2), page("f", Saves::Coming, 3), page("f", Saves::Done, 3)] {
        let m = started(false);
        assert_eq!(frames(&m, 0.0, &[page("f", Saves::Done, 2)]), vec![Do::Nothing]);
        stopped(&m, &frames(&m, 0.1, &[other])[0], "another file");
    }
}

#[test]
fn nothing_is_copied_when_the_words_cannot_be_saved() {
    for (saves, words) in [(Saves::Failed, "couldn't be saved"), (Saves::Offline, "no connection"), (Saves::SignedOut, "signed out")] {
        let m = started(false);
        stopped(&m, &frames(&m, 0.0, &[page("f", saves, 2)])[0], words);
    }
}

#[test]
fn who_may_only_look_has_nothing_to_wait_for() {
    for saves in [Saves::Coming, Saves::Failed, Saves::Offline, Saves::SignedOut] {
        let m = started(true);
        let p = page("f", saves, 2);
        assert_eq!(frames(&m, 0.0, &[p, p]), vec![Do::Nothing, copy(1)], "{saves:?}");
    }
}

#[test]
fn saving_has_a_limit_also_when_the_tab_was_hidden() {
    let coming = page("f", Saves::Coming, 2);
    let m = started(false);
    assert_eq!(m.step(9.9, coming, open), Do::Nothing);
    stopped(&m, &m.step(10.1, coming, open), "isn't saved yet");
    // A hidden tab draws nothing for minutes: not a copy then, of whatever the file is by that time.
    let m = started(false);
    assert_eq!(m.step(0.1, page("f", Saves::Done, 2), open), Do::Nothing);
    stopped(&m, &m.step(300.0, page("f", Saves::Done, 2), open), "isn't saved yet");
}

#[test]
fn cancel_works_while_saving_and_not_once_it_is_asked_for() {
    let done = page("f", Saves::Done, 2);
    let m = started(false);
    assert_eq!(m.step(0.1, done, open), Do::Nothing);
    assert_eq!(m.step(0.2, done, |w| if w == Window::Saving { Confirm::Cancel } else { Confirm::Open }), Do::Nothing);
    assert!(!m.running());
    assert_eq!(frames(&m, 0.3, &[done, done]), vec![Do::Nothing; 2], "nothing is copied after Cancel");
    m.start(1.0, done, false);
    assert_eq!(frames(&m, 1.0, &[done, done]), vec![Do::Nothing, copy(2)]);
    assert_eq!(m.step(1.2, done, |w| if w == Window::Copying { Confirm::Cancel } else { Confirm::Open }), Do::Nothing);
    assert!(m.running(), "the server is already making it");
}

#[test]
fn the_answer_opens_the_copy_or_says_what_happened() {
    let done = page("f", Saves::Done, 2);
    let asked = || {
        let m = started(false);
        assert_eq!(frames(&m, 0.0, &[done, done]), vec![Do::Nothing, copy(1)]);
        m
    };
    let name = || "Copy of plan.pptx".to_string();
    let m = asked();
    assert_eq!(m.answered(1, made(Some("c"), false)), Heard::Open { id: "c".into(), name: name() });
    assert!(!m.running());
    // Newer than the page: told first, opened by the person.
    assert_eq!(asked().answered(1, made(Some("c"), true)), Heard::Offer { id: "c".into(), name: name(), newer: true });
    assert_eq!(asked().answered(1, Err("No copy made: full.".into())), Heard::Say("No copy made: full.".into()));
    let Heard::Say(big) = asked().answered(1, made(None, false)) else { panic!("a big file is said") };
    assert!(big.contains("being made") && !big.contains("newer"), "{big}");
    let Heard::Say(big) = asked().answered(1, made(None, true)) else { panic!("a big file is said") };
    assert!(big.contains("being made") && big.contains("newer changes"), "{big}");
}

#[test]
fn a_late_answer_is_offered_and_a_late_no_is_not_said_twice() {
    let done = page("f", Saves::Done, 2);
    let late = || {
        let m = started(false);
        assert_eq!(frames(&m, 0.0, &[done, done]), vec![Do::Nothing, copy(1)]);
        assert_eq!(m.step(20.0, done, open), Do::Nothing);
        let Do::Stop(why) = m.step(20.2, done, open) else { panic!("a limit") };
        assert!(why.contains("may have been made or not"), "{why}");
        m
    };
    let offer = Heard::Offer { id: "c".into(), name: "Copy of plan.pptx".into(), newer: false };
    assert_eq!(late().answered(1, made(Some("c"), false)), offer, "no tab opens long after the click");
    assert_eq!(late().answered(1, Err("No copy made: full.".into())), Heard::Nothing);
    // The first one's answer comes while the second one runs.
    let m = late();
    m.start(21.0, done, false);
    assert_eq!(frames(&m, 21.0, &[done, done]), vec![Do::Nothing, copy(2)]);
    assert_eq!(m.answered(1, made(Some("c"), false)), offer);
    assert!(m.running(), "the second is still waited for");
    assert_eq!(m.answered(2, made(Some("d"), false)), Heard::Open { id: "d".into(), name: "Copy of plan.pptx".into() });
}

#[test]
fn the_servers_answer_in_words() {
    let of = |code: u16, body: &str| answer(Ok((code, body.as_bytes().to_vec())));
    let id = r#"{"id":"c","name":"Copy of plan.pptx"}"#;
    assert_eq!(of(200, id), made(Some("c"), false));
    assert_eq!(of(200, r#"{"id":"c","name":"Copy of plan.pptx","newer":true}"#), made(Some("c"), true));
    let job = of(200, r#"{"moving":true,"job":"j1","newer":true}"#).unwrap();
    assert_eq!((job.id, job.newer), (None, true));
    for (code, body, words) in [
        (401, "{}", "signed out"),
        (403, r#"{"error":"You can't add files there"}"#, "You can't add files there"),
        (404, r#"{"error":"no such file"}"#, "deleted, or you can't open it"),
        (409, r#"{"error":"This folder is being moved"}"#, "This folder is being moved"),
        (starbase_design::page_person::STATUS, "{}", starbase_design::ui::not_open::SOMEBODY_ELSE),
        (507, r#"{"error":"The disk is full"}"#, "The disk is full"),
        (200, "<html>sign in here</html>", starbase_design::browser_file::FOREIGN),
        (200, "{}", starbase_design::browser_file::FOREIGN),
    ] {
        let why = of(code, body).unwrap_err();
        assert!(why.starts_with("No copy made") && why.contains(words), "{code}: {why}");
    }
    for unknown in [of(502, "<html>Bad gateway</html>"), of(500, ""), answer(Err("failed to fetch".into()))] {
        assert!(unknown.unwrap_err().contains("may have been made or not"));
    }
}

#[test]
fn who_may_choose_it() {
    assert!(may(Shown::Live, false, false, "v1"));
    assert!(!may(Shown::Live, true, false, "v1"), "an older version in the history panel");
    assert!(!may(Shown::Live, false, true, "v1"), "being moved");
    assert!(!may(Shown::Live, false, false, ""), "not opened yet");
    for shown in [Shown::Older { restored: false }, Shown::Older { restored: true }, Shown::Returning { restored: false }, Shown::NotOpened] {
        assert!(!may(shown, false, false, "v1"), "{shown:?}");
    }
}

const ROW: [&str; 1] = ["File"];

fn choose(h: &mut Deck) {
    open_menu(h, &ROW);
    row(h, menus::MAKE_COPY.name).click();
    steps(h, 2);
}

fn greyed(h: &mut Deck) -> bool {
    use egui_kittest::kittest::NodeT;
    steps(h, 2);
    open_menu(h, &ROW);
    let grey = row(h, menus::MAKE_COPY.name).accesskit_node().is_disabled();
    steps(h, 1);
    h.get_by_label(ROW[0]).click();
    steps(h, 2);
    let (State { app, shell }, d) = h.state_mut();
    assert_eq!(shell.allowed(app, Some(&*d), "slides.makeCopy"), !grey, "the row and the command say the same");
    grey
}

fn said(h: &Deck) -> String {
    message_bar::current(&h.ctx).map(|m| m.text).unwrap_or_default()
}

fn has(h: &Deck, target: &str) -> bool {
    crate::shell::targets(&h.ctx).get(target).is_some()
}

#[test]
fn the_row_is_for_everybody_who_sees_the_file_itself() {
    for view_only in [false, true] {
        let mut h = harness_on_server(view_only);
        assert!(!greyed(&mut h), "view only: {view_only}");
        h.state_mut().1.moving = true;
        assert!(greyed(&mut h), "being moved");
        h.state_mut().1.moving = false;
        h.state().1.older.set(true);
        assert!(greyed(&mut h), "an older version is shown");
        h.state().1.older.set(false);
        assert!(!greyed(&mut h), "and back");
        h.state().1.opening.set(true);
        steps(&mut h, 2);
        let (State { app, shell }, d) = h.state_mut();
        assert!(!shell.allowed(app, Some(&*d), "slides.makeCopy"), "not opened yet");
        assert!(shell.command(app, Some(&*d), "slides.makeCopy", json!({})).is_err());
        assert!(!h.state().1.copy.steps.running());
    }
    let mut h = harness_on_server(false);
    let (State { app, shell }, _) = h.state_mut();
    assert!(!shell.allowed(app, None, "slides.makeCopy"), "no server, nothing to copy there");
}

#[test]
fn the_row_asks_for_a_copy_of_the_open_file_and_shows_what_it_waits_for() {
    let mut h = ready();
    h.state().1.copy.saves.set(Saves::Coming);
    let before = slides(&h);
    choose(&mut h);
    assert!(h.query_by_label_contains("Saving your last changes first").is_some());
    assert!(has(&h, "copy:cancel"));
    // The window is over the page: a key there would be missing in the copy.
    h.input_mut().events.push(egui::Event::Text("x".into()));
    crate::help_menu_tests::press(&mut h, "Delete");
    assert_eq!(slides(&h), before);
    assert!(h.state().1.copy.asked.borrow().is_empty());
    h.state().1.copy.saves.set(Saves::Done);
    steps(&mut h, 4);
    assert_eq!(*h.state().1.copy.asked.borrow(), [("f1".to_string(), 1)]);
    assert!(h.query_by_label_contains("Making a copy").is_some() && !has(&h, "copy:cancel"));
    let ctx = h.ctx.clone();
    h.state().1.copy_answer(&ctx, 1, Ok((200, br#"{"id":"c1","name":"Copy of plan.pptx"}"#.to_vec())));
    steps(&mut h, 3);
    assert_eq!(*h.state().1.copy.tabs.borrow(), ["c1"]);
    assert!(h.query_by_label_contains("Making a copy").is_none());
    assert_eq!(said(&h), "", "the copy is on the screen");
}

#[test]
fn cancel_in_the_window_makes_no_copy() {
    let mut h = ready();
    h.state().1.copy.saves.set(Saves::Coming);
    choose(&mut h);
    h.get_by_label("Cancel").click();
    steps(&mut h, 2);
    h.state().1.copy.saves.set(Saves::Done);
    steps(&mut h, 4);
    assert!(h.state().1.copy.asked.borrow().is_empty() && !has(&h, "copy:cancel"));
}

#[test]
fn a_conflict_while_saving_is_said_and_nothing_is_copied() {
    let mut h = ready();
    h.state().1.copy.saves.set(Saves::Coming);
    choose(&mut h);
    h.state().1.copy.beside.set(1);
    h.state().1.copy.saves.set(Saves::Done);
    steps(&mut h, 4);
    assert!(h.state().1.copy.asked.borrow().is_empty());
    assert!(said(&h).contains("saved in another file"), "{}", said(&h));
}

fn answered(h: &mut Deck, number: u32, body: &str) {
    let ctx = h.ctx.clone();
    h.state().1.copy_answer(&ctx, number, Ok((200, body.as_bytes().to_vec())));
    steps(h, 3);
}

#[test]
fn a_blocked_tab_is_offered_and_open_takes_the_latest() {
    let mut h = ready();
    h.state().1.copy.blocked.set(true);
    for (number, id) in [(1, "c1"), (2, "c2")] {
        choose(&mut h);
        steps(&mut h, 3);
        answered(&mut h, number, &format!(r#"{{"id":"{id}","name":"Copy {number}.pptx"}}"#));
        assert_eq!(said(&h), format!("Made \u{201c}Copy {number}\u{201d}."));
    }
    h.get_by_label("Open").click();
    steps(&mut h, 3);
    assert_eq!(*h.state().1.copy.tabs.borrow(), ["c2"]);
}

#[test]
fn a_copy_with_newer_changes_is_told_and_opened_by_the_person() {
    let mut h = ready();
    choose(&mut h);
    steps(&mut h, 3);
    answered(&mut h, 1, r#"{"id":"c1","name":"Copy of plan.pptx","newer":true}"#);
    assert!(h.state().1.copy.tabs.borrow().is_empty(), "not behind the person's back");
    let bar = message_bar::current(&h.ctx).expect("a message");
    assert!(bar.text.starts_with("Made \u{201c}Copy of plan\u{201d}.") && bar.text.contains("newer changes than this page shows"), "{}", bar.text);
    assert!(bar.until.is_infinite(), "until it is closed");
    h.get_by_label("Open").click();
    steps(&mut h, 3);
    assert_eq!(*h.state().1.copy.tabs.borrow(), ["c1"]);
}

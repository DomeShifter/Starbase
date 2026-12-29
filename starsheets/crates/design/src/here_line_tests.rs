//! Card 661: the line of a page of Docs or Slides that tells who else has the file open.

use super::here_line::{Line, Sock, Step, with};
use super::ui::Look;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const PAGE: &str = "p1";
const ME: Option<&str> = Some("zoe");

fn people(who: &[(&str, &str, bool)]) -> String {
    let one = |(name, can, typing): &(&str, &str, bool)| serde_json::json!({"username": name.to_lowercase(), "name": name, "colour": "#336699", "can": can, "typing": typing});
    serde_json::json!({"people": who.iter().map(one).collect::<Vec<_>>()}).to_string()
}

/// A line that said hello at 0 s.
fn open() -> Line {
    let mut l = Line::default();
    assert_eq!(l.step(0.0, Sock::None, Some("f1"), PAGE, ME, false), Step::Connect);
    assert_eq!(l.step(0.1, Sock::Opening, Some("f1"), PAGE, ME, true), Step::Nothing);
    let Step::Send(hello) = l.step(0.2, Sock::Open, Some("f1"), PAGE, ME, false) else { panic!("no hello") };
    let hello: serde_json::Value = serde_json::from_str(&hello).unwrap();
    assert_eq!(hello, serde_json::json!({"here": 1, "file": "f1", "page": "p1", "as": "zoe"}));
    l
}

#[test]
fn a_page_without_a_file_opens_no_line() {
    let mut l = Line::default();
    assert_eq!(l.step(0.0, Sock::None, None, PAGE, ME, true), Step::Nothing);
    assert_eq!(l.wait(0.0, Sock::None, true), None, "and doesn't wake the page");
}

#[test]
fn typing_is_said_while_something_is_unsaved_and_not_at_every_key() {
    let mut l = open();
    let mut said = Vec::new();
    for tenth in 3..1000 {
        let now = f64::from(tenth) / 10.0;
        l.heard(now, r#"{"beat":1}"#);
        // Unsaved from 10 s to 70 s.
        match l.step(now, Sock::Open, Some("f1"), PAGE, ME, (100..700).contains(&tenth)) {
            Step::Nothing => {}
            Step::Send(t) if t == r#"{"typing":true}"# => said.push(now),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(said, [10.0, 35.0, 60.0]);
}

#[test]
fn who_is_here_goes_with_the_line_and_comes_back() {
    let mut l = open();
    assert!(l.heard(1.0, &people(&[("Ada", "edit", false)])));
    assert!(!l.heard(2.0, &people(&[("Ada", "edit", false)])), "nothing new: the page isn't drawn again");
    assert!(!l.heard(30.0, r#"{"beat":1}"#));
    assert_eq!(l.step(104.0, Sock::Open, Some("f1"), PAGE, ME, false), Step::Nothing);
    // A laptop that slept: the browser still calls the socket open.
    assert_eq!(l.step(105.0, Sock::Open, Some("f1"), PAGE, ME, false), Step::Close);
    assert!(l.people().is_empty(), "not known any more");
    assert_eq!(l.step(105.5, Sock::None, Some("f1"), PAGE, ME, false), Step::Nothing);
    assert_eq!(l.step(106.0, Sock::None, Some("f1"), PAGE, ME, false), Step::Connect);
    assert!(matches!(l.step(106.1, Sock::Open, Some("f1"), PAGE, ME, false), Step::Send(_)), "says again which file");
}

#[test]
fn a_server_without_it_is_asked_ever_less_often() {
    let mut l = Line::default();
    let (mut now, mut tries) = (0.0, 0);
    while now < 3600.0 {
        if l.step(now, Sock::None, Some("f1"), PAGE, ME, false) == Step::Connect {
            tries += 1;
            assert_eq!(l.step(now, Sock::Closed, Some("f1"), PAGE, ME, false), Step::Close);
        }
        now += l.wait(now, Sock::None, false).unwrap().max(0.1);
    }
    assert!((30..=40).contains(&tries), "{tries} an hour");
}

#[test]
fn who_is_refused_sees_nobody_and_asks_again_later() {
    for why in ["no_access", "other_person", "old"] {
        let mut l = open();
        l.heard(1.0, &people(&[("Ada", "edit", true)]));
        assert!(l.heard(2.0, &format!(r#"{{"{why}":true}}"#)), "{why}");
        assert!(l.people().is_empty() && l.words().is_none(), "{why}");
        assert_eq!(l.step(2.1, Sock::Closed, Some("f1"), PAGE, ME, false), Step::Close);
        assert_eq!(l.step(100.0, Sock::None, Some("f1"), PAGE, ME, false), Step::Nothing, "{why}");
        assert_eq!(l.step(123.0, Sock::None, Some("f1"), PAGE, ME, false), Step::Connect, "{why}: access may be given back");
    }
}

#[test]
fn the_network_coming_back_ends_the_wait_but_not_that_of_a_refusal() {
    let mut l = Line::default();
    let mut now = 0.0;
    while l.wait(now, Sock::None, false).is_none_or(|w| w < 100.0) {
        now += l.wait(now, Sock::None, false).unwrap_or(0.0);
        assert_eq!(l.step(now, Sock::None, Some("f1"), PAGE, ME, false), Step::Connect);
        assert_eq!(l.step(now, Sock::Closed, Some("f1"), PAGE, ME, false), Step::Close);
    }
    assert_eq!(l.step(now + 1.0, Sock::None, Some("f1"), PAGE, ME, false), Step::Nothing);
    l.online();
    assert_eq!(l.step(now + 1.0, Sock::None, Some("f1"), PAGE, ME, false), Step::Connect);
    for why in ["no_access", "other_person", "old"] {
        let mut l = open();
        l.heard(2.0, &format!(r#"{{"{why}":true}}"#));
        assert_eq!(l.step(2.1, Sock::Closed, Some("f1"), PAGE, ME, false), Step::Close);
        l.online();
        assert_eq!(l.step(100.0, Sock::None, Some("f1"), PAGE, ME, false), Step::Nothing, "{why}");
    }
}

#[test]
fn another_file_on_the_page_starts_afresh() {
    let mut l = open();
    l.heard(1.0, &people(&[("Ada", "edit", true)]));
    assert_eq!(l.step(2.0, Sock::Open, Some("f2"), PAGE, ME, false), Step::Close);
    assert!(l.people().is_empty());
    assert_eq!(l.step(2.1, Sock::None, Some("f2"), PAGE, ME, false), Step::Connect);
}

#[test]
fn the_line_names_who_is_editing_and_only_them() {
    let copy = " If you both type, one of you may get a copy.";
    let all = " If you all type, some of you may get a copy.";
    let mut l = open();
    let mut says = |who: &[(&str, &str, bool)]| {
        l.heard(1.0, &people(who));
        l.words()
    };
    assert_eq!(says(&[]), None);
    assert_eq!(says(&[("Ada", "edit", false), ("Ben", "view", false)]), None, "having it open is not editing");
    assert_eq!(says(&[("Ada", "edit", true), ("Ben", "edit", false)]), Some(format!("Ada is editing this too.{copy}")));
    assert_eq!(says(&[("Ada", "edit", true), ("Ben", "edit", true)]), Some(format!("Ada and Ben are editing this too.{all}")));
    assert_eq!(
        says(&[("Ada", "edit", true), ("Ben", "edit", true), ("Cy", "edit", true)]),
        Some(format!("Ada and 2 others are editing this too.{all}"))
    );
    let two =
        r##"{"people":[{"username":"ann1","name":"Ann","can":"edit","typing":true},{"username":"ann2","name":"Ann","can":"view","typing":false}]}"##;
    l.heard(1.0, two);
    assert_eq!(l.words(), Some(format!("Ann (ann1) is editing this too.{copy}")));
    // Word for word what the real server sent a page of Docs (recorded by testing/card661-docs-slides-input.py).
    l.heard(1.0, r##"{"people":[{"can":"edit","colour":"#B06000","name":"Ada","typing":true,"username":"ada"}]}"##);
    assert_eq!(l.words(), Some(format!("Ada is editing this too.{copy}")));
    assert_eq!((l.people()[0].username.as_str(), l.people()[0].colour.as_str()), ("ada", "#B06000"));
    // Without sign-in: perhaps your own other tab.
    l.heard(1.0, r#"{"people":[{"username":"","name":"Guest 2","can":"edit","typing":true}]}"#);
    assert_eq!(l.words(), Some(format!("This is also being edited in another tab or by someone else.{copy}")));
}

#[test]
fn once_closed_it_stays_away_for_those_it_named_until_nobody_is_editing() {
    let mut l = open();
    l.heard(1.0, &people(&[("Ada", "edit", true)]));
    l.close();
    l.heard(2.0, &people(&[("Ada", "edit", true), ("Ben", "edit", false)]));
    assert_eq!(l.words(), None);
    // The line itself going and coming back is not the end of the editing.
    assert_eq!(l.step(3.0, Sock::Closed, Some("f1"), PAGE, ME, false), Step::Close);
    l.heard(4.0, &people(&[("Ada", "edit", true)]));
    assert_eq!(l.words(), None);
    // Somebody who wasn't named then: said, with everybody who is editing now.
    l.heard(5.0, &people(&[("Ada", "edit", true), ("Ben", "edit", true)]));
    assert!(l.words().is_some_and(|w| w.starts_with("Ada and Ben are editing this too.")), "{:?}", l.words());
    l.close();
    l.heard(6.0, &people(&[("Ada", "edit", false), ("Ben", "edit", true)]));
    assert_eq!(l.words(), None);
    l.heard(7.0, &people(&[("Ada", "edit", false)]));
    l.heard(8.0, &people(&[("Ada", "edit", true)]));
    assert!(l.words().is_some());
}

/// Without sign-in the words name nobody, so another page brings nothing new.
#[test]
fn once_closed_without_sign_in_another_guest_does_not_bring_it_back() {
    let guests = |n: usize| {
        let one = |i: usize| serde_json::json!({"username": "", "name": format!("Guest {i}"), "can": "edit", "typing": true});
        serde_json::json!({"people": (1..=n).map(one).collect::<Vec<_>>()}).to_string()
    };
    let mut l = open();
    l.heard(1.0, &guests(1));
    assert!(l.words().is_some());
    l.close();
    l.heard(2.0, &guests(2));
    assert_eq!(l.words(), None);
}

/// The server takes a hello without a name for somebody else's when people sign in, and turns the page away.
#[test]
fn it_says_hello_only_once_it_knows_whose_page_this_is() {
    let mut l = Line::default();
    for tenth in 0..200 {
        assert_eq!(l.step(f64::from(tenth) / 10.0, Sock::None, Some("f1"), PAGE, None, true), Step::Nothing);
    }
    assert_eq!(l.wait(20.0, Sock::None, true), None, "and doesn't wake the page for it");
    // The first reply came late: at once.
    assert_eq!(l.step(20.1, Sock::None, Some("f1"), PAGE, ME, false), Step::Connect);
    let Step::Send(hello) = l.step(20.2, Sock::Open, Some("f1"), PAGE, ME, false) else { panic!("no hello") };
    assert!(hello.contains(r#""as":"zoe""#), "{hello}");
    // Known to be nobody: people don't sign in here.
    let mut l = Line::default();
    assert_eq!(l.step(0.0, Sock::None, Some("f1"), PAGE, Some(""), false), Step::Connect);
    let Step::Send(hello) = l.step(0.1, Sock::Open, Some("f1"), PAGE, Some(""), false) else { panic!("no hello") };
    assert!(hello.contains(r#""as":"""#), "{hello}");
}

#[test]
fn another_person_starts_at_once_and_not_after_the_wait_of_a_refusal() {
    let mut l = open();
    l.heard(1.0, &people(&[("Ada", "edit", true)]));
    l.close();
    l.heard(1.5, r#"{"other_person":true}"#);
    assert_eq!(l.step(2.0, Sock::Closed, Some("f1"), PAGE, ME, false), Step::Close);
    assert_eq!(l.step(3.0, Sock::None, Some("f1"), PAGE, ME, false), Step::Nothing, "the same person waits");
    assert_eq!(l.step(3.1, Sock::None, Some("f1"), PAGE, Some("ada"), false), Step::Connect);
    // With the line still open: it is the other one's, and so is what it said.
    let mut l = open();
    l.heard(1.0, &people(&[("Ada", "edit", true)]));
    assert_eq!(l.step(2.0, Sock::Open, Some("f1"), PAGE, Some("ada"), false), Step::Close);
    assert!(l.people().is_empty());
    assert_eq!(l.step(2.1, Sock::None, Some("f1"), PAGE, Some("ada"), false), Step::Connect);
}

/// Drawn: on one row at 1200 px, only for who may type, and its × closes it.
#[test]
fn the_line_shows_under_the_toolbar_and_closes() {
    for may_edit in [false, true] {
        with(|l| {
            *l = open();
            l.heard(1.0, &people(&[("Ada", "edit", true)]));
        });
        let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_ui_state(
            move |ui, at: &mut Vec<(String, egui::Rect)>| *at = super::here_line::bar(ui.ctx(), &Look::LIGHT, may_edit, 96.0),
            Vec::new(),
        );
        h.run();
        let words = "Ada is editing this too. If you both type, one of you may get a copy.";
        assert_eq!(h.query_by_label(words).is_some(), may_edit);
        if !may_edit {
            continue;
        }
        let bar = h.state()[0].1;
        assert!(bar.top() >= 96.0 && bar.height() < 60.0 && (bar.center().x - 600.0).abs() < 1.0, "{bar:?}");
        h.get_by_label("\u{00D7}").click();
        h.run();
        assert!(h.query_by_label(words).is_none());
    }
}

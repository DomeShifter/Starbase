#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]
use egui::{Event, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::*;

const THINGS: [Thing; 5] = [Thing::Spreadsheet, Thing::Document, Thing::Presentation, Thing::Board, Thing::Notebook];

struct Shown {
    thing: Thing,
    why: Why,
    keeps_trying: bool,
    kept: Vec<KeptHere>,
    dark: bool,
    pressed: Vec<Act>,
    targets: Vec<(String, Rect)>,
}

fn window(thing: Thing, why: Why, keeps_trying: bool, kept: Vec<KeptHere>, dark: bool, size: (f32, f32)) -> Harness<'static, Shown> {
    let mut h = Harness::builder().with_size(vec2(size.0, size.1)).build_ui_state(
        |ui, s: &mut Shown| {
            let page = NotOpen { thing: s.thing, why: &s.why, keeps_trying: s.keeps_trying, kept: &s.kept };
            let (pressed, targets) = not_open_page(ui, Look::pick(s.dark), &page);
            s.pressed.extend(pressed);
            s.targets = targets;
        },
        Shown { thing, why, keeps_trying, kept, dark, pressed: Vec::new(), targets: Vec::new() },
    );
    h.run_steps(3);
    h
}

fn click(h: &mut Harness<'static, Shown>, name: &str) {
    let at: Pos2 = h.state().targets.iter().find(|t| t.0 == name).unwrap_or_else(|| panic!("no {name}")).1.center();
    h.event(Event::PointerMoved(at));
    h.step();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
}

#[test]
fn gone_and_not_shared_read_the_same_and_claim_neither() {
    // What the server says of either must not reach the page: it could tell that a file exists.
    let gone = Why::refused(404, "no such file");
    let kept_out = Why::refused(403, "You don't have access to that.");
    assert_eq!(gone, kept_out);
    for thing in THINGS {
        let line = gone.line(thing);
        assert!(line.contains("may have been deleted") && line.contains("isn't shared with you"), "{line}");
        assert!(!line.contains("no such file") && !line.contains("access"), "{line}");
    }
}

#[test]
fn only_a_sure_answer_says_it_may_be_deleted() {
    for why in
        [Why::Away, Why::refused(500, "x"), Why::refused(503, "x"), Why::refused(429, "x"), Why::refused(401, "x"), Why::SomebodyElse, Why::Damaged]
    {
        for thing in THINGS {
            assert!(!why.line(thing).contains("deleted"), "{why:?}");
        }
    }
    assert!(Why::refused(500, "the disk is full").line(Thing::Document).contains("the disk is full"));
}

#[test]
fn the_buttons_fit_the_reason() {
    let names = |thing, why, keeps| {
        let h = window(thing, why, keeps, Vec::new(), false, (1200.0, 700.0));
        h.state().targets.iter().skip(1).map(|t| t.0.trim_start_matches("page:not-open:").to_string()).collect::<Vec<_>>()
    };
    for thing in [Thing::Spreadsheet, Thing::Document, Thing::Presentation] {
        assert_eq!(names(thing, Why::NotHere, false), ["home", "again", "new"], "{thing:?}");
        assert_eq!(names(thing, Why::Damaged, false), ["home", "new"], "{thing:?}");
        assert_eq!(names(thing, Why::Away, false), ["again", "home"], "{thing:?}");
        assert_eq!(names(thing, Why::Away, true), ["home"], "it asks again by itself");
        assert_eq!(names(thing, Why::SomebodyElse, false), ["again", "home"], "{thing:?}");
    }
    for thing in [Thing::Board, Thing::Notebook] {
        assert_eq!(names(thing, Why::NotHere, false), ["home", "again"], "{thing:?}");
    }
}

#[test]
fn every_button_answers_and_stays_in_the_window_light_and_dark() {
    let kept = vec![KeptHere::Copy("Your unsent changes, up to 14:05".into()), KeptHere::Text("half a sentence".into())];
    for dark in [false, true] {
        let size = (1200.0, 700.0);
        let mut h = window(Thing::Document, Why::NotHere, false, kept.clone(), dark, size);
        for (name, r) in &h.state().targets {
            assert!(Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1)).contains_rect(*r), "{name} {r:?}");
        }
        assert!(h.query_by_label("This document isn't open").is_some());
        assert!(h.query_by_label("half a sentence").is_some(), "kept words can be read");
        for (name, act) in [("home", Act::Home), ("again", Act::Again), ("new", Act::New), ("kept:0", Act::Download(0))] {
            click(&mut h, &format!("page:not-open:{name}"));
            assert_eq!(std::mem::take(&mut h.state_mut().pressed), [act]);
        }
    }
}

#[test]
fn nothing_is_said_of_kept_words_when_there_are_none() {
    let h = window(Thing::Document, Why::NotHere, false, Vec::new(), false, (1200.0, 700.0));
    assert!(h.query_by_label_contains("Kept in this browser").is_none());
    let h = window(Thing::Document, Why::Away, true, Vec::new(), false, (1200.0, 700.0));
    assert!(h.query_by_label_contains("keeps trying").is_some());
}

#[test]
fn many_kept_copies_can_all_be_reached() {
    let kept = (0..20).map(|i| KeptHere::Copy(format!("copy {i}"))).collect();
    let mut h = window(Thing::Document, Why::NotHere, false, kept, false, (1200.0, 700.0));
    h.event(Event::PointerMoved(Pos2::new(600.0, 400.0)));
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -5000.0),
        phase: egui::TouchPhase::Move,
        modifiers: Default::default(),
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(30);
    click(&mut h, "page:not-open:kept:19");
    assert_eq!(h.state().pressed, [Act::Download(19)]);
}

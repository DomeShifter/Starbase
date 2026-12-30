//! Card 619: the line spacing menu, the same in the toolbar and in Format, driven as a person would.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::json;
use wordcraft_doc::StoryRef;
use wordcraft_doc::props::LineSpacing;

use crate::shell_tests::{Win, body_text, keys, run, steps, type_text, window};

const FIELD: &str = "Custom line spacing";
const CHOICES: [(&str, f32); 8] =
    [("Single", 1.0), ("1.15", 1.15), ("1.25", 1.25), ("1.5", 1.5), ("1.75", 1.75), ("Double", 2.0), ("2.5", 2.5), ("Triple", 3.0)];

/// Two ways to the same menu.
#[derive(Clone, Copy, Debug)]
enum Place {
    Toolbar,
    Format,
}
const PLACES: [Place; 2] = [Place::Toolbar, Place::Format];

fn click(h: &mut Harness<'static, Win>, label: &str) {
    h.get(By::new().label(label)).click();
    steps(h, 3);
}

fn open(h: &mut Harness<'static, Win>, place: Place) {
    if let Place::Format = place {
        click(h, "Format");
        // The toolbar's button has the same name: the menu's row is the lower one.
        let rows = h.query_all(By::new().label("Line and paragraph spacing"));
        rows.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap().click();
        steps(h, 3);
    } else {
        click(h, "Line and paragraph spacing");
    }
    assert!(is_open(h), "{place:?}: the menu is open");
}

fn is_open(h: &Harness<'static, Win>) -> bool {
    h.query(By::new().label(FIELD)).is_some()
}

/// Each paragraph's line spacing, its style's included.
fn spacings(h: &Harness<'static, Win>) -> Vec<LineSpacing> {
    let doc = &h.state().app.session.doc;
    let paras = doc.story(StoryRef::Body).unwrap().iter().filter_map(|b| b.as_para());
    paras.map(|p| doc.styles.resolve_para(&p.props).line_spacing).collect()
}

fn ticked(h: &Harness<'static, Win>) -> Vec<&'static str> {
    let on = |l: &str| h.get(By::new().role(Role::Button).label(l)).accesskit_node().toggled() == Some(Toggled::True);
    CHOICES.iter().map(|(l, _)| *l).filter(|l| on(l)).collect()
}

fn field(h: &Harness<'static, Win>) -> String {
    h.get(By::new().label(FIELD)).value().unwrap_or_default()
}

fn enter(h: &mut Harness<'static, Win>, text: &str) {
    h.get(By::new().label(FIELD)).focus();
    steps(h, 2);
    keys(h, Modifiers::COMMAND, Key::A);
    type_text(h, text);
    keys(h, Modifiers::NONE, Key::Enter);
}

/// "one" and "two", both selected, on single spacing.
fn two_paragraphs() -> Harness<'static, Win> {
    let mut h = window(1440.0);
    type_text(&mut h, "one");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    type_text(&mut h, "two");
    run(&mut h, "select.all", json!({}));
    run(&mut h, "para.lineSpacing", json!({"value": 1.0}));
    h
}

/// The same with "two" on another spacing.
fn mixed(second: serde_json::Value) -> Harness<'static, Win> {
    let mut h = two_paragraphs();
    keys(&mut h, Modifiers::COMMAND, Key::End);
    run(&mut h, "para.lineSpacing", second);
    run(&mut h, "select.all", json!({}));
    h
}

#[test]
fn every_choice_sets_both_paragraphs_and_is_ticked_in_both_places() {
    for place in PLACES {
        let mut h = two_paragraphs();
        for (label, v) in CHOICES.into_iter().rev() {
            open(&mut h, place);
            click(&mut h, label);
            assert!(!is_open(&h), "{place:?}: a choice closes the menu");
            assert_eq!(spacings(&h), [LineSpacing::Multiple(v); 2], "{place:?} {label}");
            open(&mut h, place);
            assert_eq!(ticked(&h), [label], "{place:?}");
            keys(&mut h, Modifiers::NONE, Key::Escape);
            assert!(!is_open(&h), "{place:?}: Escape closes the menu");
        }
    }
}

#[test]
fn a_typed_value_applies_and_the_menu_stays_open_for_the_next() {
    for place in PLACES {
        let mut h = two_paragraphs();
        open(&mut h, place);
        h.get(By::new().label(FIELD)).click();
        steps(&mut h, 3);
        assert!(is_open(&h), "{place:?}: a click in the field keeps the menu open");
        enter(&mut h, "1,35");
        assert_eq!(spacings(&h), [LineSpacing::Multiple(1.35); 2], "{place:?}");
        assert!(is_open(&h) && ticked(&h).is_empty(), "{place:?}: open, and no choice is 1.35");
        assert_eq!(field(&h), "1.35");
        enter(&mut h, "1.25");
        assert_eq!((spacings(&h), ticked(&h)), (vec![LineSpacing::Multiple(1.25); 2], vec!["1.25"]), "{place:?}");
        // One step at a time, with the menu still open.
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        assert_eq!(spacings(&h), [LineSpacing::Multiple(1.35); 2], "{place:?}");
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        assert_eq!(spacings(&h), [LineSpacing::Multiple(1.0); 2], "{place:?}");
        keys(&mut h, Modifiers::NONE, Key::Escape);
        assert!(!is_open(&h));
        keys(&mut h, Modifiers::COMMAND, Key::End);
        type_text(&mut h, " more");
        assert!(body_text(&mut h).contains("two more"), "{place:?}: the page has the keyboard again");
    }
}

#[test]
fn plus_and_minus_apply_at_once_and_each_press_is_one_undo() {
    for place in PLACES {
        let mut h = two_paragraphs();
        open(&mut h, place);
        for label in ["Increase line spacing", "Increase line spacing", "Decrease line spacing"] {
            click(&mut h, label);
            assert!(is_open(&h), "{place:?}: the menu stays open");
        }
        assert_eq!(spacings(&h), [LineSpacing::Multiple(1.05); 2], "{place:?}");
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        assert_eq!(spacings(&h), [LineSpacing::Multiple(1.1); 2], "{place:?}");
        keys(&mut h, Modifiers::NONE, Key::Escape);
        keys(&mut h, Modifiers::COMMAND, Key::Z);
        assert_eq!(spacings(&h), [LineSpacing::Multiple(1.05); 2], "{place:?}");
    }
}

#[test]
fn a_wrong_text_changes_nothing_and_the_field_says_the_limits() {
    let mut h = two_paragraphs();
    let rev = h.state().app.session.undo_depth();
    open(&mut h, Place::Toolbar);
    for text in ["wide", "0.4", "11", ""] {
        enter(&mut h, text);
        assert!(h.query(By::new().label("Type 0.5 to 10")).is_some(), "{text:?}");
    }
    assert_eq!((spacings(&h), h.state().app.session.undo_depth()), (vec![LineSpacing::Multiple(1.0); 2], rev));
    // The next opening starts clean.
    keys(&mut h, Modifiers::NONE, Key::Escape);
    open(&mut h, Place::Toolbar);
    assert_eq!(field(&h), "1");
    assert!(h.query(By::new().label("From 0.5 to 10")).is_some());
}

#[test]
fn paragraphs_that_differ_tick_nothing_and_leave_the_field_empty() {
    let mut h = mixed(json!({"value": 2.0}));
    open(&mut h, Place::Toolbar);
    assert_eq!((ticked(&h), field(&h)), (vec![], String::new()));
    assert!(h.query(By::new().label("The paragraphs differ")).is_some());
    assert!(h.get(By::new().label("Increase line spacing")).accesskit_node().is_disabled());
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(spacings(&h), [LineSpacing::Multiple(1.0), LineSpacing::Multiple(2.0)], "looking changes nothing");
}

#[test]
fn spacing_in_points_is_said_in_points_and_left_alone() {
    for (cmd, is, words) in [
        (json!({"exactly": 14.0}), LineSpacing::Exactly(14.0), "Now exactly 14 pt"),
        (json!({"atLeast": 12.5}), LineSpacing::AtLeast(12.5), "Now at least 12.5 pt"),
    ] {
        let mut h = two_paragraphs();
        run(&mut h, "para.lineSpacing", cmd);
        open(&mut h, Place::Toolbar);
        assert_eq!((ticked(&h), field(&h)), (vec![], String::new()), "{words}");
        assert!(h.query(By::new().label(words)).is_some(), "{words}");
        h.get(By::new().label(FIELD)).focus();
        steps(&mut h, 2);
        keys(&mut h, Modifiers::NONE, Key::Enter);
        keys(&mut h, Modifiers::NONE, Key::Escape);
        assert_eq!(spacings(&h), [is; 2], "{words}: looking changes nothing");
    }
}

#[test]
fn a_word_files_own_value_is_shown_and_entering_it_again_changes_nothing() {
    let mut h = two_paragraphs();
    let word = 259.0_f32 / 240.0;
    run(&mut h, "para.lineSpacing", json!({"value": word}));
    let depth = h.state().app.session.undo_depth();
    open(&mut h, Place::Toolbar);
    assert_eq!((ticked(&h), field(&h).as_str()), (vec![], "1.08"));
    enter(&mut h, "1.08");
    assert_eq!((spacings(&h), h.state().app.session.undo_depth()), (vec![LineSpacing::Multiple(word); 2], depth));
}

#[test]
fn the_ticked_choice_again_leaves_nothing_to_undo() {
    let mut h = two_paragraphs();
    let depth = h.state().app.session.undo_depth();
    open(&mut h, Place::Toolbar);
    click(&mut h, "Single");
    assert_eq!((is_open(&h), h.state().app.session.undo_depth()), (false, depth));
}

#[test]
fn a_value_of_ones_own_survives_docx() {
    use wordcraft_engine::io::{open_bytes, save_bytes};
    let mut h = two_paragraphs();
    open(&mut h, Place::Toolbar);
    enter(&mut h, "1.35");
    let again = open_bytes("t.docx", &save_bytes("t.docx", &h.state().app.session.doc).unwrap()).unwrap();
    let paras = again.story(StoryRef::Body).unwrap().iter().filter_map(|b| b.as_para());
    let got: Vec<_> = paras.map(|p| again.styles.resolve_para(&p.props).line_spacing).collect();
    assert_eq!(got, [LineSpacing::Multiple(1.35); 2]);
}

#[test]
fn space_before_and_after_and_the_paragraph_dialog_are_in_both_places() {
    for place in PLACES {
        let mut h = two_paragraphs();
        let has = |h: &Harness<'static, Win>| {
            let p = crate::shell::selection_para(&h.state().app);
            [p.space_before > 0.0, p.space_after > 0.0]
        };
        let was = has(&h);
        for (i, side) in ["before", "after"].into_iter().enumerate() {
            open(&mut h, place);
            click(&mut h, &format!("{} space {side} paragraph", if was[i] { "Remove" } else { "Add" }));
            assert_eq!(has(&h)[i], !was[i], "{place:?} {side}");
        }
        open(&mut h, place);
        click(&mut h, "Paragraph…");
        assert!(h.state_mut().state()["dialogs"]["paragraph"].is_object(), "{place:?}: the paragraph window opens");
    }
}

/// On a small window the button is in the toolbar's "..." menu: there the menu is a submenu.
#[test]
fn the_field_works_from_the_toolbars_more_menu() {
    let mut h = window(900.0);
    type_text(&mut h, "one");
    click(&mut h, "More");
    open(&mut h, Place::Toolbar);
    click(&mut h, "Increase line spacing");
    assert!(is_open(&h), "the menu stays open");
    enter(&mut h, "2.2");
    assert_eq!(spacings(&h), [LineSpacing::Multiple(2.2)]);
}

#[test]
fn someone_who_only_views_cannot_change_it() {
    let mut h = two_paragraphs();
    crate::shell::set_mode(&mut h.state_mut().app, crate::shell::Mode::Viewing);
    steps(&mut h, 3);
    click(&mut h, "Format");
    let rows = h.query_all(By::new().label("Line and paragraph spacing"));
    rows.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap().click();
    steps(&mut h, 3);
    for label in ["Double", FIELD, "Increase line spacing"] {
        assert!(h.get(By::new().label(label)).accesskit_node().is_disabled(), "{label}");
    }
}

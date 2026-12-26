//! Card 595, part 1B: the "Fields" window with real clicks and keys.

use egui::{Key, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::{Value, json};

use super::kanban_fields_window::{self, FieldsWindow};
use super::kanban_model::Board;
use super::kanban_model::tags::{self, At};
use super::kanban_tags_tests::{click, file, keys, mouse, sample, seen, spot};

const NOW: &str = "2026-03-03T00:00:00Z";

struct State {
    board: Board,
    window: Option<FieldsWindow>,
    changed: usize,
}

fn open(board: Board) -> Harness<'static, State> {
    let state = State { board, window: Some(FieldsWindow::default()), changed: 0 };
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, s: &mut State| {
            if let Some(w) = &mut s.window {
                let out = w.show(ui.ctx(), &mut s.board, NOW);
                s.changed += usize::from(out.changed);
                if out.close {
                    s.window = None;
                }
            }
        },
        state,
    );
    h.run_steps(4);
    h
}

fn field(h: &Harness<'_, State>, i: usize) -> Value {
    file(&h.state().board)["fields"][i].clone()
}

fn tag_names(h: &Harness<'_, State>, i: usize) -> Vec<String> {
    field(h, i)["options"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

/// An empty board: New field, name, type, then tag after tag with Enter alone.
#[test]
fn a_field_and_its_tags_are_made_in_one_go() {
    let mut h = open(Board::default());
    click(&mut h, "kanban:new-field");
    keys(&mut h, "Place", None);
    click(&mut h, "kanban:new-field:Multi-select");
    click(&mut h, "kanban:new-field-add");
    keys(&mut h, "Drive", Some(Key::Enter));
    keys(&mut h, "Docs", Some(Key::Enter));
    keys(&mut h, "", Some(Key::Enter));
    assert_eq!((field(&h, 0)["name"].clone(), field(&h, 0)["kind"].clone()), (json!("Place"), json!("multi")));
    assert_eq!(tag_names(&h, 0), ["Drive", "Docs"], "each once, and no empty one");
    click(&mut h, "kanban:fields-done");
    assert!(h.state().window.is_none());
}

#[test]
fn a_name_is_taken_by_enter_by_leaving_and_by_done() {
    let mut h = open(sample());
    click(&mut h, "kanban:field-open:Stage");
    for (how, name) in [("enter", "Making"), ("leave", "Made"), ("done", "Doing")] {
        let old = tag_names(&h, 0)[0].clone();
        click(&mut h, &format!("kanban:tag-row:{old}"));
        h.input_mut().events.push(egui::Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        });
        keys(&mut h, name, (how == "enter").then_some(Key::Enter));
        match how {
            "leave" => click(&mut h, "kanban:field-name"),
            "done" => click(&mut h, "kanban:fields-done"),
            _ => {}
        }
        assert_eq!(tag_names(&h, 0)[0], name, "{how}");
    }
    assert!(h.state().window.is_none());
}

/// A name that is there already: said, the window stays, and Escape gives the old name back.
#[test]
fn a_name_that_cannot_be_used_keeps_the_window_open() {
    let mut h = open(sample());
    click(&mut h, "kanban:field-open:Place");
    click(&mut h, "kanban:add-tag");
    keys(&mut h, "drive", None);
    click(&mut h, "kanban:fields-done");
    let state = |h: &Harness<'_, State>| h.state().window.as_ref().map(FieldsWindow::state).unwrap_or_default();
    assert_eq!(state(&h)["said"], "There is already a tag \u{201c}drive\u{201d}.");
    assert_eq!(h.state().changed, 0);
    // The box still has the keys, so it can be put right by typing on.
    keys(&mut h, "way", Some(Key::Enter));
    assert_eq!(tag_names(&h, 1).last().unwrap(), "driveway");
    keys(&mut h, "docs", None);
    click(&mut h, "kanban:fields-done");
    keys(&mut h, "", Some(Key::Escape));
    assert_eq!((state(&h)["typing"].clone(), state(&h)["said"].clone()), (Value::Null, json!("")));
    keys(&mut h, "", Some(Key::Escape));
    assert!(h.state().window.is_none(), "the next Escape closes the window");
}

#[test]
fn deleting_asks_when_cards_have_it_and_it_comes_back() {
    let mut h = open(sample());
    click(&mut h, "kanban:field-open:Place");
    click(&mut h, "kanban:tag-delete:Docs");
    assert_eq!(field(&h, 1)["options"][2]["deleted"], NOW, "on no card: at once");
    click(&mut h, "kanban:tag-delete:Drive");
    click(&mut h, "kanban_field_delete:cancel");
    assert!(field(&h, 1)["options"][0].get("deleted").is_none());
    click(&mut h, "kanban:delete-field");
    click(&mut h, "kanban_field_delete:ok");
    assert_eq!(field(&h, 1)["deleted"], NOW);
    assert!(seen(&h, "kanban:field-row:Place").is_none());
    click(&mut h, "kanban:fields-deleted");
    click(&mut h, "kanban:restore:Place");
    click(&mut h, "kanban:deleted-back");
    assert!(field(&h, 1).get("deleted").is_none() && seen(&h, "kanban:field-row:Place").is_some());
}

#[test]
fn colour_stand_out_and_front_are_one_click() {
    let mut h = open(sample());
    click(&mut h, "kanban:field-open:Stage");
    click(&mut h, "kanban:tag-colour:In review");
    click(&mut h, "kanban:tag-look:Green");
    click(&mut h, "kanban:tag-look:stand-out");
    assert_eq!(field(&h, 0)["options"][1], json!({"id": "s2", "name": "In review", "colour": 4, "stand_out": true}));
    keys(&mut h, "", Some(Key::Escape));
    assert!(h.state().window.is_some() && seen(&h, "kanban:tag-look:none").is_none(), "Escape closes the colours only");
    click(&mut h, "kanban:field-front:Stage");
    assert!(field(&h, 0).get("front").is_none());
}

/// Escape with the colours open closes the colours, not the new field that is half typed.
#[test]
fn escape_takes_the_colours_before_a_new_field() {
    let mut h = open(sample());
    click(&mut h, "kanban:new-field");
    keys(&mut h, "Cause", None);
    click(&mut h, "kanban:field-open:Stage");
    click(&mut h, "kanban:tag-colour:In review");
    let new = |h: &Harness<'_, State>| h.state().window.as_ref().unwrap().state()["new"].clone();
    for (shown, name) in [(true, json!("Cause")), (false, json!("Cause")), (false, Value::Null)] {
        assert_eq!((seen(&h, "kanban:tag-look:none").is_some(), new(&h)), (shown, name));
        keys(&mut h, "", Some(Key::Escape));
    }
}

/// Dragging by the dots: a tag within its field, and a field.
#[test]
fn the_dots_move_a_tag_and_a_field() {
    let mut h = open(sample());
    click(&mut h, "kanban:field-open:Stage");
    let drag = |h: &mut Harness<'_, State>, from: &str, to: egui::Pos2| {
        let at = spot(h, from).center();
        mouse(h, at, Some(true));
        mouse(h, at + vec2(0.0, 12.0), None);
        mouse(h, to, None);
        mouse(h, to, Some(false));
        h.run_steps(3);
    };
    let below = spot(&h, "kanban:tag-row:Waiting").center() + vec2(0.0, 12.0);
    drag(&mut h, "kanban:tag-grip:Building", below);
    assert_eq!(tag_names(&h, 0), ["In review", "Waiting", "Building"]);
    let above = spot(&h, "kanban:field-row:Stage").center() - vec2(0.0, 15.0);
    drag(&mut h, "kanban:field-grip:Mood", above);
    assert_eq!(tags::live(&h.state().board)[0].name, "Mood");
}

/// Somebody else deletes the field that is open here, with a name half typed.
#[test]
fn a_newer_board_under_the_window() {
    let mut h = open(sample());
    click(&mut h, "kanban:field-open:Place");
    click(&mut h, "kanban:add-tag");
    keys(&mut h, "half", None);
    tags::delete(&mut h.state_mut().board, &At::field("place"), NOW);
    h.run_steps(3);
    let state = h.state().window.as_ref().unwrap().state();
    assert!(state["field"].is_null() && state["typing"].is_null());
    click(&mut h, "kanban:fields-done");
    assert_eq!((h.state().changed, h.state().window.is_none()), (0, true));
}

/// The new field's form stands under the list. A name half typed in the list is taken too, and one
/// that can't be used stops "Add field" instead of getting lost.
#[test]
fn adding_a_field_keeps_a_name_typed_in_the_list() {
    let mut h = open(sample());
    click(&mut h, "kanban:new-field");
    keys(&mut h, "Size", None);
    assert!(spot(&h, "kanban:new-field-name").top() > spot(&h, "kanban:field-row:Mood").bottom());
    click(&mut h, "kanban:field-open:Place");
    click(&mut h, "kanban:add-tag");
    keys(&mut h, "drive", None);
    click(&mut h, "kanban:new-field-add");
    assert_eq!(tags::live(&h.state().board).len(), 3, "not added yet");
    keys(&mut h, "way", None);
    let at = spot(&h, "kanban:new-field-add").center();
    mouse(&mut h, at, Some(true));
    assert_eq!(h.state().window.as_ref().unwrap().state()["typing"], "driveway", "nothing moves under a press");
    mouse(&mut h, at, Some(false));
    h.run_steps(3);
    assert_eq!(tag_names(&h, 1).last().unwrap(), "driveway");
    let live: Vec<_> = tags::live(&h.state().board).into_iter().map(|f| f.name).collect();
    assert_eq!(live, ["Stage", "Place", "Mood", "Size"]);
    // A name that is taken: said, and nothing is made.
    click(&mut h, "kanban:new-field");
    keys(&mut h, "stage", Some(Key::Enter));
    assert_eq!(h.state().window.as_ref().unwrap().state()["said"], "There is already a field \u{201c}stage\u{201d}.");
    keys(&mut h, "s", Some(Key::Enter));
    assert_eq!(tags::live(&h.state().board).last().unwrap().name, "stages");
}

/// A name that was only clicked renames nothing, so somebody else's new name stays.
#[test]
fn a_name_only_opened_does_not_undo_a_rename() {
    for (target, at) in [("kanban:tag-row:Building", At::tag("stage", "s1")), ("kanban:field-name", At::field("stage"))] {
        let mut h = open(sample());
        click(&mut h, "kanban:field-open:Stage");
        click(&mut h, target);
        tags::rename(&mut h.state_mut().board, &at, "Theirs").unwrap();
        h.run_steps(3);
        click(&mut h, "kanban:fields-done");
        assert!(h.state().window.is_none(), "{target}: closed");
        let name = if at.tag.is_some() { tag_names(&h, 0)[0].clone() } else { field(&h, 0)["name"].as_str().unwrap().to_string() };
        assert_eq!(name, "Theirs");
    }
}

/// Two fields of one name (two people made them): looking at one doesn't keep the window open.
#[test]
fn two_fields_of_one_name_do_not_lock_the_window() {
    let mut b = sample();
    b.extra.get_mut("fields").unwrap().as_array_mut().unwrap()[1]["name"] = json!("Stage");
    let mut h = open(b);
    let at = spot(&h, "kanban:field-row:Stage").center();
    mouse(&mut h, at, Some(true));
    mouse(&mut h, at, Some(false));
    h.run_steps(3);
    click(&mut h, "kanban:field-name");
    click(&mut h, "kanban:fields-done");
    let left = h.state().window.as_ref().map(FieldsWindow::state);
    assert!(left.is_none(), "still open: {left:?}");
}

/// "Delete?" is answered by the one who was asked, also when its last card is gone meanwhile.
#[test]
fn an_open_question_waits_for_its_answer() {
    let mut h = open(sample());
    click(&mut h, "kanban:field-open:Stage");
    click(&mut h, "kanban:delete-field");
    for c in &mut h.state_mut().board.columns[0].cards {
        c.extra.remove("values");
    }
    h.run_steps(3);
    assert!(field(&h, 0).get("deleted").is_none(), "deleted without an answer");
    click(&mut h, "kanban_field_delete:ok");
    assert!(field(&h, 0).get("deleted").is_some(), "and with one");
}

/// A half-typed name whose tag or field somebody else deletes: the window says so.
#[test]
fn a_name_whose_tag_is_deleted_is_not_dropped_in_silence() {
    for (target, gone, words) in [
        ("kanban:tag-row:Building", At::tag("stage", "s1"), "Someone else deleted \u{201c}Building\u{201d}. The name you typed is not saved."),
        ("kanban:add-tag", At::field("stage"), "Someone else deleted this field. The tag you typed is not saved."),
    ] {
        for typed in ["New", ""] {
            let mut h = open(sample());
            click(&mut h, "kanban:field-open:Stage");
            click(&mut h, target);
            keys(&mut h, typed, None);
            tags::delete(&mut h.state_mut().board, &gone, "now");
            h.run_steps(3);
            let said = h.state().window.as_ref().unwrap().state()["said"].clone();
            assert_eq!(said, if typed.is_empty() { "" } else { words }, "{target}");
        }
    }
}

/// The two ways in: "Fields" above the board, and "+ Add a field" on a card, straight to a new field's name.
/// Somebody who may only look has neither.
#[test]
fn the_button_and_the_row_on_a_card_open_the_window() {
    let page = |writable: bool, board: Board| {
        let state = State { board, window: None, changed: 0 };
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
            move |ui, s: &mut State| {
                if kanban_fields_window::button(ui, writable) {
                    s.window = Some(FieldsWindow::default());
                }
                if kanban_fields_window::add_row(ui, writable) {
                    s.window = Some(FieldsWindow::new_field());
                }
                if s.window.as_mut().is_some_and(|w| w.show(ui.ctx(), &mut s.board, NOW).close) {
                    s.window = None;
                }
            },
            state,
        );
        h.run_steps(4);
        h
    };
    for board in [Board::default(), sample()] {
        let before = tags::live(&board).len();
        let mut h = page(true, board);
        click(&mut h, "kanban:fields");
        assert!(h.state().window.as_ref().unwrap().state()["new"].is_null());
        h.get_by_label("Fields are for the whole board: every card gets them.");
        click(&mut h, "kanban:fields-done");
        assert!(h.state().window.is_none());
        click(&mut h, "kanban:add-field");
        keys(&mut h, "Size", None);
        assert_eq!(h.state().window.as_ref().unwrap().state()["new"], "Size");
        keys(&mut h, "", Some(Key::Enter));
        click(&mut h, "kanban:fields-done");
        assert!(h.state().window.is_none());
        assert_eq!(tags::live(&h.state().board).len(), before + 1);
    }
    let h = page(false, sample());
    assert!(seen(&h, "kanban:fields").is_none() && seen(&h, "kanban:add-field").is_none());
}

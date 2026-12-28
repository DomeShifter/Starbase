//! Card 595, part 1B: fields and tags as people make and change them, and the tags on a card, with
//! real clicks and keys.

use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use serde_json::{Value, json};
use starbase_design::ui::{Tag, TagColour};

use super::kanban_model::tags::{self, At, Kind};
use super::kanban_model::{Board, Card};
use super::kanban_save::{CardUndo, undo_card, undo_leaves};
use super::kanban_tags_ui::{Act, TagList, boxes, front, front_of};
use crate::{house, theme};

pub(super) fn card(uid: u64, values: Value) -> Value {
    json!({"uid": uid, "title": format!("card {uid}"), "number": uid, "description": "", "label": "", "due": "", "checklist": [], "values": values})
}

/// Stage (select, on the front), Place (multi, with one deleted tag) and a field from a newer version.
pub(super) fn sample() -> Board {
    let fields = json!([
        {"id": "stage", "name": "Stage", "kind": "select", "front": true, "options": [
            {"id": "s1", "name": "Building", "colour": 7}, {"id": "s2", "name": "In review"}, {"id": "s3", "name": "Waiting", "colour": 1, "stand_out": true}]},
        {"id": "place", "name": "Place", "kind": "multi", "options": [
            {"id": "p1", "name": "Drive", "colour": "none"}, {"id": "old", "name": "Attic", "colour": "none", "deleted": "2026-01-01T00:00:00Z"},
            {"id": "p2", "name": "Docs", "colour": "none"}, {"id": "p3", "name": "Sheets", "colour": "none"}]},
        {"id": "gone", "name": "Size", "kind": "select", "deleted": "2026-01-01T00:00:00Z", "options": []},
        {"id": "new", "name": "Mood", "kind": "from the future", "smile": 3},
    ]);
    let cards = json!([
        card(1, json!({"stage": ["s1"], "place": ["old", "p1"], "new": {"x": 1}})),
        card(2, json!({"stage": ["s1"]})),
        card(3, json!({"place": ["p1", "nobody"]}))
    ]);
    let archive = json!([card(4, json!({"place": ["p1"]}))]);
    read(&json!({"columns": [{"name": "To do", "limit": null, "cards": cards}], "archive": archive, "fields": fields}))
}

fn read(v: &Value) -> Board {
    serde_json::from_value(v.clone()).unwrap()
}

pub(super) fn file(b: &Board) -> Value {
    serde_json::to_value(b).unwrap()
}

fn names(b: &Board, field: &str) -> Vec<String> {
    let live = tags::live(b);
    match field {
        "" => live.iter().map(|f| f.name.clone()).collect(),
        id => live.iter().find(|f| f.id == id).unwrap().tags().map(|t| t.look.name.clone()).collect(),
    }
}

#[test]
fn a_board_has_no_fields_until_somebody_makes_one() {
    let mut b = Board::default();
    assert!(tags::live(&b).is_empty() && file(&b).get("fields").is_none());
    let id = tags::add_field(&mut b, "  Stage ", Kind::Select).unwrap();
    let tag = tags::add_tag(&mut b, &id, "Building").unwrap();
    assert_eq!(
        file(&b)["fields"],
        json!([{"id": id, "name": "Stage", "kind": "select", "front": true, "options": [{"id": tag, "name": "Building", "colour": "none"}]}])
    );
}

#[test]
fn two_of_the_same_name_are_refused() {
    let mut b = sample();
    let before = file(&b);
    assert_eq!(tags::add_field(&mut b, " stage", Kind::Multi).unwrap_err(), "There is already a field \u{201c}stage\u{201d}.");
    assert!(tags::add_tag(&mut b, "stage", "IN REVIEW").is_err());
    assert!(tags::rename(&mut b, &At::tag("place", "p2"), "drive").is_err());
    assert!(tags::rename(&mut b, &At::field("place"), "Stage").is_err());
    assert!(tags::add_field(&mut b, "   ", Kind::Select).is_err());
    assert_eq!(file(&b), before, "nothing is changed");
    // Its own name in other letters, and the name of a deleted one, are free.
    assert_eq!(tags::rename(&mut b, &At::tag("place", "p1"), "DRIVE"), Ok(true));
    tags::add_tag(&mut b, "place", "Attic").unwrap();
    let why = tags::restore(&mut b, &At::tag("place", "old")).unwrap_err();
    assert_eq!(why, "There is already a tag \u{201c}Attic\u{201d}. Rename that one first.");
}

#[test]
fn a_deleted_tag_leaves_the_cards_and_comes_back_to_them() {
    let mut b = sample();
    let place = At::tag("place", "p1");
    assert_eq!((tags::cards_with(&b, &place), tags::cards_with(&b, &At::field("stage"))), (3, 2), "the archive counts");
    assert!(tags::delete(&mut b, &place, "2026-02-02T00:00:00Z"));
    assert_eq!(names(&b, "place"), ["Docs", "Sheets"]);
    let on = |b: &Board| tags::live(b)[1].on(&b.columns[0].cards[0]).iter().map(|t| t.look.name.clone()).collect::<Vec<_>>();
    assert!(on(&b).is_empty());
    assert_eq!(file(&b)["columns"][0]["cards"][0]["values"]["place"], json!(["old", "p1"]), "the card keeps it");
    let gone: Vec<_> = tags::gone(&b).into_iter().map(|g| (g.name, g.of)).collect();
    assert_eq!(gone, [("Drive".into(), Some("Place".to_string())), ("Attic".into(), Some("Place".into())), ("Size".into(), None)]);
    tags::restore(&mut b, &place).unwrap();
    assert_eq!(on(&b), ["Drive"]);
    assert!(file(&b)["fields"][1]["options"][0].get("deleted").is_none());
}

#[test]
fn moving_goes_past_deleted_ones() {
    let mut b = sample();
    let at = At::tag("place", "p1");
    assert!(!tags::move_to(&mut b, &at, 0) && !tags::move_to(&mut b, &at, 1) && !tags::move_to(&mut b, &at, 9));
    assert!(tags::move_to(&mut b, &at, 2));
    assert_eq!(names(&b, "place"), ["Docs", "Drive", "Sheets"]);
    assert!(tags::move_to(&mut b, &at, 3));
    assert_eq!(names(&b, "place"), ["Docs", "Sheets", "Drive"]);
    assert!(tags::move_to(&mut b, &at, 0));
    assert_eq!(names(&b, "place"), ["Drive", "Docs", "Sheets"]);
    assert!(tags::move_to(&mut b, &At::field("new"), 0));
    assert_eq!(names(&b, ""), ["Mood", "Stage", "Place"]);
}

#[test]
fn the_look_of_a_tag_is_stored_as_agreed() {
    let mut b = sample();
    let look = |colour, stand_out| Tag { name: "ignored".into(), colour, stand_out };
    assert!(tags::set_look(&mut b, "stage", "s2", &look(TagColour::Chosen(4), true)));
    assert!(!tags::set_look(&mut b, "stage", "s2", &look(TagColour::Chosen(4), true)), "the same again changes nothing");
    assert_eq!(file(&b)["fields"][0]["options"][1], json!({"id": "s2", "name": "In review", "colour": 4, "stand_out": true}));
    assert!(tags::set_look(&mut b, "stage", "s3", &look(TagColour::Plain, false)));
    assert_eq!(file(&b)["fields"][0]["options"][2], json!({"id": "s3", "name": "Waiting", "colour": "none"}));
    assert!(tags::set_front(&mut b, "place", true) && tags::set_front(&mut b, "stage", false));
    assert!(file(&b)["fields"][0].get("front").is_none() && file(&b)["fields"][1]["front"] == true);
}

#[test]
fn a_select_holds_one_tag_and_a_multi_keeps_what_does_not_show() {
    let b = sample();
    let (stage, place) = (&tags::live(&b)[0], &tags::live(&b)[1]);
    let mut c = b.columns[0].cards[0].clone();
    tags::toggle(&mut c, stage, "s2");
    tags::toggle(&mut c, place, "p2");
    assert_eq!(c.extra["values"], json!({"stage": ["s2"], "place": ["old", "p1", "p2"], "new": {"x": 1}}));
    tags::toggle(&mut c, stage, "s2");
    tags::toggle(&mut c, place, "p1");
    assert_eq!(c.extra["values"], json!({"place": ["old", "p2"], "new": {"x": 1}}));
    let mut c: Card = b.columns[0].cards[1].clone();
    tags::take_off(&mut c, "stage", "s1");
    assert!(c.extra.get("values").is_none(), "a card with nothing filled in has no empty list");
}

#[test]
fn what_a_newer_version_wrote_stays() {
    let mut b = sample();
    let was = file(&b)["fields"][3].clone();
    assert!(tags::add_tag(&mut b, "new", "Happy").is_err());
    assert_eq!(tags::live(&b)[2].kind, Kind::Newer);
    assert_eq!(file(&b)["fields"][3], was);
    let mut b = Board::default();
    b.extra.insert("fields".into(), json!({"v": 2}));
    assert!(tags::add_field(&mut b, "Stage", Kind::Select).is_err());
    assert_eq!(file(&b)["fields"], json!({"v": 2}));
}

/// Undo of a line that somebody else changed too says that it stays.
#[test]
fn undo_says_what_it_leaves() {
    let mut b = sample();
    let before = b.columns[0].cards[1].clone();
    let mut after = before.clone();
    after.title = "mine".into();
    after.due = "2026-05-05".into();
    after.extra.insert("values".into(), json!({"stage": ["s2"]}));
    let mut now = after.clone();
    now.title = "theirs".into();
    now.extra.insert("values".into(), json!({"stage": ["s3"]}));
    b.columns[0].cards[1] = now;
    let undo = || CardUndo { uid: 2, before: Some(before.clone()), after: after.clone() };
    assert_eq!(undo_leaves(&b, &undo()).unwrap(), "Not undone, because somebody else changed it too: Title, Stage.");
    assert!(undo_card(&mut b, undo()));
    assert_eq!((b.columns[0].cards[1].title.as_str(), b.columns[0].cards[1].due.as_str()), ("theirs", ""));
    b.columns[0].cards[1] = after.clone();
    assert_eq!(undo_leaves(&b, &undo()), None, "nobody else: all of it goes back");
}

// ---------------------------------------------------------------- on screen

struct State {
    board: Board,
    list: TagList,
    writable: bool,
    acts: Vec<Act>,
}

/// The first card's fields, as in the card window.
fn window(board: Board, writable: bool) -> Harness<'static, State> {
    let state = State { board, list: TagList::default(), writable, acts: Vec::new() };
    let mut h = Harness::builder().with_size(vec2(400.0, 700.0)).build_ui_state(
        |ui, s: &mut State| {
            ui.set_width(280.0);
            let mut card = s.board.columns[0].cards[0].clone();
            let act = boxes(ui, theme::look(), &s.board, &mut card, s.writable, &mut s.list);
            s.board.columns[0].cards[0] = card;
            s.acts.extend(act);
            // As the page does at the end of every frame.
            house::style_tooltips(ui.ctx());
        },
        state,
    );
    h.run();
    h
}

pub(super) fn mouse<S>(h: &mut Harness<'_, S>, pos: egui::Pos2, pressed: Option<bool>) {
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    if let Some(pressed) = pressed {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
    h.run_steps(2);
}

/// Where a control is now; the test fails if it isn't there.
#[track_caller]
pub(super) fn spot<S>(h: &Harness<'_, S>, name: &str) -> egui::Rect {
    seen(h, name).unwrap_or_else(|| panic!("no {name}"))
}

pub(super) fn seen<S>(h: &Harness<'_, S>, name: &str) -> Option<egui::Rect> {
    let t = h.ctx.data(|d| d.get_temp::<house::Targets>(egui::Id::NULL))?;
    let newest = t.0.values().map(|(pass, _)| *pass).max()?;
    t.0.get(name).filter(|(pass, _)| *pass == newest).map(|(_, r)| *r)
}

#[track_caller]
pub(super) fn click<S>(h: &mut Harness<'_, S>, name: &str) {
    let at = spot(h, name).center();
    mouse(h, at, None);
    mouse(h, at, Some(true));
    mouse(h, at, Some(false));
    h.run_steps(3);
}

pub(super) fn keys<S>(h: &mut Harness<'_, S>, text: &str, key: Option<Key>) {
    if !text.is_empty() {
        h.input_mut().events.push(egui::Event::Text(text.into()));
    }
    for pressed in [true, false].into_iter().filter(|_| key.is_some()) {
        let key = key.unwrap();
        h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    }
    h.run_steps(4);
}

fn on(h: &Harness<'_, State>) -> Value {
    h.state().board.columns[0].cards[0].extra.get("values").cloned().unwrap_or(Value::Null)
}

/// One click on the box, one on each tag: a multi-select stays open, a select closes.
#[test]
fn tags_are_chosen_from_the_list() {
    let mut h = window(sample(), true);
    click(&mut h, "kanban:field:Place");
    click(&mut h, "kanban:tag-list:tag:Docs");
    assert_eq!(on(&h)["place"], json!(["old", "p1", "p2"]));
    click(&mut h, "kanban:tag-list:tag:Sheets");
    assert_eq!(on(&h)["place"], json!(["old", "p1", "p2", "p3"]), "still open for the next");
    // The box is two rows high now; its cross takes one off.
    let chip = spot(&h, "kanban:field:Place:Drive");
    let cross = egui::pos2(chip.right() - 15.0, chip.center().y);
    mouse(&mut h, cross, Some(true));
    mouse(&mut h, cross, Some(false));
    assert_eq!(on(&h)["place"], json!(["old", "p2", "p3"]));
    click(&mut h, "kanban:field:Stage");
    click(&mut h, "kanban:field:Stage");
    click(&mut h, "kanban:tag-list:tag:Waiting");
    assert_eq!(on(&h)["stage"], json!(["s3"]));
    assert!(seen(&h, "kanban:tag-list").is_none(), "a select closes");
    assert!(h.state().acts.iter().all(|a| *a == Act::Picked));
}

/// What the card has comes first in the list, and no row moves while you choose.
#[test]
fn what_the_card_has_comes_first() {
    let mut h = window(sample(), true);
    let order = |h: &Harness<'_, State>| {
        let mut rows = ["Drive", "Docs", "Sheets"].map(|n| (spot(h, &format!("kanban:tag-list:tag:{n}")).top(), n));
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.map(|r| r.1)
    };
    click(&mut h, "kanban:field:Place");
    click(&mut h, "kanban:tag-list:tag:Drive");
    click(&mut h, "kanban:tag-list:tag:Sheets");
    assert_eq!(on(&h)["place"], json!(["old", "p3"]));
    let before = order(&h);
    assert_eq!(before[0], "Drive", "still where it was when the list opened");
    keys(&mut h, "", Some(Key::Escape));
    click(&mut h, "kanban:field:Place");
    assert_eq!(order(&h), ["Sheets", "Drive", "Docs"]);
}

/// Every text in a painted shape, and whether it was painted over in white.
fn texts(shape: &egui::Shape, out: &mut Vec<(String, bool)>) {
    match shape {
        egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.override_text_color == Some(egui::Color32::WHITE))),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

/// The list is drawn where tooltips are; it isn't painted as one (white words on dark grey).
#[test]
fn the_list_keeps_its_own_colours() {
    let mut h = window(sample(), true);
    click(&mut h, "kanban:field:Place");
    let mut all = Vec::new();
    h.output().shapes.iter().for_each(|c| texts(&c.shape, &mut all));
    assert!(all.iter().any(|(words, _)| words == "Docs"), "the list is there: {all:?}");
    assert!(!all.iter().any(|(_, white)| *white), "{all:?}");
}

/// Typing finds a tag; Enter in the same frame as the text takes the one that was typed.
#[test]
fn typing_finds_or_makes_a_tag() {
    let mut h = window(sample(), true);
    click(&mut h, "kanban:field:Place");
    keys(&mut h, "she", Some(Key::Enter));
    assert_eq!(on(&h)["place"], json!(["old", "p1", "p3"]));
    assert_eq!(h.state().list.state(), Some(("place", "")), "ready for the next");
    keys(&mut h, "Dr", None);
    assert!(seen(&h, "kanban:tag-list:create").is_some() && seen(&h, "kanban:tag-list:tag:Docs").is_none());
    keys(&mut h, "ive", None);
    assert!(seen(&h, "kanban:tag-list:create").is_none(), "that one is there");
    keys(&mut h, "way", Some(Key::Enter));
    assert_eq!(h.state().acts.last(), Some(&Act::Create { field: "place".into(), name: "Driveway".into() }));
    // Nothing typed and nothing lit: Enter does nothing; the arrow lights the first.
    let acts = h.state().acts.len();
    keys(&mut h, "", Some(Key::Enter));
    assert_eq!(h.state().acts.len(), acts);
    keys(&mut h, "", Some(Key::ArrowDown));
    keys(&mut h, "", Some(Key::Enter));
    assert_eq!(on(&h)["place"], json!(["old", "p3"]), "Drive was on and is off");
}

/// A slow frame can hold several presses of an arrow, and Enter after them: each one counts.
#[test]
fn arrows_pressed_in_one_frame_all_count() {
    let press = |h: &mut Harness<'static, State>, all: &[Key]| {
        for key in all {
            for pressed in [true, false] {
                h.input_mut().events.push(egui::Event::Key { key: *key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
            }
        }
        h.run_steps(4);
    };
    let mut h = window(sample(), true);
    click(&mut h, "kanban:field:Place");
    press(&mut h, &[Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::Enter]);
    assert_eq!(on(&h)["place"], json!(["old", "p1", "p3"]), "the third row is Sheets");
    press(&mut h, &[Key::ArrowUp, Key::ArrowUp, Key::Enter]);
    assert_eq!(on(&h)["place"], json!(["old", "p1", "p3", "p2"]), "nothing is lit after a choice: up is the last row, and up again is Docs");
}

#[test]
fn the_list_closes_on_escape_tab_and_a_press_outside() {
    let mut h = window(sample(), true);
    for how in ["escape", "tab", "outside"] {
        click(&mut h, "kanban:field:Place");
        assert!(seen(&h, "kanban:tag-list").is_some(), "{how}");
        match how {
            "escape" => keys(&mut h, "", Some(Key::Escape)),
            "tab" => keys(&mut h, "", Some(Key::Tab)),
            _ => mouse(&mut h, egui::pos2(390.0, 690.0), Some(true)),
        }
        mouse(&mut h, egui::pos2(390.0, 690.0), Some(false));
        assert!(seen(&h, "kanban:tag-list").is_none(), "{how}");
    }
    assert!(h.state().acts.is_empty());
}

/// Somebody else takes the tag above away between the press and the next frame, or the field.
#[test]
fn a_newer_board_under_an_open_list() {
    let mut h = window(sample(), true);
    click(&mut h, "kanban:field:Place");
    keys(&mut h, "", Some(Key::ArrowDown));
    keys(&mut h, "", Some(Key::ArrowDown));
    tags::delete(&mut h.state_mut().board, &At::tag("place", "p1"), "now");
    h.run_steps(2);
    keys(&mut h, "", Some(Key::Enter));
    assert_eq!(on(&h)["place"], json!(["old", "p1", "p2"]), "the lit tag is still Docs");
    tags::delete(&mut h.state_mut().board, &At::field("place"), "now");
    h.run_steps(2);
    assert!(h.state().list.state().is_none() && seen(&h, "kanban:tag-list").is_none());
}

#[test]
fn a_viewer_sees_the_tags_and_changes_nothing() {
    let mut h = window(sample(), false);
    let (chip, whole) = (spot(&h, "kanban:field:Place:Drive"), window(sample(), true));
    assert!(chip.width() < spot(&whole, "kanban:field:Place:Drive").width() - 10.0, "no cross");
    click(&mut h, "kanban:field:Place");
    click(&mut h, "kanban:field:Place:Drive");
    assert!(seen(&h, "kanban:tag-list").is_none() && h.state().acts.is_empty());
}

/// The front has the tags of the fields that are shown there, two lines at most.
#[test]
fn the_front_of_a_card_shows_two_lines_of_tags() {
    let mut b = sample();
    let fields = tags::live(&b);
    let shown = |b: &Board, f: &[tags::FieldView]| front_of(f, &b.columns[0].cards[0]).iter().map(|t| t.name.clone()).collect::<Vec<_>>();
    assert_eq!(shown(&b, &fields), ["Building"]);
    tags::set_front(&mut b, "place", true);
    assert_eq!(shown(&b, &tags::live(&b)), ["Building", "Drive"]);
    let many: Vec<Tag> = (0..12).map(|i| Tag { name: format!("a long tag {i}"), ..Tag::default() }).collect();
    let h = |tags: Vec<Tag>| {
        let mut h = Harness::builder().with_size(vec2(300.0, 300.0)).build_ui(move |ui| {
            ui.set_width(260.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                front(ui, theme::look(), &tags, "0:0");
            });
        });
        h.run();
        h
    };
    let few = h(many[..2].to_vec());
    assert!(seen(&few, "kanban:chip-more:0:0").is_none());
    let all = h(many);
    let (first, more) = (spot(&all, "kanban:chip-tag:0:0:a long tag 0"), spot(&all, "kanban:chip-more:0:0"));
    assert!(more.top() > first.top() && more.top() < first.bottom() + 10.0, "+N ends the second line: {first} {more}");
    assert!(seen(&all, "kanban:chip-tag:0:0:a long tag 11").is_none());
}

/// Another window over an open list (or a form of the web page over everything): the list closes and
/// the keys go to what lies on top.
#[test]
fn another_window_over_the_list_keeps_the_keys() {
    struct Covered {
        s: State,
        modal: bool,
        page: bool,
        asked: bool,
        typed: String,
    }
    for page in [false, true] {
        let s = State { board: sample(), list: TagList::default(), writable: true, acts: Vec::new() };
        let state = Covered { s, modal: false, page: false, asked: false, typed: String::new() };
        let mut h = Harness::builder().with_size(vec2(900.0, 700.0)).build_ui_state(
            |ui, x: &mut Covered| {
                let ctx = ui.ctx().clone();
                starbase_design::ui::cover_page(&ctx, x.page);
                egui::Modal::new(egui::Id::unique("card")).show(&ctx, |ui| {
                    ui.set_width(280.0);
                    let mut card = x.s.board.columns[0].cards[0].clone();
                    x.s.acts.extend(boxes(ui, theme::look(), &x.s.board, &mut card, true, &mut x.s.list));
                });
                if x.modal {
                    house::dialog(&ctx, "on_top", 380.0, "On top", None, |ui| {
                        let r = house::text_box(ui, "word", &mut starbase_design::half_written::WindowField(&mut x.typed), "");
                        if !std::mem::replace(&mut x.asked, true) {
                            r.request_focus();
                        }
                    });
                }
            },
            state,
        );
        h.run_steps(4);
        click(&mut h, "kanban:field:Place");
        keys(&mut h, "Gar", None);
        assert_eq!(h.state().s.list.state(), Some(("place", "Gar")), "typing works before");
        (h.state_mut().modal, h.state_mut().page) = (!page, page);
        h.run_steps(4);
        keys(&mut h, "one", None);
        keys(&mut h, "two", Some(Key::Enter));
        let x = h.state();
        assert!(x.s.list.state().is_none() && x.s.acts.is_empty(), "page {page}: {:?} {:?}", x.s.list.state(), x.s.acts);
        assert_eq!(x.typed, if page { "" } else { "onetwo" });
    }
}

/// The list keeps the keyboard while it is used, not by asking for it all the time.
#[test]
fn the_list_can_be_typed_in_after_a_pick_and_a_press_on_it() {
    let mut h = window(sample(), true);
    click(&mut h, "kanban:field:Place");
    click(&mut h, "kanban:tag-list:tag:Docs");
    keys(&mut h, "Sh", None);
    assert_eq!(h.state().list.state(), Some(("place", "Sh")), "after a pick");
    let list = spot(&h, "kanban:tag-list");
    let edge = egui::pos2(list.left() + 4.0, list.top() + 1.0);
    mouse(&mut h, edge, Some(true));
    mouse(&mut h, edge, Some(false));
    h.run_steps(3);
    keys(&mut h, "e", None);
    assert_eq!(h.state().list.state(), Some(("place", "She")), "after a press on its edge");
}

/// Leaving with a tag typed: its whole name counts as picked; other words wait once.
#[test]
fn a_typed_tag_is_not_dropped_when_the_list_is_left() {
    let outside = |h: &mut Harness<'_, State>| {
        for down in [true, false] {
            mouse(h, egui::pos2(390.0, 690.0), Some(down));
        }
        h.run_steps(3);
    };
    // At the arrow: the middle of a box with two tags is the cross of one.
    let open_list = |h: &mut Harness<'_, State>| {
        let at = spot(h, "kanban:field:Place").right_center() - vec2(14.0, 0.0);
        for down in [true, false] {
            mouse(h, at, Some(down));
        }
        h.run_steps(3);
        assert_eq!(h.state().list.state(), Some(("place", "")), "the list is open");
    };
    let mut h = window(sample(), true);
    for (typed, want) in [("docs ", json!(["old", "p1", "p2"])), ("DOCS", json!(["old", "p1", "p2"]))] {
        open_list(&mut h);
        keys(&mut h, typed, None);
        outside(&mut h);
        assert_eq!((on(&h)["place"].clone(), h.state().list.state()), (want, None), "{typed}: there, and not taken off again");
    }
    open_list(&mut h);
    keys(&mut h, "Do", None);
    outside(&mut h);
    assert_eq!(h.state().list.state(), Some(("place", "Do")));
    assert!(seen(&h, "kanban:tag-list:create").is_some(), "it can be made now");
    assert!(h.state_mut().list.keeps_card() && !h.state_mut().list.keeps_card(), "the card window waits once");
    keys(&mut h, "g", None);
    assert_eq!(h.state().list.state(), Some(("place", "Dog")), "typing goes on");
    outside(&mut h);
    outside(&mut h);
    assert!(h.state().list.state().is_none(), "the second time it closes");
    assert_eq!(on(&h)["place"], json!(["old", "p1", "p2"]));
}

/// A card scrolled out of sight has the same height as one in sight, and its tags aren't drawn.
#[test]
fn a_card_out_of_sight_keeps_its_height() {
    let tags: Vec<Tag> = (0..12).map(|i| Tag { name: format!("a long tag {i}"), ..Tag::default() }).collect();
    let mut h = Harness::builder().with_size(vec2(300.0, 200.0)).build_ui_state(
        |ui, tops: &mut Vec<f32>| {
            tops.clear();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for i in 0..12 {
                    let r = ui.horizontal_wrapped(|ui| {
                        let few = if i % 2 == 0 { &tags[..] } else { &tags[..3] };
                        front(ui, theme::look(), few, &format!("0:{i}"));
                    });
                    tops.push(r.response.rect.height());
                }
            });
        },
        Vec::new(),
    );
    h.run_steps(3);
    assert!(seen(&h, "kanban:chip-tag:0:0:a long tag 0").is_some() && seen(&h, "kanban:chip-tag:0:11:a long tag 0").is_none());
    let heights = h.state().clone();
    for i in 2..12 {
        assert_eq!(heights[i], heights[i % 2], "card {i}: {heights:?}");
    }
}

/// Words that name no tag, then a click in another box of the card: where do the letters go?
#[test]
fn letters_go_where_somebody_clicked() {
    struct N {
        s: State,
        notes: String,
    }
    let s = N { s: State { board: sample(), list: TagList::default(), writable: true, acts: Vec::new() }, notes: String::new() };
    let mut h = Harness::builder().with_accessibility_check(false).with_size(vec2(900.0, 700.0)).build_ui_state(
        |ui, x: &mut N| {
            let ctx = ui.ctx().clone();
            egui::Modal::new(egui::Id::unique("card")).show(&ctx, |ui| {
                ui.set_width(280.0);
                let r = ui.add(egui::TextEdit::multiline(&mut x.notes).id(egui::Id::unique("notes")));
                house::target(ui.ctx(), "notes", r.rect);
                let mut card = x.s.board.columns[0].cards[0].clone();
                let act = boxes(ui, theme::look(), &x.s.board, &mut card, true, &mut x.s.list);
                x.s.board.columns[0].cards[0] = card;
                x.s.acts.extend(act);
            });
        },
        s,
    );
    h.run_steps(4);
    click(&mut h, "notes");
    keys(&mut h, "a", None);
    assert_eq!(h.state().notes, "a", "control: the notes take letters");
    let at = spot(&h, "kanban:field:Place").right_center() - vec2(14.0, 0.0);
    mouse(&mut h, at, Some(true));
    mouse(&mut h, at, Some(false));
    h.run_steps(3);
    keys(&mut h, "Gar", None);
    assert_eq!(h.state().s.list.state(), Some(("place", "Gar")));
    let mut seen_at = Vec::new();
    for word in ["one", "two"] {
        click(&mut h, "notes");
        keys(&mut h, word, None);
        seen_at.push((h.state().notes.clone(), h.state().s.list.state().map(|l| l.1.to_string())));
        if word == "one" {
            assert_eq!(seen_at[0].1.as_deref(), Some("Gar"), "still asked about: {seen_at:?}");
            keys(&mut h, "", Some(Key::Enter));
        }
    }
    keys(&mut h, "", Some(Key::Enter));
    let x = h.state();
    assert!(x.notes.contains("one") && x.notes.contains("two") && x.s.acts.is_empty(), "{seen_at:?} acts {:?}", x.s.acts);
}

/// The height of a card's chips row, in sight and out of it, with "+N" and a label behind the tags.
#[test]
fn a_card_out_of_sight_keeps_its_height_with_a_label_behind_the_tags() {
    let mut bad = Vec::new();
    for n in [3usize, 9, 10, 11, 12, 20, 101] {
        for len in 1..22usize {
            for width in [200.0f32, 258.0, 280.0] {
                let tags: Vec<Tag> = (0..n).map(|i| Tag { name: format!("{}{i}", "x".repeat(4 + (i * 7) % 9)), ..Tag::default() }).collect();
                let label = "l".repeat(len);
                let mut h = Harness::builder().with_size(vec2(width, 150.0)).build_ui_state(
                    |ui, tops: &mut Vec<f32>| {
                        tops.clear();
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for i in 0..8 {
                                let r = ui.horizontal_wrapped(|ui| {
                                    front(ui, theme::look(), &tags, &format!("0:{i}"));
                                    starbase_design::ui::label_chip(ui, &label, None);
                                });
                                tops.push(r.response.rect.height());
                            }
                        });
                    },
                    Vec::new(),
                );
                h.run_steps(2);
                let t = h.state();
                if t[0] != t[7] {
                    bad.push((n, len, width as i32, t[0], t[7]));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} differ, first {:?}", bad.len(), &bad[..bad.len().min(6)]);
}

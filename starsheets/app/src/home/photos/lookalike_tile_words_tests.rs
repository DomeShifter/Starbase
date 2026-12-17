//! Card 368 S5a: the words on a Look-alikes tile that are true today. A line is 30 letters or
//! fewer (a longer one ends with "…" and the hover has it all), the file a copy's details move to
//! is a line of its own, and a smaller copy he chose says so in place of "A changed copy". The
//! scene is S6b's (lookalike_v3_tests.rs, the server's real reply): version 2 = C c.jpg (best,
//! 80 × 60) and D small.jpg (40 × 30); "Make this the best copy" on D bins C.
use super::super::header_tests::{page, reply};
use super::scene6b;
use egui_kittest::kittest::Queryable;
use serde_json::{Value as Json, json};
use starbase_design::ui::photo_stack::PAD;

type H = egui_kittest::Harness<'static, super::super::super::PhotoMode>;

const LONG: &str = "599490_10151383196673280614_n.jpg";
const CHANGED: &str = "A changed copy, so it is kept";

/// C records `c` (date, place, camera) and D none of them, so after the click all of `c` moves.
fn gives(g: &mut Json, c: [bool; 3]) {
    scene6b(g);
    let d = |x: [bool; 3]| json!({"date": x[0], "place": x[1], "camera": x[2]});
    for (k, x) in [(2, c), (3, [false; 3])] {
        g["photos"][k]["v3"]["has"] = d(x);
        g["photos"][k]["v3"]["gives"] = d(x);
    }
}

fn make_best(h: &mut H, name: &str) {
    h.get_by_label_contains(&format!("Make this the best copy: {name}")).click();
    h.run_steps(3);
}

fn target(h: &H, name: &str) -> egui::Rect {
    let two = |j: Json| egui::vec2(j[name][0].as_f64().unwrap_or_else(|| panic!("{name} was not drawn")) as f32, j[name][1].as_f64().unwrap() as f32);
    egui::Rect::from_center_size(two(crate::house::targets(&h.ctx)).to_pos2(), two(crate::house::target_sizes(&h.ctx)))
}

/// The file the details move to is the line under "Its place moves to", never the same line.
#[test]
fn kittest_the_file_a_detail_moves_to_is_on_its_own_line() {
    let mut h = page(&reply(|g| gives(g, [false, true, false])));
    assert!(h.query_by_label("Its place moves to").is_none(), "nothing moved before the click");
    let names = h.query_all_by_label("small.jpg").count();
    make_best(&mut h, "small.jpg");
    assert!(h.query_by_label("Its place moves to").is_some(), "the sentence stops before the file");
    assert!(h.query_by_label("Its place moves to small.jpg").is_none(), "the old one-line form is gone");
    assert_eq!(h.query_all_by_label("small.jpg").count(), names + 1, "the file is a line of its own");
    let (a, b) = (target(&h, "look:moves:0:2"), target(&h, "look:moves_to:0:2"));
    assert!(b.top() >= a.bottom() - 2.0 && (a.left() - b.left()).abs() < 0.5, "under it, same left edge: {a:?} {b:?}");
}

/// Date, place and camera together are "Its details move to" (lead, 17 Dec), never the 34-letter
/// list; the hover has the sentence with the whole file name. Two details are still named.
#[test]
fn kittest_all_three_details_are_its_details_and_hover_has_the_whole_name() {
    let mut h = page(&reply(|g| {
        gives(g, [true; 3]);
        g["photos"][3]["name"] = LONG.into();
    }));
    make_best(&mut h, LONG);
    assert!(h.query_by_label_contains("Its date, place and camera").is_none(), "the 34-letter list is never drawn");
    let full = format!("Its details move to {LONG}");
    assert!(h.query_by_label(&full).is_none(), "the hover is not up before the pointer is there");
    h.get_by_label("Its details move to").hover();
    h.run_steps(6);
    assert!(h.query_by_label(&full).is_some(), "the hover has the sentence and the whole name");
    let mut h = page(&reply(|g| gives(g, [true, false, true])));
    make_best(&mut h, "small.jpg");
    assert!(h.query_by_label("Its date and camera move to").is_some() && h.query_by_label("Its details move to").is_none());
}

/// Any line over 30 letters ends with "…" at 30 and its hover has it all (here: sizes so big
/// that "binned copy 100000000 × 100000000" is 33 letters); a shorter line is left alone.
#[test]
fn kittest_a_cut_line_ends_with_an_ellipsis_and_hover_has_it_all() {
    let mut h = page(&reply(|g| {
        gives(g, [false; 3]);
        g["photos"][2]["pixels"] = json!([100000000, 100000000]);
        g["photos"][3]["pixels"] = json!([99999999, 99999999]);
    }));
    make_best(&mut h, "small.jpg");
    let (full, cut) = ("binned copy 100000000 × 100000000", "binned copy 100000000 × 10000…");
    assert_eq!((full.chars().count(), cut.chars().count()), (33, 30));
    assert!(h.query_by_label("Smaller: 99999999 × 99999999,").is_some(), "28 letters: left alone");
    assert!(h.query_by_label(full).is_none(), "33 letters are never drawn");
    h.get_by_label(cut).hover();
    h.run_steps(6);
    assert!(h.query_by_label(full).is_some(), "the hover has it all");
}

/// Every line this slice draws stays inside its tile, with the longest words and a long name.
#[test]
fn kittest_every_tile_line_fits_the_tile() {
    let mut h = page(&reply(|g| {
        gives(g, [true; 3]);
        g["photos"][3]["name"] = LONG.into();
        g["photos"][2]["pixels"] = json!([10000, 7500]);
        g["photos"][3]["pixels"] = json!([9000, 6750]);
    }));
    make_best(&mut h, LONG);
    let mut seen = 0;
    for (line, pi) in [("moves", 2), ("moves_to", 2), ("smaller", 3), ("smaller_than", 3)] {
        let (r, tile) = (target(&h, &format!("look:{line}:0:{pi}")), target(&h, &format!("look:pic:0:{pi}")).expand2(egui::vec2(PAD, 0.0)));
        assert!(r.width() > 20.0, "{line} is drawn: {r:?}");
        assert!(r.left() >= tile.left() - 0.5 && r.right() <= tile.right() + 0.5, "{line} {r:?} is inside its tile {tile:?}");
        seen += 1;
    }
    assert_eq!(seen, 4);
}

/// He makes the 40 × 30 copy the best of a version whose 80 × 60 copy then goes to the Bin: the
/// kept tile says so and the old note is not there. Control: the same tile, kept by its own tick
/// and not the best, shows the old note and no "Smaller" line.
#[test]
fn kittest_a_smaller_chosen_copy_says_so_and_not_a_changed_copy() {
    let mut h = page(&reply(|g| {
        gives(g, [false; 3]);
        g["photos"][3]["why_not"] = CHANGED.into();
    }));
    assert!(h.query_by_label_contains("Smaller:").is_none(), "nothing chosen yet");
    h.get_by_label_contains("Bin this copy (3 files): small.jpg").click();
    h.run_steps(3);
    assert!(h.query_by_label(CHANGED).is_some(), "control: a kept copy that is not the best shows the old note");
    assert!(h.query_by_label_contains("Smaller:").is_none(), "and c.jpg is not binned, so nothing is smaller than a binned copy");
    make_best(&mut h, "small.jpg");
    assert!(h.query_by_label("Smaller: 40 × 30,").is_some() && h.query_by_label("binned copy 80 × 60").is_some());
    assert!(h.query_by_label(CHANGED).is_none(), "the old note is gone from that tile");
    let (a, b) = (target(&h, "look:smaller:0:3"), target(&h, "look:smaller_than:0:3"));
    assert!(b.top() >= a.bottom() - 2.0, "two lines: {a:?} {b:?}");
    // He keeps the bigger copy after all: nothing is binned for being bigger, so the line goes.
    h.get_by_label_contains("Bin this copy (1 file): c.jpg").click();
    h.run_steps(3);
    assert!(h.query_by_label_contains("Smaller:").is_none(), "c.jpg is kept again");
}

/// A size the server did not send is never guessed, and a copy that is not smaller says nothing.
#[test]
fn kittest_no_smaller_line_without_both_sizes_or_for_a_bigger_copy() {
    for (name, c, d) in [
        ("the binned copy's size unknown", json!([0, 0]), json!([40, 30])),
        ("the kept copy's size unknown", json!([80, 60]), json!([0, 0])),
        ("same", json!([40, 30]), json!([40, 30])),
        ("bigger", json!([40, 30]), json!([80, 60])),
    ] {
        let mut h = page(&reply(|g| {
            gives(g, [false; 3]);
            g["photos"][2]["pixels"] = c.clone();
            g["photos"][3]["pixels"] = d.clone();
        }));
        make_best(&mut h, "small.jpg");
        assert!(h.query_by_label("You chose another copy").is_some(), "{name}: the click took");
        assert!(h.query_by_label_contains("Smaller:").is_none() && h.query_by_label_contains("binned copy").is_none(), "{name}");
    }
}

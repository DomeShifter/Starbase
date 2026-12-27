//! Cards 413 and 414: merging cells and splitting text to columns never lose a value or a comment
//! without asking, whichever way they are chosen: the menu, the toolbar or Search the menus, all
//! with real clicks and keys. Search the menus runs a row exactly as a click on it does.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, RangeRef, Value};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use crate::merge::MergeGuard;
use crate::shell::{Item, MENUS, Shell, entries, entry_enabled, run_found};

type Page = Harness<'static, (SheetApp, Shell, MergeGuard)>;

/// The ways to choose a command.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Menu,
    Search,
    Toolbar,
}
use Way::{Menu, Search, Toolbar};

const MERGES: [&str; 3] = ["Merge all", "Merge vertically", "Merge horizontally"];
const HEADS_UP: &str = "Heads up!";
const SPLIT: &str = "Split text to columns";

/// The page as web.rs draws it: the shell, then the questions. Text goes in as it is (tabs too).
fn page(cells: &[(&str, &str)], select: &str) -> Page {
    let mut app = SheetApp::new(Session::new(), Services::default());
    app.fonts_ready = true;
    let s = &mut app.session;
    s.execute("file.new", json!({})).unwrap();
    for (cell, input) in cells {
        s.execute("range.setValues", json!({"range": cell, "values": [[input]], "parse": input.parse::<f64>().is_ok()})).unwrap();
    }
    s.execute("selection.set", json!({"range": select})).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(2200.0, 900.0)).allow_missing_glyphs().build_ui_state(
        |ui, (app, shell, guard): &mut (SheetApp, Shell, MergeGuard)| {
            shell.ui(app, ui);
            let ctx = ui.ctx().clone();
            guard.ui(app, &ctx);
        },
        (app, Shell::default(), MergeGuard::default()),
    );
    h.run_steps(4);
    h
}

fn session(h: &Page) -> &Session {
    &h.state().0.session
}

fn value(h: &Page, a: &str) -> Value {
    session(h).active().unwrap().wb.active().unwrap().value(CellRef::parse(a).unwrap())
}

fn merges(h: &Page) -> Vec<String> {
    let mut m: Vec<String> = session(h).active().unwrap().wb.active().unwrap().merges.iter().map(RangeRef::a1).collect();
    m.sort();
    m
}

fn commented(h: &Page, a: &str) -> bool {
    session(h).active().unwrap().wb.active().unwrap().comments.contains_key(&CellRef::parse(a).unwrap())
}

/// The whole workbook, to see that nothing at all changed.
fn all(h: &Page) -> String {
    serde_json::to_string(&*session(h).active().unwrap().wb).unwrap()
}

fn note(h: &mut Page, cell: &str) {
    h.state_mut().0.session.execute("review.newNote", json!({"cell": cell, "text": "a note", "author": "Ed"})).unwrap();
}

fn undo(h: &mut Page) {
    h.state_mut().0.session.execute("edit.undo", json!({})).unwrap();
    h.run_steps(2);
}

/// The menu a row is in, from its menu down: "Format", "Merge cells".
fn parents(row: &str) -> Vec<&'static str> {
    if row == SPLIT { vec!["Data"] } else { vec!["Format", "Merge cells"] }
}

/// Opens a menu of the menu bar and its sub-menus with real clicks, by their own names: the
/// toolbar's merge button is called "Merge cells" too.
fn open_menu(h: &mut Page, path: &[&str]) {
    click_named(h, &format!("menu:{}", path[0]));
    for sub in &path[1..] {
        click_named(h, &format!("submenu:{sub}"));
    }
}

/// Clicks the menu button named `text`. A row's label also holds its icon's gap and its shortcut, so
/// it is found by what it contains: of several, the shortest, and of equals the one drawn last (menus
/// are drawn over the page).
fn click_menu(h: &mut Page, text: &str) {
    let label = |n: &egui_kittest::Node| n.accesskit_node().label().unwrap_or_default();
    let mut found: Vec<_> = h.query_all_by_label_contains(text).filter(|n| n.accesskit_node().role() == egui::accesskit::Role::Button).collect();
    found.reverse();
    let Some(n) = found.iter().min_by_key(|n| label(n).trim().len()) else {
        let all: Vec<String> = h.query_all_by_role(egui::accesskit::Role::Button).map(|n| label(&n)).collect();
        panic!("no button {text:?}; on screen: {all:?}")
    };
    n.click();
    h.run_steps(4);
}

/// Clicks the control that registered exactly this test name, where the last frame drew it.
fn click_named(h: &mut Page, name: &str) {
    let all = crate::house::targets(&h.ctx);
    let at =
        all.get(name).unwrap_or_else(|| panic!("no control named {name:?}; there are: {:?}", all.as_object().map(|o| o.keys().collect::<Vec<_>>())));
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
    }
    h.run_steps(4);
}

fn choose(h: &mut Page, way: Way, row: &str) {
    match way {
        Menu => {
            open_menu(h, &parents(row));
            click_named(h, row);
        }
        Search => {
            h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Slash);
            h.run_steps(4);
            h.event(egui::Event::Text(row.to_string()));
            h.run_steps(4);
            h.key_press(egui::Key::Enter);
        }
        Toolbar => {
            click_named(h, "toolbar:Merge cells");
            click_menu(h, row);
        }
    }
    h.run_steps(6);
}

fn asked(h: &Page) -> bool {
    h.query_by_label(HEADS_UP).is_some()
}

fn answer(h: &mut Page, button: &str) {
    h.get_by_label(button).click();
    h.run_steps(6);
}

const BOTH: [(&str, &str); 4] = [("A1", "one"), ("B1", "two"), ("A2", "three"), ("B2", "four")];

#[test]
fn every_way_to_merge_asks_before_a_value_is_lost() {
    for way in [Menu, Search, Toolbar] {
        for row in MERGES {
            let mut h = page(&BOTH, "A1:B2");
            let before = all(&h);
            choose(&mut h, way, row);
            assert!(asked(&h), "{way:?} {row}: no question");
            assert!(all(&h) == before, "{way:?} {row}: changed before the answer");
            answer(&mut h, "Cancel");
            assert!(!asked(&h) && all(&h) == before, "{way:?} {row}: Cancel leaves the sheet as it was");

            choose(&mut h, way, row);
            answer(&mut h, "Merge");
            assert!(!merges(&h).is_empty(), "{way:?} {row}: merged");
            assert_eq!((value(&h, "A1"), value(&h, "B2")), (Value::text("one"), Value::Empty), "{way:?} {row}");
            undo(&mut h);
            assert!(all(&h) == before, "{way:?} {row}: one Undo brings everything back");
        }
    }
}

#[test]
fn every_way_to_merge_keeps_a_lone_value_wherever_it_stands() {
    for way in [Menu, Search, Toolbar] {
        for (row, ends) in MERGES.into_iter().zip([["A1", "A1", "A1", "A1"], ["A1", "B1", "A1", "B1"], ["A1", "A1", "A2", "A2"]]) {
            for (from, to) in ["A1", "B1", "A2", "B2"].into_iter().zip(ends) {
                let mut h = page(&[(from, "lone")], "A1:B2");
                note(&mut h, from);
                let before = all(&h);
                choose(&mut h, way, row);
                assert!(!asked(&h), "{way:?} {row}: nothing is lost, so nothing to ask");
                assert_eq!(value(&h, to), Value::text("lone"), "{way:?} {row}: {from} is kept in {to}");
                assert!(commented(&h, to), "{way:?} {row}: its note comes along");
                undo(&mut h);
                assert!(all(&h) == before, "{way:?} {row}: one Undo brings everything back");
            }
        }
    }
}

#[test]
fn merging_asks_before_a_comment_goes_out_of_sight() {
    for way in [Menu, Search, Toolbar] {
        let mut h = page(&[("A1", "one")], "A1:A2");
        note(&mut h, "A2");
        let before = all(&h);
        choose(&mut h, way, "Merge all");
        assert!(asked(&h), "{way:?}");
        assert!(h.query_by_label_contains("Comments and notes").is_some(), "{way:?}: it says what would be hidden");
        assert!(h.query_by_label_contains("top-leftmost").is_none(), "{way:?}: no value is lost here");
        answer(&mut h, "Cancel");
        assert!(all(&h) == before);
    }
}

#[test]
fn the_first_value_is_kept_when_the_top_left_cell_is_empty() {
    let mut h = page(&[("B1", "first"), ("A2", "second")], "A1:B2");
    choose(&mut h, Search, "Merge all");
    answer(&mut h, "Merge");
    assert_eq!(value(&h, "A1"), Value::text("first"), "the question promised the top-leftmost value");
}

#[test]
fn dont_show_this_again_counts_for_every_way_in() {
    let mut h = page(&BOTH, "A1:B2");
    choose(&mut h, Search, "Merge all");
    h.get_by_label("Don't show this again for 5 minutes").click();
    h.run_steps(2);
    answer(&mut h, "Merge");
    undo(&mut h);
    choose(&mut h, Menu, "Merge all");
    assert!(!asked(&h));
    assert_eq!((merges(&h), value(&h, "A1")), (vec!["A1:B2".to_string()], Value::text("one")));
}

/// Greyed out in Search the menus as in the menu itself, and unmerging through it works.
#[test]
fn search_the_menus_greys_out_what_the_menu_does() {
    let mut h = page(&BOTH, "A1");
    for id in ["home.mergeCells", "home.mergeDown", "home.mergeAcross", "home.unmergeCells"] {
        assert!(!entry_enabled(&h.state().0, &h.ctx, id), "{id}: one cell, nothing merged");
    }
    choose(&mut h, Search, "Merge all");
    assert!(!asked(&h) && merges(&h).is_empty(), "a greyed row does nothing");
    h.state_mut().0.session.execute("home.mergeCells", json!({"range": "D1:E2"})).unwrap();
    h.state_mut().0.session.execute("selection.set", json!({"range": "D1:E2"})).unwrap();
    assert!(entry_enabled(&h.state().0, &h.ctx, "home.unmergeCells"));
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    choose(&mut h, Search, "Unmerge");
    assert!(merges(&h).is_empty(), "Unmerge from Search the menus");
}

/// The rule behind both cards: whatever a row does when it is clicked, it does from Search the
/// menus. Every row is clicked in one page and run from the search in another, and both must end
/// up with the same sheet, the same question and the same message.
#[test]
fn every_row_does_the_same_from_search_the_menus_as_from_a_click() {
    fn rows(items: &'static [Item], path: Vec<&'static str>, out: &mut Vec<(Vec<&'static str>, &'static str)>) {
        for i in items {
            match i {
                Item::Cmd(l, ..) | Item::CmdWith(l, ..) => out.push((path.clone(), l)),
                Item::Sub(l, s) => rows(s, [path.clone(), vec![l]].concat(), out),
                Item::Sep => {}
            }
        }
    }
    let mut every = Vec::new();
    for (menu, items) in MENUS.iter().filter(|(m, _)| ["Format", "Data"].contains(m)) {
        rows(items, vec![menu], &mut every);
    }
    assert!(every.len() > 40, "{}", every.len());
    let cells = [("A1", "a\tb"), ("B1", "mine"), ("A2", "=1/3"), ("B2", "4")];
    let (mut same, mut did) = (0, 0);
    for (path, label) in every {
        // Randomise is random: two runs differ whichever way they are started.
        if label == "Randomise range" {
            continue;
        }
        let (mut clicked, mut searched) = (page(&cells, "A1:B2"), page(&cells, "A1:B2"));
        open_menu(&mut clicked, &path);
        // By its exact name: "Number" is both a sub-menu and a row in it.
        let named = crate::menuactions::label(&clicked.state().0.session, label);
        let before = all(&clicked);
        click_named(&mut clicked, &named);
        clicked.run_steps(6);
        let entry = entries().into_iter().find(|e| e.path == format!("{} › {label}", path.join(" › "))).unwrap();
        let ctx = searched.ctx.clone();
        if entry_enabled(&searched.state().0, &searched.ctx, entry.id) {
            run_found(&mut searched.state_mut().0, &ctx, &entry);
        }
        searched.run_steps(6);
        assert_eq!(asked(&clicked), asked(&searched), "{}: only one of them asks", entry.path);
        assert_eq!(clicked.state().0.message, searched.state().0.message, "{}", entry.path);
        assert!(all(&clicked) == all(&searched), "{}: the sheets differ", entry.path);
        assert_eq!(clicked.state().0.dialog.is_some(), searched.state().0.dialog.is_some(), "{}: only one opens a box", entry.path);
        same += 1;
        did += usize::from(all(&clicked) != before || asked(&clicked));
    }
    assert!(same > 40, "{same} rows compared");
    // The clicks did reach the rows: most of them change the sheet or ask.
    assert!(did > 25, "only {did} of {same} rows did anything when clicked");
}

#[test]
fn splitting_leaves_formulas_and_says_how_many() {
    for way in [Menu, Search] {
        let mut h = page(&[("A1", "=1/3"), ("A2", "x\ty"), ("A3", "=2*2"), ("A4", "p\tq")], "A1:A4");
        note(&mut h, "A2");
        let before = all(&h);
        choose(&mut h, way, SPLIT);
        assert!(!asked(&h), "{way:?}: the cells to the right are empty");
        let formula = |h: &Page, a: &str| session(h).active().unwrap().wb.active().unwrap().input_text(CellRef::parse(a).unwrap());
        assert_eq!((formula(&h, "A1"), formula(&h, "A3")), ("=1/3".into(), "=2*2".into()), "{way:?}: still formulas");
        assert_eq!((value(&h, "A2"), value(&h, "B2"), value(&h, "B4")), (Value::text("x"), Value::text("y"), Value::text("q")));
        assert_eq!(h.state().0.message.as_ref().map(|m| m.1.as_str()), Some("2 cells with formulas were left as they are."), "{way:?}");
        assert!(commented(&h, "A2"));
        undo(&mut h);
        assert!(all(&h) == before, "{way:?}: one Undo brings everything back");
    }
}

#[test]
fn splitting_asks_before_it_writes_over_filled_cells() {
    for way in [Menu, Search] {
        let mut h = page(&[("A1", "x\ty"), ("B1", "mine"), ("A2", "p\tq"), ("B2", "=2*2")], "A1:A2");
        note(&mut h, "B1");
        let before = all(&h);
        choose(&mut h, way, SPLIT);
        assert!(asked(&h), "{way:?}: no question");
        assert!(h.query_by_label_contains("2 cells").is_some(), "{way:?}: it says how many");
        assert!(all(&h) == before, "{way:?}: changed before the answer");
        answer(&mut h, "Cancel");
        assert!(!asked(&h) && all(&h) == before, "{way:?}: Cancel");
        choose(&mut h, way, SPLIT);
        answer(&mut h, "Split");
        assert_eq!((value(&h, "B1"), value(&h, "B2")), (Value::text("y"), Value::text("q")), "{way:?}");
        assert!(commented(&h, "B1"), "{way:?}: the note stays on its cell");
        undo(&mut h);
        assert!(all(&h) == before, "{way:?}: one Undo brings everything back");
    }
}

/// Someone else fills another of the cells while the question is open.
#[test]
fn splitting_asks_again_when_more_would_be_replaced_than_it_said() {
    let mut h = page(&[("A1", "x\ty"), ("B1", "mine"), ("A2", "p\tq")], "A1:A2");
    choose(&mut h, Menu, SPLIT);
    assert!(h.query_by_label_contains("1 cell ").is_some());
    h.state_mut().0.session.execute("cell.set", json!({"cell": "B2", "input": "theirs"})).unwrap();
    answer(&mut h, "Split");
    assert!(asked(&h) && h.query_by_label_contains("2 cells").is_some(), "asked again, with the new number");
    assert_eq!(value(&h, "B2"), Value::text("theirs"));
}

#[test]
fn a_split_that_does_nothing_says_so() {
    let mut h = page(&[("A1", "x,y"), ("A2", "=1/3")], "A1:A2");
    let before = all(&h);
    choose(&mut h, Search, SPLIT);
    let said = h.state().0.message.clone().expect("a message").1;
    assert!(said.contains("nothing was split") && said.contains("1 cell with a formula"), "{said}");
    assert!(all(&h) == before);

    // Merged cells in the way: it can't be done at all, so there is nothing to ask, filled or not.
    let mut h = page(&[("A1", "x\ty"), ("B1", "mine")], "A1");
    h.state_mut().0.session.execute("home.mergeCells", json!({"range": "B1:C1"})).unwrap();
    let before = all(&h);
    choose(&mut h, Menu, SPLIT);
    assert!(!asked(&h));
    assert!(h.state().0.message.as_ref().is_some_and(|m| m.1.contains("merged cells")), "{:?}", h.state().0.message);
    assert!(all(&h) == before);
}

/// Two ranges over each other (Ctrl+drag): refused in plain words instead of losing the value.
#[test]
fn overlapping_ranges_are_refused_with_a_message() {
    for way in [Menu, Search, Toolbar] {
        for row in ["Merge all", "Merge vertically"] {
            let mut h = page(&[("A3", "lone")], "A2:A3,A1:A3");
            let before = all(&h);
            choose(&mut h, way, row);
            assert!(!asked(&h), "{way:?} {row}: there is nothing to say yes to");
            assert!(h.state().0.message.as_ref().is_some_and(|m| m.1.contains("overlap")), "{way:?} {row}: {:?}", h.state().0.message);
            assert!(all(&h) == before, "{way:?} {row}: the value is still there");
        }
    }
}

/// Someone else fills another of the cells while the question is open.
#[test]
fn merging_asks_again_when_something_else_would_be_lost_than_it_said() {
    let mut h = page(&[("A1", "one")], "A1:B2");
    note(&mut h, "B1");
    choose(&mut h, Menu, "Merge all");
    assert!(asked(&h) && h.query_by_label_contains("top-leftmost").is_none(), "only the note is asked about");
    h.state_mut().0.session.execute("cell.set", json!({"cell": "B2", "input": "theirs"})).unwrap();
    answer(&mut h, "Merge");
    assert!(asked(&h) && h.query_by_label_contains("top-leftmost").is_some(), "asked again, about the value too");
    assert_eq!((value(&h, "B2"), merges(&h).len()), (Value::text("theirs"), 0));
    // The same cell with something else in it is not what the question was about either.
    h.state_mut().0.session.execute("cell.set", json!({"cell": "B2", "input": "newer"})).unwrap();
    answer(&mut h, "Merge");
    assert!(asked(&h));
    assert_eq!((value(&h, "B2"), merges(&h).len()), (Value::text("newer"), 0));
    answer(&mut h, "Merge");
    assert!(!asked(&h));
    assert_eq!((value(&h, "A1"), value(&h, "B2"), merges(&h)), (Value::text("one"), Value::Empty, vec!["A1:B2".to_string()]));
}

/// Someone else inserts or deletes a row while the question is open: other cells are under it now.
#[test]
fn a_row_inserted_or_deleted_meanwhile_is_asked_about_again() {
    for (row, button, cells) in [
        ("Merge all", "Merge", [("A1", "one"), ("A2", "two"), ("A3", "three"), ("A4", "four")]),
        (SPLIT, "Split", [("A1", "a\tb"), ("B1", "one"), ("B2", "two"), ("A2", "c\td")]),
    ] {
        for (cmd, rows) in [("home.insertRows", "2"), ("home.deleteRows", "1")] {
            let mut h = page(&cells, "A1:A2");
            choose(&mut h, Menu, row);
            assert!(asked(&h), "{row}");
            h.state_mut().0.session.execute(cmd, json!({"rows": rows})).unwrap();
            h.state_mut().0.session.execute("selection.set", json!({"range": "A1:A2"})).unwrap();
            let before = all(&h);
            answer(&mut h, button);
            assert!(all(&h) == before, "{row}, {cmd}: nothing goes on the old yes");
            assert!(asked(&h) || h.state().0.message.is_some(), "{row}, {cmd}: and it says so");
        }
    }
}

/// "Don't show this again" on a question about comments is no yes to losing values.
#[test]
fn quiet_about_comments_is_not_quiet_about_values() {
    let mut h = page(&[("A1", "one"), ("D1", "x"), ("D2", "y")], "A1:A2");
    note(&mut h, "A2");
    choose(&mut h, Menu, "Merge all");
    h.get_by_label("Don't show this again for 5 minutes").click();
    h.run_steps(2);
    answer(&mut h, "Merge");
    undo(&mut h);
    choose(&mut h, Menu, "Merge all");
    assert!(!asked(&h) && merges(&h) == ["A1:A2"], "quiet about comments, as chosen");
    h.state_mut().0.session.execute("selection.set", json!({"range": "D1:D2"})).unwrap();
    choose(&mut h, Menu, "Merge all");
    assert!(asked(&h), "a value would be lost");
    assert_eq!(value(&h, "D2"), Value::text("y"));
}

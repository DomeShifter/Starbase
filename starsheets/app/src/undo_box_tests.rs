//! Card 605: Ctrl+Z (and Ctrl+Y) in a side panel's text box stays with the rule, the title or the chart it was typed for.
//! These boxes go onto the sheet with every key, so another one's words would be saved there. Real clicks and keys.
use egui::{Event, Key, Modifiers, PointerButton, Pos2, accesskit::Role, vec2};
use egui_kittest::{Harness, kittest::NodeT, kittest::Queryable};
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::{ObjKind, ObjRef, Sheet};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::{Value, json};

use crate::panels::SidePanels;

struct App {
    app: SheetApp,
    panels: SidePanels,
}
type H = Harness<'static, App>;

/// Numbers in A1:B4, and then `commands`.
fn app(commands: &[(&str, Value)]) -> H {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    for (i, v) in ["x", "y", "a", "1", "b", "2", "c", "3"].iter().enumerate() {
        let cell = format!("{}{}", ["A", "B"][i % 2], i / 2 + 1);
        s.execute("cell.set", json!({ "cell": cell, "input": v })).unwrap();
    }
    for (id, p) in commands {
        s.execute(id, p.clone()).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    let mut app = SheetApp::new(s, Services::default());
    app.fonts_ready = true;
    app.ui.sheets_keys = true;
    let mut h = Harness::builder().with_size(vec2(1280.0, 1000.0)).with_accessibility_check(false).allow_missing_glyphs().build_ui_state(
        |ui, a: &mut App| {
            let ctx = ui.ctx().clone();
            a.app.logic(&ctx);
            a.panels.intercept(&mut a.app, &ctx);
            a.panels.ui(&mut a.app, ui);
            a.app.ui(ui);
            a.panels.intercept(&mut a.app, &ctx);
        },
        App { app, panels: SidePanels::default() },
    );
    egui_extras::install_image_loaders(&h.ctx);
    starbase_design::fonts::install_shared_faces(&h.ctx);
    h.run_steps(6);
    h
}

// ---------------------------------------------------------------- what a person does

fn click(h: &mut H, pos: Pos2) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() });
        h.run_steps(3);
    }
    h.run_steps(3);
}
fn target(h: &H, name: &str) -> Pos2 {
    crate::house::target_drawn(&h.ctx, name).unwrap_or_else(|| panic!("no {name} on the screen")).center()
}
fn press(h: &mut H, name: &str) {
    let at = target(h, name);
    click(h, at);
}
fn button(h: &mut H, label: &str) {
    let at = h.query_all_by_label(label).last().unwrap_or_else(|| panic!("no button {label}")).rect().center();
    click(h, at);
}
fn run(h: &mut H, id: &str, p: Value) {
    h.state_mut().app.run(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
    h.run_steps(4);
}

/// A text box: by its target, or by what stands in it.
#[derive(Clone, Copy)]
enum Field {
    Named(&'static str),
    Says(&'static str),
}
use Field::{Named, Says};

fn says(h: &H, words: &str) -> Option<Pos2> {
    h.query_all_by(|n| n.role() == Role::TextInput && n.value().as_deref() == Some(words)).last().map(|n| n.rect().center())
}
fn go(h: &mut H, to: Field) {
    let at = match to {
        Named(name) => target(h, name),
        Says(words) => says(h, words).unwrap_or_else(|| panic!("no box says {words:?}")),
    };
    click(h, at);
}
/// Letters as they come from the keyboard, and then the pause after which they are one step to undo.
fn keys(h: &mut H, words: &str) {
    for c in words.chars() {
        h.input_mut().events.push(Event::Text(c.into()));
        h.run_steps(2);
    }
    h.run_steps(12);
}
/// A click in the box, and `words` at its end.
fn write(h: &mut H, to: Field, words: &str) {
    go(h, to);
    h.key_press(Key::End);
    h.run_steps(2);
    keys(h, words);
}
fn undo(h: &mut H, times: usize) {
    for _ in 0..times {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
    }
}
fn redo(h: &mut H, times: usize) {
    for _ in 0..times {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
        h.run_steps(3);
    }
}

// ---------------------------------------------------------------- what is on the sheet

fn front(h: &H) -> &Sheet {
    h.state().app.session.active().unwrap().wb.active().unwrap()
}
/// Everything the boxes write, without the order of the rules.
fn sheet(h: &H) -> Vec<String> {
    let sh = front(h);
    let mut all: Vec<String> = sh
        .validations
        .iter()
        .map(|v| {
            let at: Vec<String> = v.ranges.iter().map(|r| r.a1()).collect();
            format!("{at:?} {:?} {:?} {:?} {:?}", v.kind, v.f1, v.f2, v.input_message)
        })
        .collect();
    all.extend(sh.cond_formats.iter().map(|c| format!("{} {:?}", c.ranges[0].a1(), c.rule)));
    all.extend(sh.charts.iter().map(|c| format!("{:?} {:?} {:?} {:?}", c.title, c.x_title, c.y_title, c.value_axis)));
    all.sort();
    all
}

/// `words` are typed in `a` of the first thing. In the second one Ctrl+Z and Ctrl+Y change nothing, and after a letter
/// typed there Ctrl+Z takes back only that.
fn stays(h: &mut H, first: impl Fn(&mut H), (a, words): (Field, &str), second: impl Fn(&mut H), b: Field, letter: &str) {
    let empty = sheet(h);
    first(h);
    write(h, a, words);
    assert_ne!(sheet(h), empty, "typed in the first one: {words:?}");
    second(h);
    go(h, b);
    let was = sheet(h);
    undo(h, 3);
    assert_eq!(sheet(h), was, "Ctrl+Z in the second one");
    redo(h, 3);
    assert_eq!(sheet(h), was, "Ctrl+Y in the second one");
    h.key_press(Key::End);
    h.run_steps(2);
    keys(h, letter);
    assert_ne!(sheet(h), was, "typed in the second one: {letter:?}");
    undo(h, 3);
    assert_eq!(sheet(h), was, "Ctrl+Z after a letter in the second one");
}

// ---------------------------------------------------------------- data validation

fn rule(range: &str, more: Value) -> (&'static str, Value) {
    let mut p = json!({ "range": range });
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    ("data.validation", p)
}
fn list(range: &str, options: &str) -> (&'static str, Value) {
    rule(range, json!({ "type": "list", "formula1": options }))
}
fn number(range: &str, from: &str) -> (&'static str, Value) {
    rule(range, json!({ "type": "decimal", "operator": "greaterThan", "formula1": from }))
}
/// "Edit rule" on that cell.
fn edit(at: &'static str) -> impl Fn(&mut H) {
    move |h| {
        h.state_mut().app.grid.edit_validation = Some(CellRef::parse(at).unwrap());
        h.run_steps(4);
    }
}
/// Done, and then the card in the list of the rule that starts at `at`: a rule that is edited goes to the end.
fn done_then_card(at: &'static str) -> impl Fn(&mut H) {
    move |h| {
        press(h, "dv:done");
        let start = CellRef::parse(at).unwrap();
        let i = front(h).validations.iter().position(|v| v.ranges[0].start == start).unwrap();
        let bin = target(h, &format!("dv:bin:{i}"));
        click(h, bin - vec2(150.0, 0.0));
    }
}

#[test]
fn undo_box_validation_option() {
    let mut h = app(&[list("D2:D9", "red,blue"), list("F2:F9", "one,two")]);
    stays(&mut h, edit("D2"), (Named("dv:item:0"), "XY"), done_then_card("F2"), Named("dv:item:0"), "q");
}

/// Seen in the browser: a new rule, where the box looks empty, kept an option of the rule before.
#[test]
fn undo_box_validation_new_rule() {
    let mut h = app(&[list("D2:D9", "red,blue")]);
    edit("D2")(&mut h);
    write(&mut h, Named("dv:item:0"), "XY");
    press(&mut h, "dv:done");
    run(&mut h, "selection.set", json!({ "range": "F2:F9" }));
    press(&mut h, "dv:add_rule");
    go(&mut h, Named("dv:item:0"));
    undo(&mut h, 3);
    assert_eq!(front(&h).validations.len(), 1, "nothing was typed in the new rule: {:?}", sheet(&h));
    keys(&mut h, "own");
    assert!(sheet(&h).iter().any(|r| r.contains("own") && !r.contains("red")), "{:?}", sheet(&h));
}

#[test]
fn undo_box_validation_range() {
    let mut h = app(&[list("D2:D9", "red,blue"), list("F2:F9", "one,two")]);
    stays(&mut h, edit("D2"), (Named("dv:range"), "9"), done_then_card("F2"), Named("dv:range"), "0");
}

#[test]
fn undo_box_validation_value() {
    let mut h = app(&[number("D2:D9", "5"), number("F2:F9", "7")]);
    stays(&mut h, edit("D2"), (Named("dv:text"), "1"), done_then_card("F2"), Named("dv:text"), "2");
}

/// "Is between" has two boxes: each has its own words and steps.
#[test]
fn undo_box_validation_between() {
    let between = |range, a, b| rule(range, json!({ "type": "decimal", "operator": "between", "formula1": a, "formula2": b }));
    let mut h = app(&[between("D2:D9", "11", "99")]);
    edit("D2")(&mut h);
    write(&mut h, Says("11"), "3");
    assert!(says(&h, "113").is_some() && says(&h, "99").is_some(), "only the first box was typed in");
    write(&mut h, Says("99"), "4");
    assert!(says(&h, "113").is_some() && says(&h, "994").is_some(), "only the second box was typed in");
    undo(&mut h, 3);
    assert!(says(&h, "113").is_some() && says(&h, "99").is_some(), "the second box's own step");
    go(&mut h, Says("113"));
    undo(&mut h, 3);
    assert!(says(&h, "11").is_some() && says(&h, "99").is_some(), "the first box's own step");
}

#[test]
fn undo_box_validation_help() {
    let help = |range, words| rule(range, json!({ "type": "decimal", "operator": "greaterThan", "formula1": "5", "inputMessage": words }));
    let mut h = app(&[help("D2:D9", "first"), help("F2:F9", "second")]);
    let open = |h: &mut H| {
        edit("D2")(h);
        button(h, "Advanced options");
        if crate::house::target_drawn(&h.ctx, "dv:help").is_none() {
            button(h, "Show help text for a selected cell");
        }
    };
    let second = |h: &mut H| {
        done_then_card("F2")(h);
        if crate::house::target_drawn(&h.ctx, "dv:help").is_none() {
            button(h, "Show help text for a selected cell");
        }
    };
    stays(&mut h, open, (Named("dv:help"), "XY"), second, Named("dv:help"), "q");
}

/// "Delete item" at row `i`: the button behind its box.
fn delete_item(h: &mut H, i: usize) {
    let row = target(h, &format!("dv:item:{i}"));
    let behind = |p: Pos2| (p.y - row.y).abs() < 10.0 && p.x > row.x;
    let all: Vec<Pos2> = h.query_all_by(|n| n.role() == Role::Button).map(|n| n.rect().center()).filter(|p| behind(*p)).collect();
    let at = all.into_iter().min_by(|a, b| a.x.total_cmp(&b.x)).expect("a Delete item button");
    click(h, at);
}

/// The options below a deleted one move up, and a new one comes in the place of the last: each keeps its own steps.
#[test]
fn undo_box_validation_options_that_move() {
    let start = || {
        let mut h = app(&[list("D2:D9", "red,blue,green")]);
        edit("D2")(&mut h);
        h
    };
    let mut h = start();
    write(&mut h, Named("dv:item:1"), "XY");
    delete_item(&mut h, 1);
    let was = sheet(&h);
    assert!(was[0].contains("red,green"), "{was:?}");
    go(&mut h, Named("dv:item:1"));
    undo(&mut h, 3);
    assert_eq!(sheet(&h), was, "green has no steps");

    let mut h = start();
    write(&mut h, Named("dv:item:2"), "XY");
    delete_item(&mut h, 2);
    let was = sheet(&h);
    press(&mut h, "dv:add");
    go(&mut h, Named("dv:item:2"));
    undo(&mut h, 3);
    assert_eq!(sheet(&h), was, "nor has a new one");

    // The one that moves up keeps what was typed in it, with its step.
    let mut h = start();
    write(&mut h, Named("dv:item:2"), "XY");
    delete_item(&mut h, 0);
    assert!(sheet(&h)[0].contains("blue,greenXY"), "{:?}", sheet(&h));
    go(&mut h, Named("dv:item:1"));
    undo(&mut h, 3);
    assert!(sheet(&h)[0].contains("blue,green") && !sheet(&h)[0].contains("XY"), "{:?}", sheet(&h));
}

/// Undo inside one box is as it was: step by step, also after another box, while every letter goes onto the sheet.
#[test]
fn undo_box_validation_steps_of_one_box() {
    let mut h = app(&[list("D2:D9", "red,blue")]);
    edit("D2")(&mut h);
    write(&mut h, Named("dv:item:0"), " one");
    keys(&mut h, " two");
    assert!(sheet(&h)[0].contains("red one two,blue"), "the keyboard stayed in the box: {:?}", sheet(&h));
    undo(&mut h, 1);
    assert!(sheet(&h)[0].contains("red one,blue"), "{:?}", sheet(&h));
    redo(&mut h, 1);
    assert!(sheet(&h)[0].contains("red one two,blue"), "{:?}", sheet(&h));
    go(&mut h, Named("dv:range"));
    go(&mut h, Named("dv:item:0"));
    undo(&mut h, 3);
    assert!(sheet(&h)[0].contains("red,blue"), "{:?}", sheet(&h));
}

/// A rule is open on each of two sheets (card 554): the panel that is put away comes back with its own steps.
#[test]
fn undo_box_validation_on_two_sheets() {
    let on = |name: &str| ("sheet.activate", json!({ "sheet": name }));
    let mut h = app(&[
        ("sheet.rename", json!({ "sheet": 0, "name": "One" })),
        list("D2:D9", "red,blue"),
        ("home.insertSheet", json!({ "name": "Two" })),
        on("Two"),
        list("D2:D9", "one,two"),
        on("One"),
    ]);
    edit("D2")(&mut h);
    write(&mut h, Named("dv:item:0"), "XY");
    run(&mut h, "sheet.activate", json!({ "sheet": "Two" }));
    edit("D2")(&mut h);
    let two = sheet(&h);
    go(&mut h, Named("dv:item:0"));
    undo(&mut h, 3);
    assert_eq!(sheet(&h), two, "Two's rule is its own");
    keys(&mut h, "Z");
    press(&mut h, "dv:done");
    press(&mut h, "dv:close");
    run(&mut h, "sheet.activate", json!({ "sheet": "One" }));
    h.run_steps(4);
    go(&mut h, Named("dv:item:0"));
    undo(&mut h, 3);
    assert!(sheet(&h)[0].contains("red,blue"), "One's rule has its step: {:?}", sheet(&h));
}

// ---------------------------------------------------------------- conditional formatting

fn colour(range: &str, rule: Value) -> (&'static str, Value) {
    let mut rule = rule;
    rule["style"] = json!({ "fill": "#FF0000" });
    ("home.conditionalFormat", json!({ "range": range, "rule": rule }))
}
fn cf_card(i: usize) -> impl Fn(&mut H) {
    move |h| {
        if !h.state().panels.cf.open {
            let a = h.state_mut();
            a.panels.cf.open(&a.app);
            h.run_steps(4);
        }
        if crate::house::target_drawn(&h.ctx, "cf:range").is_some() {
            press(h, "Done");
        }
        let bin = target(h, &format!("cf:bin:{i}"));
        click(h, bin - vec2(150.0, 0.0));
    }
}

#[test]
fn undo_box_colour_rule_value_and_range() {
    let rules = [("D2:D9", "red"), ("F2:F9", "one")].map(|(at, words)| colour(at, json!({ "type": "containsText", "text": words })));
    for (name, words, letter) in [("cf:value1", "XY", "q"), ("cf:range", "9", "0")] {
        let mut h = app(&rules);
        stays(&mut h, cf_card(0), (Named(name), words), cf_card(1), Named(name), letter);
    }
}

#[test]
fn undo_box_colour_rule_second_value() {
    let rules =
        [("D2:D9", "50"), ("F2:F9", "60")].map(|(at, to)| colour(at, json!({ "type": "cellIs", "operator": "between", "value": "1", "value2": to })));
    let mut h = app(&rules);
    stays(&mut h, cf_card(0), (Named("cf:value2"), "1"), cf_card(1), Named("cf:value2"), "2");
}

#[test]
fn undo_box_colour_scale_point() {
    let scale = |range, low| {
        let stop = |v: i32, c: &str| json!({ "type": "num", "value": v, "color": c });
        ("home.conditionalFormat", json!({ "range": range, "rule": { "type": "colorScale", "stops": [stop(low, "#FFFFFF"), stop(90, "#00FF00")] } }))
    };
    // The rule added last is the first card.
    let mut h = app(&[scale("F2:F9", 21), scale("D2:D9", 11)]);
    stays(&mut h, cf_card(0), (Says("11"), "3"), cf_card(1), Says("21"), "4");
}

// ---------------------------------------------------------------- alternating colours

#[test]
fn undo_box_alternating_colours_range() {
    let at = |range: &'static str| {
        move |h: &mut H| {
            run(h, "selection.set", json!({ "range": range }));
            h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::altcolours::REQUEST), true));
            h.run_steps(4);
        }
    };
    let mut h = app(&[]);
    at("H2:H5")(&mut h);
    stays(&mut h, at("D2:D5"), (Says("D2:D5"), "0"), at("H2:H5"), Says("H2:H5"), "1");
}

// ---------------------------------------------------------------- the chart editor

/// Two charts, "Alpha" and "Beta", and the editor on the first one.
fn charts() -> H {
    let chart = |title: &str| ("insert.chart", json!({ "range": "A1:B4", "title": title }));
    let mut h = app(&[chart("Alpha"), chart("Beta")]);
    select(0)(&mut h);
    h.state_mut().app.grid.pane = Some("formatChart".into());
    h.run_steps(4);
    press(&mut h, "tab:Customise");
    h
}
/// The chart is the selected one now: the open editor follows.
fn select(i: usize) -> impl Fn(&mut H) {
    move |h| {
        let id = front(h).charts[i].id;
        h.state_mut().app.selected_object = Some(ObjRef::new(ObjKind::Chart, id));
        h.run_steps(4);
    }
}

#[test]
fn undo_box_chart_title() {
    let mut h = charts();
    button(&mut h, "Chart & axis titles ▾");
    stays(&mut h, select(0), (Named("chart:title"), "XY"), select(1), Named("chart:title"), "q");
}

#[test]
fn undo_box_chart_axis_title() {
    let mut h = charts();
    button(&mut h, "Chart & axis titles ▾");
    let axis = |h: &mut H| {
        press(h, "select:chart_title_which");
        press(h, "select:chart_title_which:Horizontal axis title");
    };
    stays(&mut h, select(0), (Named("chart:title"), "XY"), axis, Named("chart:title"), "q");
}

#[test]
fn undo_box_chart_axis_bound() {
    for name in ["chart:min", "chart:max"] {
        let mut h = charts();
        let second = front(&h).charts[1].id;
        run(&mut h, "chart.set", json!({ "chart": second, "axisMin": 1, "axisMax": 900 }));
        button(&mut h, "Vertical axis ▾");
        stays(&mut h, select(0), (Named(name), "5"), select(1), Named(name), "0");
    }
}

/// A bound that is half typed is not the other chart's.
#[test]
fn undo_box_chart_half_typed_bound() {
    let mut h = charts();
    button(&mut h, "Vertical axis ▾");
    write(&mut h, Named("chart:min"), "-");
    assert!(says(&h, "-").is_some());
    select(1)(&mut h);
    assert!(says(&h, "-").is_none(), "the second chart has no Min");
}

/// The keyboard and the steps stay while the title is typed, also when the sheet gets another name.
#[test]
fn undo_box_chart_steps_of_one_title() {
    let mut h = charts();
    button(&mut h, "Chart & axis titles ▾");
    write(&mut h, Named("chart:title"), " one");
    let now = front(&h).name.clone();
    h.state_mut().app.session.execute("sheet.rename", json!({ "sheet": now, "name": "Other" })).unwrap();
    keys(&mut h, " two");
    let title = |h: &H| front(h).charts[0].title.clone().unwrap();
    assert_eq!(title(&h), "Alpha one two", "the keyboard stayed in the box");
    undo(&mut h, 1);
    assert_eq!(title(&h), "Alpha one");
    redo(&mut h, 1);
    assert_eq!(title(&h), "Alpha one two");
    undo(&mut h, 3);
    assert_eq!(title(&h), "Alpha");
}

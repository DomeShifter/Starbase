//! The help box with real clicks and keys. It took over the promises of the older hint and result
//! bubble (card 307): neither the typed text nor the formula bar is ever covered.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::{Value as Json, json};

use super::*;

type St = (SheetApp, FormulaBox);
type H = Harness<'static, St>;

fn harness_at(cell: &str, size: Vec2) -> H {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    for (c, v) in [("A1", "40"), ("A2", "62"), ("A3", "46"), ("K2", "405")] {
        s.execute("cell.set", json!({"cell": c, "input": v})).unwrap();
    }
    s.execute("selection.set", json!({"cell": cell})).unwrap();
    let mut app = SheetApp::new(s, Services::default());
    app.ui.function_hint = false;
    let mut h = Harness::builder().with_size(size).with_accessibility_check(false).build_ui_state(
        |ui, st: &mut St| {
            let ctx = ui.ctx().clone();
            egui_extras::install_image_loaders(&ctx);
            st.0.logic(&ctx);
            st.1.before(&ctx);
            st.0.ui(ui);
            st.1.ui(&st.0, &ctx);
        },
        (app, FormulaBox::default()),
    );
    h.run_steps(4);
    h
}

fn harness(cell: &str) -> H {
    harness_at(cell, vec2(1280.0, 800.0))
}

/// Begins an edit and types, letter by letter, as a person does.
fn typing(cell: &str, from_bar: bool, text: &str) -> H {
    let mut h = harness(cell);
    begin(&mut h, from_bar, text);
    h
}

fn begin(h: &mut H, from_bar: bool, text: &str) {
    h.state_mut().0.begin_edit(Some(String::new()), from_bar);
    h.run_steps(3);
    type_on(h, text);
}

fn type_on(h: &mut H, text: &str) {
    for ch in text.chars() {
        h.input_mut().events.push(Event::Text(ch.to_string()));
        h.run_steps(1);
    }
    h.run_steps(4);
}

fn text(h: &H) -> String {
    h.state().0.editor.as_ref().map(|e| e.text.clone()).unwrap_or_default()
}

fn said(h: &H) -> Json {
    shown(&h.ctx).unwrap_or(Json::Null)
}

fn line2(h: &H) -> String {
    let s = said(h);
    let v = s["value"].as_str().map(|v| format!(" {v}")).unwrap_or_default();
    format!("{}{v}", s["label"].as_str().unwrap_or("(no box)"))
}

fn rect(h: &H) -> Rect {
    h.state().1.last.expect("the box is there").0
}

/// The box as it is painted: the one shape filled with the dialogs' colour.
fn painted(h: &H) -> Vec<Rect> {
    fn look(s: &egui::Shape, fill: Color32, out: &mut Vec<Rect>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| look(s, fill, out)),
            egui::Shape::Rect(r) if r.fill == fill => out.push(r.rect),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for s in h.output().shapes.iter().filter(|s| s.clip_rect == h.ctx.content_rect()) {
        look(&s.shape, theme::look().dialog, &mut out);
    }
    out
}

fn click(h: &mut H, at: Pos2) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(3);
}

fn arrow_at(h: &H) -> Pos2 {
    h.get_by_label_contains("How to use").rect().center()
}

fn cell_rect(h: &H, cell: &str) -> Rect {
    crate::linkcard::cell_rect(&h.state().0, CellRef::parse(cell).unwrap()).unwrap()
}

/// A cell in the last row that can be seen whole.
fn low_cell(h: &H) -> String {
    let cells = h.state().0.grid.cells_rect.unwrap();
    let row = (1..100).take_while(|r| cell_rect(h, &format!("D{r}")).bottom() <= cells.bottom()).last().unwrap();
    format!("D{row}")
}

fn bar(h: &H) -> Rect {
    BarLayout::get(&h.ctx).field
}

#[test]
fn line_two_says_what_the_part_means_until_there_is_an_answer() {
    let mut h = typing("D5", false, "=SUM(");
    assert_eq!((said(&h)["function"].clone(), line2(&h)), (json!("SUM"), "Adds numbers together.".into()));
    type_on(&mut h, "A1:A3");
    assert_eq!(line2(&h), "Answer so far: 148");
    type_on(&mut h, ", ");
    assert_eq!((said(&h)["part"].clone(), line2(&h)), (json!("number2"), "More numbers or ranges. Optional.".into()));
    assert_eq!(h.state().1.calc.last_asked(), Some("=SUM(A1:A3"), "a hidden answer is not worked out");
    type_on(&mut h, "A1)");
    assert_eq!((said(&h)["function"].clone(), line2(&h)), (Json::Null, "Answer so far: 188".into()));
    type_on(&mut h, "+VLOOKUP(A1");
    assert_eq!(line2(&h), "What to look for.");
}

#[test]
fn a_selected_part_and_a_formula_without_a_function() {
    let mut h = typing("D5", false, "=A1*2+A2");
    assert_eq!(line2(&h), "Answer so far: 142");
    assert!(h.query_by_label_contains("How to use").is_none(), "no arrow without a function");
    // Selected with the keyboard, as after F2 (while typing, a shifted arrow picks cells).
    h.state_mut().0.editor.as_mut().unwrap().enter_mode = false;
    let select = |h: &mut H, letters: usize| {
        for _ in 0..letters {
            h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
            h.run_steps(2);
        }
    };
    select(&mut h, 2);
    assert_eq!(line2(&h), "Selected part: 62", "A2");
    select(&mut h, 3);
    assert_eq!(line2(&h), "Answer so far: 142", "*2+A2 can't be read alone");
    h.key_press(Key::ArrowLeft);
    h.run_steps(2);
    select(&mut h, 2);
    assert_eq!(line2(&h), "Selected part: 40", "A1");
}

/// "A1," is no part with an answer of its own, and a new part begins behind it.
#[test]
fn a_selection_that_ends_after_a_comma_explains_the_next_part() {
    let mut h = typing("D5", false, "=SUM(A1,A2)");
    h.state_mut().0.editor.as_mut().unwrap().enter_mode = false;
    for (modifiers, times) in [(Modifiers::NONE, 3), (Modifiers::SHIFT, 3)] {
        for _ in 0..times {
            h.key_press_modifiers(modifiers, Key::ArrowLeft);
            h.run_steps(2);
        }
    }
    let ed = h.state().0.editor.as_ref().unwrap();
    assert_eq!((ed.anchor, ed.caret), (8, 5), "A1, is selected");
    assert_eq!(line2(&h), "More numbers or ranges. Optional.");
}

/// The rule that protects the typing: a click on the box or its arrow changes nothing about it.
#[test]
fn a_click_on_the_box_or_its_arrow_leaves_the_typing_alone() {
    for from_bar in [false, true] {
        let mut h = typing("D5", from_bar, "=SUM(A1:A3");
        let focus = h.ctx.memory(|m| m.focused());
        assert!(focus.is_some());
        let mode = h.state().0.editor.as_ref().unwrap().enter_mode;
        let body = rect(&h).left_bottom() + vec2(30.0, -12.0);
        click(&mut h, body);
        assert_eq!(h.ctx.memory(|m| m.focused()), focus, "bar={from_bar}: the box took the keyboard");
        type_on(&mut h, ",");
        assert_eq!(text(&h), "=SUM(A1:A3,");
        let at = arrow_at(&h);
        click(&mut h, at);
        assert_eq!(said(&h)["open"], json!(true));
        type_on(&mut h, "5");
        assert_eq!(text(&h), "=SUM(A1:A3,5", "bar={from_bar}");
        assert_eq!(h.state().0.editor.as_ref().unwrap().enter_mode, mode, "still the same way of typing");
        let at = arrow_at(&h);
        click(&mut h, at);
        assert_eq!(said(&h)["open"], json!(false));
        // egui's own rule is back: a click elsewhere works as before.
        h.input_mut().events.push(Event::PointerMoved(egui::pos2(5.0, 5.0)));
        h.run_steps(2);
        assert_eq!(h.ctx.options(|o| o.input_options.surrender_focus_on), Default::default());
    }
}

/// A letter typed in the same frame as the click isn't lost.
#[test]
fn a_letter_with_the_click_is_kept() {
    let mut h = typing("D5", false, "=SUM(A1");
    let at = arrow_at(&h);
    h.input_mut().events.extend([
        Event::PointerMoved(at),
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        Event::Text("0".into()),
    ]);
    h.run_steps(4);
    assert_eq!(text(&h), "=SUM(A10");
}

#[test]
fn arrow_keys_still_pick_cells_after_a_click_on_the_box() {
    let mut h = typing("D5", false, "=SUM(");
    let at = arrow_at(&h);
    click(&mut h, at);
    h.key_press(Key::ArrowUp);
    h.run_steps(3);
    assert_eq!(text(&h), "=SUM(D4");
}

#[test]
fn f1_opens_and_folds_and_escape_keeps_its_meaning() {
    let mut h = typing("D5", false, "=SUM(A1");
    for open in [true, false, true] {
        h.key_press(Key::F1);
        h.run_steps(3);
        assert_eq!(said(&h)["open"], json!(open));
    }
    assert_eq!(text(&h), "=SUM(A1");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.state().0.editor.is_none(), "Esc ends the edit");
    assert!(crate::smartfill::help_open(), "and leaves the details as they were");
    begin(&mut h, false, "=VLOOKUP(");
    assert_eq!(said(&h)["open"], json!(true), "remembered for the next formula");
    assert_eq!(line2(&h), "What to look for.", "what it does stands below already");
    h.key_press(Key::Enter);
    h.run_steps(2);
}

#[test]
fn the_list_of_names_has_the_place_to_itself() {
    let mut h = typing("D5", false, "=SUM(A1, AV");
    assert!(!h.state().0.editor.as_ref().unwrap().autocomplete.is_empty());
    assert!(shown(&h.ctx).is_none());
    type_on(&mut h, "ERAGE(");
    assert_eq!(said(&h)["function"], json!("AVERAGE"));
}

#[test]
fn the_setting_takes_the_answer_away_and_leaves_the_help() {
    crate::smartfill::set_answer_off(true);
    let mut h = typing("D5", false, "=SUM(A1:A3");
    assert_eq!(line2(&h), "The first number or range to add.");
    type_on(&mut h, ")");
    assert!(shown(&h.ctx).is_none(), "nothing left to say");
    crate::smartfill::set_answer_off(false);
}

/// Neither the cell, the typed text nor the formula bar is covered, wherever the cell is.
#[test]
fn the_box_covers_neither_the_typing_nor_the_formula_bar() {
    for open in [false, true] {
        for from_bar in [false, true] {
            for cell in ["K2", "A1", "D12", "low"] {
                let mut h = harness(if cell == "low" { "D12" } else { cell });
                let cell = &if cell == "low" { low_cell(&h) } else { cell.to_string() };
                h.state_mut().0.session.execute("selection.set", json!({"cell": cell})).unwrap();
                h.run_steps(3);
                begin(&mut h, from_bar, "=VLOOKUP(A1, A1:A3, 1, FALSE");
                crate::smartfill::set_help_open(open);
                h.run_steps(4);
                let (b, what) = (rect(&h), format!("{cell} open={open} bar={from_bar}"));
                assert!(painted(&h).contains(&b), "{what}: painted {:?}, not where it is reckoned {b:?}", painted(&h));
                assert!(!b.intersects(cell_rect(&h, cell).shrink(1.0)), "{what}: {b:?} covers the cell");
                assert!(!b.intersects(cell_editor(&h.ctx).expect("the editor's place is stored by the layer").shrink(1.0)), "{what}: over the text");
                assert!(!b.intersects(bar(&h)), "{what}: {b:?} covers the bar");
                let cells = h.state().0.grid.cells_rect.unwrap();
                assert!(cells.expand(0.5).contains_rect(b), "{what}: {b:?} leaves the sheet {cells:?}");
            }
        }
    }
    crate::smartfill::set_help_open(false);
}

#[test]
fn near_the_bottom_it_opens_upwards_and_the_two_lines_stay_by_the_cell() {
    let mut h = harness("D12");
    let low = low_cell(&h);
    h.state_mut().0.session.execute("selection.set", json!({"cell": low})).unwrap();
    h.run_steps(3);
    begin(&mut h, false, "=VLOOKUP(A1");
    crate::smartfill::set_help_open(true);
    h.run_steps(4);
    let (b, cell) = (rect(&h), cell_rect(&h, &low));
    assert!(b.bottom() <= cell.top(), "{b:?} above {cell:?}");
    let arrow = arrow_at(&h);
    assert!(cell.top() - arrow.y < 60.0, "line 1 is next to the cell");
    crate::smartfill::set_help_open(false);
}

#[test]
fn in_a_low_window_the_details_scroll_inside() {
    let mut h = harness_at("D5", vec2(1200.0, 420.0));
    begin(&mut h, false, "=VLOOKUP(A1");
    crate::smartfill::set_help_open(true);
    h.run_steps(4);
    let cells = h.state().0.grid.cells_rect.unwrap();
    assert!(cells.expand(0.5).contains_rect(rect(&h)), "{:?} in {cells:?}", rect(&h));
    crate::smartfill::set_help_open(false);
}

#[test]
fn on_another_sheet_it_stands_under_the_formula_bar() {
    let mut h = harness("D5");
    h.state_mut().0.session.execute("home.insertSheet", json!({})).unwrap();
    h.state_mut().0.session.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    h.run_steps(3);
    begin(&mut h, true, "=SUM(");
    h.state_mut().0.session.execute("sheet.activate", json!({"sheet": 1})).unwrap();
    h.run_steps(4);
    let (b, bar) = (rect(&h), bar(&h));
    assert!((b.top() - bar.bottom() - GAP).abs() < 1.0 && (b.left() - bar.left()).abs() < 1.0, "{b:?} under {bar:?}");
}

#[test]
fn an_open_box_folds_while_a_range_is_dragged() {
    let mut h = typing("D5", false, "=SUM(");
    crate::smartfill::set_help_open(true);
    h.run_steps(3);
    assert_eq!(said(&h)["open"], json!(true));
    let (from, to) = (cell_rect(&h, "A1").center(), cell_rect(&h, "A3").center());
    h.input_mut().events.push(Event::PointerMoved(from));
    h.input_mut().events.push(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    h.input_mut().events.push(Event::PointerMoved(to));
    h.run_steps(3);
    assert_eq!(said(&h)["open"], json!(false), "folded while dragging");
    h.input_mut().events.push(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(4);
    assert_eq!((said(&h)["open"].clone(), text(&h)), (json!(true), "=SUM(A1:A3".into()));
    crate::smartfill::set_help_open(false);
}

#[test]
fn the_cell_and_the_formula_bar_show_the_same_text() {
    for from_bar in [false, true] {
        let h = typing("K2", from_bar, "=IF(ROW(K:K");
        let shown = |label: &str| h.get_by_label(label).value().unwrap_or_default();
        assert_eq!(shown("Formula Bar"), "=IF(ROW(K:K");
        assert_eq!(shown("Cell Editor"), "=IF(ROW(K:K", "in step, not the old value");
        assert!(cell_editor(&h.ctx).unwrap().contains_rect(cell_rect(&h, "K2").shrink(1.0)), "the editor covers the old value");
    }
}

#[test]
fn a_formula_with_its_own_cell_in_it_says_so_and_enter_agrees() {
    let mut h = typing("A4", false, "=SUM(A1:A3");
    assert_eq!(line2(&h), "Answer so far: 148");
    h.key_press(Key::Escape);
    h.run_steps(3);
    begin(&mut h, false, "=SUM(A1:A4");
    assert_eq!(line2(&h), "Answer so far: uses its own cell");
    h.key_press(Key::Enter);
    h.run_steps(4);
    let v = h.state().0.session.active().unwrap().wb.sheet(0).unwrap().value(CellRef::parse("A4").unwrap());
    assert_eq!(v, gridcraft_engine::core::Value::Error(gridcraft_engine::core::CellError::Circ));
}

/// The cell is out of sight and the formula bar is hidden: there is no place to stand.
#[test]
fn without_the_cell_and_the_bar_there_is_no_box() {
    for bar in [true, false] {
        let mut h = harness("D5");
        h.state_mut().0.session.execute("home.insertSheet", json!({})).unwrap();
        h.state_mut().0.session.execute("sheet.activate", json!({"sheet": 0})).unwrap();
        h.state_mut().0.session.prefs.formula_bar = bar;
        h.run_steps(3);
        begin(&mut h, false, "=SUM(");
        assert!(shown(&h.ctx).is_some(), "bar={bar}: beside the cell");
        h.state_mut().0.session.execute("sheet.activate", json!({"sheet": 1})).unwrap();
        h.run_steps(4);
        assert_eq!(shown(&h.ctx).is_some(), bar, "bar={bar}");
    }
}

/// A formula of so many lines that its editor fills the sheet: the sheet tabs stay free.
#[test]
fn a_very_long_formula_leaves_the_sheet_tabs_free() {
    // The top row: the formula bar grows with the text here and pushes lower rows out of sight.
    let mut h = harness_at("D1", vec2(1200.0, 460.0));
    begin(&mut h, false, "=SUM(");
    let mut seen = Vec::new();
    for _ in 0..30 {
        let more = "A1+A2+A3+".repeat(12);
        h.input_mut().events.push(Event::Text(more));
        h.run_steps(3);
        let cells = h.state().0.grid.cells_rect.unwrap();
        let (b, editor) = (h.state().1.last.map(|l| l.0), cell_editor(&h.ctx).unwrap());
        assert!(b.is_none_or(|b| cells.expand(0.5).contains_rect(b) && !b.intersects(editor.shrink(1.0))), "{b:?} in {cells:?}, editor {editor:?}");
        seen.push(b.is_some());
    }
    assert!(seen.first() == Some(&true) && seen.last() == Some(&false), "{seen:?}");
}

#[test]
fn line_one_follows_the_language_of_the_formula() {
    let mut h = typing("D5", false, "=SUM(");
    let of = |h: &H, locale| {
        let said = Said { call: Called::find("SUM", 0, locale), label: "x".into(), value: None };
        Paper::new(&h.ctx, &said, false, 600.0).one.unwrap().text().to_string()
    };
    assert_eq!(of(&h, FormulaLocale::En), "SUM(number1, [number2], …)");
    assert_eq!(of(&h, FormulaLocale::Es), "SUMA(number1; [number2]; …)");
    // And the box takes the language from the edit.
    h.state_mut().0.editor.as_mut().unwrap().locale = FormulaLocale::Es;
    type_on(&mut h, "A1;");
    assert_eq!(said(&h)["part"], json!("number2"));
}

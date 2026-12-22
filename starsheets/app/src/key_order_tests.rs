//! Card 430: values typed in the grid land in the cells they were typed for when many keys share a frame.
use egui::{Event, Key, Modifiers};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

type Harness = egui_kittest::Harness<'static, SheetApp>;

fn harness() -> Harness {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), Services::default());
    app.ui.sheets_keys = true;
    app.fonts_ready = true;
    app.session.execute("file.new", json!({})).unwrap();
    app.session.execute("selection.set", json!({"range": "A1"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 700.0)).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut SheetApp| {
            ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            app.ui(ui);
        },
        app,
    );
    egui_extras::install_image_loaders(&h.ctx);
    starbase_design::fonts::install_shared_faces(&h.ctx);
    h.run_steps(4);
    assert!(h.state().grid.cells_rect.is_some(), "the grid is drawn");
    h
}

fn press(key: Key, m: Modifiers) -> [Event; 2] {
    [true, false].map(|pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: m })
}

/// Letters as the browser sends them, `⏎` Enter, `⇥` Tab, `⇤` Shift+Tab, `→` the arrow, `⎋` Escape.
fn keys(s: &str) -> Vec<Event> {
    s.chars()
        .flat_map(|c| match c {
            '⏎' => press(Key::Enter, Modifiers::NONE).to_vec(),
            '⇥' => press(Key::Tab, Modifiers::NONE).to_vec(),
            '⇤' => {
                let [down, up] = press(Key::Tab, Modifiers::SHIFT);
                vec![Event::ModifiersChanged(Modifiers::SHIFT), down, up, Event::ModifiersChanged(Modifiers::NONE)]
            }
            '→' => press(Key::ArrowRight, Modifiers::NONE).to_vec(),
            '⎋' => press(Key::Escape, Modifiers::NONE).to_vec(),
            c => match Key::from_name(&c.to_ascii_uppercase().to_string()) {
                Some(k) => {
                    let [down, up] = press(k, Modifiers::NONE);
                    vec![down, Event::Text(c.to_string()), up]
                }
                None => vec![Event::Text(c.to_string())],
            },
        })
        .collect()
}

/// One drawn frame with everything in `s`, as the web app hands it over, and the frames after it.
fn burst(h: &mut Harness, s: &str) {
    h.input_mut().events.extend(keys(s));
    for _ in 0..60 {
        let ctx = h.ctx.clone();
        let place = crate::input::keys_place(&ctx, h.state(), false);
        starbase_design::key_order::step(&ctx, h.input_mut(), place);
        h.step();
    }
}

fn cell(h: &Harness, a1: &str) -> String {
    let at = gridcraft_engine::core::CellRef::parse(a1).unwrap();
    h.state().session.active().and_then(|d| d.wb.sheet(0)).map(|sh| sh.input_text(at)).unwrap_or_default()
}

fn cells<const N: usize>(h: &Harness, at: [&str; N]) -> [String; N] {
    at.map(|a| cell(h, a))
}

#[test]
fn letters_after_enter_in_an_open_cell_go_to_the_next_cell() {
    let mut h = harness();
    burst(&mut h, "a");
    burst(&mut h, "a11⏎bb22⏎cc33⏎");
    assert_eq!(cells(&h, ["A1", "A2", "A3", "A4"]), ["aa11", "bb22", "cc33", ""]);
}

#[test]
fn letters_after_tab_and_shift_tab_go_to_the_cell_moved_to() {
    let mut h = harness();
    burst(&mut h, "a");
    burst(&mut h, "1⇥b2⇥c3⇤d4⏎");
    assert_eq!(cells(&h, ["A1", "B1", "C1"]), ["a1", "d4", "c3"]);
}

#[test]
fn letters_after_an_arrow_go_to_the_cell_moved_to() {
    let mut h = harness();
    burst(&mut h, "1");
    burst(&mut h, "2→34→→5⏎");
    assert_eq!(cells(&h, ["A1", "B1", "C1", "D1"]), ["12", "34", "", "5"]);
    let mut h = harness();
    burst(&mut h, "12→34→5⏎");
    assert_eq!(cells(&h, ["A1", "B1", "C1"]), ["12", "34", "5"], "all from one frame, no cell open");
}

#[test]
fn enter_opens_the_cell_and_the_letters_are_added_to_it() {
    let mut h = harness();
    h.state_mut().session.execute("cell.set", json!({"cell": "A1", "input": "tea"})).unwrap();
    burst(&mut h, "⏎pot⏎x⏎");
    assert_eq!(cells(&h, ["A1", "A2"]), ["teapot", "x"]);
}

#[test]
fn escape_drops_only_what_was_typed_before_it() {
    let mut h = harness();
    burst(&mut h, "a");
    burst(&mut h, "bc⎋new⏎");
    assert_eq!(cells(&h, ["A1", "A2"]), ["new", ""]);
}

#[test]
fn accented_letters_keep_their_place() {
    let mut h = harness();
    burst(&mut h, "f");
    burst(&mut h, "ête⏎être⏎");
    assert_eq!(cells(&h, ["A1", "A2"]), ["fête", "être"]);
}

/// Firefox, 22 December: `^` and `e` right after an Enter were composed while the cell was closing. The
/// grid had the keys when the finished letter came, takes only plain text, and the cell showed "t".
#[test]
fn an_accent_composed_as_the_cell_closes_is_not_lost() {
    let preedit = Event::Ime(egui::ImeEvent::Preedit { text: "¨".into(), active_range_chars: None });
    let commit = Event::Ime(egui::ImeEvent::Commit("ü".into()));
    for later in [false, true] {
        let mut h = harness();
        burst(&mut h, "a");
        h.input_mut().events.extend(keys("⏎"));
        h.input_mut().events.push(preedit.clone());
        if later {
            burst(&mut h, "");
        }
        h.input_mut().events.push(commit.clone());
        burst(&mut h, "t⏎x⏎");
        assert_eq!(cells(&h, ["A1", "A2", "A3"]), ["a", "üt", "x"], "finished in a later frame: {later}");
    }
}

#[test]
fn two_hundred_values_in_a_few_slow_frames_are_all_in_their_cells() {
    let mut h = harness();
    let all: String = (0..200).map(|n| format!("v{n}⏎")).collect();
    let all: Vec<char> = all.chars().collect();
    // 7 keys a frame, so the frames begin at every place in a value.
    for part in all.chunks(7) {
        h.input_mut().events.extend(keys(&part.iter().collect::<String>()));
        let ctx = h.ctx.clone();
        let place = crate::input::keys_place(&ctx, h.state(), false);
        starbase_design::key_order::step(&ctx, h.input_mut(), place);
        h.step();
    }
    for _ in 0..5 {
        burst(&mut h, "");
    }
    let wrong: Vec<_> = (0..200).filter(|n| cell(&h, &format!("A{}", n + 1)) != format!("v{n}")).collect();
    assert!(wrong.is_empty(), "wrong rows: {wrong:?}");
}

/// One frame, as eframe runs it: this frame's new events after what it still had.
fn frame(h: &mut Harness, events: Vec<Event>) {
    h.input_mut().events.extend(events);
    let ctx = h.ctx.clone();
    let place = crate::input::keys_place(&ctx, h.state(), false);
    starbase_design::key_order::step(&ctx, h.input_mut(), place);
    h.step();
}

fn mouse(at: egui::Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// Somewhere in the grid right of and below the cells typed in.
fn far_cell(h: &Harness) -> egui::Pos2 {
    h.state().grid.cells_rect.unwrap().min + egui::vec2(350.0, 250.0)
}

fn active(h: &Harness) -> String {
    h.state().session.active().unwrap().selection.active.a1()
}

/// eframe draws a frame inside the press and one inside the release of a mouse button.
#[test]
fn a_click_in_the_middle_of_fast_typing_loses_no_letters() {
    for open in ["", "1→2"] {
        let mut h = harness();
        let at = far_cell(&h);
        frame(&mut h, vec![Event::PointerMoved(at)]);
        h.input_mut().events.extend(keys(if open.is_empty() { "1⏎2⏎3" } else { open }));
        frame(&mut h, vec![mouse(at, true)]);
        frame(&mut h, vec![mouse(at, false)]);
        burst(&mut h, "z⏎");
        let row = |n: u32| cells(&h, ["A1", "A2", "A3", "B1"])[n as usize].clone();
        if open.is_empty() {
            assert_eq!([row(0), row(1), row(2)], ["1", "2", "3"]);
        } else {
            assert_eq!([row(0), row(3)], ["1", "2"]);
        }
        let below = gridcraft_engine::core::CellRef::parse(&active(&h)).unwrap();
        let clicked = gridcraft_engine::core::CellRef::new(below.row - 1, below.col);
        assert!(clicked.col >= 2 && clicked.row >= 5, "the click chose {}", clicked.a1());
        assert_eq!(cell(&h, &clicked.a1()), "z", "typed after the click: in the clicked cell");
    }
}

#[test]
fn a_drag_right_after_fast_typing_selects() {
    let mut h = harness();
    let at = far_cell(&h);
    let to = at + egui::vec2(220.0, 90.0);
    frame(&mut h, vec![Event::PointerMoved(at)]);
    h.input_mut().events.extend(keys("1⏎2⏎3⏎"));
    frame(&mut h, vec![mouse(at, true)]);
    frame(&mut h, vec![Event::PointerMoved(at + egui::vec2(60.0, 30.0)), Event::PointerMoved(to)]);
    frame(&mut h, vec![mouse(to, false)]);
    burst(&mut h, "");
    assert_eq!(cells(&h, ["A1", "A2", "A3"]), ["1", "2", "3"]);
    let r = h.state().session.active().unwrap().selection.ranges[0];
    assert!(r.end.col > r.start.col && r.end.row > r.start.row, "a range is selected: {r:?}");
}

#[test]
fn letters_after_a_copy_are_kept() {
    let mut h = harness();
    h.state_mut().session.execute("cell.set", json!({"cell": "A1", "input": "tea"})).unwrap();
    h.input_mut().events.extend(press(Key::C, Modifiers::CTRL | Modifiers::COMMAND));
    h.input_mut().events.push(Event::Copy);
    burst(&mut h, "x⏎");
    assert_eq!(cell(&h, "A1"), "x");
}

#[test]
fn a_tab_hidden_in_the_middle_of_typing_keeps_the_order() {
    let mut h = harness();
    h.input_mut().events.extend(keys("1⏎2⏎3⏎"));
    let ctx = h.ctx.clone();
    frame(&mut h, vec![]);
    for _ in 0..3 {
        // Hidden: eframe draws nothing and puts the events back.
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().occluded = Some(true);
        let place = crate::input::keys_place(&ctx, h.state(), false);
        starbase_design::key_order::step(&ctx, h.input_mut(), place);
    }
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().occluded = Some(false);
    burst(&mut h, "4⏎");
    assert_eq!(cells(&h, ["A1", "A2", "A3", "A4"]), ["1", "2", "3", "4"]);
}

/// One key a frame, with `idle` empty frames after each, or everything in one frame (`None`).
fn type_paced(h: &mut Harness, s: &str, idle: Option<usize>) {
    let Some(idle) = idle else { return burst(h, s) };
    for c in s.chars() {
        let mut key = keys(&c.to_string());
        // Shift is let go in a later frame than the Tab.
        let up = if c == '⇤' { key.split_off(2) } else { Vec::new() };
        frame(h, key);
        frame(h, up);
        (0..idle).for_each(|_| frame(h, vec![]));
    }
    burst(h, "");
}

/// Also when an arrow or Shift+Tab comes in the frame after a cell opened or closed: egui gave the
/// keyboard to the scroll bar then, and the letters after it were lost.
#[test]
fn the_same_keys_reach_the_same_cells_however_the_frames_fall() {
    for (typed, want) in [
        ("1→2⏎", ["1", "2", "", ""]),
        ("12→34→→5⏎", ["12", "34", "", "5"]),
        ("a1⇥b2⇥c3⇤d4⏎", ["a1", "d4", "c3", ""]),
        ("1→2⇥3→4⏎", ["1", "2", "3", "4"]),
    ] {
        for idle in [None, Some(0), Some(1), Some(3)] {
            let mut h = harness();
            type_paced(&mut h, typed, idle);
            assert_eq!(cells(&h, ["A1", "B1", "C1", "D1"]), want, "{typed}, empty frames between the keys: {idle:?}");
        }
    }
}

/// Values typed ahead of a slow page: each Tab or Enter takes one frame, or the page falls ever
/// further behind (seen in Chromium: Tab took two, and the last values came seconds later).
#[test]
fn values_typed_ahead_take_one_frame_each() {
    for (end, last) in [('⇥', "T1"), ('⏎', "A20")] {
        let mut h = harness();
        // The first frame ends in the middle of a value, as when real typing begins.
        frame(&mut h, keys("a"));
        frame(&mut h, keys("a"));
        let rest: String = (1..20).map(|n| format!("{end}v{n:02}")).collect();
        frame(&mut h, keys(&format!("00{rest}{end}")));
        let mut frames = 1;
        while cell(&h, last).is_empty() {
            assert!(frames < 200, "{end}: the last value never came");
            frame(&mut h, vec![]);
            frames += 1;
        }
        assert_eq!([cell(&h, "A1").as_str(), &cell(&h, last)], ["aa00", "v19"], "{end}");
        assert!(frames <= 25, "{end}: 20 values took {frames} frames");
    }
}

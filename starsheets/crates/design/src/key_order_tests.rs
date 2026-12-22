//! Card 430: which keys share a frame, and that none is lost or changes places.
use crate::key_order::{Place, box_or_page, put_back, step};
use egui::{Context, Event, Key, Modifiers, RawInput};

const CELL: Place = Place::Cell { arrows: true, settle: false };
const FORMULA: Place = Place::Cell { arrows: true, settle: true };

fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
}

/// "ab<Enter>cd" as events: letters as text, a named key as press and release, `<S-Tab>` with Shift,
/// `<C-F>` with Ctrl, `<A-Enter>` with Alt, `<+Enter>` pressed without a release (a held key).
fn keys(s: &str) -> Vec<Event> {
    let (mut out, mut rest) = (Vec::new(), s);
    while let Some(c) = rest.chars().next() {
        if c != '<' {
            out.push(Event::Text(c.to_string()));
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let (name, after) = rest[1..].split_once('>').unwrap();
        rest = after;
        let (m, name) = match name.split_at(name.len().min(2)) {
            ("S-", n) => (Modifiers::SHIFT, n),
            ("C-", n) => (Modifiers::CTRL | Modifiers::COMMAND, n),
            ("A-", n) => (Modifiers::ALT, n),
            _ => (Modifiers::NONE, name),
        };
        let held = name.starts_with('+');
        let k = Key::from_name(name.trim_start_matches('+')).unwrap();
        out.push(key(k, true, m));
        if !held {
            out.push(key(k, false, m));
        }
    }
    out
}

/// The presses and letters of a frame, written as in [`keys`].
fn show(events: &[Event]) -> String {
    events
        .iter()
        .map(|e| match e {
            Event::Text(t) => t.clone(),
            Event::Paste(t) => format!("[{t}]"),
            Event::Copy => "[copy]".into(),
            Event::PointerButton { pressed, .. } => if *pressed { "(down)" } else { "(up)" }.into(),
            Event::PointerMoved(_) => "~".into(),
            Event::Key { key, pressed: true, .. } => format!("<{}>", key.name()),
            _ => String::new(),
        })
        .collect()
}

/// The frames `s` is handed out in while `place` has the keys.
fn frames_of(events: Vec<Event>, place: Place) -> Vec<String> {
    let ctx = Context::default();
    let mut raw = RawInput { events, ..Default::default() };
    let mut out = Vec::new();
    for _ in 0..50 {
        step(&ctx, &mut raw, place);
        if raw.events.is_empty() {
            return out;
        }
        out.push(show(&std::mem::take(&mut raw.events)));
    }
    panic!("the keys never ran out: {out:?}");
}

fn frames(s: &str, place: Place) -> Vec<String> {
    frames_of(keys(s), place)
}

#[test]
fn what_follows_enter_or_tab_in_a_cell_waits_a_frame() {
    assert_eq!(frames("11<Enter>22<Tab>3", CELL), ["11<Enter>", "22<Tab>", "3"]);
    assert_eq!(frames("1<Tab><Tab>2", CELL), ["1<Tab>", "<Tab>", "2"], "two Tabs are two steps");
}

#[test]
fn a_formula_is_drawn_before_its_enter() {
    assert_eq!(frames("=le<Enter>3", FORMULA), ["=le", "<Enter>", "3"]);
    assert_eq!(frames("=PY<Tab>3", FORMULA), ["=PY", "<Tab>", "3"]);
}

#[test]
fn keys_that_act_on_the_letters_before_them_come_after_those() {
    for k in ["Escape", "ArrowRight", "F4", "A-Enter"] {
        let shown = k.trim_start_matches("A-");
        let shown = Key::from_name(shown).unwrap().name();
        assert_eq!(frames(&format!("1<{k}>2"), CELL), ["1".to_string(), format!("<{shown}>"), "2".into()], "{k}");
    }
    let edit = Place::Cell { arrows: false, settle: false };
    assert_eq!(frames("1<ArrowLeft>2", edit).len(), 1, "an arrow that moves the caret keeps its place by itself");
}

#[test]
fn the_grid_opens_a_cell_and_the_letters_follow() {
    assert_eq!(frames("<Enter>x", Place::Grid), ["<Enter>", "x"]);
    assert_eq!(frames("<F2>x", Place::Grid), ["<F2>", "x"]);
    assert_eq!(frames("1<ArrowRight>2", Place::Grid)[0], "1", "the arrow is for the cell the 1 opened");
    for k in ["Home", "End", "Delete", "PageDown", "C-B"] {
        assert_eq!(frames(&format!("1<{k}>"), Place::Grid)[0], "1", "{k}");
    }
    assert_eq!(frames("1<Tab>2", Place::Grid), ["1<Tab>", "2"]);
    assert_eq!(frames("<Tab><Tab><ArrowDown><ArrowDown>x", Place::Grid).len(), 1, "moving about keeps its pace");
}

#[test]
fn a_box_gives_up_the_keys_before_the_next_letters() {
    assert_eq!(frames("milk<Enter>eggs", Place::Box), ["milk<Enter>", "eggs"]);
    assert_eq!(frames("ab<Tab>cd", Place::Box), ["ab", "<Tab>", "cd"]);
    assert_eq!(frames("ab<Escape>cd", Place::Box), ["ab", "<Escape>", "cd"]);
    assert_eq!(frames("a<ArrowLeft>b", Place::Box).len(), 1);
}

#[test]
fn a_page_takes_all_its_keys_at_once_but_a_shortcut_comes_first() {
    assert_eq!(frames("one<Enter>two<Tab>x<Escape>", Place::Page).len(), 1);
    assert_eq!(frames("<C-F>cat", Place::Page), ["<F>", "cat"]);
    assert_eq!(frames("<C-B><C-I>", Place::Page).len(), 1, "no letters: nothing to wait for");
    let mut paste = keys("<C-V>");
    paste.insert(1, Event::Paste("p".into()));
    paste.extend(keys("x"));
    assert_eq!(frames_of(paste, Place::Page), ["<V>[p]", "x"], "Ctrl+V keeps its paste");
}

#[test]
fn a_paste_after_enter_goes_to_the_next_cell() {
    let mut e = keys("1<Enter>");
    e.push(Event::Paste("p".into()));
    assert_eq!(frames_of(e, CELL), ["1<Enter>", "[p]"]);
}

#[test]
fn a_held_key_stays_in_one_frame() {
    assert_eq!(frames("<+ArrowRight><+ArrowRight><+ArrowRight>", CELL).len(), 1);
    assert_eq!(frames("<+Enter><+Enter>", Place::Box).len(), 1);
    assert_eq!(frames("<+Enter><+Enter>x", Place::Box), ["<Enter>", "<Enter>", "x"]);
}

#[test]
fn accents_and_input_methods_keep_their_place() {
    let mut e = keys("ê<Enter>");
    e.push(Event::Ime(egui::ImeEvent::Commit("に".into())));
    let ctx = Context::default();
    let mut raw = RawInput { events: e.clone(), ..Default::default() };
    step(&ctx, &mut raw, CELL);
    assert_eq!(raw.events, e[..2]);
    raw.events.clear();
    step(&ctx, &mut raw, CELL);
    assert_eq!(raw.events, e[2..]);
}

#[test]
fn new_keys_come_after_the_waiting_ones_and_shift_is_as_it_was() {
    let ctx = Context::default();
    let shift = |m| Event::ModifiersChanged(m);
    let mut raw = RawInput { events: keys("1"), ..Default::default() };
    raw.events.push(shift(Modifiers::SHIFT));
    raw.events.extend(keys("<S-Tab>"));
    raw.events.push(shift(Modifiers::NONE));
    step(&ctx, &mut raw, CELL);
    assert_eq!(show(&raw.events), "1<Tab>");
    assert!(!raw.events.contains(&shift(Modifiers::NONE)), "Shift is let go in the next frame: {:?}", raw.events);
    raw.events = keys("3");
    step(&ctx, &mut raw, CELL);
    assert_eq!(show(&raw.events), "3");
    assert!(raw.events.contains(&shift(Modifiers::NONE)));
}

fn button(pressed: bool) -> Event {
    Event::PointerButton { pos: egui::pos2(5.0, 5.0), button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// `events`, then `more`.
fn then(mut events: Vec<Event>, more: impl IntoIterator<Item = Event>) -> Vec<Event> {
    events.extend(more);
    events
}

/// eframe hands a hidden tab's events over, draws nothing, puts them back and hands them over again.
#[test]
fn a_hidden_tab_keeps_the_order_however_often_its_events_come_back() {
    let ctx = Context::default();
    let mut raw = RawInput { events: keys("1<Enter>2<Enter>3"), ..Default::default() };
    step(&ctx, &mut raw, CELL);
    assert_eq!(show(&std::mem::take(&mut raw.events)), "1<Enter>");
    raw.events = keys("4");
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().occluded = Some(true);
    for _ in 0..3 {
        step(&ctx, &mut raw, CELL);
        assert_eq!(show(&raw.events), "2<Enter>34");
    }
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().occluded = Some(false);
    step(&ctx, &mut raw, CELL);
    assert_eq!(show(&std::mem::take(&mut raw.events)), "2<Enter>");
    step(&ctx, &mut raw, CELL);
    assert_eq!(show(&raw.events), "34");
}

#[test]
fn a_mouse_button_ends_its_frame() {
    let click = then(keys("3"), [button(true), button(false)]);
    assert_eq!(frames_of(then(click, keys("z")), Place::Grid), ["3", "(down)", "(up)", "z"]);
    assert_eq!(frames_of(vec![Event::PointerMoved(egui::pos2(1.0, 1.0)), button(true)], Place::Page), ["~(down)"], "alone: at once");
}

#[test]
fn a_drag_that_waited_keeps_its_moves_before_its_release() {
    let ctx = Context::default();
    let moved = Event::PointerMoved(egui::pos2(9.0, 9.0));
    let mut raw = RawInput { events: then(keys("1<Enter>"), [button(true), moved.clone(), moved, button(false)]), ..Default::default() };
    let mut out = Vec::new();
    for _ in 0..4 {
        step(&ctx, &mut raw, CELL);
        out.push(show(&std::mem::take(&mut raw.events)));
    }
    assert_eq!(out, ["1<Enter>", "(down)", "~~", "(up)"]);
}

#[test]
fn each_use_of_the_clipboard_ends_its_frame() {
    let copy = then(keys("<C-C>"), [Event::Copy]);
    assert_eq!(frames_of(then(copy, keys("x")), Place::Grid), ["<C>[copy]", "x"]);
    let paste = then(keys("<C-F><C-V>"), [Event::Paste("p".into())]);
    assert_eq!(frames_of(paste, Place::Page), ["<F>", "<V>[p]"], "a paste into what Ctrl+F opened");
    let typed = then(keys("a"), [Event::Paste("p".into())]);
    assert_eq!(frames_of(typed, Place::Grid), ["a", "[p]"], "the paste is for the cell the a opened");
}

/// Ctrl+V as the browser sends it: the key, then the paste; held, both again without a release.
fn ctrl_v(times: usize) -> Vec<Event> {
    let m = Modifiers::CTRL | Modifiers::COMMAND;
    let mut out: Vec<Event> =
        (0..times).flat_map(|_| [key(Key::V, true, m), Event::Paste("p".into()), Event::PointerMoved(egui::pos2(1.0, 1.0))]).collect();
    out.push(key(Key::V, false, m));
    out
}

#[test]
fn a_held_paste_stops_when_the_key_is_let_go() {
    for place in [Place::Grid, CELL, Place::Box, Place::Page] {
        assert_eq!(frames_of(then(ctrl_v(3), keys("x")), place), ["<V>[p]~<V>[p]~<V>[p]", "~x"], "{place:?}: the repeats share a frame");
        assert_eq!(frames_of(then(ctrl_v(1), ctrl_v(1)), place), ["<V>[p]", "~<V>[p]~"], "{place:?}: pressed twice is two pastes");
        let desktop = vec![Event::Paste("p".into()); 3];
        assert_eq!(frames_of(desktop, place), ["[p][p][p]"], "{place:?}: the desktop sends no key with a paste");
        let other = then(ctrl_v(1)[..2].to_vec(), then(keys("<+Enter>"), ctrl_v(1)));
        assert_eq!(frames_of(other, place)[0], "<V>[p]", "{place:?}: another key between them");
    }
    let typed = then(keys("a"), ctrl_v(2));
    assert_eq!(frames_of(typed, Place::Grid), ["a", "<V>[p]~<V>[p]~"], "the first paste still waits for the cell the a opened");
}

#[test]
fn an_arrow_waits_until_the_widget_that_just_got_the_keyboard_has_claimed_it() {
    for k in ["ArrowRight", "Tab", "S-Tab"] {
        let ctx = Context::default();
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique("cell")));
        let mut raw = RawInput { events: keys(&format!("a<{k}>b")), ..Default::default() };
        let mut out = Vec::new();
        // No frame is drawn here, so the widget never claims its keys: the wait still ends.
        for _ in 0..3 {
            step(&ctx, &mut raw, Place::Page);
            out.push(show(&std::mem::take(&mut raw.events)));
        }
        let shown = Key::from_name(k.trim_start_matches("S-")).unwrap().name();
        assert_eq!(out, ["a".to_string(), String::new(), format!("<{shown}>b")], "{k}");
    }
    // Each cell's box has the same id, so only the place tells that a cell has just opened.
    let ctx = Context::default();
    let mut raw = RawInput { events: keys("1<ArrowRight>2"), ..Default::default() };
    let mut out = Vec::new();
    for place in [Place::Grid, CELL, CELL, Place::Grid] {
        step(&ctx, &mut raw, place);
        out.push(show(&std::mem::take(&mut raw.events)));
    }
    assert_eq!(out, ["1", "", "<Right>", "2"]);
    assert_eq!(frames("a<ArrowRight>b", Place::Page).len(), 1, "nothing has just got the keyboard: no wait");
}

#[test]
fn a_composition_over_several_frames_stays_whole() {
    let preedit = |t: &str| Event::Ime(egui::ImeEvent::Preedit { text: t.into(), active_range_chars: None });
    let commit = Event::Ime(egui::ImeEvent::Commit("にほん".into()));
    let typed = [then(keys("1<Enter>"), [preedit("に")]), vec![preedit("にほ"), preedit("にほん")], then(vec![commit], keys("<Enter>x"))];
    let ctx = Context::default();
    let mut raw = RawInput::default();
    let mut out = Vec::new();
    for n in 0..8 {
        raw.events = typed.get(n).cloned().unwrap_or_default();
        step(&ctx, &mut raw, CELL);
        out.append(&mut raw.events);
    }
    assert_eq!(out, typed.concat(), "all of it, once, in order");
}

#[test]
fn what_waits_asks_for_its_frame_and_what_was_put_back_goes_first() {
    let ctx = Context::default();
    for _ in 0..3 {
        // The test has no painter: drop the frame's texture changes on purpose.
        ctx.run_ui(RawInput::default(), |_| {}).textures_delta.clear();
    }
    assert!(!ctx.has_requested_repaint(), "at rest");
    let mut raw = RawInput { events: keys("1<Enter>2"), ..Default::default() };
    step(&ctx, &mut raw, CELL);
    assert!(ctx.has_requested_repaint(), "the 2 waits for a frame nobody else asks for");
    put_back(&ctx, keys("0"));
    raw.events = keys("3");
    step(&ctx, &mut raw, CELL);
    assert_eq!(show(&raw.events), "023", "put back, waiting, new (the release of Enter shows nothing)");
}

/// A real one-line box: Enter adds the item and keeps the box, as the lists in Kanban and Notes do.
#[test]
fn items_typed_in_one_frame_are_all_added() {
    let mut h = egui_kittest::Harness::builder().with_accessibility_check(false).build_ui_state(
        |ui, (text, items): &mut (String, Vec<String>)| {
            let r = ui.text_edit_singleline(text);
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                items.push(std::mem::take(text));
                r.request_focus();
            } else if items.is_empty() && text.is_empty() {
                r.request_focus();
            }
        },
        (String::new(), Vec::new()),
    );
    h.run_steps(2);
    h.input_mut().events = keys("milk<Enter>eggs<Enter>tea<Enter>");
    for _ in 0..8 {
        let ctx = h.ctx.clone();
        let place = box_or_page(&ctx);
        assert_eq!(place, Place::Box);
        step(&ctx, h.input_mut(), place);
        h.step();
    }
    assert_eq!(h.state().1, ["milk", "eggs", "tea"]);
}

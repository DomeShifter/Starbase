//! The Keyboard shortcuts window over a page that reads the keyboard itself, as the editors do.

use super::*;
use egui::{Pos2, Rect};
use egui_kittest::Harness;

const SIZES: [(f32, f32); 2] = [(1280.0, 720.0), (640.0, 720.0)];
const LOOKS: [&Look; 2] = [&Look::LIGHT, &Look::DARK];

fn groups() -> Vec<ShortcutGroup> {
    let g = |t: &str, rows: &[(&str, &str)]| ShortcutGroup { title: t.into(), rows: rows.iter().map(|(n, k)| Shortcut::new(*n, k)).collect() };
    vec![
        g("Common", &[("Undo", "Ctrl+Z"), ("Redo", "Ctrl+Y"), ("Copy", "Ctrl+C"), ("Zoom in", "Ctrl++")]),
        g("Rows and columns", &[("Select row", "Shift+Space"), ("Insert row above", "Ctrl+Alt+=")]),
        g("Format", &[("Bold", "Ctrl+B"), ("Version history \u{203a} See the whole version history of this file", "Ctrl+Alt+Shift+H")]),
        g("Move around", &[("Bring to front", "Ctrl+Shift+↑")]),
    ]
}

/// The app: the window, then a page with one text box that also counts what it sees of the keyboard.
#[derive(Default)]
struct Page {
    window: ShortcutsWindow,
    text: String,
    seen: usize,
    other: bool,
    out: ShortcutsOut,
}

type Win = Harness<'static, Page>;

fn harness((w, h): (f32, f32), look: &'static Look) -> Win {
    let mut h = Harness::builder().with_size(vec2(w, h)).build_ui_state(
        move |ui, st: &mut Page| {
            let ctx = ui.ctx().clone();
            st.out = st.window.ui(&ctx, look, groups, &|_, _| None);
            if st.other {
                egui::Modal::new(Id::unique("another window")).show(&ctx, |ui| ui.label("Share"));
            }
            st.seen += ctx.input(|i| i.events.iter().filter(|e| is_typing(e)).count());
            let name = ui.label("Page").id;
            ui.add(egui::TextEdit::singleline(&mut st.text).id(page_box())).labelled_by(name);
        },
        Page::default(),
    );
    h.step();
    h
}

fn page_box() -> Id {
    Id::unique("the page")
}

fn steps(h: &mut Win, n: usize) {
    (0..n).for_each(|_| h.step());
}

fn open(h: &mut Win) {
    h.state_mut().window.open = true;
    steps(h, 2);
}

/// Open with the cursor in the page's text.
fn open_from_text(look: &'static Look) -> Win {
    let mut h = harness(SIZES[0], look);
    h.ctx.memory_mut(|m| m.request_focus(page_box()));
    h.step();
    typed(&mut h, "one");
    assert_eq!(h.state().text, "one");
    open(&mut h);
    h
}

fn typed(h: &mut Win, t: &str) {
    h.event(Event::Text(t.into()));
    h.step();
}

fn key(h: &mut Win, key: Key) {
    for pressed in [true, false] {
        h.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    }
    h.step();
}

fn click(h: &mut Win, at: Pos2) {
    h.event(Event::PointerMoved(at));
    h.step();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.step();
    }
}

fn at(h: &Win, name: &str) -> Rect {
    h.state().out.targets.iter().find(|t| t.0 == name).unwrap_or_else(|| panic!("no {name}")).1
}

fn found(search: &str) -> Vec<String> {
    filter_shortcuts(groups(), search).into_iter().flat_map(|g| g.rows).map(|r| r.name).collect()
}

#[test]
fn search_finds_a_name_or_keys_however_they_are_typed() {
    assert_eq!(filter_shortcuts(groups(), "").len(), 4);
    for q in ["bold", "BOLD", "ctrl b", "Ctrl+B", "ctrlb", " ctrl + b "] {
        assert_eq!(found(q), ["Bold"], "{q}");
    }
    assert_eq!(found("space"), ["Select row"]);
    assert!(found("zzz").is_empty());
}

#[test]
fn a_plus_key_stays_one_key() {
    assert_eq!(keys_of("Ctrl++"), ["Ctrl", "+"]);
    assert_eq!(keys_of("Ctrl+Shift+V"), ["Ctrl", "Shift", "V"]);
    assert_eq!(keys_of("F2"), ["F2"]);
    assert!(keys_of("").is_empty());
}

#[test]
fn columns_are_in_order_and_about_as_tall() {
    let cols = split_columns(groups(), 2);
    let names: Vec<&str> = cols.iter().flatten().map(|g| g.title.as_str()).collect();
    assert_eq!(names, ["Common", "Rows and columns", "Format", "Move around"], "order kept");
    assert!(cols.len() == 2 && !cols[0].is_empty() && !cols[1].is_empty());
    assert_eq!(split_columns(groups(), 1)[0].len(), 4);
}

#[test]
fn it_fits_and_each_way_of_closing_gives_the_keyboard_back() {
    for look in LOOKS {
        for size in SIZES {
            for way in ["shortcuts:close", "shortcuts:close-x", "outside", "esc"] {
                let mut h = harness(size, look);
                h.ctx.memory_mut(|m| m.request_focus(page_box()));
                h.step();
                open(&mut h);
                assert_eq!(h.state().out.columns, if size.0 > 700.0 { 2 } else { 1 });
                assert_eq!(h.state().out.shown.len(), 9);
                let window = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
                for (n, r) in &h.state().out.targets {
                    assert!(window.contains_rect(*r), "{n} {r:?} outside {window:?}");
                }
                match way {
                    "esc" => key(&mut h, Key::Escape),
                    "outside" => click(&mut h, egui::pos2(4.0, 4.0)),
                    name => {
                        let to = at(&h, name).center();
                        click(&mut h, to);
                    }
                }
                assert!(!h.state().window.open, "{way} closes it");
                typed(&mut h, "x");
                steps(&mut h, 4);
                typed(&mut h, "y");
                assert_eq!(h.state().text, "xy", "typed right after {way}");
            }
        }
    }
}

#[test]
fn what_is_typed_goes_in_the_search_box_and_never_in_the_page() {
    let mut h = open_from_text(&Look::DARK);
    h.state_mut().seen = 0;
    typed(&mut h, "bo");
    assert_eq!(h.state().out.shown, ["Insert row above", "Bold"]);
    let list = at(&h, "shortcuts:list");
    click(&mut h, list.center());
    typed(&mut h, "l");
    key(&mut h, Key::Enter);
    typed(&mut h, "d");
    let st = h.state();
    assert_eq!((st.window.search.as_str(), st.text.as_str(), st.seen), ("bold", "one", 0));
}

#[test]
fn letters_in_the_frame_it_opens_are_for_the_search_box() {
    let mut h = open_from_text(&Look::LIGHT);
    typed(&mut h, "undo");
    key(&mut h, Key::Escape);
    steps(&mut h, 4);
    h.state_mut().window.open = true;
    h.event(Event::Text("re".into()));
    h.step();
    typed(&mut h, "do");
    assert_eq!((h.state().window.search.as_str(), h.state().text.as_str()), ("redo", "one"), "an empty box, then all four letters in order");
}

#[test]
fn letters_after_an_esc_in_one_frame_are_for_the_page() {
    let mut h = open_from_text(&Look::LIGHT);
    h.event(Event::Text("a".into()));
    h.event(Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.event(Event::Text("b".into()));
    h.step();
    assert!(!h.state().window.open);
    assert_eq!(h.state().text, "oneb");
}

/// The same while the search box hasn't got the keyboard: only what came before the Esc is for it.
#[test]
fn letters_after_an_esc_are_for_the_page_wherever_the_keyboard_is() {
    let mut h = open_from_text(&Look::DARK);
    let field = h.state().window.field.unwrap();
    h.ctx.memory_mut(|m| m.surrender_focus(field));
    h.state_mut().seen = 0;
    h.event(Event::Text("a".into()));
    h.event(Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.event(Event::Text("b".into()));
    h.step();
    assert!(!h.state().window.open);
    assert_eq!((h.state().window.search.as_str(), h.state().seen), ("a", 1), "a was searched for, b reached the page");
}

#[test]
fn without_a_cursor_before_the_page_reads_the_keys_again() {
    let mut h = harness(SIZES[0], &Look::DARK);
    open(&mut h);
    key(&mut h, Key::Escape);
    steps(&mut h, 4);
    assert_eq!(h.ctx.memory(|m| m.focused()), None);
    h.state_mut().seen = 0;
    typed(&mut h, "x");
    assert_eq!(h.state().seen, 1);
}

/// Opened from a menu, the row clicked had the keyboard, and it is gone by now.
#[test]
fn a_widget_that_is_gone_doesnt_get_the_keyboard() {
    let mut h = harness(SIZES[0], &Look::DARK);
    let row = Id::unique("a menu's row");
    h.ctx.memory_mut(|m| m.request_focus(row));
    h.state_mut().window.open = true;
    h.step();
    assert_eq!(h.state().window.before, Some(row), "control");
    key(&mut h, Key::Escape);
    assert_eq!((h.ctx.memory(|m| m.focused()), h.state().window.give_back), (None, None));
}

#[test]
fn it_keeps_its_height_and_says_when_nothing_is_found() {
    let mut h = open_from_text(&Look::DARK);
    let before = (at(&h, "shortcuts:dialog"), at(&h, "shortcuts:list"));
    typed(&mut h, "no such thing");
    steps(&mut h, 2);
    assert!(h.state().out.shown.is_empty());
    use egui_kittest::kittest::Queryable;
    h.get_by_label("No shortcuts match your search.");
    assert_eq!((at(&h, "shortcuts:dialog"), at(&h, "shortcuts:list")), before);
}

#[test]
fn it_never_opens_on_another_window_nor_after_it() {
    let mut h = harness(SIZES[0], &Look::LIGHT);
    h.state_mut().other = true;
    steps(&mut h, 2);
    h.state_mut().window.open = true;
    steps(&mut h, 5);
    assert_eq!((h.state().out.columns, h.state().window.open), (0, false));
    h.state_mut().other = false;
    steps(&mut h, 3);
    assert_eq!(h.state().out.columns, 0, "nor when that window has gone");
}

/// Chosen in the menu search, the row runs while that box is only just closing.
#[test]
fn it_waits_for_a_window_that_is_just_closing() {
    let mut h = harness(SIZES[0], &Look::LIGHT);
    h.state_mut().other = true;
    steps(&mut h, 2);
    h.state_mut().other = false;
    h.state_mut().window.open = true;
    steps(&mut h, 3);
    assert_eq!(h.state().out.columns, 2);
}

#[test]
fn a_long_name_goes_on_two_lines_beside_its_keys() {
    let long = &groups()[2].rows[1];
    let heights = std::cell::RefCell::new(Vec::new());
    let mut h = Harness::builder().with_size(vec2(330.0, 200.0)).build_ui(|ui| {
        let (caps, room) = cap_widths(ui, &long.keys, 330.0);
        let taken: f32 = caps.iter().map(|w| w + space::XS).sum();
        assert!(room + taken < 330.0, "the name stops before the keys: {room} and {taken}");
        let top = ui.cursor().top();
        row_ui(ui, &Look::DARK, long);
        let one = ui.cursor().top();
        row_ui(ui, &Look::DARK, &groups()[0].rows[0]);
        *heights.borrow_mut() = vec![one - top, ui.cursor().top() - one];
    });
    h.run();
    let seen = heights.borrow();
    assert!(seen[0] > seen[1] + 4.0, "the long row is taller: {seen:?}");
}

//! Card 621: what the panel does with keys and clicks, without a document behind it.

use super::*;
use egui::Modifiers;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

struct App {
    view: ProofView,
    st: ProofState,
    open: bool,
    acts: Vec<ProofAct>,
    /// What got past the panel to the app.
    through: Vec<Event>,
    rects: Vec<(ProofStop, Rect)>,
    size: egui::Vec2,
    page: bool,
    icons: ProofIcons,
}

fn finding(key: u64, words: &str, suggestions: &[&str]) -> ProofView {
    let sentence = format!("They said {words} was here.");
    ProofView::Finding(Box::new(ProofFinding {
        key,
        heading: "Possible spelling mistake".into(),
        marked: 10..10 + words.len(),
        sentence,
        words: words.into(),
        suggestions: suggestions.iter().map(|s| ProofSuggestion { label: (*s).to_string(), words: (*s).to_string() }).collect(),
        grammar: false,
        lang: "qaa".into(),
        lang_name: "Made-up".into(),
        at: Some((2, 12)),
        hints: ["once".into(), "all".into(), "add".into()],
    }))
}

fn app(view: ProofView) -> Harness<'static, App> {
    sized(view, vec2(1200.0, 700.0))
}

fn sized(view: ProofView, size: egui::Vec2) -> Harness<'static, App> {
    let st = App {
        view,
        st: ProofState::default(),
        open: true,
        acts: vec![],
        through: vec![],
        rects: vec![],
        size,
        page: false,
        icons: ProofIcons::default(),
    };
    let mut h = Harness::builder().with_step_dt(1.0 / 60.0).with_size(size).build_ui_state(
        |ui, a: &mut App| {
            let ctx = ui.ctx().clone();
            proof_keys(&ctx, &mut a.st);
            a.through.extend(ctx.input(|i| i.events.iter().filter(|e| typing(e)).cloned().collect::<Vec<_>>()));
            let page = ui.add_sized(vec2(200.0, 40.0), egui::Button::new("The page"));
            if std::mem::take(&mut a.page) || page.clicked() {
                page.request_focus();
            }
            let area = Rect::from_min_size(egui::Pos2::ZERO, a.size);
            let out = proof_panel(&ctx, &Look::LIGHT, area, &mut a.open, &mut a.st, &a.view, a.icons.clone());
            a.acts.extend(out.act);
            a.rects = out.stops;
        },
        st,
    );
    h.run();
    h
}

fn focused(view: ProofView) -> Harness<'static, App> {
    let mut h = app(view);
    h.state_mut().st.take_keyboard();
    h.run();
    h
}

fn key(key: Key, repeat: bool, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat, modifiers }
}

fn press(h: &mut Harness<'static, App>, k: Key) {
    h.input_mut().events.push(key(k, false, Modifiers::NONE));
    h.input_mut().events.push(Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}

fn text(h: &mut Harness<'static, App>, t: &str) {
    h.input_mut().events.push(Event::Text(t.into()));
    h.step();
    h.run();
}

fn at(h: &Harness<'static, App>, s: ProofStop) -> egui::Pos2 {
    h.state().rects.iter().find(|(x, _)| *x == s).unwrap_or_else(|| panic!("{s:?} is not drawn")).1.center()
}

fn pointer(h: &mut Harness<'static, App>, pos: egui::Pos2, pressed: bool) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    h.step();
}

#[test]
fn opening_puts_the_keyboard_on_the_first_suggestion_and_enter_takes_it() {
    let mut h = focused(finding(1, "nv", &["v", "n", "Nev"]));
    assert_eq!(h.state().st.stop, Some(ProofStop::Suggestion(0)));
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::ArrowUp);
    press(&mut h, Key::Enter);
    assert_eq!(h.state().acts, [ProofAct::Change(1, "n".into())], "down stops at the last one");
    assert!(h.state().through.is_empty(), "nothing of it reached the document");
}

#[test]
fn without_suggestions_the_field_has_the_words_all_selected() {
    let mut h = focused(finding(1, "nv", &[]));
    h.get_by_label("No suggestions");
    assert_eq!(h.state().st.stop, Some(ProofStop::Field));
    press(&mut h, Key::Enter);
    assert!(h.state().acts.is_empty(), "the same words are no change");
    text(&mut h, "né");
    assert_eq!(h.state().st.typed(), "né", "typing replaces what was selected");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().acts, [ProofAct::Change(1, "né".into())]);
}

/// Safety rule 2: a held key is one press.
#[test]
fn a_held_key_does_nothing_more() {
    let mut h = focused(finding(1, "nv", &["v"]));
    // Not let go: egui works out itself what is a repeat, from the keys that are down.
    h.input_mut().events.push(key(Key::Enter, false, Modifiers::NONE));
    h.step();
    for n in 2..4 {
        h.state_mut().view = finding(n, "nv", &["v"]);
        // More than one frame each: in its first frame every press is dropped.
        for _ in 0..3 {
            h.input_mut().events.push(key(Key::Enter, true, Modifiers::NONE));
            h.step();
        }
    }
    h.run();
    assert_eq!(h.state().acts, [ProofAct::Change(1, "v".into())]);
}

/// Safety rule 2: two presses in one frame are one action, and the second is not the next mistake's.
#[test]
fn two_presses_in_one_frame_do_one_thing() {
    let mut h = focused(finding(1, "nv", &["v"]));
    let none = Modifiers::NONE;
    h.input_mut().events.extend([key(Key::Enter, false, none), key(Key::Enter, false, none), Event::Text("x".into())]);
    h.step();
    h.run();
    assert_eq!(h.state().acts, [ProofAct::Change(1, "v".into())]);
    assert_eq!(h.state().st.typed(), "nv");
}

/// Safety rule 2: what is pressed in the frame a new finding comes in was meant for the one before.
#[test]
fn a_press_meant_for_the_finding_before_is_dropped() {
    let mut h = focused(finding(1, "nv", &["v"]));
    h.state_mut().view = finding(2, "teh", &["the"]);
    h.input_mut().events.push(key(Key::Enter, false, Modifiers::NONE));
    h.step();
    h.run();
    assert!(h.state().acts.is_empty(), "{:?}", h.state().acts);
    // The same for a click that began before it came.
    let ignore = at(&h, ProofStop::Ignore);
    pointer(&mut h, ignore, true);
    h.state_mut().view = finding(3, "wrod", &["word"]);
    pointer(&mut h, ignore, false);
    h.run();
    assert!(h.state().acts.is_empty(), "{:?}", h.state().acts);
}

/// Safety rule 2: the second click of a double click does nothing.
#[test]
fn a_double_click_is_one_action() {
    let mut h = app(finding(1, "nv", &["v"]));
    let ignore = at(&h, ProofStop::IgnoreAll);
    pointer(&mut h, ignore, true);
    pointer(&mut h, ignore, false);
    h.state_mut().view = finding(2, "teh", &["the"]);
    h.step();
    pointer(&mut h, ignore, true);
    pointer(&mut h, ignore, false);
    assert_eq!(h.state().acts, [ProofAct::IgnoreAll(1)]);
}

#[test]
fn a_letter_on_a_row_goes_into_the_field() {
    let mut h = focused(finding(1, "nv", &["v", "n"]));
    // Two letters before the field has the keyboard, then two that are its own.
    h.input_mut().events.extend([Event::Text("ż".into()), Event::Text("ó".into())]);
    h.step();
    h.input_mut().events.push(Event::Text("ł".into()));
    h.step();
    h.run();
    text(&mut h, "w");
    assert_eq!(h.state().st.typed(), "żółw");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().acts, [ProofAct::Change(1, "żółw".into())]);
    assert_eq!(h.state().through, [Event::Text("ł".into()), Event::Text("w".into())], "only the text box's own letters");
}

/// Safety rule 5: from a row only Save, Print and Find go on; Undo and Redo are asked for.
#[test]
fn a_row_lets_only_a_few_keys_through() {
    let mut h = focused(finding(1, "nv", &["v"]));
    let c = Modifiers::COMMAND;
    for k in [Key::S, Key::P, Key::F] {
        h.input_mut().events.push(key(k, false, c));
        h.step();
    }
    assert_eq!(h.state().through.len(), 3);
    for e in [
        key(Key::B, false, c),
        key(Key::A, false, c),
        key(Key::Delete, false, Modifiers::NONE),
        key(Key::Backspace, false, Modifiers::NONE),
        key(Key::End, false, Modifiers::NONE),
        Event::Paste("lost".into()),
        Event::Cut,
        Event::Copy,
        key(Key::S, false, c | Modifiers::SHIFT),
    ] {
        h.input_mut().events.push(e);
        h.step();
    }
    assert_eq!(h.state().through.len(), 3, "{:?}", h.state().through);
    assert!(h.state().acts.is_empty());
    for (k, m) in [(Key::Z, c), (Key::Z, c | Modifiers::SHIFT), (Key::Y, c), (Key::F7, Modifiers::NONE)] {
        h.input_mut().events.push(key(k, false, m));
        h.input_mut().events.push(Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: m });
        h.step();
    }
    assert_eq!(h.state().acts, [ProofAct::Undo, ProofAct::Redo, ProofAct::Redo, ProofAct::Step(1)]);
}

#[test]
fn undo_in_the_field_is_the_fields_own() {
    let mut h = focused(finding(1, "nv", &[]));
    text(&mut h, "new");
    h.input_mut().events.push(key(Key::Z, false, Modifiers::COMMAND));
    h.step();
    h.run();
    assert!(h.state().acts.is_empty());
}

#[test]
fn tab_goes_round_in_the_order_of_the_panel() {
    let mut h = focused(finding(1, "nv", &["v", "n"]));
    use ProofStop::*;
    let mut seen = vec![];
    for _ in 0..9 {
        press(&mut h, Key::Tab);
        seen.push(h.state().st.stop.unwrap());
    }
    assert_eq!(seen, [Field, Ignore, IgnoreAll, Add, Close, Previous, Next, Suggestion(0), Field], "Change is grey, so it is passed over");
    text(&mut h, "x");
    press(&mut h, Key::Tab);
    assert_eq!(h.state().st.stop, Some(Change));
    press(&mut h, Key::Enter);
    assert_eq!(h.state().acts, [ProofAct::Change(1, "x".into())]);
    h.input_mut().events.push(key(Key::Tab, false, Modifiers::SHIFT));
    h.step();
    h.run();
    assert_eq!(h.state().st.stop, Some(Field));
}

#[test]
fn esc_puts_the_words_back_and_then_closes() {
    let mut h = focused(finding(1, "nv", &["v"]));
    text(&mut h, "new");
    press(&mut h, Key::Escape);
    assert!(h.state().open);
    assert_eq!(h.state().st.typed(), "nv");
    text(&mut h, "x");
    assert_eq!(h.state().st.typed(), "x", "the words are selected again");
    press(&mut h, Key::Escape);
    press(&mut h, Key::Escape);
    assert!(!h.state().open);
    assert_eq!(h.state().acts, [ProofAct::Close]);
    text(&mut h, "y");
    assert_eq!(h.state().through.last(), Some(&Event::Text("y".into())), "after closing a letter is the document's");
}

/// Safety rule 4: the same finding drawn with new counts keeps what is typed; another finding does not.
#[test]
fn a_new_count_leaves_a_half_typed_correction_alone() {
    let mut h = focused(finding(1, "nv", &["v"]));
    text(&mut h, "nav");
    if let ProofView::Finding(f) = &mut h.state_mut().view {
        f.at = Some((2, 14));
    }
    h.run();
    h.get_by_label("3 of 14");
    assert_eq!((h.state().st.typed(), h.state().st.stop), ("nav", Some(ProofStop::Field)));
    h.state_mut().view = finding(2, "teh", &["the"]);
    h.run();
    assert_eq!((h.state().st.typed(), h.state().st.stop), ("teh", Some(ProofStop::Suggestion(0))));
}

/// Safety rule 6: a finding shown because the text was clicked leaves the keyboard in the text.
#[test]
fn a_click_in_the_page_keeps_the_keyboard_there() {
    let mut h = focused(finding(1, "nv", &["v"]));
    let page = h.get_by_label("The page").rect().center();
    pointer(&mut h, page, true);
    pointer(&mut h, page, false);
    h.state_mut().view = finding(2, "teh", &["the"]);
    h.run();
    assert!(!h.state().st.holds_keyboard());
    text(&mut h, "a");
    assert_eq!(h.state().through, [Event::Text("a".into())]);
    assert_eq!(h.state().st.typed(), "teh");
}

#[test]
fn a_finding_that_goes_away_keeps_the_keyboard_in_the_panel() {
    let mut h = focused(finding(1, "nv", &["v"]));
    h.state_mut().view = ProofView::Elsewhere { left: Some(9) };
    h.run();
    h.get_by_label("9 left");
    text(&mut h, "a");
    assert!(h.state().through.is_empty(), "a letter does not fall into the text");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().acts, [ProofAct::Step(1)]);
}

#[test]
fn more_suggestions_shows_the_rest() {
    let mut h = focused(finding(1, "nv", &["a", "b", "c", "d", "e", "f", "g", "h"]));
    assert!(h.query_by_label("g").is_none());
    for _ in 0..6 {
        press(&mut h, Key::ArrowDown);
    }
    press(&mut h, Key::Enter);
    assert!(h.state().acts.is_empty());
    h.get_by_label("h");
    assert_eq!(h.state().st.stop, Some(ProofStop::Suggestion(6)));
}

#[test]
fn grammar_has_only_ignore_and_it_does_not_move() {
    let mut h = app(finding(1, "nv", &["v"]));
    let spelling = at(&h, ProofStop::Ignore);
    let mut g = finding(2, "nv", &["v"]);
    if let ProofView::Finding(f) = &mut g {
        f.grammar = true;
    }
    h.state_mut().view = g;
    h.run();
    assert_eq!(at(&h, ProofStop::Ignore), spelling);
    assert!(h.query_by_label("Ignore all").is_none() && h.query_by_label("Add to dictionary").is_none());
}

/// In a low window the top part scrolls and the three rows stay.
#[test]
fn a_low_window_keeps_the_rows_in_sight() {
    let mut h = sized(finding(1, "nv", &["a", "b", "c", "d", "e", "f", "g"]), vec2(1200.0, 380.0));
    h.run();
    for s in [ProofStop::Ignore, ProofStop::IgnoreAll, ProofStop::Add] {
        assert!(at(&h, s).y < 380.0 - space::L, "{s:?}");
    }
    h.state_mut().st.take_keyboard();
    h.run();
    press(&mut h, Key::Tab);
    let field = at(&h, ProofStop::Field);
    assert!(field.y < at(&h, ProofStop::Ignore).y, "the field with the keyboard is scrolled into sight: {field:?}");
}

/// Docs has wider buttons than egui: nothing in the panel may be cut off at its right edge because of it.
#[test]
fn with_docs_spacing_nothing_is_wider_than_the_panel() {
    for (high, many) in [(900.0, 3), (420.0, 8)] {
        let words = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let mut h = sized(finding(1, "nv", &words[..many]), vec2(1200.0, high));
        let icon = Some(egui::Image::from_texture((egui::TextureId::default(), vec2(24.0, 24.0))));
        h.state_mut().icons = ProofIcons { up: icon.clone(), down: icon.clone(), ignore: icon.clone(), add: icon, check: None };
        h.ctx.all_styles_mut(|s| {
            s.spacing.button_padding = vec2(12.0, 6.0);
            s.spacing.item_spacing = vec2(10.0, 6.0);
            s.spacing.icon_spacing = 4.0;
        });
        h.run();
        let edge = 1200.0 - space::L;
        for (s, r) in h.state().rects.iter().filter(|(s, _)| *s != ProofStop::Close) {
            assert!(r.right() <= edge + 0.5, "{s:?} ends at {} of {edge}, {high} high", r.right());
        }
        let rect = |s| h.state().rects.iter().find(|(x, _)| *x == s).unwrap().1;
        assert_eq!(rect(ProofStop::Add).top() - rect(ProofStop::Ignore).top(), 2.0 * MENU_ROW_HEIGHT);
        assert_eq!(rect(ProofStop::Next).size(), vec2(size::ROW_HEIGHT, size::ROW_HEIGHT));
    }
}

#[test]
fn a_disabled_arrow_is_not_a_stop() {
    let mut one = finding(1, "nv", &["v"]);
    if let ProofView::Finding(f) = &mut one {
        f.at = Some((0, 1));
    }
    let h = app(one);
    assert!(h.get_by_label("Next mistake").accesskit_node().is_disabled());
    assert!(!h.state().rects.iter().any(|(s, _)| *s == ProofStop::Next));
}

#[test]
fn finished_says_what_was_left_out() {
    use ProofPart::*;
    let line = |i, g, p| finished_words(i, g, p);
    assert_eq!(line(0, None, Whole), ("All checked", "No mistakes left.".into()));
    assert_eq!(line(2, None, Whole).1, "No mistakes left. You ignored 2.");
    assert_eq!(line(0, None, Main).1, "No mistakes left in the main text.");
    assert_eq!(line(0, None, Aside).1, "No mistakes left in this part.");
    assert_eq!(line(3, Some(ProofGap::Language), Whole), ("Partly checked", "Some text is in a language Starbase can't check.".into()));
    let mut h = focused(ProofView::Finished { ignored: 2, gap: None, part: Whole });
    h.get_by_label("No mistakes left. You ignored 2.");
    press(&mut h, Key::Enter);
    assert!(!h.state().open);
}

/// The part of the sentence that is shown: whole words, the marked ones always, in any script.
#[test]
fn the_sentence_is_cut_between_words() {
    let around = |before: &str, words: &str, after: &str| {
        let (t, r) = sentence_part(&format!("{before}{words}{after}"), &(before.len()..before.len() + words.len()));
        (t.clone(), t[r].to_string())
    };
    assert_eq!(around("a ", "nv", " b"), ("a nv b".into(), "nv".into()));
    let long = "Zażółć gęślą jaźń ".repeat(8);
    let (t, m) = around(&long, "l’été", &format!(" {}", long.trim()));
    assert_eq!(m, "l’été");
    assert!(t.starts_with("… ") && t.ends_with(" …"), "{t}");
    let known = ["Zażółć", "gęślą", "jaźń", "l’été", "…"];
    assert!(t.split_whitespace().all(|w| known.contains(&w)), "a word was cut: {t}");
    // Right to left, with vowel signs.
    let shalom = "שָׁלוֹם עוֹלָם ".repeat(10);
    let (t, m) = around(&shalom, "טעוּת", &format!(" {}", shalom.trim()));
    assert_eq!(m, "טעוּת");
    assert!(t.split_whitespace().all(|w| ["שָׁלוֹם", "עוֹלָם", "טעוּת", "…"].contains(&w)), "{t}");
    // A script without spaces: cut near the marked part, which stays whole.
    let (t, m) = around(&"漢".repeat(200), "誤字", &"字".repeat(200));
    assert_eq!(m, "誤字");
    assert!(t.chars().count() < 80 && t.starts_with('…') && t.ends_with('…'), "{t}");
    // A very long word, marked: shortened in its middle.
    let (t, m) = around("a ", &"x".repeat(500), " b");
    assert_eq!(m.chars().count(), LONG_WORD + 1);
    assert_eq!(t, format!("a {m} b"));
    // An accent of its own stays on its letter.
    let word = "e\u{301}".repeat(60);
    assert!(!shortened(&word).contains("…\u{301}"));
    // A place that is not between letters does not stop the drawing.
    sentence_part("né", &(2..99));
}

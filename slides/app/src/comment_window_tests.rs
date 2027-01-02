//! Card 645: a comment being typed is never lost.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use starbase_design::half_written::half_written;
use starbase_design::ui::message_bar;

use crate::shell::unsaved_here;
use crate::shell_tests::{FakeDrive, State, harness_on_server};
use starbase_design::half_written::asks_on_leaving;

type Deck = Harness<'static, (State, FakeDrive)>;

const BOX: &str = "Write a comment";
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..Modifiers::COMMAND };

/// Frames with the input going first through our own keys and then DeckCraft's, as in the browser.
fn steps(h: &mut Deck, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        let ctx = h.ctx.clone();
        let State { app, shell } = &mut h.state_mut().0;
        shell.help_keys(app, &ctx, &mut raw.events);
        app.raw_input_hook(&ctx, &mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn ev(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
}

fn tap(key: Key, modifiers: Modifiers) -> Vec<Event> {
    vec![ev(key, modifiers, true), ev(key, modifiers, false)]
}

fn letters(t: &str) -> Vec<Event> {
    t.chars().map(|c| Event::Text(c.to_string())).collect()
}

/// All of `events` in one frame.
fn send(h: &mut Deck, events: impl IntoIterator<Item = Vec<Event>>) {
    h.input_mut().events.extend(events.into_iter().flatten());
    steps(h, 4);
}

fn click_at(h: &mut Deck, pos: Pos2) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        steps(h, 1);
    }
    steps(h, 3);
}

/// The middle of a control the window drew.
fn place(h: &Deck, name: &str) -> Pos2 {
    let t = crate::shell::targets(&h.ctx);
    let at = t.get(name).unwrap_or_else(|| panic!("no {name} in {t}"));
    pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32)
}

fn click(h: &mut Deck, name: &str) {
    let at = place(h, name);
    click_at(h, at);
}

fn run(h: &mut Deck, id: &str, p: Value) -> Value {
    let r = h.state_mut().0.app.run(id, p).unwrap();
    steps(h, 2);
    r
}

fn comment(h: &mut Deck) {
    send(h, [tap(Key::M, CTRL_ALT)]);
}

fn state(h: &Deck) -> Value {
    let s = &h.state().0;
    s.shell.comment.state(&s.app)
}

fn text(h: &Deck) -> String {
    state(h)["text"].as_str().unwrap_or("(no window)").to_string()
}

fn is_open(h: &Deck) -> bool {
    assert_eq!(state(h)["open"], h.query_by_label(BOX).is_some(), "asked for and drawn");
    state(h)["open"] == true
}

/// Every comment: (its slide's number, its text, its shape).
fn comments(h: &Deck) -> Vec<(usize, String, Option<u32>)> {
    let d = h.state().0.app.session.active().unwrap();
    d.doc.slides.iter().enumerate().flat_map(|(i, s)| s.comments.iter().map(move |c| (i + 1, c.text.clone(), c.shape.map(|s| s.0)))).collect()
}

fn slide_words(h: &Deck) -> String {
    format!("{:?}", h.state().0.app.session.active().unwrap().doc.slides.iter().map(|s| &s.shapes).collect::<Vec<_>>())
}

fn showing(h: &Deck) -> bool {
    h.state().0.app.show.is_some()
}

fn slide_id(h: &Deck, at: usize) -> u32 {
    h.state().0.app.session.active().unwrap().doc.slides[at].id.0
}

fn rect(h: &mut Deck) -> u32 {
    let r = run(h, "shape.insert", json!({"preset": "rect", "rect": [100.0, 100.0, 80.0, 60.0]}));
    u32::try_from(r["id"].as_u64().unwrap()).unwrap()
}

fn select(h: &mut Deck, id: u32) {
    let id = deckcraft_engine::model::ShapeId(id);
    h.state_mut().0.app.session.active_mut().unwrap().selection.shapes = vec![id];
    steps(h, 2);
}

/// Two slides, the second is shown.
fn deck() -> Deck {
    let mut h = harness_on_server(false);
    run(&mut h, "slide.new", json!({}));
    h
}

#[test]
fn enter_gives_a_line_and_ctrl_enter_sends_once() {
    let mut h = deck();
    comment(&mut h);
    send(&mut h, [letters("one"), tap(Key::Enter, Modifiers::NONE), letters("two")]);
    assert_eq!(text(&h), "one\ntwo");
    assert!(comments(&h).is_empty() && is_open(&h));
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert_eq!(comments(&h), [(2, "one\ntwo".to_string(), None)]);
    assert!(!is_open(&h) && !showing(&h));
    assert_eq!(h.state().0.app.ui.pane.as_deref(), Some("comments"));
}

#[test]
fn ctrl_enter_held_or_twice_sends_one_comment_and_starts_no_show() {
    let twice = [letters("one"), tap(Key::Enter, Modifiers::COMMAND), tap(Key::Enter, Modifiers::COMMAND)].concat();
    let mut h = deck();
    comment(&mut h);
    send(&mut h, [twice]);
    assert_eq!(comments(&h).len(), 1);
    assert!(!showing(&h), "twice in one frame");

    let mut h = deck();
    comment(&mut h);
    send(&mut h, [letters("one")]);
    for _ in 0..12 {
        h.input_mut().events.push(ev(Key::Enter, Modifiers::COMMAND, true));
        steps(&mut h, 1);
    }
    assert_eq!(comments(&h).len(), 1);
    assert!(!showing(&h), "held down");
    // Let go and pressed again, it is the show's key.
    send(&mut h, [vec![ev(Key::Enter, Modifiers::COMMAND, false)]]);
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert!(showing(&h));
    assert_eq!(comments(&h).len(), 1);
}

#[test]
fn only_spaces_are_not_sent() {
    let mut h = deck();
    comment(&mut h);
    send(&mut h, [letters("  "), tap(Key::Enter, Modifiers::COMMAND)]);
    click(&mut h, "comment:send");
    assert!(comments(&h).is_empty() && is_open(&h) && !showing(&h));
    send(&mut h, [letters("x")]);
    click(&mut h, "comment:send");
    assert_eq!(comments(&h), [(2, "x".to_string(), None)]);
}

fn typed(words: &str) -> Deck {
    let mut h = deck();
    comment(&mut h);
    send(&mut h, [letters(words)]);
    assert_eq!(text(&h), words, "control: typed");
    h
}

#[track_caller]
fn kept(h: &mut Deck) {
    assert!(!is_open(h));
    assert_eq!(state(h)["kept"], 1);
    let said = message_bar::current(&h.ctx).expect("a message").text;
    assert_eq!(said, "Comment kept. Choose Comment on slide 2 to go on.");
    comment(h);
    assert_eq!(text(h), "half a thought");
    assert!(h.query_by_label("You had started this comment.").is_some());
    assert_eq!(state(h)["kept"], 0);
    send(h, [letters("!")]);
    assert_eq!(text(h), "half a thought!", "the keyboard is in the box, at the end");
}

#[test]
fn esc_keeps_the_text() {
    let mut h = typed("half a thought");
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    kept(&mut h);
}

#[test]
fn the_cross_keeps_the_text() {
    let mut h = typed("half a thought");
    click(&mut h, "comment:cross");
    kept(&mut h);
}

#[test]
fn a_click_beside_the_window_leaves_it_open() {
    let mut h = typed("half a thought");
    for at in [pos2(8.0, 890.0), pos2(1200.0, 20.0)] {
        click_at(&mut h, at);
        assert!(is_open(&h) && !showing(&h));
        send(&mut h, [letters("!")]);
    }
    assert_eq!(text(&h), "half a thought!!", "the keyboard too");
}

#[test]
fn cancel_drops_the_text() {
    let mut h = typed("half a thought");
    click(&mut h, "comment:cancel");
    assert!(!is_open(&h));
    assert_eq!(state(&h)["kept"], 0);
    comment(&mut h);
    assert_eq!(text(&h), "");
}

#[test]
fn the_object_picked_when_it_opened_gets_the_comment() {
    let mut h = deck();
    let (a, b) = (rect(&mut h), rect(&mut h));
    select(&mut h, a);
    comment(&mut h);
    send(&mut h, [letters("on a")]);
    select(&mut h, b);
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert_eq!(comments(&h), [(2, "on a".to_string(), Some(a))]);
}

#[test]
fn a_moved_slide_keeps_its_comment() {
    let mut h = typed("for this slide");
    assert!(h.query_by_label("On slide 2").is_some());
    let id = slide_id(&h, 1);
    run(&mut h, "slide.move", json!({"ids": [id], "to": 0}));
    run(&mut h, "slide.go", json!({"index": 1}));
    assert!(h.query_by_label("On slide 1").is_some(), "the line follows");
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert_eq!(comments(&h), [(1, "for this slide".to_string(), None)]);
}

#[test]
fn the_line_names_the_object() {
    let mut h = deck();
    run(&mut h, "insert.textBox", json!({"text": "Tea in the garden shed"}));
    comment(&mut h);
    assert!(h.query_by_label("On slide 2, the text box \"Tea in the garden shed\"").is_some());
}

#[test]
fn a_deleted_object_leaves_the_window_and_the_slide_can_have_it() {
    let mut h = deck();
    let a = rect(&mut h);
    select(&mut h, a);
    comment(&mut h);
    send(&mut h, [letters("about it")]);
    run(&mut h, "edit.delete", json!({"ids": [a]}));
    assert!(h.query_by_label("That object is gone. Comment on the slide instead?").is_some());
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert!(comments(&h).is_empty() && !showing(&h));
    assert_eq!(text(&h), "about it");
    click(&mut h, "comment:on-slide");
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert_eq!(comments(&h), [(2, "about it".to_string(), None)]);
}

#[test]
fn a_deleted_slide_leaves_the_window_and_its_text() {
    let mut h = typed("about it");
    let id = slide_id(&h, 1);
    run(&mut h, "slide.delete", json!({"ids": [id]}));
    assert!(h.query_by_label_contains("That slide is gone.").is_some());
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert!(comments(&h).is_empty() && !showing(&h));
    assert_eq!(text(&h), "about it");
    // Kept, it comes back on the slide where Comment is chosen next, and says so.
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    comment(&mut h);
    assert_eq!(text(&h), "about it");
    assert!(h.query_by_label_contains("a slide that can't be found any more").is_some());
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert_eq!(comments(&h), [(1, "about it".to_string(), None)]);
}

#[test]
fn a_refused_comment_stays_in_the_window() {
    let mut h = typed("about it");
    h.state().1.opening.set(true);
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert!(comments(&h).is_empty() && is_open(&h));
    assert!(h.query_by_label_contains("The comment couldn't be sent:").is_some());
    assert_eq!(text(&h), "about it");
    h.state().1.opening.set(false);
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert_eq!(comments(&h).len(), 1);
}

#[test]
fn a_kept_text_waits_for_its_own_slide_and_object() {
    let mut h = deck();
    let (a, b) = (rect(&mut h), rect(&mut h));
    select(&mut h, a);
    comment(&mut h);
    send(&mut h, [letters("on a"), tap(Key::Escape, Modifiers::NONE)]);
    run(&mut h, "slide.go", json!({"index": 0}));
    comment(&mut h);
    assert_eq!(text(&h), "", "another slide: an empty box");
    send(&mut h, [letters("first"), tap(Key::Escape, Modifiers::NONE)]);
    assert_eq!(state(&h)["kept"], 2);
    run(&mut h, "slide.go", json!({"index": 1}));
    select(&mut h, b);
    comment(&mut h);
    assert_eq!(text(&h), "on a");
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert_eq!(comments(&h), [(2, "on a".to_string(), Some(a))]);
    assert_eq!(state(&h)["kept"], 1);
}

#[test]
fn a_file_read_again_closes_the_window_and_keeps_the_text() {
    let mut h = typed("about it");
    let old = h.state().0.app.session.active_index().unwrap();
    run(&mut h, "file.new", json!({}));
    assert!(!is_open(&h), "other slides are shown");
    assert_eq!(state(&h)["kept"], 1);
    h.state_mut().0.app.session.close_document(old);
    steps(&mut h, 2);
    comment(&mut h);
    assert_eq!(text(&h), "about it");
    assert!(h.query_by_label_contains("a slide that can't be found any more").is_some());
}

#[test]
fn typing_right_after_the_key_is_all_in_the_box() {
    let mut h = deck();
    let before = slide_words(&h);
    send(&mut h, [tap(Key::M, CTRL_ALT), letters("hello")]);
    assert_eq!(text(&h), "hello");
    assert_eq!(slide_words(&h), before);
    assert!(comments(&h).is_empty());
}

/// A text box on the slide with the cursor in it.
fn writing() -> Deck {
    let mut h = deck();
    let r = run(&mut h, "insert.textBox", json!({"text": "Tea"}));
    run(&mut h, "text.edit", json!({"id": r["id"]}));
    assert!(h.state().0.app.session.active().unwrap().selection.text.is_some(), "control: a text box in use");
    h
}

#[test]
fn what_was_typed_before_the_key_is_the_slides() {
    let mut h = writing();
    send(&mut h, [letters("q"), tap(Key::M, CTRL_ALT), letters("w")]);
    assert_eq!(text(&h), "w");
    assert_eq!(slide_words(&h).matches('q').count(), 1);
}

#[test]
fn a_letter_right_after_esc_or_sending_is_the_slides_once() {
    for close in [tap(Key::Escape, Modifiers::NONE), tap(Key::Enter, Modifiers::COMMAND)] {
        let mut h = writing();
        let before = slide_words(&h).matches('q').count();
        comment(&mut h);
        send(&mut h, [letters("note"), close, letters("q")]);
        steps(&mut h, 3);
        assert!(!is_open(&h));
        assert_eq!(slide_words(&h).matches('q').count(), before + 1);
        assert!(!format!("{:?}{:?}", comments(&h), h.state().0.shell.comment.state(&h.state().0.app)).contains('q'));
    }
}

/// A click, with DeckCraft's own box looked for in every frame of it.
#[track_caller]
fn pick(h: &mut Deck, pos: Pos2, button: PointerButton) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE });
        steps(h, 1);
        assert!(h.query_by_label("Post").is_none(), "DeckCraft's box was drawn");
    }
    for _ in 0..3 {
        steps(h, 1);
        assert!(h.query_by_label("Post").is_none(), "DeckCraft's box was drawn");
    }
}

#[test]
fn every_way_in_opens_our_window_and_never_deckcrafts() {
    #[track_caller]
    fn ours(h: &mut Deck, way: &str) {
        for _ in 0..4 {
            steps(h, 1);
            assert!(h.query_by_label("New Comment").is_none() && h.query_by_label("Post").is_none(), "{way}: DeckCraft's box was drawn");
        }
        assert!(is_open(h), "{way}");
        assert!(h.state().0.app.dialog.is_none(), "{way}");
        send(h, [letters("x"), tap(Key::Enter, Modifiers::COMMAND)]);
        assert_eq!(comments(h).len(), 1, "{way}");
    }
    let mut h = deck();
    h.get_by_label("Add comment (Ctrl+Alt+M)").click();
    ours(&mut h, "toolbar");

    let mut h = deck();
    h.get_by_label("Insert").click();
    steps(&mut h, 3);
    let row = crate::menus_tests::row(&h, "Comment").rect().center();
    click_at(&mut h, row);
    ours(&mut h, "menu");

    let mut h = deck();
    h.state_mut().0.app.ui.pane = Some("comments".into());
    steps(&mut h, 3);
    let at = h.get_by_label("+ New Comment").rect().center();
    pick(&mut h, at, PointerButton::Primary);
    ours(&mut h, "comments panel");

    let mut h = deck();
    // An empty slide: a placeholder has a menu of its own, without a comment in it.
    let all: Vec<u32> = h.state().0.app.session.active().unwrap().doc.slides[1].shapes.iter().map(|s| s.id.0).collect();
    run(&mut h, "edit.delete", json!({"ids": all}));
    pick(&mut h, pos2(700.0, 480.0), PointerButton::Secondary);
    let at = h.get_by_label_contains("New Comment").rect().center();
    pick(&mut h, at, PointerButton::Primary);
    ours(&mut h, "right-click");

    let mut h = deck();
    send(&mut h, [tap(Key::M, CTRL_ALT)]);
    ours(&mut h, "key");

    let mut h = deck();
    h.state_mut().0.app.run("app.dialog", json!({"id": "comment"})).unwrap();
    ours(&mut h, "by name");
}

#[test]
fn a_viewer_gets_no_window() {
    let mut h = harness_on_server(true);
    comment(&mut h);
    assert!(!is_open(&h));
    h.state_mut().0.app.run("app.dialog", json!({"id": "comment"})).unwrap();
    steps(&mut h, 4);
    assert!(!is_open(&h));
    assert!(h.state().0.app.dialog.is_none());
}

#[test]
fn the_browser_asks_before_a_text_is_lost() {
    let asks = |h: &Deck| {
        let s = &h.state().0;
        asks_on_leaving(unsaved_here(&s.app))
    };
    let mut h = harness_on_server(false);
    assert!(!asks(&h), "control: a presentation without changes");
    comment(&mut h);
    assert!(!asks(&h), "an empty box");
    send(&mut h, [letters("half")]);
    assert!(asks(&h), "being typed");
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    assert!(asks(&h), "kept");
    comment(&mut h);
    click(&mut h, "comment:cancel");
    assert!(!asks(&h), "cancelled");
    comment(&mut h);
    send(&mut h, [letters("whole"), tap(Key::Enter, Modifiers::COMMAND)]);
    assert!(half_written().is_none(), "sent");
}

#[test]
fn both_buttons_stay_in_view_in_a_low_window() {
    let mut h = deck();
    h.set_size(egui::vec2(1200.0, 600.0));
    steps(&mut h, 3);
    comment(&mut h);
    for i in 0..40 {
        send(&mut h, [letters(&i.to_string()), tap(Key::Enter, Modifiers::NONE)]);
    }
    assert_eq!(text(&h).lines().count(), 40);
    for name in ["comment:cancel", "comment:send"] {
        let at = place(&h, name);
        assert!(at.y > 0.0 && at.y < 585.0, "{name} at {at}");
    }
    click(&mut h, "comment:send");
    assert_eq!(comments(&h).len(), 1);
}

const VIEW_ONLY: &str = "You can't change this presentation now. Your text stays here; you can copy it.";

fn view_only(h: &mut Deck, on: bool) {
    h.state_mut().1.view_only = on;
    steps(h, 3);
}

fn insert_menu(h: &mut Deck) -> Pos2 {
    h.get_by_label("Insert").click();
    steps(h, 3);
    crate::menus_tests::row(h, "Comment").rect().center()
}

/// Every way in that a person has while nothing may be changed.
fn ways() -> [(&'static str, fn(&mut Deck)); 4] {
    [
        ("key", comment),
        ("toolbar", |h| click(h, "tool:Add comment (Ctrl+Alt+M)")),
        ("menu", |h| {
            let at = insert_menu(h);
            click_at(h, at);
        }),
        ("panel", |h| {
            h.state_mut().0.app.ui.pane = Some("comments".into());
            steps(h, 3);
            let at = h.get_by_label("+ New Comment").rect().center();
            click_at(h, at);
        }),
    ]
}

/// Neither the keys nor the button send, and the text stays.
#[track_caller]
fn cannot_be_sent(h: &mut Deck, words: &str) {
    assert!(h.query_by_label(VIEW_ONLY).is_some(), "it says why");
    send(h, [tap(Key::Enter, Modifiers::COMMAND)]);
    click(h, "comment:send");
    assert!(comments(h).is_empty() && !showing(h));
    assert_eq!(text(h), words);
}

#[test]
fn a_text_is_reached_again_when_the_file_became_view_only_under_the_window() {
    let mut h = typed("half a thought");
    view_only(&mut h, true);
    cannot_be_sent(&mut h, "half a thought");
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    assert!(!is_open(&h));
    comment(&mut h);
    assert_eq!(text(&h), "half a thought");
    assert_eq!(state(&h)["slide"], 2, "it keeps its place");
    cannot_be_sent(&mut h, "half a thought");
    // Picked and copied, as in any box.
    h.input_mut().events.extend(tap(Key::A, Modifiers::COMMAND));
    steps(&mut h, 1);
    h.input_mut().events.push(Event::Copy);
    steps(&mut h, 1);
    let copied = format!("{:?}", h.output().platform_output.commands);
    assert!(copied.contains("half a thought"), "{copied}");
}

#[test]
fn a_kept_text_is_reached_by_every_way_in_when_the_file_is_view_only() {
    for (way, open) in ways() {
        let mut h = typed("half a thought");
        send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
        view_only(&mut h, true);
        // Another slide is shown: its place stays its own.
        h.state_mut().0.app.run("slide.go", json!({"index": 0})).unwrap();
        steps(&mut h, 2);
        open(&mut h);
        assert_eq!(text(&h), "half a thought", "{way}");
        assert!(h.query_by_label("On slide 2").is_some(), "{way}");
        cannot_be_sent(&mut h, "half a thought");
        view_only(&mut h, false);
        send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
        assert_eq!(comments(&h), [(2, "half a thought".to_string(), None)], "{way}: with the right back it goes where it belongs");
    }
}

#[test]
fn a_text_closed_when_view_only_is_not_promised_to_go_on() {
    let mut h = typed("half a thought");
    view_only(&mut h, true);
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    assert_eq!(message_bar::current(&h.ctx).expect("a message").text, "Comment kept. Choose Comment to see and copy it.");
}

#[test]
fn every_kept_text_can_be_reached_when_view_only() {
    let mut h = typed("second");
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    run(&mut h, "slide.go", json!({"index": 0}));
    comment(&mut h);
    send(&mut h, [letters("first"), tap(Key::Escape, Modifiers::NONE)]);
    run(&mut h, "slide.new", json!({}));
    view_only(&mut h, true);
    let mut seen = Vec::new();
    for _ in 0..2 {
        comment(&mut h);
        seen.push(text(&h));
        send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    }
    seen.sort();
    assert_eq!(seen, ["first", "second"]);
}

#[test]
fn a_text_can_be_read_while_an_older_version_is_shown() {
    let mut h = typed("about it");
    let old = h.state().0.app.session.active_index().unwrap();
    h.state_mut().1.view_only = true;
    run(&mut h, "file.new", json!({}));
    h.state_mut().0.app.session.close_document(old);
    steps(&mut h, 2);
    comment(&mut h);
    assert_eq!(text(&h), "about it");
    steps(&mut h, 5);
    cannot_be_sent(&mut h, "about it");
    view_only(&mut h, false);
    assert_eq!(state(&h)["kept"], 1, "it has no slide yet: kept for the next Comment");
    comment(&mut h);
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert_eq!(comments(&h), [(1, "about it".to_string(), None)]);
}

#[test]
fn a_kept_text_is_reached_when_the_presentation_can_not_be_read_again() {
    let mut h = typed("about it");
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    h.state().1.opening.set(true);
    view_only(&mut h, true);
    click(&mut h, "tool:Add comment (Ctrl+Alt+M)");
    assert_eq!(text(&h), "about it");
}

#[test]
fn a_viewer_without_a_kept_text_has_no_way_in() {
    let mut h = deck();
    view_only(&mut h, true);
    assert!(h.get_by_label("Add comment (Ctrl+Alt+M)").accesskit_node().is_disabled());
    let at = insert_menu(&mut h);
    click_at(&mut h, at);
    assert!(!is_open(&h));

    let mut h = typed("kept");
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    view_only(&mut h, true);
    assert!(h.get_by_label("Insert table").accesskit_node().is_disabled(), "only Comment works");
}

#[test]
fn a_new_object_with_a_gone_ones_id_does_not_get_its_text() {
    let mut h = deck();
    let a = rect(&mut h);
    select(&mut h, a);
    comment(&mut h);
    send(&mut h, [letters("about it"), tap(Key::Escape, Modifiers::NONE)]);
    // Deleted and brought back, it is the same one.
    run(&mut h, "edit.delete", json!({"ids": [a]}));
    run(&mut h, "edit.undo", json!({}));
    comment(&mut h);
    assert!(h.query_by_label_contains("That object is gone.").is_none(), "brought back");
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(rect(&mut h), a, "control: the id is given out again");
    comment(&mut h);
    assert_eq!(text(&h), "about it");
    assert!(h.query_by_label("That object is gone. Comment on the slide instead?").is_some());
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert!(comments(&h).is_empty());
}

#[test]
fn a_new_slide_with_a_gone_ones_id_does_not_get_its_text_in_silence() {
    let mut h = typed("about it");
    let id = slide_id(&h, 1);
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    run(&mut h, "edit.undo", json!({}));
    run(&mut h, "slide.new", json!({}));
    assert_eq!(slide_id(&h, 1), id, "control: the id is given out again");
    comment(&mut h);
    assert_eq!(text(&h), "about it");
    assert!(h.query_by_label_contains("a slide that can't be found any more").is_some());
}

#[test]
fn a_second_ctrl_enter_right_after_sending_starts_no_show() {
    let mut h = typed("one");
    for _ in 0..2 {
        h.input_mut().events.extend(tap(Key::Enter, Modifiers::COMMAND));
        steps(&mut h, 1);
    }
    steps(&mut h, 6);
    assert_eq!(comments(&h).len(), 1);
    assert!(!showing(&h));
    send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
    assert!(showing(&h), "a little later it is the show's key again");
}

#[test]
fn enter_still_held_after_ctrl_is_let_go_types_nothing() {
    let mut h = writing();
    let before = slide_words(&h);
    comment(&mut h);
    send(&mut h, [letters("note")]);
    h.input_mut().events.push(ev(Key::Enter, Modifiers::COMMAND, true));
    steps(&mut h, 2);
    for _ in 0..5 {
        h.input_mut().events.push(ev(Key::Enter, Modifiers::NONE, true));
        steps(&mut h, 1);
    }
    assert_eq!(comments(&h).len(), 1);
    assert_eq!(slide_words(&h), before, "no new lines");
    send(&mut h, [vec![ev(Key::Enter, Modifiers::NONE, false)], tap(Key::Enter, Modifiers::NONE)]);
    assert_ne!(slide_words(&h), before, "control: pressed again it is a new line");
}

/// The click that chooses Comment and what is typed after it, in one frame.
fn click_and_type(h: &mut Deck, pos: Pos2) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 1);
    let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.push(button(true));
    steps(h, 1);
    h.input_mut().events.push(button(false));
    send(h, [letters("hello")]);
}

#[test]
fn typing_right_after_a_click_in_deckcrafts_panel_or_menu_is_all_in_the_box() {
    let mut h = writing();
    let before = slide_words(&h);
    h.state_mut().0.app.ui.pane = Some("comments".into());
    steps(&mut h, 3);
    let at = h.get_by_label("+ New Comment").rect().center();
    click_and_type(&mut h, at);
    assert_eq!(text(&h), "hello", "panel");
    assert_eq!(slide_words(&h), before, "panel");

    let mut h = deck();
    let all: Vec<u32> = h.state().0.app.session.active().unwrap().doc.slides[1].shapes.iter().map(|s| s.id.0).collect();
    run(&mut h, "edit.delete", json!({"ids": all}));
    pick(&mut h, pos2(700.0, 480.0), PointerButton::Secondary);
    let at = h.get_by_label_contains("New Comment").rect().center();
    click_and_type(&mut h, at);
    assert_eq!(text(&h), "hello", "right-click");
}

/// The window's upper and lower edge.
fn edges(h: &Deck) -> (f32, f32) {
    let top = place(h, "comment:cross").y - starbase_design::current::space::XL - starbase_design::ui::ROUND_BUTTON / 2.0;
    (top, 2.0 * place(h, "comment:window").y - top)
}

#[test]
fn the_whole_window_is_in_view_with_its_messages() {
    for refused in [false, true] {
        let mut h = deck();
        h.set_size(egui::vec2(1200.0, 600.0));
        comment(&mut h);
        for i in 0..40 {
            send(&mut h, [letters(&i.to_string()), tap(Key::Enter, Modifiers::NONE)]);
        }
        send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
        let id = slide_id(&h, 1);
        run(&mut h, "slide.delete", json!({"ids": [id]}));
        let a = run(&mut h, "insert.textBox", json!({"text": "W".repeat(60)}))["id"].clone();
        comment(&mut h);
        assert!(h.query_by_label_contains("a slide that can't be found any more").is_some());
        if refused {
            h.state().1.opening.set(true);
            send(&mut h, [tap(Key::Enter, Modifiers::COMMAND)]);
            assert!(h.query_by_label_contains("The comment couldn't be sent:").is_some());
        } else {
            run(&mut h, "edit.delete", json!({"ids": [a]}));
            assert!(h.query_by_label_contains("That object is gone.").is_some());
        }
        steps(&mut h, 3);
        let (top, bottom) = edges(&h);
        assert!(top >= 0.0 && bottom <= 600.0, "from {top} to {bottom}, refused: {refused}");
        assert!(bottom - top > 400.0, "control: the text has the room there is, {top} to {bottom}");
    }
}

/// Card 583: written anew from its text, a comment that came back would count as saved.
#[test]
fn a_comment_that_lost_its_slide_is_still_asked_about() {
    let mut h = typed("about it");
    let id = slide_id(&h, 1);
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    run(&mut h, "slide.delete", json!({"ids": [id]}));
    assert_eq!(half_written(), Some("a comment"));
    comment(&mut h);
    assert_eq!((text(&h).as_str(), half_written()), ("about it", Some("a comment")));
    click(&mut h, "comment:cancel");
    assert_eq!(half_written(), None);
}

fn signed_out(h: &Deck) -> bool {
    h.ctx.data(|d| d.get_temp(egui::Id::unique("signed out"))).unwrap_or(false)
}

/// As after a save: what isn't saved has a question of its own.
fn saved(h: &mut Deck) {
    deckcraft_engine::cmd::file::mark_saved(&mut h.state_mut().0.app.session, None).unwrap();
}

fn sign_out(h: &mut Deck) {
    let ctx = h.ctx.clone();
    h.state_mut().0.shell.sign_out.chosen(&ctx, "../");
    steps(h, 3);
}

#[test]
fn sign_out_asks_before_a_comment_is_lost() {
    let asks = |h: &Deck| h.query_by_label("You are still writing a comment. Sign out and lose it?").is_some();
    let mut h = typed("half");
    saved(&mut h);
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    for no in ["Cancel", "Escape"] {
        sign_out(&mut h);
        assert!(asks(&h) && !signed_out(&h), "{no}: nothing happens before the answer");
        comment(&mut h);
        assert!(!is_open(&h) && asks(&h), "{no}: no comment window under the question");
        if no == "Escape" {
            send(&mut h, [tap(Key::Escape, Modifiers::NONE)])
        } else {
            click(&mut h, "signout:Cancel")
        }
        assert!(!asks(&h) && !signed_out(&h), "{no}");
        assert_eq!((state(&h)["kept"].as_u64(), half_written()), (Some(1), Some("a comment")), "{no}: the words stay");
    }
    sign_out(&mut h);
    click(&mut h, "signout:Sign out");
    assert_eq!((asks(&h), signed_out(&h)), (false, true));
}

#[test]
fn sign_out_with_nothing_half_written_asks_nothing() {
    let mut h = deck();
    saved(&mut h);
    sign_out(&mut h);
    assert!(signed_out(&h) && h.query_by_label("Sign out?").is_none());
}

/// A change that isn't saved is asked about before the request too: afterwards it can't be saved any more.
#[test]
fn sign_out_asks_before_a_change_is_lost() {
    let mut h = deck();
    sign_out(&mut h);
    assert!(!signed_out(&h) && h.query_by_label("Your last changes aren't saved yet. Sign out and lose them?").is_some());
    click(&mut h, "signout:Sign out");
    assert!(signed_out(&h));
    assert!(!asks_on_leaving(true), "it was given up");
    assert!(asks_on_leaving(true), "only once");
}

/// Words given up don't hide a change of the presentation that isn't saved.
#[test]
fn the_let_through_is_only_for_the_words() {
    for unsaved in [true, false] {
        let mut h = typed("half");
        saved(&mut h);
        sign_out(&mut h);
        click(&mut h, "signout:Sign out");
        assert_eq!(asks_on_leaving(unsaved), unsaved);
    }
}

/// Card 679: the comment is nowhere but on this page, open or kept.
#[test]
fn move_to_bin_waits_for_a_half_written_comment() {
    let bin = |h: &mut Deck| {
        let (State { app, shell }, drive) = h.state_mut();
        shell.run(app, Some(&*drive), "slides.bin", json!({}));
        drive.binned.take().expect("Move to bin was heard")
    };
    let mut h = typed("half a thought");
    assert!(bin(&mut h).contains("a comment"));
    send(&mut h, [tap(Key::Escape, Modifiers::NONE)]);
    assert!(bin(&mut h).contains("a comment"), "kept for later");
    comment(&mut h);
    click(&mut h, "comment:cancel");
    assert_eq!(bin(&mut h), "", "nothing is being written");
}

/// Card 639: nothing is lost by a copy, so nobody is stopped; the comment is still there afterwards.
#[test]
fn a_half_written_comment_stays_on_the_page_when_a_copy_is_made() {
    let mut h = typed("half a thought");
    let (State { app, shell }, drive) = h.state_mut();
    shell.run(app, Some(&*drive), "slides.makeCopy", json!({}));
    steps(&mut h, 4);
    assert_eq!(*h.state().1.copy.asked.borrow(), [("f1".to_string(), 1)]);
    let ctx = h.ctx.clone();
    h.state().1.copy_answer(&ctx, 1, Ok((200, br#"{"id":"c1","name":"Copy.pptx"}"#.to_vec())));
    steps(&mut h, 3);
    assert_eq!((h.state().1.copy.tabs.borrow().len(), text(&h)), (1, "half a thought".to_string()));
}

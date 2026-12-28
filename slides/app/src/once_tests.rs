//! Card 430: cut, copy and paste happen once, however the browser's key press and its own event arrive.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use deckcraft_engine::Session;
use deckcraft_ui_egui::{Services, SlideApp};
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use serde_json::{Value, json};

use crate::once::{Once, Own};
use crate::shell::Shell;
use crate::theme::Mode;

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M/wHwAEBgIApD5fRAAAAABJRU5ErkJggg==";
/// What Slides puts on the clipboard for a thing without text.
const MARK: &str = "\u{2060}";

struct State {
    app: SlideApp,
    shell: Shell,
    once: Once,
}

/// A deck of three slides (ONE, TWO, THREE), the first one clicked in the list.
struct Deck {
    h: Harness<'static, State>,
    /// The computer's clipboard.
    clipboard: String,
    /// Plain http: a copy does not reach the computer's clipboard.
    http: bool,
}

/// How the key press and the browser's event arrive.
#[derive(Clone, Copy, Debug)]
enum Way {
    Together,
    FrameLater,
}
const WAYS: [Way; 2] = [Way::Together, Way::FrameLater];

fn key(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
}

impl Deck {
    fn new() -> Self {
        let mut app = SlideApp::new(Session::new(), Services::default()).with_chrome(crate::shell::chrome());
        app.run("file.new", json!({})).unwrap();
        let state = State { app, shell: Shell::new(Mode::Light), once: Once::default() };
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
            |ui, s: &mut State| {
                s.app.logic(ui.ctx());
                s.shell.ui(&mut s.app, ui, None);
                s.app.ui(ui);
            },
            state,
        );
        egui_extras::install_image_loaders(&h.ctx);
        h.run_steps(4);
        let mut d = Self { h, clipboard: "OLD".into(), http: false };
        let old = d.slides().len();
        for (i, name) in ["ONE", "TWO", "THREE"].iter().enumerate() {
            d.run("slide.new", json!({"at": old + i, "layout": "blank"}));
            d.run("slide.go", json!({ "index": old + i }));
            d.run("insert.textBox", json!({"rect": [100, 300, 300, 40], "text": name}));
        }
        d.run("slide.selectSlides", json!({"indices": (0..old).collect::<Vec<_>>()}));
        d.run("slide.delete", json!({}));
        d.choose(0);
        assert_eq!(d.slides(), ["ONE", "TWO", "THREE"]);
        d
    }

    fn run(&mut self, id: &str, p: Value) -> Value {
        let r = self.h.state_mut().app.session.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
        self.h.run_steps(2);
        r
    }

    /// Slide `i` clicked in the list.
    fn choose(&mut self, i: usize) {
        let pos = egui::pos2(130.0, 185.0 + 130.0 * i as f32);
        self.h.event(Event::PointerMoved(pos));
        self.h.step();
        for pressed in [true, false] {
            self.h.event(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            self.h.step();
        }
        self.h.run_steps(2);
        let st = self.h.state().app.session.active().unwrap();
        assert_eq!((st.selection.slide, st.selection.slides.as_slice()), (i, [st.doc.slides[i].id].as_slice()), "slide {} is clicked", i + 1);
    }

    fn slides(&self) -> Vec<String> {
        let doc = &self.h.state().app.session.active().unwrap().doc;
        let name = |s: &str| ["ONE", "TWO", "THREE"].iter().find(|n| s.contains(&format!("\"{n}\""))).map_or("?", |n| n).to_string();
        doc.slides.iter().map(|s| name(&format!("{:?}", s.shapes))).collect()
    }

    /// The things on slide 1.
    fn things(&self) -> usize {
        self.h.state().app.session.active().unwrap().doc.slides[0].shapes.len()
    }

    fn dump(&self) -> String {
        format!("{:?}", self.h.state().app.session.active().unwrap().doc.slides[0].shapes)
    }

    /// One frame of the page with these events, as `web.rs` hands them over.
    fn frame(&mut self, mut events: Vec<Event>) {
        let own = Own::of(&self.h.ctx, &self.h.state().app, self.http);
        let ctx = self.h.ctx.clone();
        self.h.state_mut().once.frame(&ctx, &mut events, &own);
        self.h.input_mut().events.extend(events);
        self.h.step();
        for c in &self.h.output().platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c
                && !self.http
            {
                self.clipboard = t.clone();
            }
        }
    }

    fn press(&mut self, way: Way, k: Key, m: Modifiers, event: Option<Event>) {
        let mut first = vec![key(k, m, true)];
        match (way, event) {
            (Way::Together, Some(e)) => first.push(e),
            (Way::FrameLater, Some(e)) => {
                self.frame(std::mem::take(&mut first));
                first.push(e);
            }
            (_, None) => {}
        }
        self.frame(first);
        self.frame(vec![key(k, m, false)]);
        self.frame(vec![]);
        self.frame(vec![]);
    }

    fn cut(&mut self, way: Way, shift_delete: bool) {
        let (k, m) = if shift_delete { (Key::Delete, Modifiers::SHIFT) } else { (Key::X, Modifiers::COMMAND) };
        self.press(way, k, m, Some(Event::Cut));
    }

    fn copy(&mut self, way: Way) {
        self.press(way, Key::C, Modifiers::COMMAND, Some(Event::Copy));
    }

    /// Ctrl+V: the browser sends no paste event while the clipboard is empty.
    fn paste(&mut self, way: Way, more: Modifiers) {
        let text = Some(self.clipboard.clone()).filter(|t| !t.is_empty());
        self.press(way, Key::V, Modifiers::COMMAND | more, text.map(Event::Paste));
    }

    fn undo(&mut self) {
        self.press(Way::Together, Key::Z, Modifiers::COMMAND, None);
    }

    /// A star or a picture on slide 1, chosen.
    fn put(&mut self, picture: bool) {
        if picture {
            self.run("insert.picture", json!({"name": "p.png", "data": PNG, "rect": [300, 60, 100, 60]}));
        } else {
            self.run("shape.insert", json!({"preset": "star5", "rect": [300, 60, 100, 60]}));
        }
    }
}

/// Every way a cut comes: both arrivals, Ctrl+X and Shift+Delete.
fn cuts() -> impl Iterator<Item = (Way, bool)> {
    WAYS.into_iter().flat_map(|w| [(w, false), (w, true)])
}

#[test]
fn kittest_card430_a_cut_slide_goes_alone() {
    for (way, shift_delete) in cuts() {
        let at = format!("{way:?}, Shift+Delete {shift_delete}");
        let mut d = Deck::new();
        d.choose(1);
        d.cut(way, shift_delete);
        assert_eq!(d.slides(), ["ONE", "THREE"], "{at}: only slide 2 goes");
        assert_eq!(d.clipboard, MARK, "{at}");
        d.undo();
        assert_eq!(d.slides(), ["ONE", "TWO", "THREE"], "{at}: one Undo");
        d.choose(1);
        d.cut(way, shift_delete);
        d.choose(0);
        d.paste(way, Modifiers::NONE);
        assert_eq!(d.slides(), ["ONE", "TWO", "THREE"], "{at}: pasted once, and the one that was cut");
    }
}

#[test]
fn kittest_card430_a_cut_shape_or_picture_leaves_its_slide() {
    for picture in [false, true] {
        for (way, shift_delete) in cuts() {
            let at = format!("picture {picture}, {way:?}, Shift+Delete {shift_delete}");
            let mut d = Deck::new();
            d.put(picture);
            assert_eq!(d.things(), 2, "{at}");
            d.cut(way, shift_delete);
            assert_eq!((d.slides().join(" ").as_str(), d.things()), ("ONE TWO THREE", 1), "{at}: only the thing goes");
            assert_eq!(d.clipboard, MARK, "{at}");
            d.undo();
            assert_eq!(d.things(), 2, "{at}: one Undo");
            d.cut(way, shift_delete);
            d.paste(way, Modifiers::NONE);
            assert_eq!((d.slides().len(), d.things()), (3, 2), "{at}: pasted once");
        }
    }
}

#[test]
fn kittest_card430_cut_text_is_on_the_clipboard() {
    for (way, shift_delete) in cuts() {
        let at = format!("{way:?}, Shift+Delete {shift_delete}");
        let mut d = Deck::new();
        d.run("insert.textBox", json!({"rect": [100, 60, 300, 40], "text": "hello world"}));
        d.run("text.edit", json!({}));
        d.run("text.select", json!({"anchor": [0, 0], "caret": [0, 5]}));
        d.cut(way, shift_delete);
        assert!(d.dump().contains("\" world\""), "{at}: only the chosen text goes: {}", d.dump());
        assert_eq!(d.clipboard, "hello", "{at}");
        d.paste(way, Modifiers::NONE);
        assert_eq!(d.run("text.get", json!({}))["text"], "hello world", "{at}: pasted once");
        d.undo();
        assert_eq!(d.run("text.get", json!({}))["text"], " world", "{at}: the paste is one step");
        d.undo();
        assert_eq!(d.run("text.get", json!({}))["text"], "hello world", "{at}: the cut is one step");
    }
}

#[test]
fn kittest_card430_cut_cells_are_on_the_clipboard() {
    for (way, shift_delete) in cuts() {
        let at = format!("{way:?}, Shift+Delete {shift_delete}");
        let mut d = Deck::new();
        d.run("insert.table", json!({"rows": 2, "cols": 2, "rect": [100, 60, 500, 90]}));
        for (i, t) in ["aa", "bb", "cc", "dd"].iter().enumerate() {
            d.run("text.edit", json!({"cell": [i / 2, i % 2]}));
            d.run("text.insert", json!({ "text": t }));
        }
        d.run("text.exit", json!({}));
        d.run("table.selectCells", json!({"from": [0, 0], "to": [0, 1]}));
        d.cut(way, shift_delete);
        assert_eq!(d.clipboard, "aa\tbb", "{at}");
        assert!(!d.dump().contains("\"aa\"") && d.dump().contains("\"dd\""), "{at}: only those cells are emptied");
        assert_eq!(d.slides().len(), 3, "{at}");
        d.undo();
        assert!(d.dump().contains("\"aa\"") && d.dump().contains("\"bb\""), "{at}: one Undo");
    }
}

#[test]
fn kittest_card430_ctrl_c_and_ctrl_v_give_one_more() {
    for way in WAYS {
        let mut d = Deck::new();
        d.copy(way);
        d.paste(way, Modifiers::NONE);
        assert_eq!(d.slides(), ["ONE", "ONE", "TWO", "THREE"], "{way:?}: a slide");
        d.undo();
        assert_eq!(d.slides().len(), 3, "{way:?}: one Undo");
        for picture in [false, true] {
            let mut d = Deck::new();
            d.put(picture);
            d.copy(way);
            assert_eq!(d.clipboard, MARK, "{way:?}, picture {picture}");
            d.paste(way, Modifiers::NONE);
            assert_eq!(d.things(), 3, "{way:?}, picture {picture}");
        }
    }
}

/// After the menu's Copy of a thing without text the clipboard is empty: only the key press comes.
#[test]
fn kittest_card430_ctrl_v_with_an_empty_clipboard_still_pastes_once() {
    let mut d = Deck::new();
    d.put(false);
    d.h.state_mut().app.run("edit.cut", json!({})).unwrap();
    d.frame(vec![]);
    d.frame(vec![]);
    assert_eq!((d.clipboard.as_str(), d.things()), ("", 1), "the menu's Cut");
    d.paste(Way::Together, Modifiers::NONE);
    assert_eq!((d.slides().len(), d.things()), (3, 2));
}

/// On plain http the clipboard still holds older text: what Slides copied goes in, and only that.
#[test]
fn kittest_card430_on_plain_http_slides_own_copy_is_pasted_once() {
    for way in WAYS {
        let mut d = Deck::new();
        d.http = true;
        d.put(false);
        d.copy(way);
        d.paste(way, Modifiers::NONE);
        assert_eq!((d.slides().len(), d.things(), d.clipboard.as_str()), (3, 3, "OLD"), "{way:?}: a shape");
        assert!(!d.dump().contains("OLD"), "{way:?}: not the older text too");
        d.choose(1);
        d.cut(way, false);
        d.choose(0);
        d.paste(way, Modifiers::NONE);
        assert_eq!(d.slides(), ["ONE", "TWO", "THREE"], "{way:?}: a slide");
    }
}

/// Another program's text goes in once, and not Slides' own last copy with it.
#[test]
fn kittest_card430_text_from_elsewhere_is_pasted_alone() {
    for way in WAYS {
        for more in [Modifiers::NONE, Modifiers::SHIFT] {
            let mut d = Deck::new();
            d.run("insert.textBox", json!({"rect": [100, 60, 300, 40], "text": "own"}));
            d.run("text.edit", json!({}));
            d.run("text.selectAll", json!({}));
            d.copy(way);
            d.clipboard = "elsewhere".into();
            d.paste(way, more);
            assert_eq!(d.run("text.get", json!({}))["text"], "elsewhere", "{way:?} {more:?}");
        }
    }
}

/// Ctrl+Shift+V of Slides' own text: once, and without its look.
#[test]
fn kittest_card430_ctrl_shift_v_pastes_once_without_the_look() {
    for way in WAYS {
        let mut d = Deck::new();
        d.run("insert.textBox", json!({"rect": [100, 60, 300, 40], "text": "own"}));
        d.run("text.edit", json!({}));
        d.run("text.selectAll", json!({}));
        d.run("format.bold", json!({}));
        d.copy(way);
        d.run("text.exit", json!({}));
        d.run("insert.textBox", json!({"rect": [100, 160, 300, 40], "text": "x"}));
        d.run("text.edit", json!({}));
        d.run("text.selectAll", json!({}));
        d.paste(way, Modifiers::SHIFT);
        assert_eq!(d.run("text.get", json!({}))["text"], "own", "{way:?}");
        let (dump, bold) = (d.dump(), "bold: Some(true)");
        let (before, pasted) = dump.rsplit_once("TextBox").unwrap();
        assert!(before.contains(bold) && !pasted.contains(bold), "{way:?}: only the first box is bold: {dump}");
    }
}

/// Ctrl+V twice, quickly or held down: as many pastes as the browser sends, in one frame or spread over more.
#[test]
fn kittest_card430_quick_and_held_ctrl_v_paste_each_time() {
    let v = || key(Key::V, Modifiers::COMMAND, true);
    let up = || key(Key::V, Modifiers::COMMAND, false);
    let mark = || Event::Paste(MARK.into());
    let quick = vec![
        vec![vec![v(), mark(), up(), v(), mark(), up()]],
        vec![vec![v(), mark(), up()], vec![v(), mark(), up()]],
        vec![vec![v()], vec![mark(), up(), v()], vec![mark(), up()]],
    ];
    let held =
        vec![vec![vec![v(), mark(), v(), mark(), v(), mark(), up()]], vec![vec![v(), mark()], vec![v(), mark()], vec![v(), mark()], vec![up()]]];
    for (frames, more) in quick.into_iter().map(|f| (f, 2)).chain(held.into_iter().map(|f| (f, 3))) {
        for (http, empty) in [(false, false), (true, false), (false, true)] {
            let at = format!("http {http}, empty clipboard {empty}, {frames:?}");
            let mut d = Deck::new();
            d.http = http;
            d.put(false);
            d.copy(Way::Together);
            for mut events in frames.clone() {
                events.retain(|e| !empty || !matches!(e, Event::Paste(_)));
                d.frame(events);
            }
            d.frame(vec![]);
            d.frame(vec![]);
            assert_eq!((d.slides().len(), d.things()), (3, 2 + more), "{at}");
        }
    }
}

/// The browser takes the text for the clipboard only while its own event lasts: Copy and Cut never wait, also
/// behind a Ctrl+V that nothing answered, or one that waited already.
#[test]
fn card430_copy_and_cut_leave_in_the_frame_they_came_in() {
    let ctx = egui::Context::default();
    let v = key(Key::V, Modifiers::COMMAND, true);
    for (k, event) in [(Key::C, Event::Copy), (Key::X, Event::Cut)] {
        let press = key(k, Modifiers::COMMAND, true);
        for before in [vec![], vec![v.clone()], vec![v.clone(), key(Key::V, Modifiers::COMMAND, false)]] {
            let mut events = before.clone();
            events.extend([press.clone(), event.clone()]);
            let mut once = Once::default();
            once.frame(&ctx, &mut events, &Own::default());
            let mut want = before.clone();
            want.push(event.clone());
            assert_eq!(events, want, "in one frame");
            let mut events = vec![];
            once.frame(&ctx, &mut events, &Own::default());
            assert_eq!(events, [], "nothing was kept");
        }
        for first in [vec![v.clone()], vec![v.clone(), press.clone()]] {
            let mut once = Once::default();
            once.frame(&ctx, &mut first.clone(), &Own::default());
            let mut events = vec![press.clone(), event.clone()];
            once.frame(&ctx, &mut events, &Own::default());
            assert_eq!(events, [v.clone(), event.clone()], "after a key press that waited");
        }
    }
}

/// A waiting key press asks for the frame it waits for; without one it would wait for the next mouse move.
#[test]
fn card430_a_waiting_key_asks_for_the_next_frame() {
    let ctx = egui::Context::default();
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = asked.clone();
    ctx.set_request_repaint_callback(move |_| {
        count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    });
    let times = || asked.swap(0, std::sync::atomic::Ordering::Relaxed);
    let v = key(Key::V, Modifiers::COMMAND, true);
    let mut once = Once::default();
    times();
    once.frame(&ctx, &mut vec![v.clone(), Event::Paste("a".into())], &Own::default());
    assert_eq!(times(), 0, "nothing waits");
    once.frame(&ctx, &mut vec![v], &Own::default());
    assert!(times() > 0, "a key press waits");
    once.frame(&ctx, &mut vec![], &Own::default());
    assert_eq!(times(), 0, "it has gone");
}

/// Keys pressed right after a paste keep their place, and everything else passes in the same frame.
#[test]
fn card430_a_waiting_key_keeps_its_place() {
    let v = key(Key::V, Modifiers::COMMAND, true);
    let (a, enter) = (Event::Text("a".into()), key(Key::Enter, Modifiers::NONE, true));
    let (ctx, mut once) = (egui::Context::default(), Once::default());
    let mut events = vec![a.clone(), v.clone(), enter.clone()];
    once.frame(&ctx, &mut events, &Own::default());
    assert_eq!(events, std::slice::from_ref(&a));
    events.clear();
    once.frame(&ctx, &mut events, &Own::default());
    assert_eq!(events, [v, enter]);
    for m in [Modifiers::NONE, Modifiers::ALT | Modifiers::COMMAND] {
        let mut events = vec![key(Key::V, m, true), key(Key::Delete, Modifiers::NONE, true), key(Key::Z, Modifiers::COMMAND, true)];
        once.frame(&ctx, &mut events, &Own::default());
        assert_eq!(events.len(), 3, "not a paste or a cut: nothing waits");
    }
}

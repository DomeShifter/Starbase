//! "My dictionary" with a pretend server that uses the real rules (`own_words::apply`), and a pretend
//! person: what is typed and clicked, in every order, never loses or changes a word nobody asked for.
#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]
use super::*;
use egui::{Modifiers, Vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use starbase_spell::own_words::{Did, Words, apply};
use starbase_spell::web::WordsError;
use starbase_spell::word_sync::{Answer, Nowhere, Op};

struct T {
    win: DictionaryWindow,
    book: Book,
    server: Words,
    /// A request the pretend server has, and has not answered yet.
    out: Option<Op>,
    /// Typing keys that were left for what is behind the window.
    leaked: Vec<Event>,
    /// Rows drawn in the last frame.
    rows: usize,
}

thread_local! {
    static SAVED: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
    static ASKED: RefCell<Vec<Inbox>> = const { RefCell::new(Vec::new()) };
    static ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

type H = Harness<'static, T>;

fn words(list: &[&str]) -> Words {
    list.iter().map(|w| (key(w), Entry::new(w))).collect()
}

/// The window over an account with these words, not read yet.
fn unread(server: Words) -> H {
    let mut win = DictionaryWindow {
        files: Files {
            pick: |inbox, _| ASKED.with_borrow_mut(|a| a.push(inbox)),
            save: |name, bytes| {
                SAVED.with_borrow_mut(|s| s.push((name.into(), bytes.to_vec())));
                Ok(())
            },
        },
        ..Default::default()
    };
    win.open();
    let mut book = Book::default();
    book.ask_read();
    let t = T { win, book, server, out: None, leaked: vec![], rows: 0 };
    Harness::builder().with_step_dt(1.0 / 60.0).with_size(Vec2::new(1200.0, 800.0)).build_ui_state(
        |ui, t: &mut T| {
            ROWS.set(0);
            let target = |_: &Context, name: &str, _: Rect| ROWS.set(ROWS.get() + usize::from(name.starts_with("dict:row:")));
            let parts = DictionaryParts { look: &Look::LIGHT, icon: &|_, _| None, target };
            let was_open = t.win.is_open();
            t.win.ui(ui.ctx(), &parts, &mut t.book, &Nowhere);
            t.rows = ROWS.get();
            if was_open {
                ui.input(|i| t.leaked.extend(i.events.iter().filter(|e| crate::ui::is_typing(e)).cloned()));
            }
        },
        t,
    )
}

fn open(list: &[&str]) -> H {
    let mut h = unread(words(list));
    serve(&mut h);
    h
}

impl T {
    /// The server gets the next request, if there is none out.
    fn send(&mut self) {
        if self.out.is_none() {
            self.out = self.book.next(&Nowhere);
        }
    }
    fn answer(&mut self) {
        let Some(op) = self.out.take() else { return };
        let did = match op {
            Op::Read | Op::New { .. } => Did::default(),
            Op::Change { change, .. } => apply(&mut self.server, &change, Some("2026-12-25")),
        };
        let list = starbase_spell::word_sync::List { who: Some("ann".into()), words: self.server.clone(), did, made: false };
        self.book.answered(Ok(list), &Nowhere);
    }
    fn fail(&mut self, damaged: bool) {
        self.send();
        if self.out.take().is_some() {
            let e = WordsError { status: 503, message: "The server can't be reached.".into(), who: Some("ann".into()), damaged };
            self.book.answered(Answer::Err(e), &Nowhere);
        }
    }
    fn texts(&self) -> Vec<String> {
        self.book.texts()
    }
}

/// Everything that waits is sent and answered.
fn serve(h: &mut H) {
    for _ in 0..20 {
        h.state_mut().send();
        h.state_mut().answer();
        h.step();
    }
    assert!(h.state().out.is_none());
    h.run_steps(2);
}

/// Another device changes the list, and this page reads it again.
fn elsewhere(h: &mut H, f: impl FnOnce(&mut Words)) {
    f(&mut h.state_mut().server);
    h.state_mut().book.ask_read();
    serve(h);
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

/// All of it in one frame, as after a hiccup.
fn at_once(h: &mut H, events: Vec<Event>) {
    for e in events {
        // A key goes up again before the next one comes down; one that is held goes on.
        let up = match e {
            Event::Key { key, repeat: false, modifiers, .. } => {
                Some(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers })
            }
            _ => None,
        };
        h.input_mut().events.push(e);
        h.input_mut().events.extend(up);
    }
    h.run_steps(6);
}

fn hit(h: &mut H, key: Key) {
    at_once(h, vec![press(key, Modifiers::NONE)]);
}

fn command(h: &mut H, key: Key) {
    at_once(h, vec![press(key, Modifiers::COMMAND)]);
}

fn typed(h: &mut H, words: &str) {
    at_once(h, vec![Event::Text(words.into())]);
}

fn click(h: &mut H, label: &str) {
    click_with(h, label, Modifiers::NONE);
}

fn click_with(h: &mut H, label: &str, modifiers: Modifiers) {
    let at = h.get_by_label(label).rect().center();
    click_at(h, at, modifiers);
}

fn click_at(h: &mut H, pos: egui::Pos2, modifiers: Modifiers) {
    h.input_mut().events.push(Event::ModifiersChanged(modifiers));
    h.input_mut().events.push(Event::PointerMoved(pos));
    h.step();
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers });
        h.step();
    }
    h.input_mut().events.push(Event::ModifiersChanged(Modifiers::NONE));
    // Longer than a double-click.
    h.run_steps(24);
}

/// A click there, for [`at_once`].
fn mouse(h: &H, label: &str) -> Vec<Event> {
    let pos = h.get_by_label(label).rect().center();
    let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    vec![Event::PointerMoved(pos), button(true), button(false)]
}

/// Longer than a double-click.
fn pause(h: &mut H) {
    h.run_steps(24);
}

/// Scrolls to a word first: it may be under the bar at the bottom.
fn reach(h: &mut H, word: &str) {
    h.state_mut().win.show = Some(key(word));
    h.run_steps(3);
    click(h, word);
}

fn has(h: &H, label: &str) -> bool {
    h.query_by_label(label).is_some()
}

fn why(h: &H) -> String {
    h.state().win.line.as_ref().and_then(|l| l.why.clone()).unwrap_or_default()
}

fn bar(h: &H) -> String {
    h.state().win.bar.as_ref().map(|b| b.text.clone()).unwrap_or_default()
}

fn picked(h: &H) -> Vec<String> {
    h.state().win.picked.iter().cloned().collect()
}

#[test]
fn s634_find_finds_and_never_adds() {
    let mut h = open(&["Crémant", "remark", "Fenwick", "kita"]);
    assert!(has(&h, "4 words"));
    typed(&mut h, "rem");
    assert!(has(&h, "2 of 4 words") && has(&h, "Crémant") && has(&h, "remark") && !has(&h, "kita"));
    assert!(h.get_by_label("remark").rect().top() < h.get_by_label("Crémant").rect().top(), "what begins with it comes first");
    hit(&mut h, Key::Enter);
    typed(&mut h, "brandt");
    hit(&mut h, Key::Enter);
    serve(&mut h);
    assert_eq!((h.state().server.len(), h.state().texts().len()), (4, 4), "Enter in Find adds nothing");
    assert!(has(&h, "\u{201c}rembrandt\u{201d} is not in your dictionary"));
    click(&mut h, "Add \u{201c}rembrandt\u{201d}");
    serve(&mut h);
    assert!(h.state().server.contains_key("rembrandt") && has(&h, "rembrandt"), "the button does");
}

#[test]
fn s634_words_are_added_one_after_the_other_and_nothing_twice() {
    let mut h = open(&["Fenwick"]);
    click(&mut h, "Add a word");
    // Quicker than the frames.
    let (text, enter) = (|w: &str| Event::Text(w.into()), press(Key::Enter, Modifiers::NONE));
    at_once(&mut h, vec![text("Kita"), enter.clone(), text("NHS"), enter.clone(), text("fenwick"), enter]);
    assert_eq!(h.state().texts(), ["Fenwick", "Kita", "NHS"]);
    assert!(why(&h).contains("\u{201c}Fenwick\u{201d} is in your dictionary already"), "{}", why(&h));
    assert_eq!(h.state().win.mark.as_deref(), Some("fenwick"), "and it is shown");
    assert_eq!(h.state().win.line.as_ref().unwrap().text, "fenwick", "what was typed stays");
    command(&mut h, Key::A);
    typed(&mut h, "alpha, beta fenwick");
    click(&mut h, "Add 3 words");
    assert_eq!(h.state().texts(), ["alpha", "beta", "Fenwick", "Kita", "NHS"]);
    assert_eq!(bar(&h), "Added 2 words. 1 was already there.");
    click(&mut h, "Undo");
    serve(&mut h);
    assert_eq!(h.state().server, h.state().book.words().clone());
    assert_eq!(h.state().texts(), ["Fenwick", "Kita", "NHS"], "Undo takes only the two that were new");
}

#[test]
fn s634_a_word_is_changed_in_its_line() {
    let mut h = open(&["Fenwik", "Fenwick", "kita"]);
    click(&mut h, "Fenwik");
    hit(&mut h, Key::F2);
    command(&mut h, Key::A);
    typed(&mut h, "New Malden");
    hit(&mut h, Key::Enter);
    assert!(why(&h).starts_with("One word at a time"), "{}", why(&h));
    hit(&mut h, Key::Escape);
    assert_eq!(h.state().texts(), ["Fenwick", "Fenwik", "kita"], "Escape leaves the word as it was");
    assert!(h.state().win.is_open());
    // Into a word that is there: the two become one, and Undo brings back exactly the first.
    hit(&mut h, Key::Enter);
    command(&mut h, Key::A);
    typed(&mut h, "Fenwick");
    click(&mut h, "Save");
    serve(&mut h);
    assert_eq!(h.state().texts(), ["Fenwick", "kita"]);
    assert_eq!(bar(&h), "\u{201c}Fenwick\u{201d} was in your dictionary already, so \u{201c}Fenwik\u{201d} was removed");
    click(&mut h, "Undo");
    serve(&mut h);
    assert_eq!(h.state().server.values().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["Fenwick", "Fenwik", "kita"]);
    // Only the capitals.
    let at = h.get_by_label("kita").rect().center();
    h.hover_at(at);
    h.run_steps(3);
    click(&mut h, "Edit kita");
    command(&mut h, Key::A);
    at_once(&mut h, vec![Event::Text("Kita".into()), press(Key::Enter, Modifiers::NONE)]);
    serve(&mut h);
    assert_eq!(h.state().server["kita"].text, "Kita");
}

#[test]
fn s634_several_words_are_chosen_and_find_ends_the_choice() {
    let mut h = open(&["alpha", "beta", "delta", "gamma", "omega"]);
    click(&mut h, "beta");
    assert!(!h.state().win.choosing && picked(&h).is_empty(), "a click only marks");
    click_with(&mut h, "gamma", Modifiers::SHIFT);
    assert_eq!(picked(&h), ["beta", "delta", "gamma"]);
    click(&mut h, "delta");
    assert_eq!(picked(&h), ["beta", "gamma"], "from then on a click ticks");
    hit(&mut h, Key::Escape);
    assert!(!h.state().win.choosing && h.state().win.is_open());
    click(&mut h, "alpha");
    click_with(&mut h, "omega", Modifiers::COMMAND);
    assert_eq!(picked(&h), ["alpha", "omega"]);
    assert!(has(&h, "2 selected"));
    let find = h.state().win.find_id.unwrap();
    h.ctx.memory_mut(|m| m.request_focus(find));
    h.run_steps(2);
    typed(&mut h, "ta");
    assert!(!h.state().win.choosing && picked(&h).is_empty(), "nothing chosen is hidden by what is found");
    hit(&mut h, Key::ArrowDown);
    command(&mut h, Key::A);
    assert_eq!(picked(&h), ["beta", "delta"], "only the words shown");
    hit(&mut h, Key::Delete);
    serve(&mut h);
    assert_eq!(h.state().texts(), ["alpha", "gamma", "omega"]);
    assert_eq!(bar(&h), "Removed 2 words");
    command(&mut h, Key::Z);
    serve(&mut h);
    assert_eq!(h.state().server.len(), 5);
}

#[test]
fn s634_delete_removes_one_word_and_undo_brings_back_all_of_it() {
    let mut h = open(&["alpha", "beta", "gamma"]);
    let extra: Entry = Entry {
        extra: [("added".to_string(), "2025-01-02".into()), ("langs".to_string(), serde_json::json!(["de"]))].into_iter().collect(),
        ..Entry::new("Beta")
    };
    elsewhere(&mut h, |s| drop(s.insert("beta".into(), extra.clone())));
    click(&mut h, "Beta");
    // Held down, a key does its work once.
    let again = Event::Key { key: Key::Delete, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([press(Key::Delete, Modifiers::NONE), again.clone(), again]);
    h.run_steps(6);
    serve(&mut h);
    assert_eq!(h.state().texts(), ["alpha", "gamma"]);
    assert_eq!(h.state().win.mark.as_deref(), Some("gamma"), "the next one is marked");
    click(&mut h, "Undo");
    serve(&mut h);
    assert_eq!(h.state().server["beta"], extra, "with its day and all else");
}

/// Undo is for what was done in this window, the last first; and never for a word another device put back.
#[test]
fn s634_undo_leaves_the_words_of_another_device_alone() {
    let mut h = open(&["alpha", "beta"]);
    click(&mut h, "alpha");
    hit(&mut h, Key::Delete);
    serve(&mut h);
    elsewhere(&mut h, |s| drop(s.insert("alpha".into(), Entry::new("ALPHA"))));
    click(&mut h, "Undo");
    serve(&mut h);
    assert_eq!(h.state().server["alpha"].text, "ALPHA");
    command(&mut h, Key::Z);
    serve(&mut h);
    assert_eq!(h.state().texts(), ["ALPHA", "beta"], "nothing left to undo");
}

#[test]
fn s634_words_out_of_sight_are_not_removed_without_asking() {
    let many: Vec<String> = (0..60).map(|i| format!("word{i:02}")).collect();
    let mut h = open(&many.iter().map(String::as_str).collect::<Vec<_>>());
    hit(&mut h, Key::Escape);
    command(&mut h, Key::A);
    click(&mut h, "Remove");
    assert_eq!(h.state().texts().len(), 60);
    assert!(has(&h, "Remove 60 words?"));
    // Meanwhile another device removes some: the question goes on about those that are left.
    elsewhere(&mut h, |s| s.retain(|k, _| k.as_str() < "word50"));
    assert!(has(&h, "Remove 50 words?"));
    // What was pressed before the question could be read is no answer to it, nor kept for later.
    let cancel = |h: &mut H| {
        // The bar over the list has a Cancel too, higher up.
        let at = h.get_all_by_label("Cancel").map(|n| n.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        click_at(h, at, Modifiers::NONE);
    };
    cancel(&mut h);
    at_once(&mut h, vec![press(Key::Delete, Modifiers::NONE), press(Key::Delete, Modifiers::NONE)]);
    assert!(has(&h, "Remove 50 words?"));
    cancel(&mut h);
    assert!(h.state().win.ask.is_none() && h.state().texts().len() == 50);
    hit(&mut h, Key::Delete);
    // Escape belongs to the question alone.
    hit(&mut h, Key::Escape);
    assert!(h.state().win.ask.is_none() && h.state().win.is_open() && h.state().win.choosing);
    hit(&mut h, Key::Delete);
    assert!(has(&h, "Remove 50 words?"));
    elsewhere(&mut h, Words::clear);
    assert!(h.state().win.ask.is_none(), "nothing left to ask about");
    elsewhere(&mut h, |s| *s = words(&["one", "two"]));
    assert_eq!(h.state().texts(), ["one", "two"]);
}

#[test]
fn s634_a_list_that_is_not_known_is_never_an_empty_one() {
    let mut h = unread(words(&["alpha"]));
    h.run_steps(3);
    assert!(has(&h, "Reading your words\u{2026}") && !has(&h, "No words yet"));
    h.state_mut().fail(false);
    h.run_steps(3);
    assert!(has(&h, "Your dictionary could not be read") && !has(&h, "No words yet") && !has(&h, "0 words"));
    assert!(!has(&h, "Start a new dictionary"), "only a damaged one is begun again");
    // Locked: no key changes anything.
    at_once(
        &mut h,
        vec![Event::Text("x".into()), press(Key::Enter, Modifiers::NONE), press(Key::A, Modifiers::COMMAND), press(Key::Delete, Modifiers::NONE)],
    );
    click(&mut h, "Add a word");
    assert!(h.state().win.line.is_none() && !h.state().win.choosing);
    click(&mut h, "Try again");
    serve(&mut h);
    assert!(has(&h, "alpha") && has(&h, "1 word"));

    let mut h = unread(Words::new());
    h.state_mut().fail(true);
    h.run_steps(3);
    click(&mut h, "Start a new dictionary");
    h.state_mut().send();
    assert!(matches!(h.state().out, Some(Op::New { .. })), "{:?}", h.state().out);

    // The same when it is found damaged later, while the words are shown.
    let mut h = open(&["alpha"]);
    h.state_mut().book.ask_read();
    h.state_mut().fail(true);
    h.run_steps(3);
    assert!(has(&h, "alpha") && h.query_by_label_contains("Export your words before").is_some());
    click(&mut h, "Start a new dictionary");
    h.state_mut().send();
    assert!(matches!(h.state().out, Some(Op::New { .. })), "{:?}", h.state().out);

    let mut h = open(&[]);
    assert!(has(&h, "No words yet"));
    click(&mut h, "Add a word");
    at_once(&mut h, vec![Event::Text("alpha".into()), press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(h.state().texts(), ["alpha"]);
}

/// The answer changes the list while a word is typed, chosen or marked.
#[test]
fn s634_what_another_device_does_never_touches_what_is_typed_here() {
    let mut h = open(&["alpha", "beta", "gamma"]);
    click(&mut h, "beta");
    hit(&mut h, Key::F2);
    typed(&mut h, "s");
    elsewhere(&mut h, |s| {
        s.remove("beta");
        s.insert("aaa".into(), Entry::new("aaa"));
    });
    typed(&mut h, "x");
    let line = h.state().win.line.clone().unwrap();
    assert_eq!(line.text, "betasx");
    hit(&mut h, Key::Enter);
    assert!(why(&h).contains("not in your dictionary any more"), "{}", why(&h));
    assert_eq!(h.state().texts(), ["aaa", "alpha", "gamma"]);
    hit(&mut h, Key::Enter);
    serve(&mut h);
    assert_eq!(h.state().texts(), ["aaa", "alpha", "betasx", "gamma"]);

    click(&mut h, "alpha");
    click_with(&mut h, "gamma", Modifiers::COMMAND);
    elsewhere(&mut h, |s| drop(s.remove("gamma")));
    assert_eq!(picked(&h), ["alpha"], "a word that is gone is not chosen any more");
    elsewhere(&mut h, |s| drop(s.insert("gamma".into(), Entry::new("gamma"))));
    assert_eq!(picked(&h), ["alpha"], "nor when it comes back");
}

#[test]
fn s634_a_typed_word_is_not_thrown_away() {
    let mut h = open(&["alpha", "beta"]);
    click(&mut h, "Add a word");
    typed(&mut h, "Fenwick");
    // Another line, and a click beside the window.
    let at = h.get_by_label("beta").rect().center();
    h.hover_at(at);
    h.run_steps(3);
    click(&mut h, "Edit beta");
    assert!(why(&h).starts_with("Save or cancel"), "{}", why(&h));
    click_at(&mut h, pos2(30.0, 400.0), Modifiers::NONE);
    assert!(h.state().win.is_open());
    assert_eq!(h.state().win.line.as_ref().unwrap().text, "Fenwick");
    click(&mut h, "Cancel");
    click_at(&mut h, pos2(30.0, 400.0), Modifiers::NONE);
    assert!(!h.state().win.is_open(), "with nothing typed the click closes it");
}

/// A key does one thing, and none is left for the window or the document behind.
#[test]
fn s634_a_key_belongs_to_one_thing() {
    let mut h = open(&["alpha", "beta"]);
    click(&mut h, "More");
    assert!(has(&h, "Export\u{2026}"));
    hit(&mut h, Key::Escape);
    assert!(!has(&h, "Export\u{2026}") && h.state().win.is_open(), "Escape closes the menu alone");
    click(&mut h, "alpha");
    click(&mut h, "Add a word");
    typed(&mut h, "xy");
    for key in [Key::Delete, Key::Home, Key::Delete] {
        hit(&mut h, key);
    }
    command(&mut h, Key::A);
    assert_eq!(h.state().texts(), ["alpha", "beta"]);
    assert_eq!(h.state().win.line.as_ref().unwrap().text, "y", "in a box the keys are the text's");
    assert!(!h.state().win.choosing);
    // The line, then the window; the Delete after it is nobody's.
    let esc = press(Key::Escape, Modifiers::NONE);
    at_once(&mut h, vec![esc.clone(), esc, press(Key::Delete, Modifiers::NONE), Event::Text("z".into())]);
    assert!(!h.state().win.is_open());
    assert_eq!(h.state().texts(), ["alpha", "beta"]);
    assert_eq!(h.state().leaked, []);

    // A key and a click in one frame: what came first is done first.
    let key = |k| vec![press(k, Modifiers::NONE)];
    let four = ["alpha", "beta", "delta", "gamma"];
    let marked = || {
        let mut h = open(&four);
        click(&mut h, "alpha");
        h
    };
    let mut h = marked();
    let gamma = mouse(&h, "gamma");
    at_once(&mut h, [key(Key::Delete), gamma.clone()].concat());
    assert_eq!((h.state().texts(), h.state().win.mark.as_deref()), (vec!["beta".into(), "delta".into(), "gamma".into()], Some("gamma")));
    let mut h = marked();
    at_once(&mut h, [gamma.clone(), key(Key::Delete)].concat());
    assert_eq!(h.state().texts(), ["alpha", "beta", "delta"]);
    let mut h = marked();
    at_once(&mut h, [key(Key::Delete), key(Key::Delete), gamma.clone()].concat());
    assert_eq!(h.state().texts(), ["delta", "gamma"], "both keys were before the click");
    let mut h = marked();
    at_once(&mut h, [key(Key::Delete), gamma.clone(), key(Key::Delete)].concat());
    assert_eq!(h.state().texts(), ["beta", "delta"]);
    // Of two clicks in one frame egui tells only the last: the key between them is for a word nobody knows.
    let mut h = marked();
    let beta = mouse(&h, "beta");
    at_once(&mut h, [beta, key(Key::Delete), gamma.clone()].concat());
    assert_eq!(h.state().texts(), four);
    // After a click into a box the key is the text's.
    let mut h = marked();
    let find = h.ctx.read_response(h.state().win.find_id.unwrap()).unwrap().rect.center();
    let mut into = mouse(&h, "alpha");
    for e in &mut into {
        if let Event::PointerMoved(pos) | Event::PointerButton { pos, .. } = e {
            *pos = find;
        }
    }
    at_once(&mut h, [into.clone(), key(Key::Delete)].concat());
    assert_eq!(h.state().texts(), four);

    let chosen = || {
        let mut h = marked();
        click_with(&mut h, "beta", Modifiers::COMMAND);
        h
    };
    let mut h = chosen();
    let gamma = mouse(&h, "gamma");
    at_once(&mut h, [key(Key::Delete), gamma.clone()].concat());
    assert_eq!(h.state().texts(), ["delta", "gamma"], "gamma was not chosen yet");
    let mut h = chosen();
    at_once(&mut h, [gamma, key(Key::Delete)].concat());
    assert_eq!(h.state().texts(), ["delta"]);

    let typing = || {
        let mut h = marked();
        click(&mut h, "Add a word");
        typed(&mut h, "omega");
        h
    };
    let mut h = typing();
    let cancel = mouse(&h, "Cancel");
    at_once(&mut h, [key(Key::Enter), cancel.clone()].concat());
    assert!(h.state().texts().contains(&"omega".to_string()) && h.state().win.line.is_none());
    let mut h = typing();
    at_once(&mut h, [cancel.clone(), key(Key::Enter)].concat());
    assert_eq!(h.state().texts(), four);
    let mut h = typing();
    at_once(&mut h, [key(Key::Escape), cancel.clone()].concat());
    assert!(h.state().win.is_open() && h.state().win.line.is_none(), "Escape was for the line");
    let mut h = typing();
    at_once(&mut h, [key(Key::Escape), into].concat());
    assert!(h.state().win.is_open() && h.state().win.line.is_none(), "also when the click is into Find");
    let mut h = typing();
    at_once(&mut h, [cancel, key(Key::Escape)].concat());
    assert!(!h.state().win.is_open(), "and here for the window");
    assert_eq!(h.state().leaked, []);
    // A click that opens a menu, then Escape: it closes the menu alone.
    let mut h = marked();
    let more = mouse(&h, "More");
    at_once(&mut h, [more, key(Key::Escape)].concat());
    assert!(!has(&h, "Export\u{2026}") && h.state().win.is_open());
}

/// The Undo of the bar is for the change it tells of, whatever was done since.
#[test]
fn s634_the_bars_undo_is_for_its_own_change() {
    let enter = vec![press(Key::Enter, Modifiers::NONE)];
    let typing = || {
        let mut h = open(&["alpha", "beta"]);
        click(&mut h, "alpha");
        hit(&mut h, Key::Delete);
        click(&mut h, "Add a word");
        typed(&mut h, "kita");
        assert_eq!(bar(&h), "Removed \u{201c}alpha\u{201d}");
        h
    };
    let mut h = typing();
    let undo = mouse(&h, "Undo");
    at_once(&mut h, [enter.clone(), undo.clone()].concat());
    serve(&mut h);
    assert_eq!(h.state().texts(), ["alpha", "beta", "kita"]);
    let mut h = typing();
    at_once(&mut h, [undo, enter].concat());
    let line = h.state().win.line.as_ref().map(|l| l.text.clone()).unwrap_or_default();
    let texts = h.state().texts();
    assert!(texts.starts_with(&["alpha".into(), "beta".into()]) && (line == "kita" || texts.len() == 3), "{texts:?} {line}");
    // Ctrl+Z has reversed it already: the click doesn't go on to the change before.
    let mut h = open(&["alpha", "beta", "gamma"]);
    click(&mut h, "alpha");
    hit(&mut h, Key::Delete);
    hit(&mut h, Key::Delete);
    let undo = mouse(&h, "Undo");
    at_once(&mut h, [vec![press(Key::Z, Modifiers::COMMAND)], undo].concat());
    assert_eq!(h.state().texts(), ["beta", "gamma"]);
}

/// "Remove" takes the words that are chosen when its turn comes.
#[test]
fn s634_remove_takes_what_is_chosen_by_then() {
    let chosen = || {
        let mut h = open(&["alpha", "beta", "delta", "gamma"]);
        click(&mut h, "alpha");
        click_with(&mut h, "beta", Modifiers::COMMAND);
        h
    };
    let (space, all) = (vec![press(Key::Space, Modifiers::NONE)], vec![press(Key::A, Modifiers::COMMAND)]);
    let mut h = chosen();
    let remove = mouse(&h, "Remove");
    at_once(&mut h, [space.clone(), remove.clone()].concat());
    assert_eq!(h.state().texts(), ["beta", "delta", "gamma"], "Space took beta out of the choice");
    let mut h = chosen();
    at_once(&mut h, [remove.clone(), space].concat());
    assert_eq!(h.state().texts(), ["delta", "gamma"]);
    let mut h = chosen();
    at_once(&mut h, [all.clone(), remove.clone()].concat());
    assert!(h.state().texts().is_empty(), "all were chosen");
    let mut h = chosen();
    at_once(&mut h, [remove, all].concat());
    assert_eq!((h.state().texts(), picked(&h)), (vec!["delta".to_string(), "gamma".into()], vec!["delta".to_string(), "gamma".into()]));
}

#[test]
fn s634_a_double_click_on_a_bin_removes_one_word() {
    let mut h = open(&["alpha", "beta", "delta", "gamma"]);
    let at = h.get_by_label("beta").rect().center();
    h.hover_at(at);
    h.run_steps(3);
    let bin = mouse(&h, "Remove beta");
    at_once(&mut h, bin.clone());
    at_once(&mut h, bin.clone());
    at_once(&mut h, bin.clone());
    assert_eq!(h.state().texts(), ["alpha", "delta", "gamma"]);
    pause(&mut h);
    at_once(&mut h, bin);
    assert_eq!(h.state().texts(), ["alpha", "gamma"], "a click later on is one of its own");
}

/// What didn't fit is still there to be read, in the line and in Find.
#[test]
fn s634_words_that_do_not_fit_stay_where_they_were_typed() {
    let many: Vec<String> = (0..MAX_WORDS - 3).map(|i| format!("word{i:04}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let mut h = open(&many);
    click(&mut h, "Add a word");
    typed(&mut h, "zz yy xx ww vv uu tt ss rr qq");
    hit(&mut h, Key::Enter);
    assert_eq!(h.state().texts().len(), MAX_WORDS);
    assert!(["zz", "yy", "xx"].iter().all(|w| h.state().book.words().contains_key(*w)), "the first ones fit");
    assert_eq!(h.state().win.line.as_ref().unwrap().text, "ww vv uu tt ss rr qq");
    assert_eq!(why(&h), "Your dictionary is full (5,000 words). These 7 words were not added.");

    let mut h = open(&many);
    typed(&mut h, "zz yy xx ww vv");
    click(&mut h, "Add 5 words");
    assert_eq!((h.state().texts().len(), h.state().win.find.as_str()), (MAX_WORDS, "ww vv"));
    assert_eq!(bar(&h), "Added 3 words. 2 were left out. Your dictionary is full (5,000 words).");
}

#[test]
fn s634_import_and_export() {
    ASKED.take();
    SAVED.take();
    let mut h = open(&["Fenwick", "O\u{2019}Brien"]);
    click(&mut h, "More");
    click(&mut h, "Export\u{2026}");
    assert_eq!(SAVED.take(), [("my-dictionary.txt".to_string(), "Fenwick\nO\u{2019}Brien\n".as_bytes().to_vec())]);
    click(&mut h, "More");
    click(&mut h, "Import\u{2026}");
    let inbox = ASKED.take().remove(0);
    inbox.put("mine.dic", b"4\nKita/S\nNHS\nfenwick\nabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghij\n".to_vec());
    h.run_steps(4);
    serve(&mut h);
    assert_eq!(h.state().texts(), ["Fenwick", "Kita", "NHS", "O\u{2019}Brien"]);
    assert_eq!(bar(&h), "Added 2 words. 1 was already there. 1 was left out.");
    click(&mut h, "Undo");
    serve(&mut h);
    assert_eq!(h.state().server.len(), 2);
    inbox.failed("The file could not be read.");
    h.run_steps(4);
    assert_eq!(bar(&h), "Nothing was imported. The file could not be read.");
    // A file that comes after the window was closed is for nobody.
    h.state_mut().win.open = false;
    h.run_steps(2);
    h.state_mut().win.open();
    inbox.put("late.txt", b"late".to_vec());
    h.run_steps(4);
    assert_eq!(h.state().texts().len(), 2);
}

#[test]
fn s634_a_full_dictionary_takes_what_fits() {
    let many: Vec<String> = (0..MAX_WORDS - 1).map(|i| format!("word{i:04}")).collect();
    let mut h = open(&many.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(h.state().rows > 5 && h.state().rows < 14, "only the words in sight are drawn: {}", h.state().rows);
    h.state().win.inbox.put("a.txt", b"one two three".to_vec());
    h.run_steps(4);
    assert_eq!(bar(&h), "Added 1 word. 2 were left out. Your dictionary is full (5,000 words).");
    let add = |h: &H| h.get_by_label("Add a word").accesskit_node().is_disabled();
    assert!(add(&h));
    click(&mut h, "Undo");
    assert!(!add(&h) && h.state().texts().len() == MAX_WORDS - 1);
    hit(&mut h, Key::End);
    assert!(has(&h, "word4998") && !has(&h, "word0000"));
}

/// The bar with Undo lies over the last rows: a click on it is not one on the word under it, and the last
/// word can still be reached.
#[test]
fn s634_nothing_is_clicked_through_the_bar_at_the_bottom() {
    let many: Vec<String> = (0..40).map(|i| format!("word{i:02}")).collect();
    let mut h = open(&many.iter().map(String::as_str).collect::<Vec<_>>());
    click(&mut h, "word03");
    hit(&mut h, Key::Delete);
    let undo = h.get_by_label("Undo").rect();
    click_at(&mut h, undo.center() - vec2(160.0, 0.0), Modifiers::NONE);
    // Nor in the space under it, where no word can be seen.
    click_at(&mut h, undo.center() + vec2(-160.0, 32.0), Modifiers::NONE);
    assert_eq!(h.state().win.mark.as_deref(), Some("word04"), "the mark did not move");
    hit(&mut h, Key::End);
    assert!(h.get_by_label("word39").rect().bottom() <= undo.top(), "the last word is above it");
}

/// What the book has to say is said here, and does not take the Undo away.
#[test]
fn s634_a_change_that_failed_is_said_in_the_window() {
    let mut h = open(&["alpha", "beta"]);
    click(&mut h, "alpha");
    hit(&mut h, Key::Delete);
    h.state_mut().fail(false);
    h.run_steps(3);
    let line = h.get_by_label_contains("Your last changes are waiting").rect();
    assert!(has(&h, "The server can't be reached. Your last changes are waiting to be sent: keep this page open."));
    assert_eq!(bar(&h), "Removed \u{201c}alpha\u{201d}", "it is not said twice");
    assert!(h.get_by_label("Undo").rect().bottom() < line.top(), "the bar leaves that line in sight");
    assert_eq!(h.state().texts(), ["beta"]);
    click(&mut h, "Undo");
    click(&mut h, "Try again");
    serve(&mut h);
    assert_eq!(h.state().server.len(), 2);
    assert!(h.query_by_label_contains("waiting").is_none());
}

/// A person and another device at the same time, with answers that are late or fail. The person's words
/// begin with p, the other device's with o; what each of them did is what is there at the end.
#[test]
fn s634_a_long_afternoon_loses_nothing() {
    for seed in 1..=12u64 {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut rnd = move |n: u64| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) % n
        };
        let mut h = open(&["p1", "P2", "p3", "o1", "o2"]);
        let mut mine: BTreeSet<String> = ["p1", "P2", "p3"].map(String::from).into();
        let mut before: Vec<BTreeSet<String>> = vec![];
        let mut theirs: BTreeSet<String> = ["o1", "o2"].map(String::from).into();
        let mut log = vec![];
        for _ in 0..60 {
            let (n, m) = (rnd(9), rnd(9));
            let word = if rnd(2) == 0 { format!("p{n}") } else { format!("P{n}") };
            let there = mine.iter().find(|w| key(w) == format!("p{m}")).cloned();
            let step = rnd(14);
            log.push(format!("{step} {word} {}", there.as_deref().unwrap_or("-")));
            match step {
                0 | 1 => {
                    click(&mut h, "Add a word");
                    at_once(&mut h, vec![Event::Text(word.clone()), press(Key::Enter, Modifiers::NONE), press(Key::Escape, Modifiers::NONE)]);
                    if !mine.iter().any(|w| key(w) == key(&word)) {
                        before.push(mine.clone());
                        mine.insert(word);
                    }
                }
                2 | 3 => {
                    if let Some(w) = there {
                        reach(&mut h, &w);
                        hit(&mut h, Key::Delete);
                        before.push(mine.clone());
                        mine.remove(&w);
                    }
                }
                4 | 5 => {
                    if let Some(w) = there {
                        reach(&mut h, &w);
                        at_once(
                            &mut h,
                            vec![
                                press(Key::F2, Modifiers::NONE),
                                press(Key::A, Modifiers::COMMAND),
                                Event::Text(word.clone()),
                                press(Key::Enter, Modifiers::NONE),
                            ],
                        );
                        if w != word {
                            before.push(mine.clone());
                            mine.remove(&w);
                            if !mine.iter().any(|o| key(o) == key(&word)) {
                                mine.insert(word);
                            }
                        }
                    }
                }
                6 => {
                    hit(&mut h, Key::Escape);
                    if !h.state().win.is_open() {
                        let (undos, files) = (std::mem::take(&mut h.state_mut().win.undos), h.state().win.files);
                        h.state_mut().win.files = files;
                        h.state_mut().win.open();
                        h.state_mut().win.undos = undos;
                        h.run_steps(3);
                        hit(&mut h, Key::Escape);
                    }
                    command(&mut h, Key::Z);
                    if let Some(b) = before.pop() {
                        mine = b;
                    }
                }
                7 => {
                    let o = format!("o{n}");
                    if !theirs.remove(&o) {
                        theirs.insert(o);
                    }
                    let t = theirs.clone();
                    h.state_mut().server.retain(|k, _| !k.starts_with('o') || t.contains(k));
                    for o in t {
                        h.state_mut().server.entry(o.clone()).or_insert_with(|| Entry::new(&o));
                    }
                    h.state_mut().book.ask_read();
                }
                8 => h.state_mut().send(),
                // A key and a click in one frame, in both orders: only the word that was meant goes.
                10 | 11 => {
                    let Some(w) = there else { continue };
                    reach(&mut h, &w);
                    let seen: Vec<String> = mine.iter().filter(|o| **o != w && h.state().win.seen.contains(&key(o))).cloned().collect();
                    let Some(other) = seen.get(rnd(seen.len().max(1) as u64) as usize) else { continue };
                    let (click, delete) = (mouse(&h, other), vec![press(Key::Delete, Modifiers::NONE)]);
                    let (events, gone) = if step == 10 { ([delete, click], &w) } else { ([click, delete], other) };
                    at_once(&mut h, events.concat());
                    pause(&mut h);
                    before.push(mine.clone());
                    mine.remove(gone);
                }
                12 | 13 => {
                    click(&mut h, "Add a word");
                    typed(&mut h, &word);
                    let (cancel, enter) = (mouse(&h, "Cancel"), vec![press(Key::Enter, Modifiers::NONE)]);
                    at_once(&mut h, if step == 12 { [enter, cancel] } else { [cancel, enter] }.concat());
                    pause(&mut h);
                    // After Cancel the Enter is the list's: it opens the marked word.
                    if h.state().win.line.is_some() {
                        hit(&mut h, Key::Escape);
                    }
                    if step == 12 && !mine.iter().any(|w| key(w) == key(&word)) {
                        before.push(mine.clone());
                        mine.insert(word);
                    }
                }
                _ if rnd(4) == 0 => h.state_mut().fail(false),
                _ => h.state_mut().answer(),
            }
            h.run_steps(2);
            let here: BTreeSet<String> = h.state().texts().into_iter().filter(|w| key(w).starts_with('p')).collect();
            assert_eq!(here, mine, "seed {seed}: {}", log.join("; "));
        }
        h.state_mut().answer();
        h.state_mut().book.ask_read();
        serve(&mut h);
        let all: BTreeSet<String> = mine.union(&theirs).cloned().collect();
        let server: BTreeSet<String> = h.state().server.values().map(|e| e.text.clone()).collect();
        assert_eq!(server, all, "seed {seed}: {}", log.join("; "));
        assert_eq!(h.state().leaked, [], "seed {seed}");
    }
}

//! The dictionary rows of a right-click menu and their message, over the real book of words and a pretend server.
#![allow(clippy::unwrap_used, reason = "tests")]
use super::*;
use egui_kittest::{Harness, kittest::Queryable};
use starbase_spell::own_words::{Did, Words, apply};
use starbase_spell::web::WordsError;
use starbase_spell::word_sync::{List, Nowhere, Op};

struct T {
    book: Book,
    server: Words,
    says: WordSays,
    here: WordHere,
    lang: Option<Language>,
    menu: bool,
    opened: u32,
    look: &'static Look,
}

type H = Harness<'static, T>;

fn step(ui: &mut Ui, t: &mut T) {
    let ctx = ui.ctx().clone();
    t.opened += u32::from(t.says.follow(&ctx, &mut t.book, &Nowhere));
    if t.menu {
        let parts = WordParts { look: t.look, icon: &|_| None, target: &|_, _, _| () };
        if let Some(act) = word_rows(ui, &parts, &t.book, &t.here, t.lang, true) {
            t.menu = false;
            t.opened += u32::from(t.says.act(&ctx, &mut t.book, &Nowhere, &act));
        }
    }
    message_bar::show_editor(&ctx);
}

fn list(words: &[&str]) -> Words {
    words.iter().map(|w| (key(w), Entry::new(w))).collect()
}

/// The menu on `word` for a person with these words.
fn on(word: &str, marked: bool, own: &[&str]) -> H {
    let mut book = Book::default();
    book.ask_read();
    let here = WordHere { word: word.into(), marked };
    let t =
        T { book, server: list(own), says: WordSays::default(), here, lang: Some(Language::default()), menu: true, opened: 0, look: &Look::LIGHT };
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_ui_state(step, t);
    serve(&mut h);
    h
}

/// The server does and answers everything that is asked.
fn serve(h: &mut H) {
    let t = h.state_mut();
    while let Some(op) = t.book.next(&Nowhere) {
        let did = match op {
            Op::Change { change, .. } => apply(&mut t.server, &change, Some("2026-12-27")),
            _ => Did::default(),
        };
        let list = List { who: Some("ann".into()), words: t.server.clone(), did, made: false };
        t.book.answered(Ok(list), &Nowhere);
    }
    h.run_steps(3);
}

fn click(h: &mut H, label: &str) {
    // A row is named by its words and its (empty) shortcut, hence the space at the end.
    h.get_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).click();
    h.run_steps(3);
}

fn has(h: &H, label: &str) -> bool {
    h.query_by(|n| n.label().is_some_and(|l| l.trim_end() == label)).is_some()
}

/// The message on the screen.
fn says(h: &H, text: &str) -> bool {
    message_bar::current(&h.ctx).is_some_and(|m| m.text == text)
}

fn server(h: &H) -> Vec<&str> {
    h.state().server.values().map(|e| e.text.as_str()).collect()
}

const REMOVE: &str = "Remove \u{201c}Fenwick\u{201d} from dictionary";
const OPEN: &str = "My dictionary\u{2026}";

#[test]
fn s634_a_marked_word_can_be_added_and_undone() {
    let mut h = on("O’Brien", true, &["Kita"]);
    assert!(has(&h, "Add to dictionary") && has(&h, OPEN));
    click(&mut h, "Add to dictionary");
    assert!(says(&h, "\u{201c}O’Brien\u{201d} added") && has(&h, "Undo") && has(&h, "My dictionary"));
    serve(&mut h);
    assert_eq!(server(&h), ["Kita", "O’Brien"], "kept as the text writes it");
    click(&mut h, "Undo");
    serve(&mut h);
    assert_eq!(server(&h), ["Kita"]);
    assert!(!has(&h, "Undo"), "done once");
    assert_eq!(h.state().opened, 0);
}

#[test]
fn s634_the_message_opens_the_window_and_keeps_the_word() {
    let mut h = on("nv", true, &[]);
    click(&mut h, "Add to dictionary");
    click(&mut h, "My dictionary");
    serve(&mut h);
    assert_eq!((h.state().opened, server(&h)), (1, vec!["nv"]));
}

#[test]
fn s634_an_own_word_is_removed_by_the_name_it_is_kept_under() {
    for text in ["Fenwicks", "FENWICK’S", "fenwick"] {
        let mut h = on(text, false, &["Fenwick", "Kita"]);
        assert!(!has(&h, "Add to dictionary") && has(&h, OPEN), "{text}");
        click(&mut h, REMOVE);
        assert!(says(&h, "Removed \u{201c}Fenwick\u{201d}"), "{text}");
        serve(&mut h);
        assert_eq!(server(&h), ["Kita"], "{text}");
        click(&mut h, "Undo");
        serve(&mut h);
        assert_eq!(server(&h), ["Fenwick", "Kita"], "{text}: back as it was kept");
    }
}

#[test]
fn s634_a_word_of_the_language_has_only_the_window() {
    let mut h = on("house", false, &["Fenwick"]);
    assert!(h.query_by(|n| n.label().is_some_and(|l| l.starts_with("Remove"))).is_none() && !has(&h, "Add to dictionary"));
    click(&mut h, OPEN);
    assert_eq!((h.state().opened, server(&h)), (1, vec!["Fenwick"]));
}

#[test]
fn s634_text_in_a_language_without_a_dictionary_knows_only_the_word_itself() {
    for (text, there) in [("Fenwick", true), ("Fenwicks", false)] {
        let mut h = on(text, false, &["Fenwick"]);
        h.state_mut().lang = None;
        h.run_steps(2);
        assert_eq!(has(&h, REMOVE), there, "{text}");
    }
}

/// Another device takes the word away while the menu is open, or after the message came.
#[test]
fn s634_a_word_that_went_meanwhile() {
    let gone = |h: &mut H| {
        h.state_mut().server.clear();
        h.state_mut().book.ask_read();
        serve(h);
    };
    let mut h = on("Fenwick", false, &["Fenwick"]);
    gone(&mut h);
    assert!(!has(&h, REMOVE) && has(&h, OPEN), "nothing left to remove");
    let t = h.state_mut();
    let ctx = egui::Context::default();
    assert!(!t.says.act(&ctx, &mut t.book, &Nowhere, &WordAct::Remove("Fenwick".into())));
    assert_eq!(message_bar::current(&ctx).unwrap().text, "\u{201c}Fenwick\u{201d} is not in your dictionary any more");

    let mut h = on("nv", true, &["Kita"]);
    click(&mut h, "Add to dictionary");
    serve(&mut h);
    // Taken out and put in again by another device, with another date: that one is theirs.
    h.state_mut().server = [(key("nv"), Entry { text: "NV".into(), extra: Default::default() })].into();
    h.state_mut().book.ask_read();
    serve(&mut h);
    click(&mut h, "Undo");
    serve(&mut h);
    assert_eq!(server(&h), ["NV"], "Undo takes only what this person added");
}

/// The answer to the add is lost: the word is in use here, Undo still takes it out, whatever the server did.
#[test]
fn s634_undo_after_a_lost_answer() {
    for done in [true, false] {
        let mut h = on("nv", true, &["Kita"]);
        click(&mut h, "Add to dictionary");
        let t = h.state_mut();
        let Some(Op::Change { change, .. }) = t.book.next(&Nowhere) else { panic!("the word goes up") };
        if done {
            apply(&mut t.server, &change, Some("2026-12-27"));
        }
        t.book.answered(Err(WordsError { status: 0, message: "no connection".into(), who: None, damaged: false }), &Nowhere);
        h.run_steps(2);
        assert!(h.state().book.words().contains_key("nv"));
        click(&mut h, "Undo");
        assert!(!h.state().book.words().contains_key("nv"), "done={done}");
        h.state_mut().book.ask_read();
        serve(&mut h);
        assert_eq!(server(&h), ["Kita"], "done={done}");
    }
}

#[test]
fn s634_two_words_after_each_other_undo_takes_the_last() {
    let mut h = on("nv", true, &[]);
    click(&mut h, "Add to dictionary");
    h.state_mut().here.word = "qz".into();
    h.state_mut().menu = true;
    h.run_steps(2);
    click(&mut h, "Add to dictionary");
    click(&mut h, "Undo");
    serve(&mut h);
    assert_eq!(server(&h), ["nv"]);
}

/// A word that can't be kept is never called added: the book says why.
#[test]
fn s634_a_word_the_book_does_not_take() {
    let mut h = on("", true, &["Kita"]);
    click(&mut h, "Add to dictionary");
    assert!(message_bar::current(&h.ctx).is_none());
    assert!(h.state_mut().book.take_news().is_some());
    assert_eq!(server(&h), ["Kita"]);
}

/// Nobody could read the list: it isn't an empty one, and nothing is offered to take out of it.
#[test]
fn s634_a_list_that_cannot_be_read() {
    let mut h = on("Fenwick", false, &["Fenwick"]);
    h.state_mut().book = Book::default();
    h.run_steps(2);
    assert!(!has(&h, REMOVE) && has(&h, OPEN));
    // Signed out, or no account at all.
    h.state_mut().book = Book::no_account();
    h.state_mut().here = WordHere { word: "nv".into(), marked: true };
    h.run_steps(2);
    click(&mut h, "Add to dictionary");
    assert!(h.state().book.words().contains_key("nv"));
    click(&mut h, "Undo");
    assert!(h.state().book.words().is_empty());
}

#[test]
fn s634_a_long_word_is_cut_and_not_the_row() {
    let long = "Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch";
    for look in [&Look::LIGHT, &Look::DARK] {
        let mut h = on(long, false, &[long]);
        h.state_mut().look = look;
        h.run_steps(2);
        let row = h.get_by(|n| {
            n.label().is_some_and(|l| l.starts_with("Remove \u{201c}Llan") && l.trim_end().ends_with("\u{2026}\u{201d} from dictionary"))
        });
        assert!(row.rect().width() <= WORD_MENU_WIDTH + 1.0, "{:?}", row.rect());
        row.click();
        h.run_steps(3);
        serve(&mut h);
        assert!(server(&h).is_empty(), "the whole word goes, not the cut one");
    }
}

/// As much of the word as there is room for, and never a second line.
#[test]
fn s634_the_remove_row_is_one_line() {
    for word in
        ["Llanfairpwllgwyngyllgogerych", "Qqkrgszakrgszakrgszakrgs", "MMMMMMMMMMMMMMMM", "iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiii", "Featherstone"]
    {
        for from in 0..4 {
            let word = &word[from..];
            let h = on(word, false, &[word]);
            let row = h.get_by(|n| n.label().is_some_and(|l| l.starts_with("Remove ")));
            assert!(row.rect().height() <= super::super::MENU_ROW_HEIGHT + 0.5, "{word}: {:?}", row.rect());
        }
    }
    let h = on("Qqpvvhoy", false, &["Qqpvvhoy"]);
    assert!(has(&h, "Remove \u{201c}Qqpvvhoy\u{201d} from dictionary"), "eight letters fit");
}

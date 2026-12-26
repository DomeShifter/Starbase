//! The person's own words in Sheets and Kanban: the shared book (its rules are tested in
//! starbase-spell) with this app's checker and message bar.
#![allow(clippy::unwrap_used, reason = "tests")]
use super::*;

#[test]
fn s634_a_word_is_offered_as_it_was_typed_and_undo_puts_it_back() {
    with(|s| {
        s.prefs = SpellPrefs { on: true, lang: Language::EnGb, grammar: true };
        s.install(Speller::embedded(Language::EnGb));
    });
    add_word("Qzfenwick");
    assert_eq!(with(|s| s.book.texts()), ["Qzfenwick"]);
    assert!(known("qzfenwick") && suggestions("qzfenwik").contains(&"Qzfenwick".to_string()), "{:?}", suggestions("qzfenwik"));
    let id = remove_word("qzfenwick").unwrap();
    assert!(!known("qzfenwick"), "marked again at once");
    undo(id);
    assert_eq!((with(|s| s.book.texts()), known("qzfenwick")), (vec!["Qzfenwick".to_string()], true));
    import_text("Zotero, qzfenwick\nO’Brien");
    assert_eq!(with(|s| s.book.texts()), ["O’Brien", "Qzfenwick", "Zotero"]);
}

#[test]
fn s632_the_message_bar_says_it_once() {
    let ctx = egui::Context::default();
    let said = || starbase_design::ui::message_bar::current(&ctx).map(|m| m.text);
    tell(&ctx);
    assert_eq!(said(), None);
    add_word(&"x".repeat(65));
    tell(&ctx);
    assert!(said().is_some_and(|m| m.contains("too long")));
    assert!(with(|s| s.book.take_news()).is_none());
}

/// Another tab may have changed the words: they are read again each time the page gets the focus back.
#[test]
fn s634_the_words_are_read_again_when_the_page_gets_the_focus_back() {
    use starbase_spell::word_sync::{List, Nowhere, Op};
    let ctx = egui::Context::default();
    let frame = |focused| {
        ctx.run_ui(egui::RawInput { focused, ..Default::default() }, |ui| tell(ui.ctx())).textures_delta.clear();
        let op = with(|s| s.book.next(&Nowhere));
        if op.is_some() {
            let list = List { who: Some("ann".into()), words: Default::default(), did: Default::default(), made: false };
            with(|s| s.book.answered(Ok(list), &Nowhere));
        }
        op == Some(Op::Read)
    };
    with(|s| {
        s.book = Book::default();
        s.book.opened_by("ann", Some("1"), &Nowhere);
        s.book.ask_read();
    });
    assert!(frame(true), "the first time");
    for round in 0..2 {
        assert!(!frame(true) && !frame(false) && !frame(false), "{round}: nothing to look at");
        assert!(frame(true), "{round}: back again");
    }
}

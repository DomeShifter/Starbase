//! Card 628: File > Download > Word (and PDF), without names, driven as a person does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};

use super::*;
use crate::shell_tests::{Win, catch_downloads, click_target, keys, menu, run, steps, window};
use crate::without_names::pdf_tests::{all_of, names_in};
use crate::without_names::tests::{everything, opened, unreadable};

type H = Harness<'static, Win>;

fn with(doc: Document) -> H {
    let mut h = window(1200.0);
    h.state_mut().app.session.set_document(doc);
    steps(&mut h, 4);
    h
}

fn open(h: &mut H) {
    open_for(h, Format::Word);
}

fn open_for(h: &mut H, format: Format) {
    menu(h, &["File", "Download", format.title()]);
    steps(h, 3);
    assert!(is_open(h));
    assert_eq!(h.state().shell.without_names.state()["pdf"], format == Format::Pdf);
}

fn is_open(h: &H) -> bool {
    h.state().shell.without_names.is_open()
}

fn on_screen(h: &H, words: &str) -> bool {
    h.query_all(By::new().label(words)).next().is_some()
}

fn place(h: &H, name: &str) -> Pos2 {
    let at = crate::shell::targets(&h.ctx)[name].clone();
    pos2(at[0].as_f64().expect(name) as f32, at[1].as_f64().unwrap() as f32)
}

fn click(at: Pos2) -> [Event; 3] {
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    [Event::PointerMoved(at), button(true), button(false)]
}

fn enter() -> Event {
    Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
}

fn body(h: &H) -> String {
    h.state().app.session.doc.plain_text(StoryRef::Body)
}

#[test]
fn download_gives_one_file_without_names_and_leaves_the_document_alone() {
    let mut h = with(opened());
    h.state_mut().app.session.author = "ZqMe".into();
    let got = catch_downloads(&mut h);
    let mark = |h: &H| {
        let s = &h.state().app.session;
        (s.rev(), s.undo_mark(), s.dirty, s.doc.core.clone(), s.author.clone(), s.doc.settings.clone())
    };
    let before = mark(&h);
    open(&mut h);
    assert!(got.borrow().is_empty(), "nothing before Download is pressed");
    let title = h.state().app.title_stem();
    assert!(on_screen(&h, &format!("File name: {title} without names.docx")));
    click_target(&mut h, "nameless:download");
    steps(&mut h, 3);
    assert!(!is_open(&h));
    assert!(mark(&h) == before, "the document is as it was");
    let files = got.borrow();
    let [(name, bytes)] = files.as_slice() else { panic!("{} files", files.len()) };
    assert_eq!(*name, format!("{title} without names.docx"));
    let all = everything(bytes);
    assert!(all.iter().all(|(_, t)| !t.contains("zq")));
    assert!(all.iter().any(|(_, t)| t.contains("kxbody")));
}

/// The same for the PDF. The document has a comment and suggestions; Print shows them or not.
#[test]
fn the_pdf_has_no_names_and_the_document_stays_as_it_is() {
    for markup in [false, true] {
        let mut h = with(opened());
        h.state_mut().app.session.prefs.print_markup = markup;
        let got = catch_downloads(&mut h);
        let mark = |h: &H| {
            let s = &h.state().app.session;
            (s.rev(), s.undo_mark(), s.dirty, s.doc.core.clone(), s.doc.settings.clone(), s.doc.comments.len(), s.doc.revisions.clone())
        };
        let before = mark(&h);
        open_for(&mut h, Format::Pdf);
        let title = h.state().app.title_stem();
        assert!(on_screen(&h, &format!("File name: {title} without names.pdf")) && on_screen(&h, FIELDS));
        assert!(on_screen(&h, BOXES), "the field of a property of the file's own keeps its text (KxProject)");
        assert!(!on_screen(&h, FILES) && !on_screen(&h, UNSEEN) && on_screen(&h, UNSEEN_PDF), "a PDF holds less");
        assert_eq!((on_screen(&h, SEEN), on_screen(&h, SEEN_PDF)), (markup, !markup));
        let says = |words: &str| h.query_all(By::new().label_contains(words)).next().is_some();
        assert_eq!((says("they say \"Author\""), says("as in the ordinary PDF. The text is as if")), (markup, !markup));
        click_target(&mut h, "nameless:download");
        steps(&mut h, 3);
        assert!(!is_open(&h) && mark(&h) == before, "the document is as it was");
        // The ordinary one, for comparison: its author is found by the same search.
        run(&mut h, "file.exportPdf", json!({}));
        let files = got.borrow();
        let [(name, bytes), (other, ordinary)] = files.as_slice() else { panic!("{} files", files.len()) };
        assert_eq!((name, other), (&format!("{title} without names.pdf"), &format!("{title}.pdf")));
        assert_eq!(names_in(&all_of(bytes)), Vec::<String>::new());
        assert!(!names_in(&all_of(ordinary)).is_empty());
        let text = |pdf: &[u8]| all_of(pdf)[0].1.clone();
        assert!(text(bytes).contains("KxBody") && text(bytes).contains("KxProject"));
        assert_eq!(text(bytes).contains("KxCommentWords"), markup);
        let mut rest = text(ordinary).replace("ZqCreator & Son", "").replace("ZqComment", "Author").replace("ZqReply", "Author");
        for shown in ["Author", "Saver", "Company", "Manager", "User", "Head"] {
            rest = rest.replace(&format!("ZqShown{shown}"), "");
        }
        assert_eq!(text(bytes), rest);
    }
}

#[test]
fn the_pdf_of_a_document_with_nobody_in_it() {
    let mut h = with(Document::from_text("Tea."));
    let got = catch_downloads(&mut h);
    open_for(&mut h, Format::Pdf);
    assert!(h.query_all(By::new().label_contains("ordinary PDF")).next().is_none());
    assert!(!on_screen(&h, FIELDS) && on_screen(&h, BOXES));
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(!is_open(&h) && got.borrow().len() == 1 && got.borrow()[0].1.starts_with(b"%PDF"));
    let said = |comments, suggestions, others| Counted { comments, suggestions, others, ..Default::default() }.not_shown();
    assert_eq!(said(0, 0, false), None);
    assert_eq!(said(2, 0, false).unwrap(), "2 comments, as in the ordinary PDF");
    assert_eq!(said(1, 0, true).unwrap(), "1 comment and suggestions, as in the ordinary PDF. The text is as if the suggestions were accepted");
}

#[test]
fn enter_downloads_and_the_other_ways_out_do_not() {
    let mut h = with(Document::from_text("Tea and pots."));
    let got = catch_downloads(&mut h);
    open(&mut h);
    click_target(&mut h, "nameless:cancel");
    steps(&mut h, 2);
    assert!(!is_open(&h), "Cancel");
    open(&mut h);
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!is_open(&h), "Escape");
    open(&mut h);
    h.input_mut().events.extend(click(pos2(20.0, 850.0)));
    steps(&mut h, 3);
    assert!(!is_open(&h), "a click outside");
    assert!(got.borrow().is_empty());
    open(&mut h);
    keys(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 2);
    assert!(!is_open(&h));
    assert_eq!((got.borrow().len(), body(&h).trim_end()), (1, "Tea and pots."));
}

/// Two inputs in one frame, and another right after: one file. (An Enter after the click that closed the window is
/// the page's, as with the other windows.)
#[test]
fn two_presses_give_one_file() {
    for (click_first, format) in [(false, Format::Word), (true, Format::Word), (false, Format::Pdf), (true, Format::Pdf)] {
        let mut h = with(Document::from_text("Tea and pots."));
        let got = catch_downloads(&mut h);
        open_for(&mut h, format);
        let at = place(&h, "nameless:download");
        let mut both = click(at).to_vec();
        both.insert(if click_first { 3 } else { 0 }, enter());
        both.extend(click(at));
        h.input_mut().events.extend(both);
        steps(&mut h, 1);
        h.input_mut().events.extend(click(at));
        steps(&mut h, 4);
        assert!(!is_open(&h));
        assert_eq!((got.borrow().len(), body(&h).trim()), (1, "Tea and pots."));
    }
}

#[test]
fn it_says_whose_names_are_replaced_and_follows_the_document() {
    let mut h = with(Document::from_text("Tea is on the long table."));
    open(&mut h);
    let none = |h: &H| h.query_all(By::new().label_contains("Names on")).next().is_none();
    assert!(none(&h), "nobody is named");
    let select = |h: &mut H, a: u32, b: u32| run(h, "select.range", json!({"anchor": {"block": 0, "off": a}, "focus": {"block": 0, "off": b}}));
    select(&mut h, 0, 3);
    run(&mut h, "review.newComment", json!({"text": "Which tea?"}));
    steps(&mut h, 2);
    assert!(on_screen(&h, "Names on 1 comment: they say \"Author\""), "{:?}", h.state().shell.without_names.state());
    h.state_mut().app.session.doc.settings.track_changes = true;
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 12}, "focus": {"block": 0, "off": 12}}));
    run(&mut h, "text.insert", json!({"text": "very "}));
    steps(&mut h, 2);
    assert!(on_screen(&h, "Names on 1 comment and 1 suggestion: they say \"Author\""), "{:?}", h.state().shell.without_names.state());
    let said = |comments, suggestions, others| Counted { comments, suggestions, others, ..Default::default() }.words();
    assert_eq!(said(0, 0, false), None);
    assert_eq!(said(0, 3, false).unwrap(), "Names on 3 suggestions: they say \"Author\"");
    assert_eq!(said(2, 0, true).unwrap(), "Names on 2 comments and suggestions: they say \"Author\"");
}

#[test]
fn files_inside_the_document_are_mentioned() {
    for (doc, there) in [(opened(), true), (Document::from_text("Tea"), false)] {
        let mut h = with(doc);
        open(&mut h);
        assert_eq!(on_screen(&h, FILES), there);
    }
}

/// The copy is of the page at the moment of the click, unsaved changes too.
#[test]
fn what_changes_while_it_is_open_is_in_the_copy() {
    let mut h = with(Document::from_text("Tea."));
    let got = catch_downloads(&mut h);
    open(&mut h);
    run(&mut h, "text.insert", json!({"text": "Later words. "}));
    h.state_mut().app.session.doc.core.creator = "ZqLate".into();
    click_target(&mut h, "nameless:download");
    steps(&mut h, 2);
    let all = everything(&got.borrow()[0].1);
    assert!(all.iter().any(|(_, t)| t.contains("later words")) && all.iter().all(|(_, t)| !t.contains("zqlate")));
    assert!(h.state().app.session.dirty, "still unsaved here");
}

#[test]
fn another_document_closes_it_without_a_file() {
    let mut h = with(Document::from_text("Tea."));
    let got = catch_downloads(&mut h);
    open(&mut h);
    let at = place(&h, "nameless:download");
    h.state_mut().app.session.set_document(Document::from_text("Another."));
    h.input_mut().events.extend(click(at).into_iter().chain([enter()]));
    steps(&mut h, 4);
    assert!(!is_open(&h) && got.borrow().is_empty());
    assert_eq!(body(&h).trim_end(), "Another.");
}

#[test]
fn when_it_cannot_be_made_there_is_no_file_and_it_says_so() {
    for format in [Format::Word, Format::Pdf] {
        let mut h = with(unreadable());
        let got = catch_downloads(&mut h);
        open_for(&mut h, format);
        click_target(&mut h, "nameless:download");
        steps(&mut h, 2);
        assert!(is_open(&h) && got.borrow().is_empty());
        assert!(on_screen(&h, crate::without_names::NOT_MADE));
        keys(&mut h, Modifiers::NONE, Key::Escape);
        assert!(!is_open(&h));
    }
}

/// The browser refuses: it says why, and doesn't try again by itself.
#[test]
fn a_refused_download_is_said_once() {
    let mut h = with(Document::from_text("Tea."));
    let tries = std::rc::Rc::new(std::cell::Cell::new(0));
    let t = tries.clone();
    h.state_mut().app.services.download = Some(Box::new(move |_: &str, _: &[u8]| {
        t.set(t.get() + 1);
        Err("The browser refused it".into())
    }));
    open(&mut h);
    click_target(&mut h, "nameless:download");
    steps(&mut h, 5);
    assert!(on_screen(&h, "The browser refused it"));
    assert_eq!(tries.get(), 1);
}

#[test]
fn everything_is_in_view_in_a_small_window() {
    for (dark, format) in [(false, Format::Word), (true, Format::Word), (true, Format::Pdf)] {
        for zoom in [1.0, 1.5] {
            let mut h = with(opened());
            crate::theme::set_browser_dark(&mut h.state_mut().app, dark);
            h.set_size(egui::vec2(1200.0, 700.0));
            h.ctx.set_zoom_factor(zoom);
            steps(&mut h, 6);
            let w = h.state_mut();
            w.shell.without_names.open(&w.app, format);
            steps(&mut h, 4);
            let room = h.ctx.content_rect();
            for b in ["nameless:cancel", "nameless:download"] {
                assert!(room.contains(place(&h, b)), "{b} at {:?} in {room:?}", place(&h, b));
            }
        }
    }
}

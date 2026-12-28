//! Card 648: the print screen in Slides: what is chosen, seen and handed over.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]
use std::cell::RefCell;
use std::rc::Rc;

use egui::Event;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::*;
use crate::help_menu_tests::{Deck, press, ready, slides, steps};
use crate::shell_tests::harness_on_server;

type Got = Rc<RefCell<Vec<(String, Vec<u8>)>>>;

/// Nine slides, the third hidden, notes on the first, and a place where the PDFs arrive.
fn deck() -> (Deck, Got) {
    let mut h = ready();
    let got = Got::default();
    let keep = got.clone();
    let app = &mut h.state_mut().0.app;
    app.services.download = Some(Box::new(move |name: &str, b: &[u8]| keep.borrow_mut().push((name.into(), b.to_vec()))));
    for _ in 2..9 {
        app.run("slide.new", json!({})).unwrap();
    }
    app.run("slide.go", json!({"index": 0})).unwrap();
    app.run("slide.notes", json!({"text": "Say hello"})).unwrap();
    app.run("slide.go", json!({"index": 2})).unwrap();
    app.run("slide.hide", json!({})).unwrap();
    let doc = &app.session.active().unwrap().doc;
    assert!(doc.slides.len() == 9 && doc.slides[2].hidden && doc.slides[0].notes_text() == "Say hello", "control");
    steps(&mut h, 3);
    (h, got)
}

fn says(h: &Deck, words: &str) -> bool {
    h.query_by_label(words).is_some()
}

fn open(h: &Deck) -> bool {
    h.state().0.shell.print.is_open()
}

/// A real click in the middle of what was drawn as `target`.
fn click(h: &mut Deck, target: &str) {
    let at = crate::shell::targets(&h.ctx)[target].clone();
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        steps(h, 1);
    }
    steps(h, 6);
}

/// The button of the screen, not the toolbar's under it.
fn push(h: &mut Deck, name: &str) {
    click(h, &format!("print:{name}"));
}

fn pick(h: &mut Deck, field: &str, choice: &str) {
    h.query_all_by_label_contains(&format!("{field}: ")).next().unwrap().click();
    steps(h, 3);
    h.query_all_by_label(choice).last().unwrap().click();
    steps(h, 3);
}

fn type_text(h: &mut Deck, t: &str) {
    h.input_mut().events.push(Event::Text(t.into()));
    steps(h, 3);
}

fn choices(h: &Deck) -> Choices {
    h.state().0.shell.print.choices.clone().unwrap()
}

fn pages_in(pdf: &[u8]) -> usize {
    let text: Vec<u8> = pdf.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
    text.windows(11).filter(|w| w.starts_with(b"/Type/Page") && w[10] != b's').count()
}

/// The three ways in; the engine's own print page is not one of them any more.
#[test]
fn menu_toolbar_and_ctrl_p_open_the_same_screen() {
    let ways: [(&str, fn(&mut Deck)); 4] = [
        ("Ctrl+P", |h| press(h, "Ctrl+P")),
        ("the command", |h| {
            let (s, d) = h.state_mut();
            s.shell.run(&mut s.app, Some(&*d), "slides.print", json!({}));
            steps(h, 3);
        }),
        ("the engine's page", |h| {
            h.state_mut().0.app.run("app.backstage", json!({"page": "print"})).unwrap();
            steps(h, 4);
        }),
        ("Ctrl+P while a text box has the keys", |h| {
            h.get_by_label_contains("Slide 1").focus();
            press(h, "Ctrl+P");
        }),
    ];
    for (name, way) in ways {
        let (mut h, _) = deck();
        way(&mut h);
        assert!(open(&h) && !h.state().0.app.backstage_open(), "{name}");
        assert!(says(&h, "8 pages will print"), "{name}: the hidden slide stays out");
        press(&mut h, "Ctrl+P");
        assert!(open(&h) && !h.state().0.app.backstage_open(), "{name}: once more does nothing");
        press(&mut h, "Escape");
        assert!(!open(&h), "{name}");
    }
}

#[test]
fn ctrl_p_opens_nothing_over_a_window_or_a_show() {
    let (mut h, _) = deck();
    starbase_design::about::open(&h.ctx);
    steps(&mut h, 3);
    press(&mut h, "Ctrl+P");
    assert!(!open(&h));
    press(&mut h, "Escape");
    steps(&mut h, 4);
    assert!(!open(&h), "nor when it has gone");
    h.state_mut().0.app.run("show.fromStart", json!({})).unwrap();
    steps(&mut h, 2);
    press(&mut h, "Ctrl+P");
    h.state_mut().0.app.show = None;
    steps(&mut h, 4);
    assert!(!open(&h));
    press(&mut h, "Ctrl+P");
    assert!(open(&h), "control");
}

/// Every layout: the number on the screen, the pages of the PDF and its name.
#[test]
fn the_pdf_has_the_pages_the_screen_says() {
    let (mut h, got) = deck();
    press(&mut h, "Ctrl+P");
    let look = |h: &mut Deck, want: usize| {
        let words = if want == 1 { "1 page will print".to_string() } else { format!("{want} pages will print") };
        assert!(says(h, &words), "{words}");
        for button in ["print", "save"] {
            got.borrow_mut().clear();
            push(h, button);
            let got = got.borrow();
            assert_eq!(got.len(), 1, "{button}, once");
            assert_eq!(got[0].0, "Quarterly plan.pdf");
            assert_eq!(pages_in(&got[0].1), want, "{button}");
        }
        assert!(open(h), "the screen stays for another");
    };
    look(&mut h, 8);
    pick(&mut h, "What to print", "Handouts");
    look(&mut h, 2);
    pick(&mut h, "Slides on one page", "3, with lines for notes");
    look(&mut h, 3);
    pick(&mut h, "What to print", "Notes pages");
    look(&mut h, 8);
    pick(&mut h, "Slides", "This slide");
    look(&mut h, 1);
}

#[test]
fn hidden_slides_print_only_when_asked_for() {
    let (mut h, _) = deck();
    press(&mut h, "Ctrl+P");
    h.get_by_label("Hidden slides (1)").click();
    steps(&mut h, 3);
    assert!(says(&h, "9 pages will print"));
    h.get_by_label("Hidden slides (1)").click();
    steps(&mut h, 3);
    pick(&mut h, "Slides", "Some");
    type_text(&mut h, "2-4, 7");
    assert!(says(&h, "3 pages will print") && says(&h, "Slide 3 is hidden and left out"));
    pick(&mut h, "Slides", "This slide");
    assert!(says(&h, "1 page will print"), "the slide in view, also when it is hidden");
    let print = &h.state().0.shell.print;
    let laid = print.open.as_ref().unwrap().laid.as_ref().unwrap();
    assert_eq!(laid.options.slides, Some(vec![2]));
}

#[test]
fn which_slides_a_range_means() {
    let (h, _) = deck();
    let mut doc = Presentation::clone(&h.state().0.app.session.active().unwrap().doc);
    let some = |typed: &str, hidden: bool| Choices { which: Which::Some, typed: typed.into(), hidden, ..Choices::new(false) };
    assert_eq!(some("2-4, 7", true).slides(&doc, 0), Ok((vec![1, 2, 3, 6], vec![])));
    assert_eq!(some("2-4, 7", false).slides(&doc, 0), Ok((vec![1, 3, 6], vec![2])));
    assert_eq!(some("3", false).slides(&doc, 0), Err("Slide 3 is hidden and left out".into()));
    assert_eq!(some("12", false).slides(&doc, 0), Err("There are only 9 slides".into()));
    assert!(some("", false).slides(&doc, 0).is_err());
    let all = Choices::new(false);
    for s in &mut doc.slides {
        Arc::make_mut(s).hidden = true;
    }
    assert_eq!(all.slides(&doc, 0), Err(ALL_HIDDEN.into()));
    doc.slides.clear();
    for which in [Which::All, Which::This, Which::Some] {
        assert_eq!(Choices { which, ..all.clone() }.slides(&doc, 0), Err(EMPTY.into()));
    }
    assert_eq!(left_out(&[2, 4, 6]), "Slides 3, 5 and 7 are hidden and left out");
}

/// The screen for a presentation without slides: it says so, and there is nothing to press.
#[test]
fn an_empty_presentation_says_so() {
    let (mut h, got) = deck();
    let app = &mut h.state_mut().0.app;
    let ids: Vec<_> = app.session.active().unwrap().doc.slides.iter().map(|s| s.id.0).collect();
    app.run("slide.delete", json!({"ids": ids})).unwrap();
    assert!(h.state().0.app.session.active().unwrap().doc.slides.is_empty(), "control");
    press(&mut h, "Ctrl+P");
    assert!(open(&h) && says(&h, EMPTY));
    press(&mut h, "Enter");
    push(&mut h, "print");
    assert!(got.borrow().is_empty());
    press(&mut h, "Escape");
    assert!(!open(&h));
}

/// Looking, choosing and printing leave the presentation as it is: nothing to save, nothing to undo.
#[test]
fn printing_and_going_back_change_nothing() {
    for print in [false, true] {
        let (mut h, _) = deck();
        let mark = |h: &Deck| {
            let d = h.state().0.app.session.active().unwrap();
            (slides(h), d.revision, d.uid)
        };
        let bytes = |h: &Deck| deckcraft_engine::cmd::file::save_bytes(&h.state().0.app.session.active().unwrap().doc, "pptx").unwrap();
        let (before, file) = (mark(&h), bytes(&h));
        press(&mut h, "Ctrl+P");
        pick(&mut h, "What to print", "Handouts");
        pick(&mut h, "Paper", "Letter");
        h.get_by_label("Line around each slide").click();
        steps(&mut h, 2);
        for keys in ["Delete", "Ctrl+M", "Ctrl+D", "Ctrl+X", "Ctrl+V", "Page Down"] {
            press(&mut h, keys);
        }
        type_text(&mut h, "z");
        if print {
            press(&mut h, "Enter");
            steps(&mut h, 4);
        }
        press(&mut h, "Escape");
        steps(&mut h, 3);
        assert!(!open(&h));
        assert!(mark(&h) == before && bytes(&h) == file);
        press(&mut h, "Ctrl+M");
        assert!(mark(&h) != before, "control: the slides have the keys again");
    }
}

#[test]
fn choices_stay_until_another_presentation_is_open() {
    let (mut h, _) = deck();
    press(&mut h, "Ctrl+P");
    assert_eq!(choices(&h), Choices::new(starbase_design::paper_region::letter_here()));
    pick(&mut h, "What to print", "Notes pages");
    pick(&mut h, "Direction", "Landscape");
    pick(&mut h, "Paper", "A3");
    let mine = choices(&h);
    assert_eq!((mine.what, mine.landscape, mine.paper), (What::Notes, true, "a3"));
    press(&mut h, "Escape");
    press(&mut h, "Ctrl+P");
    assert_eq!(choices(&h), mine);
    press(&mut h, "Escape");
    *h.state().1.file.borrow_mut() = "f2".into();
    press(&mut h, "Ctrl+P");
    assert_eq!(choices(&h).what, What::Slides, "another file starts afresh");
}

/// Somebody else changes a slide: what is seen is what prints, until Refresh.
#[test]
fn a_change_underneath_waits_for_refresh() {
    let (mut h, got) = deck();
    press(&mut h, "Ctrl+P");
    assert!(h.query_by_label("Refresh").is_none());
    h.state_mut().0.app.run("slide.new", json!({})).unwrap();
    steps(&mut h, 3);
    assert!(says(&h, "The presentation has changed.") && says(&h, "8 pages will print"));
    push(&mut h, "save");
    assert_eq!(pages_in(&got.borrow()[0].1), 8);
    h.get_by_label("Refresh").click();
    steps(&mut h, 4);
    assert!(says(&h, "9 pages will print") && h.query_by_label("Refresh").is_none());
    push(&mut h, "save");
    assert_eq!(pages_in(&got.borrow()[1].1), 9);
}

/// One picture for a page and a size, a new one for each choice that changes the page, and when fonts come.
#[test]
fn the_preview_is_drawn_when_it_changes_and_not_every_frame() {
    let (mut h, _) = deck();
    press(&mut h, "Ctrl+P");
    let drawn = |h: &Deck| h.state().0.shell.print.open.as_ref().unwrap().drawn;
    steps(&mut h, 5);
    let first = drawn(&h);
    steps(&mut h, 20);
    assert_eq!(drawn(&h), first);
    h.get_by_label("Next page").click();
    steps(&mut h, 4);
    assert_eq!(drawn(&h), first + 1);
    h.state_mut().0.shell.print.fonts_came();
    steps(&mut h, 4);
    assert_eq!(drawn(&h), first + 2);
}

/// A failure is said in words, and the screen is still there to try again.
#[test]
fn a_pdf_that_cannot_be_handed_over_is_said() {
    let (mut h, _) = deck();
    h.state_mut().0.app.services.download = None;
    press(&mut h, "Ctrl+P");
    push(&mut h, "save");
    assert_eq!(message_bar::current(&h.ctx).map(|m| m.text), Some(NOT_SAVED.to_string()));
    assert!(open(&h));
}

/// Reading rights are enough to print, and the header and footer sit under More.
#[test]
fn a_viewer_prints_too() {
    let mut h = harness_on_server(true);
    steps(&mut h, 3);
    // The toolbar under it may have one of that name.
    let more = |h: &Deck| h.query_all_by_label("More").count();
    let under = more(&h);
    press(&mut h, "Ctrl+P");
    assert!(open(&h) && says(&h, "1 page will print"));
    assert_eq!(more(&h), under, "a slide fills the page: no header");
    pick(&mut h, "What to print", "Handouts");
    assert!(h.query_by_label("Header and footer").is_none());
    assert_eq!(more(&h), under + 1);
    h.query_all_by_label("More").last().unwrap().click();
    steps(&mut h, 3);
    h.get_by_label("Header and footer").click();
    steps(&mut h, 3);
    assert!(!choices(&h).header_footer);
}

/// The keys of `all`, each pressed and let go, in one frame; then some frames more.
fn at_once(h: &mut Deck, before: &str, all: &[&str]) {
    if !before.is_empty() {
        h.input_mut().events.push(Event::Text(before.into()));
    }
    for keys in all {
        h.input_mut().events.extend(starbase_design::menus::press(keys).unwrap());
    }
    steps(h, 6);
}

/// The words on the pages that print.
fn words(h: &Deck) -> String {
    let laid = h.state().0.shell.print.open.as_ref().unwrap().laid.as_ref().unwrap();
    laid.pages.as_ref().unwrap().iter().flat_map(|p| &p.texts).map(|t| t.body.text() + "\n").collect()
}

/// A note in which the person is still typing is printed as it stands, whichever way the screen is opened, and
/// is not taken for somebody else's change.
#[test]
fn a_note_being_typed_is_in_the_print() {
    let ways: [(&str, fn(&mut Deck)); 3] = [
        ("Ctrl+P in the frame of the last letters", |h| at_once(h, " and wave", &["Ctrl+P"])),
        ("the toolbar", |h| {
            type_text(h, " and wave");
            click(h, "tool:Print (Ctrl+P)");
        }),
        ("the command", |h| {
            type_text(h, " and wave");
            let (s, d) = h.state_mut();
            s.shell.run(&mut s.app, Some(&*d), "slides.print", json!({}));
            steps(h, 6);
        }),
    ];
    for page_view in [false, true] {
        for (name, way) in ways {
            let (mut h, _) = deck();
            h.set_size(egui::vec2(1400.0, 900.0));
            let app = &mut h.state_mut().0.app;
            app.run("slide.go", json!({"index": 0})).unwrap();
            if page_view {
                app.run("view.notesPage", json!({})).unwrap();
            }
            steps(&mut h, 3);
            let field = if page_view { egui::Id::unique(("notespage-edit", 0usize)) } else { egui::Id::unique("notes_edit") };
            h.ctx.memory_mut(|m| m.request_focus(field));
            steps(&mut h, 2);
            press(&mut h, "Ctrl+End");
            way(&mut h);
            assert!(open(&h), "{name}, page view {page_view}");
            assert!(h.query_by_label("Refresh").is_none(), "{name}, page view {page_view}: the person's own words");
            pick(&mut h, "What to print", "Notes pages");
            let seen = words(&h);
            assert!(seen.contains("Say hello") && seen.contains(" and wave"), "{name}, page view {page_view}: {seen}");
        }
    }
}

#[test]
fn a_text_box_being_typed_in_is_in_the_print() {
    let mut h = ready();
    h.state_mut().0.app.run("text.edit", json!({})).unwrap();
    steps(&mut h, 2);
    at_once(&mut h, "garden", &["Ctrl+P"]);
    assert!(open(&h) && h.query_by_label("Refresh").is_none());
    let held = format!("{:?}", h.state().0.shell.print.open.as_ref().unwrap().doc.slides);
    assert!(held.contains("garden"));
}

/// A comment that is being written stays, whatever asks for the print screen.
#[test]
fn a_comment_being_written_is_kept() {
    let (mut h, _) = deck();
    h.state_mut().0.app.run("app.dialog", json!({"id": "comment"})).unwrap();
    steps(&mut h, 4);
    type_text(&mut h, "Nice slide");
    at_once(&mut h, "", &["Ctrl+P"]);
    let comment = h.state().0.shell.comment.state(&h.state().0.app);
    assert!(!open(&h) && comment["open"] == true && comment["text"] == "Nice slide", "{comment}");
    let said = message_bar::current(&h.ctx).map(|m| m.text);
    assert_eq!(said.as_deref(), Some("Not printed: you are still writing a comment. Finish or cancel it, then try again."));
}

#[derive(Debug)]
struct Dropped;

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        std::path::Path::new("p.png")
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("not read here".into())
    }
}

/// The browser takes dropped files itself (web.rs) and asks here first.
#[test]
fn a_file_dropped_on_the_screen_does_not_reach_the_slides() {
    let (mut h, _) = deck();
    let left = |h: &Deck| {
        let mut files: Vec<egui::DroppedFileHandle> = vec![std::sync::Arc::new(Dropped)];
        h.state().0.shell.drops(&h.ctx, &mut files);
        files.len()
    };
    assert_eq!(left(&h), 1, "control: on the slides it does");
    assert!(message_bar::current(&h.ctx).is_none());
    press(&mut h, "Ctrl+P");
    steps(&mut h, 4);
    assert_eq!((open(&h), left(&h)), (true, 0));
    assert_eq!(message_bar::current(&h.ctx).unwrap().text, NOT_ADDED);
    press(&mut h, "Escape");
    steps(&mut h, 3);
    assert_eq!((open(&h), left(&h)), (false, 1), "and again afterwards");
}

/// Everything typed after Ctrl+P is the screen's, also when it all comes in one slow frame.
#[test]
fn keys_after_ctrl_p_in_one_frame_never_reach_the_slides() {
    for editing in [false, true] {
        let mut h = ready();
        if editing {
            h.state_mut().0.app.run("text.edit", json!({})).unwrap();
            steps(&mut h, 2);
        }
        let before = slides(&h);
        at_once(&mut h, "", &["Ctrl+P", "Delete", "Ctrl+M", "Ctrl+V", "Ctrl+X"]);
        assert!(open(&h), "editing {editing}");
        press(&mut h, "Escape");
        steps(&mut h, 3);
        assert!(!open(&h) && slides(&h) == before, "editing {editing}");
        at_once(&mut h, "", &["Ctrl+P", "Escape"]);
        assert!(!open(&h) && slides(&h) == before, "editing {editing}: Escape is the screen's too");
        if !editing {
            press(&mut h, "Delete");
            assert!(slides(&h) != before, "control");
        }
    }
}

/// Nothing starts, opens or hides behind the screen, from the moment it is asked for.
#[test]
fn nothing_happens_behind_the_screen() {
    use starbase_design::own_doc::Door;
    let compact = |h: &Deck| h.state().0.shell.state(&h.state().0.app, None)["compact"].clone();
    let over = |h: &Deck| h.state().0.shell.window_over(&h.state().0.app, &h.ctx);
    let new = |h: &mut Deck| {
        let ctx = h.ctx.clone();
        let (s, d) = h.state_mut();
        s.shell.door_key(&mut s.app, &*d, Door::New, &ctx);
    };
    let (mut h, _) = deck();
    let menus = compact(&h);
    assert!(!over(&h), "control");
    h.input_mut().events.extend(starbase_design::menus::press("Ctrl+P").unwrap());
    for frame in 0..4 {
        steps(&mut h, 1);
        assert!(over(&h), "frame {frame}");
    }
    for keys in ["F5", "Shift+F5", "Ctrl+Enter", "Ctrl+Shift+Enter", "Ctrl+Shift+F"] {
        press(&mut h, keys);
        assert!(open(&h) && h.state().0.app.show.is_none() && compact(&h) == menus, "{keys}");
    }
    click(&mut h, "Slideshow");
    assert!(open(&h) && h.state().0.app.show.is_none(), "the hidden Slideshow button");
    new(&mut h);
    press(&mut h, "Escape");
    steps(&mut h, 2);
    assert!(!open(&h) && !over(&h), "and no New window was waiting");
    new(&mut h);
    assert!(over(&h), "control: the key works again, and that window covers too");
}

/// The one rule about windows knows every window of ours.
#[test]
fn every_window_of_ours_covers_the_slides() {
    for (name, id, p) in [
        ("shortcuts", "slides.shortcuts", json!({})),
        ("about", "slides.about", json!({})),
        ("menu search", "app.palette", json!({})),
        ("comment", "app.dialog", json!({"id": "comment"})),
        ("new", "slides.new", json!({})),
        ("print", "slides.print", json!({})),
    ] {
        let mut h = ready();
        let (s, d) = h.state_mut();
        s.shell.run(&mut s.app, Some(&*d), id, p);
        steps(&mut h, 4);
        assert!(h.state().0.shell.window_over(&h.state().0.app, &h.ctx), "{name}");
    }
}

/// The panel of Version history is no window: it stays open behind the screen, and reads nothing meanwhile.
#[test]
fn version_history_behind_the_screen_gets_no_key() {
    use starbase_design::ui::version_history::{Action, HistoryState, Ymd};
    for naming in [None, Some((8, "Before the tr".to_string()))] {
        let (mut h, got) = deck();
        let mut st = HistoryState::new(Ymd::new(2026, 11, 30));
        (st.open, st.selected, st.cursor, st.naming) = (true, Some(8), Some(7), naming.clone());
        *h.state().1.history.borrow_mut() = Some(st);
        h.state().1.panel.set(true);
        steps(&mut h, 3);
        let look = |h: &Deck| {
            let st = h.state().1.history.borrow();
            let st = st.as_ref().unwrap();
            (st.open, st.selected, st.cursor, st.naming.clone(), h.state().1.history_did.borrow().clone())
        };
        let before = look(&h);
        press(&mut h, "Ctrl+P");
        assert!(open(&h));
        for key in [egui::Key::ArrowUp, egui::Key::ArrowDown, egui::Key::Enter] {
            let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
            h.input_mut().events.extend([event(true), event(false)]);
            steps(&mut h, 4);
            assert_eq!(look(&h), before, "{key:?}, naming {naming:?}");
        }
        assert_eq!(got.borrow().len(), 1, "Enter is the screen's: it prints");
        push(&mut h, "next");
        press(&mut h, "Escape");
        assert!(!open(&h), "the first Escape goes back, naming {naming:?}");
        assert_eq!(look(&h), before, "naming {naming:?}");
        if naming.is_some() {
            type_text(&mut h, "ip");
            press(&mut h, "Enter");
            assert_eq!(look(&h).4.first(), Some(&Action::Name(8, "Before the trip".into())), "and typing goes on");
        } else {
            press(&mut h, "Escape");
            assert_eq!(look(&h).4, [Action::Close], "control: now it is the panel's");
        }
    }
}

/// A name half typed is neither given to the file nor thrown away by what is done in the screen.
#[test]
fn a_half_typed_file_name_is_there_again_after_the_screen() {
    let (mut h, _) = deck();
    let before = slides(&h);
    let renamed = |h: &Deck| h.state().1.renamed.borrow().clone();
    {
        let (s, d) = h.state_mut();
        s.shell.run(&mut s.app, Some(&*d), "slides.rename", json!({}));
    }
    steps(&mut h, 4);
    type_text(&mut h, "Budget");
    h.input_mut().events.extend(starbase_design::menus::press("Ctrl+P").unwrap());
    steps(&mut h, 1);
    // A press before the screen is there.
    let at = egui::pos2(700.0, 600.0);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        steps(&mut h, 1);
    }
    steps(&mut h, 4);
    assert!(open(&h) && renamed(&h).is_empty(), "on the way: {:?}", renamed(&h));
    push(&mut h, "next");
    assert!(renamed(&h).is_empty(), "a click on the screen: {:?}", renamed(&h));
    h.input_mut().events.extend(starbase_design::menus::press("Escape").unwrap());
    type_text(&mut h, " 2027");
    steps(&mut h, 4);
    assert!(!open(&h) && renamed(&h).is_empty());
    press(&mut h, "Enter");
    assert_eq!(renamed(&h), ["Budget 2027"], "the box was still open, and what was typed at once is in it");
    assert_eq!(slides(&h), before);
}

/// Saving changes nothing in the presentation; only a change is one.
#[test]
fn saving_is_no_change_and_a_colleagues_change_is() {
    let (mut h, _) = deck();
    h.state_mut().0.app.run("slide.notes", json!({"text": "Mine"})).unwrap();
    press(&mut h, "Ctrl+P");
    let revision = |h: &Deck| h.state().0.app.session.active().unwrap().revision;
    let was = revision(&h);
    deckcraft_engine::cmd::file::mark_saved(&mut h.state_mut().0.app.session, None).unwrap();
    steps(&mut h, 3);
    assert!(revision(&h) != was, "control: saving counts as a revision");
    assert!(open(&h) && !says(&h, "The presentation has changed."));
    h.state_mut().0.app.run("slide.notes", json!({"text": "Theirs"})).unwrap();
    steps(&mut h, 3);
    assert!(says(&h, "The presentation has changed."));
}

/// How long the parts take, for the record: `cargo test hundred_slides -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn hundred_slides_measured() {
    let (h, _) = deck();
    let mut doc = Presentation::clone(&h.state().0.app.session.active().unwrap().doc);
    while doc.slides.len() < 100 {
        let s = doc.slides[doc.slides.len() % 9].clone();
        doc.slides.push(s);
    }
    for what in [What::Slides, What::Notes, What::Handouts] {
        let c = Choices { what, ..Choices::new(false) };
        let o = c.options(c.slides(&doc, 0).unwrap().0);
        let t = std::time::Instant::now();
        let list = pdf::pages(&doc, &o).unwrap();
        let laid = t.elapsed();
        let t = std::time::Instant::now();
        let _ = pdf::page_image(&doc, &list[0], 1.5, &RenderOpts::default());
        let seen = t.elapsed();
        let t = std::time::Instant::now();
        let bytes = pdf::export(&doc, &o).unwrap().len();
        println!("{what:?}: {} pages, list {laid:?}, one preview {seen:?}, PDF {:?}, {bytes} bytes", list.len(), t.elapsed());
    }
}

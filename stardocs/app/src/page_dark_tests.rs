//! Card 638: the pages are dark in dark mode unless this person chose white ones or a colour. It is only how the
//! page looks here: nothing of it reaches the document, a file or a copy.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_design::page_dark::{PageDark, choose, chosen};

use crate::shell_tests::{Win, click, click_target, keys, run, steps, type_text, window};

fn in_dark_mode(h: &mut Harness<'static, Win>, dark: bool) {
    crate::theme::set_browser_dark(&mut h.state_mut().app, dark);
    steps(h, 2);
}

/// The paper of a colour of this person's own.
fn paper(h: &Harness<'static, Win>) -> Option<wordcraft_doc::Rgb> {
    h.state().app.screen_paper
}

fn dark_page(h: &Harness<'static, Win>) -> bool {
    h.state().app.session.view.dark_mode
}

const ROW: &str = "Page colour in dark mode...";
const LIGHT_NOTE: &str = "You are using light mode now, where pages are white.";

#[test]
fn the_view_row_opens_the_choice_and_it_applies_at_once() {
    let mut h = window(1400.0);
    type_text(&mut h, "Words");
    in_dark_mode(&mut h, true);
    assert!(dark_page(&h), "never chosen: dark");
    click(&mut h, "View");
    click(&mut h, ROW);
    assert!(h.query_by_label("Page colour in dark mode").is_some(), "Settings is open at the row");
    assert!(h.query_by_label(LIGHT_NOTE).is_none());
    let edited = h.state().app.session.dirty;
    let rev = h.state().app.session.rev();
    click_target(&mut h, "settings:page-white");
    assert_eq!((chosen(), dark_page(&h)), (PageDark::White, false));
    click_target(&mut h, "settings:page-dark");
    assert_eq!((chosen(), dark_page(&h)), (PageDark::Dark, true));
    assert_eq!((h.state().app.session.dirty, h.state().app.session.rev()), (edited, rev), "the document isn't changed");
    click(&mut h, "Close settings");
    type_text(&mut h, "!");
    assert!(dark_page(&h), "and it stays");
}

const MIDNIGHT: [u8; 3] = [0x14, 0x21, 0x3D];

#[test]
fn a_colour_is_chosen_in_settings_and_applies_at_once() {
    use wordcraft_doc::Rgb;
    let mut h = window(1200.0);
    type_text(&mut h, "Words");
    in_dark_mode(&mut h, true);
    click(&mut h, "View");
    click(&mut h, ROW);
    let (edited, rev) = (h.state().app.session.dirty, h.state().app.session.rev());
    click_target(&mut h, "settings:page-colour");
    assert_eq!((dark_page(&h), paper(&h)), (false, Some(Rgb(0xFA, 0xF0, 0xDC))), "the first colour, Cream");
    click_target(&mut h, "settings:page-midnight");
    assert_eq!((chosen(), dark_page(&h), paper(&h)), (PageDark::Colour(MIDNIGHT), true, Some(Rgb(0x14, 0x21, 0x3D))));
    click_target(&mut h, "settings:page-colour");
    assert_eq!(chosen(), PageDark::Colour(MIDNIGHT), "the part that is on already changes nothing");
    // Escape closes only the colours; the choice stays as it was.
    click_target(&mut h, "settings:page-other");
    assert!(h.query_by_label("Custom colour").is_some());
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 2);
    assert!(h.query_by_label("Custom colour").is_none());
    assert!(h.query_by_label("Page colour in dark mode").is_some(), "Settings is still open");
    assert_eq!(chosen(), PageDark::Colour(MIDNIGHT));
    // Choose keeps what the window shows; it starts with the colour in use.
    click_target(&mut h, "settings:page-other");
    click_target(&mut h, "settings:page-mix-choose");
    assert!(h.query_by_label("Custom colour").is_none());
    assert_eq!(chosen(), PageDark::Colour(MIDNIGHT));
    // Settings closed under the colours: they don't come back with it.
    click_target(&mut h, "settings:page-other");
    click_target(&mut h, "settings:page-mix-cancel");
    click_target(&mut h, "settings:page-white");
    assert_eq!((chosen(), dark_page(&h), paper(&h)), (PageDark::White, false, None));
    assert_eq!((h.state().app.session.dirty, h.state().app.session.rev()), (edited, rev), "the document isn't changed");
    // A colour of one's own stands beside the six, chosen.
    choose(PageDark::Colour([0x40, 0x10, 0x60]));
    steps(&mut h, 2);
    assert!(h.query_by_label("Your own colour").is_some());
    in_dark_mode(&mut h, false);
    assert_eq!((dark_page(&h), paper(&h)), (false, None), "light mode has white pages");
}

#[test]
fn light_mode_has_white_pages_and_says_so() {
    let mut h = window(1200.0);
    in_dark_mode(&mut h, false);
    assert!(!dark_page(&h));
    click(&mut h, "View");
    click(&mut h, ROW);
    assert!(h.query_by_label(LIGHT_NOTE).is_some());
    click_target(&mut h, "settings:page-white");
    assert_eq!(chosen(), PageDark::White, "the choice works in light mode too");
    in_dark_mode(&mut h, true);
    assert!(!dark_page(&h), "white in dark mode");
}

/// Another file or an earlier version is a new session, with a view of its own.
#[test]
fn another_document_has_the_right_page_in_its_first_frame() {
    let cream = PageDark::Colour([0xFA, 0xF0, 0xDC]);
    for (choice, dark) in [(PageDark::Dark, true), (PageDark::White, false), (PageDark::Colour(MIDNIGHT), true), (cream, false)] {
        let mut h = window(1400.0);
        choose(choice);
        in_dark_mode(&mut h, true);
        let mut next = wordcraft_engine::Session::new(wordcraft_engine::sample::sample_document());
        next.view.dark_mode = !dark;
        h.state_mut().app.session = next;
        steps(&mut h, 1);
        assert_eq!((h.state().drawn_dark, dark_page(&h)), (dark, dark), "{choice:?}");
        assert_eq!(paper(&h).map(|c| PageDark::Colour([c.0, c.1, c.2])).unwrap_or(if dark { PageDark::Dark } else { PageDark::White }), choice);
    }
}

#[test]
fn the_choice_is_not_kept_a_second_time_in_the_browser() {
    let mut h = window(1400.0);
    in_dark_mode(&mut h, true);
    assert!(dark_page(&h));
    let kept = crate::prefs::PrefsSync::new(None).changed(&h.state().app).unwrap();
    let v: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert_eq!(v["darkPage"], json!(false), "{kept}");
    // One kept by an older page is not used.
    let mut old = v.clone();
    old["darkPage"] = json!(true);
    crate::prefs::restore(&mut h.state_mut().app, Some(&old.to_string()));
    assert!(!dark_page(&h), "only the account's choice counts");
}

#[test]
fn files_prints_and_copies_are_the_same_with_dark_and_white_pages() {
    let mut h = window(1400.0);
    type_text(&mut h, "Blue words");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    run(&mut h, "format.color", json!({ "color": "0000FF" }));
    run(&mut h, "format.highlight", json!({ "color": "yellow" }));
    let copies = Rc::new(RefCell::new(Vec::new()));
    let (c, ctx) = (copies.clone(), h.ctx.clone());
    crate::pasting::wire_copy(&mut h.state_mut().app.services, ctx, move |text, html| {
        c.borrow_mut().push((text.to_string(), html.map(str::to_string)));
        true
    });
    let mut all = |h: &mut Harness<'static, Win>, choice: PageDark| {
        choose(choice);
        in_dark_mode(h, true);
        assert_eq!(dark_page(h), starbase_design::page_dark::dark_pages(true));
        run(h, "edit.copy", json!({}));
        steps(h, 1);
        let s = &h.state().app.session;
        let l = s.export_layout();
        let page = wordcraft_render::render_page(&s.doc, &l.pages[0], 1.0, &Default::default()).to_png();
        let files = ["a.docx", "a.pdf"].map(|n| wordcraft_engine::io::save_bytes(n, &s.doc).unwrap());
        (files, page, copies.borrow_mut().pop().expect("a copy"))
    };
    // A file may hold the second it was made in: a real difference is there every time.
    for other in [PageDark::Dark, PageDark::Colour(MIDNIGHT), PageDark::Colour([0xCC, 0xE8, 0xCF])] {
        let same = (0..4).any(|_| all(&mut h, other) == all(&mut h, PageDark::White));
        assert!(same, "{other:?} reached a file or a copy");
    }
    let (_, _, (_, html)) = all(&mut h, PageDark::Dark);
    assert!(html.expect("formatted").to_uppercase().contains("0000FF"), "the stored blue is what is copied");
}

/// The end of the two colour menus shows the stored colours, only while the page shows others.
#[test]
fn the_colour_menus_show_what_everyone_else_sees() {
    let mut h = window(1400.0);
    type_text(&mut h, "Words");
    let (midnight, cream) = (PageDark::Colour(MIDNIGHT), PageDark::Colour([0xFA, 0xF0, 0xDC]));
    let all = [(false, PageDark::Dark, false), (true, PageDark::White, false), (true, PageDark::Dark, true)];
    for (dark, choice, shown) in all.into_iter().chain([(true, midnight, true), (true, cream, true), (false, cream, false)]) {
        choose(choice);
        in_dark_mode(&mut h, dark);
        for menu in ["Text colour", "Highlight colour"] {
            click(&mut h, menu);
            assert_eq!(h.query_by_label("For everyone else").is_some(), shown, "{menu}: dark mode {dark}, {choice:?}");
            keys(&mut h, Modifiers::NONE, Key::Escape);
            steps(&mut h, 2);
        }
    }
}

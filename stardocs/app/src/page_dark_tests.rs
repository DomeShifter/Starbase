//! Card 638: the pages are dark in dark mode unless this person chose white ones. It is only how the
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
    for (choice, dark) in [(PageDark::Dark, true), (PageDark::White, false)] {
        let mut h = window(1400.0);
        choose(choice);
        in_dark_mode(&mut h, true);
        let mut next = wordcraft_engine::Session::new(wordcraft_engine::sample::sample_document());
        next.view.dark_mode = !dark;
        h.state_mut().app.session = next;
        // The papers of the page pictures drawn from here on: never one of the other colour first.
        let mut drawn = Vec::new();
        for _ in 0..12 {
            steps(&mut h, 1);
            assert_eq!(dark_page(&h), dark, "{choice:?}");
            drawn.extend(papers(&h));
        }
        assert!(!drawn.is_empty(), "{choice:?}: a page was drawn");
        assert!(drawn.iter().all(|d| *d == dark), "{choice:?}: dark papers {drawn:?}");
    }
}

/// Of each picture handed to the screen in the last frame that is mostly paper: whether it is dark.
fn papers(h: &Harness<'static, Win>) -> Vec<bool> {
    let grey = egui::Color32::from_gray(wordcraft_render::DARK_PAPER);
    let sent = &h.output().textures_delta.set;
    let paper = |image: &egui::ColorImage| {
        let of = |c| image.pixels.iter().filter(|p| **p == c).count() * 2 > image.pixels.len();
        if of(grey) { Some(true) } else { of(egui::Color32::WHITE).then_some(false) }
    };
    sent.iter()
        .filter_map(|(_, delta)| {
            let egui::ImageData::Color(image) = &delta.image;
            (image.size[0] >= 64 && image.size[1] >= 64).then(|| paper(image)).flatten()
        })
        .collect()
}

#[test]
fn the_choice_is_not_kept_a_second_time_in_the_browser() {
    let mut h = window(1400.0);
    in_dark_mode(&mut h, true);
    assert!(dark_page(&h));
    let kept = crate::prefs::PrefsSync::new(None).changed(&h.state().app).unwrap();
    let v: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert_ne!(v["dark_page"], json!(true), "{kept}");
    // One kept by an older page is not used.
    let mut old = v.clone();
    old["dark_page"] = json!(true);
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
        assert_eq!(dark_page(h), choice == PageDark::Dark);
        run(h, "edit.copy", json!({}));
        steps(h, 1);
        let s = &h.state().app.session;
        let l = s.export_layout();
        let page = wordcraft_render::render_page(&s.doc, &l.pages[0], 1.0, &Default::default()).to_png();
        let files = ["a.docx", "a.pdf"].map(|n| wordcraft_engine::io::save_bytes(n, &s.doc).unwrap());
        (files, page, copies.borrow_mut().pop().expect("a copy"))
    };
    // A file may hold the second it was made in: a real difference is there every time.
    let same = (0..4).any(|_| all(&mut h, PageDark::Dark) == all(&mut h, PageDark::White));
    assert!(same, "the choice reached a file or a copy");
    let (_, _, (_, html)) = all(&mut h, PageDark::Dark);
    assert!(html.expect("formatted").to_uppercase().contains("0000FF"), "the stored blue is what is copied");
}

/// The end of the two colour menus shows the stored colours, only while the page shows others.
#[test]
fn the_colour_menus_show_what_everyone_else_sees() {
    let mut h = window(1400.0);
    type_text(&mut h, "Words");
    for (dark, choice, shown) in [(false, PageDark::Dark, false), (true, PageDark::White, false), (true, PageDark::Dark, true)] {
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

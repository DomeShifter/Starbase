//! Card 540: Slides has the one About window and never DeckCraft's, and its menu search is the box
//! the other apps have (DeckCraft's own listed "About DeckCraft").
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use deckcraft_engine::Session;
use deckcraft_ui_egui::{Services, SlideApp, backstage::Page};
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::shell::Shell;
use crate::theme::Mode;

type Deck = Harness<'static, (SlideApp, Shell)>;

fn deck() -> Deck {
    let mut app = SlideApp::new(Session::new(), Services::default()).with_chrome(crate::shell::chrome());
    app.run("file.new", json!({})).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, (app, shell): &mut (SlideApp, Shell)| {
            app.logic(ui.ctx());
            shell.ui(app, ui, None);
            app.ui(ui);
            shell.own_windows(app, ui.ctx());
        },
        (app, Shell::new(Mode::Light)),
    );
    egui_extras::install_image_loaders(&h.ctx);
    steps(&mut h, 4);
    h
}

/// Frames with the input going through DeckCraft's raw input hook, as in the browser.
fn steps(h: &mut Deck, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        let ctx = h.ctx.clone();
        h.state_mut().0.raw_input_hook(&ctx, &mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn key(h: &mut Deck, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
        steps(h, 1);
    }
}

#[track_caller]
fn ours_only(h: &mut Deck) {
    for _ in 0..4 {
        steps(h, 1);
        assert!(h.query_by_label_contains("DeckCraft").is_none(), "DeckCraft's window was drawn");
    }
    assert!(h.query_by_label(&format!("Version {}", starbase_design::about::VERSION)).is_some());
    assert!(h.state().0.dialog.is_none() && !h.state().0.backstage_open());
}

#[test]
fn help_about_starbase_opens_our_window_and_the_slides_get_no_keys() {
    let mut h = deck();
    h.get_by_label("Help").click();
    steps(&mut h, 3);
    h.get_by_label_contains("About Starbase").click();
    ours_only(&mut h);
    let before = h.state().0.session.active().map(|d| d.revision);
    key(&mut h, Key::Delete, Modifiers::NONE);
    key(&mut h, Key::M, Modifiers::COMMAND);
    h.input_mut().events.push(Event::Text("lost".into()));
    steps(&mut h, 2);
    assert_eq!(h.state().0.session.active().map(|d| d.revision), before);
    key(&mut h, Key::Escape, Modifiers::NONE);
    steps(&mut h, 3);
    assert!(h.query_by_label("About Starbase").is_none(), "Esc closes it");
}

#[test]
fn deckcrafts_about_gives_way_to_ours() {
    let mut h = deck();
    h.state_mut().0.run("app.about", json!({})).unwrap();
    assert!(h.state().0.dialog.is_some(), "control: that is DeckCraft's window");
    ours_only(&mut h);
    let mut h = deck();
    h.state_mut().0.open_backstage(Page::About);
    ours_only(&mut h);
}

fn search(h: &Deck) -> starbase_cmdsearch::State {
    starbase_cmdsearch::last_state(&h.ctx)
}

/// By the menu and by DeckCraft's own key: one box, which knows one About, our menus and the
/// engine's other commands.
#[test]
fn the_menu_search_knows_one_about() {
    for by_key in [false, true] {
        let mut h = deck();
        if by_key {
            key(&mut h, Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
        } else {
            h.state_mut().1.search_key = true;
        }
        steps(&mut h, 3);
        assert!(search(&h).open, "by key: {by_key}");
        assert!(h.state().0.palette.is_none());
        h.input_mut().events.push(Event::Text("about".into()));
        steps(&mut h, 3);
        assert_eq!(search(&h).results, ["Help › About Starbase"]);
        key(&mut h, Key::Enter, Modifiers::NONE);
        ours_only(&mut h);
    }
}

#[test]
fn the_menu_search_runs_a_menus_entry_and_an_engine_command() {
    let slides = |h: &Deck| h.state().0.session.active().unwrap().doc.slides.len();
    let mut h = deck();
    h.state_mut().1.search_key = true;
    steps(&mut h, 3);
    h.input_mut().events.push(Event::Text("slide new".into()));
    steps(&mut h, 3);
    assert!(search(&h).results.contains(&"Slide › New slide".to_string()), "{:?}", search(&h).results);
    let before = slides(&h);
    let row = search(&h).results.iter().position(|r| r == "Slide › New slide").unwrap();
    for _ in 0..row {
        key(&mut h, Key::ArrowDown, Modifiers::NONE);
    }
    key(&mut h, Key::Enter, Modifiers::NONE);
    steps(&mut h, 2);
    assert_eq!(slides(&h), before + 1);
    // Not in our menus, found all the same.
    h.state_mut().1.search_key = true;
    steps(&mut h, 3);
    h.input_mut().events.push(Event::Text("gridlines".into()));
    steps(&mut h, 3);
    assert!(search(&h).results.iter().any(|r| r == "Gridlines"), "{:?}", search(&h).results);
}

/// Open-source licences has DeckCraft's notices as they are now. Red after an engine update: run
/// starsheets/scripts/make-licences.py.
#[test]
fn the_licences_page_has_deckcrafts_notices() {
    let page = include_str!("../../../starsheets/app/licences.html");
    for text in [
        include_str!("../../upstream/deckcraft/NOTICE"),
        include_str!("../../upstream/deckcraft/ATTRIBUTION.md"),
        include_str!("../../upstream/deckcraft/licenses/pdf-writer/LICENSE-ICC.txt"),
        include_str!("../fonts/more/LICENSE-OFL-LiberationSans.txt"),
    ] {
        let shown = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        assert!(page.contains(&shown), "not on the page: {}", text.lines().next().unwrap_or_default());
    }
}

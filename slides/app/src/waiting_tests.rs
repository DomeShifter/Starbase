//! Card 429, the whole window around the real engine: until the file is on the page nothing reaches
//! the empty presentation that stands there, and what is going on is shown.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]
use std::cell::{Cell, RefCell};

use deckcraft_engine::Session;
use deckcraft_ui_egui::{Services, SlideApp};
use egui::{Event, Key, Modifiers, PointerButton, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use starbase_design::ui::Look;

use super::{NOT_OPEN, NoFile, Why, in_own_box, let_go, page};
use crate::savequeue::{Page as Shows, typed_too_early};
use crate::shell::{Drive, Saved, Shell};
use crate::theme::Mode;

#[derive(Default)]
struct Link {
    none: RefCell<Option<NoFile>>,
    said: Cell<usize>,
    went_home: Cell<usize>,
    read_again: Cell<usize>,
}

impl Drive for Link {
    fn name(&self) -> String {
        String::new()
    }
    fn saved(&self) -> Saved {
        Saved::Nothing
    }
    fn notice(&self) -> Option<String> {
        None
    }
    fn view_only(&self) -> bool {
        false
    }
    fn no_file(&self) -> Option<NoFile> {
        self.none.borrow().clone()
    }
    fn say_not_open(&self) {
        self.said.set(self.said.get() + 1);
    }
    fn read_again(&self) {
        self.read_again.set(self.read_again.get() + 1);
    }
    fn home(&self) {
        self.went_home.set(self.went_home.get() + 1);
    }
    fn rename(&self, _stem: &str) {}
}

struct Page {
    app: SlideApp,
    shell: Shell,
    link: Link,
}

type Window = Harness<'static, Page>;

const OPENING: NoFile = NoFile::Opening { slow: false };
const SLOW: NoFile = NoFile::Opening { slow: true };

fn failed() -> NoFile {
    NoFile::Failed(Why::Damaged)
}

/// The page as it starts, with a text box in the middle of the empty slide to click in.
fn window(none: Option<NoFile>) -> Window {
    let mut app = SlideApp::new(Session::new(), Services::default()).with_chrome(crate::shell::chrome());
    app.start_for_host().unwrap();
    app.session.execute("shape.insert", &json!({"preset": "rect", "rect": [0, 0, 900, 500]})).unwrap();
    let link = Link { none: RefCell::new(none), ..Link::default() };
    let mut h = Harness::builder().with_size(vec2(1400.0, 900.0)).build_ui_state(
        |ui, p: &mut Page| {
            p.app.logic(ui.ctx());
            p.shell.ui(&mut p.app, ui, Some(&p.link));
            page(&mut p.app, &mut p.shell, ui, Some(&p.link), &Look::LIGHT);
        },
        Page { app, shell: Shell::new(Mode::Light), link },
    );
    egui_extras::install_image_loaders(&h.ctx);
    h.run_steps(4);
    h
}

/// What is on the slides, and which are selected.
fn deck(h: &Window) -> String {
    let d = h.state().app.session.active().unwrap();
    format!("{:?} {:?}", d.doc.slides.iter().map(|s| &s.shapes).collect::<Vec<_>>(), d.selection)
}

fn key(h: &mut Window, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        h.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
    }
    h.run_steps(2);
}

fn click(h: &mut Window, at: egui::Pos2, button: PointerButton, times: usize) {
    h.event(Event::PointerMoved(at));
    h.run_steps(1);
    for pressed in [true, false].into_iter().cycle().take(2 * times) {
        h.event(Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
}

/// What somebody does who doesn't wait, and whether it changed the slides or what is picked on them.
fn try_everything(h: &mut Window) -> Vec<(&'static str, bool)> {
    let mut changed = Vec::new();
    let mut step = |h: &mut Window, what: &'static str, act: &mut dyn FnMut(&mut Window)| {
        let before = deck(h);
        act(h);
        changed.push((what, deck(h) != before));
    };
    let middle = pos2(800.0, 500.0);
    step(h, "double-click and type", &mut |h| {
        click(h, middle, PointerButton::Primary, 2);
        h.event(Event::Text("EARLY".into()));
        h.run_steps(2);
    });
    step(h, "paste", &mut |h| {
        h.event(Event::Paste("PASTED".into()));
        h.run_steps(2);
    });
    step(h, "paste a picture", &mut |h| {
        h.event(Event::PasteImage(std::sync::Arc::new(egui::ColorImage::filled([2, 2], egui::Color32::RED))));
        h.run_steps(2);
    });
    step(h, "select all", &mut |h| key(h, Key::A, Modifiers::COMMAND));
    step(h, "delete", &mut |h| key(h, Key::Delete, Modifiers::NONE));
    step(h, "the toolbar's new slide", &mut |h| {
        h.get_by_label("New slide (Ctrl+M)").click();
        h.run_steps(3);
    });
    changed
}

#[test]
fn nothing_reaches_the_empty_presentation_before_the_file() {
    // The same acts do change a presentation that is there, so the ones below are not blind.
    for (what, changed) in try_everything(&mut window(None)) {
        assert!(changed, "control: {what} changes an open presentation");
    }
    for none in [OPENING, SLOW, failed()] {
        let mut h = window(Some(none.clone()));
        for (what, changed) in try_everything(&mut h) {
            assert!(!changed, "{none:?}: {what}");
        }
        assert!(!h.state().app.session.documents().iter().any(|d| d.path.is_some()), "{none:?}");
    }
}

#[test]
fn a_right_click_opens_no_menu_of_the_empty_presentation() {
    let menu = |none| {
        let mut h = window(none);
        click(&mut h, pos2(800.0, 500.0), PointerButton::Secondary, 1);
        h.query_all_by_label_contains("Paste").count()
    };
    assert!(menu(None) > 0, "control: the slide has a menu");
    assert_eq!(menu(Some(OPENING)), 0);
}

#[test]
fn typing_too_early_is_said_but_not_when_a_box_has_it() {
    let mut h = window(Some(OPENING));
    h.event(Event::Text("a".into()));
    h.run_steps(2);
    assert_eq!(h.state().link.said.get(), 1);
    let Page { app, shell, link } = h.state_mut();
    assert_eq!(shell.command(app, Some(&*link), "slide.new", json!({})), Err(NOT_OPEN.to_string()));
    assert_eq!(link.said.get(), 2, "a command that is refused is answered too");
    shell.run(app, Some(&*link), "slides.rename", json!({}));
    h.run_steps(3);
    h.event(Event::Text("b".into()));
    h.run_steps(2);
    assert_eq!(h.state().link.said.get(), 2, "typed in the name's box");
}

#[test]
fn a_loading_sign_only_once_it_takes_long_and_why_when_it_failed() {
    let sign = |none| {
        let h = window(none);
        (h.query_by_label_contains("Opening the presentation").is_some(), h.query_all_by_label_contains("Opening…").count() > 0)
    };
    assert_eq!(sign(Some(OPENING)), (false, false), "a quick opening shows nothing of it");
    assert_eq!(sign(Some(SLOW)), (true, true), "the page and the save icon");
    assert_eq!(sign(None), (false, false));
    let h = window(Some(failed()));
    assert!(h.query_by_label_contains("The file is damaged").is_some(), "why");
    assert!(h.query_by_label_contains("Opening the presentation").is_none());
}

#[test]
fn the_toolbar_is_grey_only_when_the_file_will_not_come() {
    let grey = |none| window(none).get_by_label("New slide (Ctrl+M)").accesskit_node().is_disabled();
    assert!(!grey(Some(OPENING)), "no flash of grey");
    assert!(grey(Some(failed())));
}

#[test]
fn drive_new_history_and_share_work_without_the_file() {
    let mut h = window(Some(failed()));
    let Page { app, shell, link } = h.state_mut();
    for id in ["slides.home", "slides.new", "slides.compact"] {
        assert!(shell.allowed(app, Some(&*link), id), "{id}");
    }
    for id in ["slides.download", "slides.print", "slides.presenter", "show.fromStart", "app.palette", "edit.paste", "slide.new"] {
        assert!(!shell.allowed(app, Some(&*link), id), "{id}");
        assert!(shell.command(app, Some(&*link), id, json!({})).is_err(), "{id}");
    }
    shell.command(app, Some(&*link), "slides.home", json!({})).unwrap();
    assert_eq!(link.went_home.get(), 1);
}

#[test]
fn once_the_file_is_there_everything_works() {
    let mut h = window(Some(SLOW));
    let _ = try_everything(&mut h);
    *h.state().link.none.borrow_mut() = None;
    h.run_steps(3);
    assert!(h.query_by_label_contains("Opening the presentation").is_none());
    for (what, changed) in try_everything(&mut h) {
        assert!(changed, "{what}");
    }
}

/// Card 647: the shared page, with a way on that fits the reason.
#[test]
fn the_page_leads_on() {
    let mut h = window(Some(NoFile::Failed(Why::NotHere)));
    assert!(h.query_by_label("This presentation isn't open").is_some());
    h.get_by_label("Try again").click();
    h.run_steps(3);
    assert_eq!(h.state().link.read_again.get(), 1, "the storage may have been away for a moment");
    h.get_by_label("Open Drive").click();
    h.run_steps(3);
    assert_eq!(h.state().link.went_home.get(), 1);
    let mut h = window(Some(NoFile::Failed(Why::Away)));
    assert!(h.query_by_label_contains("may have been deleted").is_none());
    h.get_by_label("Try again").click();
    h.run_steps(3);
    assert_eq!((h.state().link.read_again.get(), h.state().link.went_home.get()), (1, 0));
}

/// Card 676: on the way back from Version history the presentation on the page is about to go, so
/// nothing may be typed in its notes either; the name's box is the window's own.
#[test]
fn on_the_way_back_the_notes_take_no_letters() {
    let mut h = window(None);
    let early = |h: &Window| typed_too_early(Shows::Returning { restored: false }, false, in_own_box(&h.ctx));
    let notes = egui::Id::unique("notes_edit");
    h.ctx.memory_mut(|m| m.request_focus(notes));
    h.run_steps(3);
    assert!(h.ctx.memory(|m| m.has_focus(notes)) && h.ctx.text_edit_focused(), "the notes have the keyboard");
    assert!(early(&h), "in the notes");
    let Page { app, shell, link } = h.state_mut();
    shell.run(app, Some(&*link), "slides.rename", json!({}));
    h.run_steps(3);
    assert!(h.ctx.text_edit_focused() && !h.ctx.memory(|m| m.has_focus(notes)), "the name has the keyboard");
    assert!(!early(&h), "in the name's box");
}

/// The box under the slide is the same one for every presentation: it does not keep the keyboard
/// for the next, whose first slide the letters would go to. The name's box does.
#[test]
fn another_presentation_takes_the_keyboard_from_the_notes() {
    let mut h = window(None);
    h.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("notes_edit")));
    h.run_steps(3);
    assert!(h.ctx.text_edit_focused());
    let_go(&h.ctx);
    h.run_steps(2);
    assert!(!h.ctx.text_edit_focused(), "the notes let go");
    let Page { app, shell, link } = h.state_mut();
    shell.run(app, Some(&*link), "slides.rename", json!({}));
    h.run_steps(3);
    let_go(&h.ctx);
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused(), "the name keeps it");
}

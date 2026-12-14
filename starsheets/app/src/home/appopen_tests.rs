//! Card 354: on every app home (Sheets, Docs, Slides, Kanban) a click selects a file, so the
//! selection bar (Share and the rest) shows, and a double click opens it, as in My Files.
use super::*;
use crate::store::{Done, Store};
use egui_kittest::kittest::Queryable;
use std::cell::RefCell;

#[derive(Default)]
struct Fake {
    opened: RefCell<Vec<String>>,
}

impl Store for Fake {
    fn call(&self, _: &egui::Context, _: Method, _: &str, _: Option<Vec<u8>>, done: Done) {
        done(Ok((200, b"{}".to_vec())));
    }
    fn open(&self, id: &str, _: &str) -> Result<(), String> {
        self.opened.borrow_mut().push(id.to_string());
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
}

/// (page, file id, file name) for each app home.
const HOMES: [(&str, &str, &str); 4] =
    [("sheet", "s1", "Budget.xlsx"), ("doc", "d1", "Letter.docx"), ("slides", "p1", "Talk.pptx"), ("board", "b1", "Plan.kanban")];

fn home_on(kind: &'static str, fake: &Rc<Fake>) -> egui_kittest::Harness<'static, Home> {
    let mut home = Home::with_store(Backend(fake.clone()));
    home.files = HOMES
        .iter()
        .map(|(_, id, name)| FileRow { id: (*id).into(), name: (*name).into(), folder: "ada".into(), modified: 5, owner: "ada".into(), ..Default::default() })
        .collect();
    home.view = Some(View::Kind(kind));
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 720.0)).build_ui_state(|ui, home: &mut Home| home.ui(ui), home);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    crate::theme::install(&h.ctx);
    h.run_steps(3);
    h
}

fn press(h: &mut egui_kittest::Harness<'static, Home>, at: egui::Pos2, times: usize, modifiers: egui::Modifiers) {
    h.event(egui::Event::PointerMoved(at));
    h.run();
    for _ in 0..times {
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers });
            h.run();
        }
    }
}

#[test]
fn a_click_selects_on_every_app_home_and_opens_nothing() {
    for (kind, id, name) in HOMES {
        let fake = Rc::new(Fake::default());
        let mut h = home_on(kind, &fake);
        let at = h.state().tile_rects.get(id).unwrap_or_else(|| panic!("{kind}: {name} is drawn")).center();
        assert!(h.query_by_label("Share").is_none(), "{kind}: nothing selected, no Share yet");
        press(&mut h, at, 1, egui::Modifiers::NONE);
        h.run_steps(3);
        assert_eq!(h.state().selected, [Item::File(id.into())], "{kind}: one click selects");
        assert!(fake.opened.borrow().is_empty(), "{kind}: one click opens nothing");
        assert_eq!(h.state().pending_board, None, "{kind}: one click opens no board");
        h.get_by_label("Share");
    }
}

#[test]
fn a_double_click_opens_through_the_new_tab_path_on_every_app_home() {
    for (kind, id, name) in HOMES {
        let fake = Rc::new(Fake::default());
        let mut h = home_on(kind, &fake);
        let at = h.state().tile_rects[id].center();
        press(&mut h, at, 2, egui::Modifiers::NONE);
        assert_eq!(*fake.opened.borrow(), [id.to_string()], "{kind}: a double click opens {name} once, through Store::open");
        assert_eq!(h.state().pending_board, None, "{kind}: a board does not open in this tab");
    }
}

#[test]
fn ctrl_click_still_only_selects() {
    let fake = Rc::new(Fake::default());
    let mut h = home_on("doc", &fake);
    let at = h.state().tile_rects["d1"].center();
    press(&mut h, at, 1, egui::Modifiers::CTRL);
    assert!(fake.opened.borrow().is_empty());
    assert_eq!(h.state().selected, [Item::File("d1".into())]);
}

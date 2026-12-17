//! Card 335 slice H: the shared home kittest frame runs `Home::logic` like the real driver, so a
//! request-driven behaviour (here the desktop's re-list every RELIST_MS) happens with no input.
use super::*;
use crate::store::{Done, Store};
use std::cell::RefCell;

#[derive(Default)]
struct Fake {
    calls: RefCell<Vec<(Method, String)>>,
}

impl Store for Fake {
    fn call(&self, _: &egui::Context, method: Method, url: &str, _: Option<Vec<u8>>, done: Done) {
        self.calls.borrow_mut().push((method, url.to_string()));
        let body = if url == "api/files" { r#"{"files":[],"folders":["Docs"]}"#.as_bytes().to_vec() } else { b"{}".to_vec() };
        done(Ok((200, body)));
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn open_here(&self, _: &str, _: &str) -> Result<(), String> {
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

fn lists(fake: &Fake) -> usize {
    fake.calls.borrow().iter().filter(|(m, u)| *m == Method::Get && u == "api/files").count()
}

/// With no input at all, the first frames boot the screen (the first list) and, once the re-list
/// interval has passed, the screen asks the server again.
#[test]
fn frame_runs_logic_so_the_list_is_asked_again_after_its_interval() {
    let fake = Rc::new(Fake::default());
    let home = Home::with_store(Backend(fake.clone()));
    let mut h =
        egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(|ui, home: &mut Home| home.frame_for_test(ui), home);
    for _ in 0..6 {
        h.step();
    }
    let first = lists(&fake);
    assert!(first >= 1, "logic booted the screen and listed the files (saw {first})");
    h.step();
    assert_eq!(lists(&fake), first, "no re-list before the interval has passed");
    h.state_mut().listed_at = gridcraft_ui_egui::monotonic_ms() - RELIST_MS - 1.0;
    for _ in 0..3 {
        h.step();
    }
    assert!(lists(&fake) > first, "past the interval, a frame with no input lists again");
}

/// Card 335 slice I: a harness that draws only ONE part of the screen (here the main panel) through
/// `frame_for_test_with` also runs `logic`: it boots, lists, and lists again after the interval.
#[test]
fn sub_view_frame_runs_logic_so_the_list_is_asked_again_after_its_interval() {
    let fake = Rc::new(Fake::default());
    let home = Home::with_store(Backend(fake.clone()));
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, home: &mut Home| home.frame_for_test_with(ui, |home, ui| home.main_ui(ui)), home);
    for _ in 0..6 {
        h.step();
    }
    let first = lists(&fake);
    assert!(first >= 1, "logic booted the screen and listed the files (saw {first})");
    h.state_mut().listed_at = gridcraft_ui_egui::monotonic_ms() - RELIST_MS - 1.0;
    for _ in 0..3 {
        h.step();
    }
    assert!(lists(&fake) > first, "past the interval, a sub-view frame lists again");
}

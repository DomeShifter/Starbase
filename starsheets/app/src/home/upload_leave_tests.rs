//! Card 701: whoever leaves the page during an upload is asked, and every file that did not arrive is
//! named with its folder and the reason until the person puts it away.

use std::rc::Rc;

use serde_json::json;

use super::Home;
use super::driver::{Driver, FakeServer, Reply};
use crate::store::{Method, PickedFile, dec};

/// A Drive with the folder ada/A (mine); a file sent is saved, a folder is made as asked.
fn server() -> Rc<FakeServer> {
    let s = FakeServer::new();
    let mine = |p: &str| json!({"id": p, "owner": "ada", "role": "owner", "shared": false, "starred": false});
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [], "folders": ["ada", "ada/A"], "folder_info": {"ada": mine("ada"), "ada/A": mine("ada/A")}, "admin": false,
            "space": "ada", "people": [], "moving": {}, "extra_folders": [], "shared": {"roles": {}, "folders": [], "files": []}}),
    );
    s.on_fn(Method::Post, "api/folders", |r| {
        Reply::Json(201, json!({"path": format!("{}/{}", dec(&r.query("path").unwrap_or_default()), dec(&r.query("name").unwrap_or_default()))}))
    });
    s.on(Method::Post, "api/files", json!({"id": "f1"}));
    s
}

fn refuses(s: &FakeServer) {
    s.on_fn(Method::Post, "api/files", |_| Reply::Json(403, json!({"error": "You can only view that."})));
}

fn drop_file(d: &mut Driver, name: &str) {
    let (ctx, to) = (d.h.ctx.clone(), d.home().drop_target());
    d.home_mut().take_files(&ctx, to, vec![PickedFile::here(name.into(), Some(b"1".to_vec()), 7)]);
    d.frames(8);
}

/// 30 files of one picked folder, "Trip/a/f00.txt" and on.
fn drop_trip(d: &mut Driver) -> Vec<String> {
    let names: Vec<String> = (0..30).map(|i| format!("Trip/a/f{i:02}.txt")).collect();
    let ctx = d.h.ctx.clone();
    d.home().upload_folder_to(&ctx, "ada/A");
    let files = names.iter().map(|n| PickedFile::here(n.clone(), Some(n.as_bytes().to_vec()), 7)).collect();
    d.server.picker.borrow().as_ref().expect("a file picker is open")(files);
    d.frames(60);
    names
}

#[test]
fn a_waiting_upload_asks_before_leaving() {
    let mut h = Home::default();
    assert!(!h.asks_before_leaving(), "nothing is going on");
    h.uploads.add("ada", "a.txt".into(), vec![1], 0, false);
    assert!(h.asks_before_leaving(), "a file for Drive waits");
    h.uploads.cancel();
    assert!(!h.asks_before_leaving(), "cancelled");
    h.photos.up.batch.add("ada", "a.jpg".into(), vec![1], 0, false);
    assert!(h.asks_before_leaving(), "a picture for Photos waits");
}

#[test]
fn an_upload_under_way_asks_until_it_is_saved() {
    let s = server();
    s.on_fn(Method::Post, "api/files", |_| Reply::Hold);
    let mut d = Driver::at_folder(&s, "ada/A");
    drop_file(&mut d, "film.txt");
    assert!(d.home().asks_before_leaving(), "sent, not answered");
    s.answer_held("api/files", |_| Reply::Json(201, json!({"id": "f1"})));
    d.frames(4);
    d.expect_text("Uploaded 1 of 1");
    assert!(!d.home().asks_before_leaving(), "saved");
}

/// The last step refused: the page goes on asking, and Clear ends that (else the browser asks for ever).
#[test]
fn a_failed_file_asks_until_it_is_cleared() {
    let s = server();
    refuses(&s);
    let mut d = Driver::at_folder(&s, "ada/A");
    drop_file(&mut d, "film.txt");
    d.expect_text("A/film.txt");
    d.expect_text("failed (You can only view that.)");
    assert!(d.home().asks_before_leaving(), "only this page has it");
    d.click("Clear");
    d.frames(4);
    d.expect_no_text("film.txt");
    assert!(!d.home().asks_before_leaving(), "put away by the person");
}

#[test]
fn every_failed_file_is_named_by_its_path_and_retry_all_sends_them() {
    let s = server();
    refuses(&s);
    let mut d = Driver::at_folder(&s, "ada/A");
    let names = drop_trip(&mut d);
    for n in &names {
        assert_eq!(d.count_text(n), 1, "{n}");
    }
    d.expect_text("30 failed");
    // Refused again: they are all still there.
    d.click("Retry all");
    d.frames(60);
    d.expect_text("30 failed");
    s.on(Method::Post, "api/files", json!({"id": "f1"}));
    d.click("Retry all");
    d.frames(60);
    d.expect_text("Uploaded 30 of 30");
    d.expect_no_text("Retry all");
}

/// The server cleaned the name of the file it holds a part of: the same file picked again goes on where
/// that part ends, as one upload.
#[test]
fn a_file_whose_name_the_server_cleaned_goes_on_where_it_was() {
    let s = server();
    let part =
        json!({"upload": "u1", "key": "ada/A/What now?.mkv:10:111~old.1", "folder": "ada/A", "name": "What now-.mkv", "size": 10, "offset": 4});
    s.on(Method::Get, "api/files/uploads", json!({"uploads": [part]}));
    s.on(Method::Post, "api/files/uploads", json!({"upload": "u1", "offset": 4, "size": 10}));
    s.on(Method::Put, "api/files/uploads/*", json!({"id": "f1"}));
    let mut d = Driver::at_folder(&s, "ada/A");
    d.frames(4);
    d.click("Resume");
    d.frames(2);
    s.picker.borrow().as_ref().expect("a file picker is open")(vec![PickedFile::here("What now?.mkv".into(), Some(b"0123456789".to_vec()), 111)]);
    d.frames(8);
    assert!(s.sent(Method::Post, "api/files").is_empty(), "not a second time from the start");
    let starts = s.sent(Method::Post, "api/files/uploads");
    assert_eq!(starts.iter().map(|r| dec(&r.query("key").unwrap_or_default())).collect::<Vec<_>>(), ["ada/A/What now?.mkv:10:111~old.1"]);
    let puts = s.sent(Method::Put, "api/files/uploads/*");
    assert_eq!(puts.iter().map(|r| (r.query("offset"), r.body.clone())).collect::<Vec<_>>(), [(Some("4".into()), Some(b"456789".to_vec()))]);
    d.expect_text("Uploaded 1 of 1");
}

/// The desktop's own window, one frame at a time.
#[cfg(not(target_arch = "wasm32"))]
mod closing {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn window(home: Home) -> Harness<'static, Home> {
        let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |ui, home: &mut Home| {
                home.frame_for_test(ui);
                home.ask_before_closing(ui.ctx());
            },
            home,
        );
        super::super::driver::real_fonts(&h.ctx);
        for _ in 0..4 {
            h.step();
        }
        h
    }

    /// The close button of the window, then a frame. What the window was told.
    fn close(h: &mut Harness<'static, Home>) -> Vec<egui::ViewportCommand> {
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        h.step();
        let said = h.output().viewport_output[&egui::ViewportId::ROOT].commands.clone();
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
        said
    }

    fn uploading() -> Home {
        let s = server();
        s.on_fn(Method::Post, "api/files", |_| Reply::Hold);
        let mut home = Home::with_store(crate::store::Backend(s));
        home.uploads.add("ada/A", "film.txt".into(), vec![1], 0, false);
        home
    }

    #[test]
    fn the_window_closes_at_once_when_nothing_waits() {
        let mut h = window(Home::with_store(crate::store::Backend(server())));
        assert!(!close(&mut h).contains(&egui::ViewportCommand::CancelClose));
        assert!(h.query_by_label("Close").is_none());
    }

    #[test]
    fn closing_during_an_upload_asks_and_cancel_goes_on() {
        let mut h = window(uploading());
        assert!(close(&mut h).contains(&egui::ViewportCommand::CancelClose), "the window stays");
        h.step();
        h.get_by_label("1 file is not uploaded yet. It will not be uploaded if you close now.");
        h.get_all_by_label("Cancel").last().unwrap().click();
        h.step();
        h.step();
        assert!(h.query_by_label("Close").is_none(), "the question is gone");
        assert_eq!(h.state().uploads.total(), 1, "the upload goes on");
        assert!(close(&mut h).contains(&egui::ViewportCommand::CancelClose), "asked again the next time");
    }

    #[test]
    fn yes_closes_the_window() {
        let mut h = window(uploading());
        close(&mut h);
        h.step();
        h.get_by_label("Close").click();
        let mut told = Vec::new();
        for _ in 0..3 {
            h.step();
            told.extend(h.output().viewport_output[&egui::ViewportId::ROOT].commands.clone());
        }
        assert!(told.contains(&egui::ViewportCommand::Close), "{told:?}");
        assert!(!close(&mut h).contains(&egui::ViewportCommand::CancelClose), "and that close is let through");
    }

    /// A folder on this computer takes a file of more than one piece too, in one go.
    #[test]
    fn the_own_folder_takes_a_file_bigger_than_a_piece() {
        let root = std::env::temp_dir().join(format!("starbase-big-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = crate::localstore::LocalStore::with_data(root.clone(), root.join(".data"));
        let bytes: Vec<u8> = (0..10_000_000u32).map(|i| (i % 251) as u8).collect();
        let mut home = Home::with_store(crate::store::Backend(Rc::new(store)));
        home.uploads.add("", "film.mkv".into(), bytes.clone(), 7, false);
        let mut h = window(home);
        for _ in 0..600 {
            if !h.state().uploads.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            h.step();
        }
        assert_eq!((h.state().uploads.done(), h.state().uploads.failed()), (1, 0));
        assert!(std::fs::read(root.join("film.mkv")).unwrap() == bytes, "whole");
        let _ = std::fs::remove_dir_all(&root);
    }
}

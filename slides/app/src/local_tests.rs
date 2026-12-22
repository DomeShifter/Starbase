//! The desktop program's local files, tested natively: our window over a .pptx on disk, driven
//! through egui_kittest as shell_tests.rs drives the web window, with a fake clock for the quiet
//! moment before a save.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use deckcraft_ui_egui::SlideApp;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::localfile::{Folders, Link, LocalFile, NEW_NAME, temp_dir};
use crate::shell::{Drive, Saved};

struct Win {
    app: SlideApp,
    shell: crate::shell::Shell,
    link: Link,
}

type Clock = Rc<Cell<f64>>;

fn folders(dir: &Path) -> Folders {
    Folders { documents: dir.join("home/Documents/Starbase"), data: dir.join("home/data") }
}

/// The window on `file` (or a new presentation), as native.rs sets it up.
fn window(dir: &Path, file: Option<PathBuf>, clock: &Clock) -> Harness<'static, Win> {
    let store: Box<dyn crate::localfile::Store> = match file.clone() {
        Some(f) => Box::new(LocalFile::open(f)),
        None => Box::new(LocalFile::new_in(folders(dir).documents)),
    };
    let c = clock.clone();
    let link = Link::new(store, folders(dir)).with_clock(move || c.get());
    let mut app = crate::native::make_app(&link, deckcraft_ui_egui::Services::default(), file.is_none());
    if file.is_some() {
        assert!(link.open(&mut app), "{:?}", link.notice());
    }
    let win = Win { app, shell: crate::shell::Shell::default(), link };
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, w: &mut Win| {
            w.app.logic(ui.ctx());
            w.link.tick(&mut w.app, ui.ctx());
            w.shell.ui(&mut w.app, ui, Some(&w.link));
            w.app.ui(ui);
        },
        win,
    );
    egui_extras::install_image_loaders(&h.ctx);
    h.run_steps(3);
    h
}

fn slides(app: &SlideApp) -> usize {
    app.session.active().map_or(0, |d| d.doc.slides.len())
}

/// Lets the quiet moment pass, so the window saves by itself.
fn wait_and_save(h: &mut Harness<'static, Win>, clock: &Clock) {
    h.run_steps(2);
    clock.set(clock.get() + 3000.0);
    h.run_steps(3);
}

/// A .pptx with `n` slides, written to `path`.
fn deck(path: &Path, n: usize) {
    let mut app = SlideApp::new(deckcraft_engine::Session::new(), deckcraft_ui_egui::Services::default());
    app.run("file.new", json!({})).unwrap();
    for _ in 1..n {
        app.run("slide.new", json!({})).unwrap();
    }
    let doc = app.session.active().unwrap().doc.clone();
    std::fs::write(path, deckcraft_engine::cmd::file::save_bytes(&doc, "pptx").unwrap()).unwrap();
}

#[test]
fn a_new_presentation_is_a_named_pptx_in_documents_starbase_on_its_first_change() {
    let dir = temp_dir("new");
    let clock: Clock = Rc::default();
    let mut h = window(&dir, None, &clock);
    assert!(h.query_by_label("Untitled presentation").is_some(), "the title row");
    let docs = folders(&dir).documents;
    assert!(!docs.join(NEW_NAME).exists(), "nothing is written before a change");
    h.state_mut().app.run("slide.new", json!({})).unwrap();
    wait_and_save(&mut h, &clock);
    let saved = docs.join(NEW_NAME);
    let bytes = std::fs::read(&saved).unwrap_or_default();
    assert!(bytes.starts_with(b"PK"), "a PowerPoint (zip) file at {}", saved.display());
    assert_eq!(h.state().link.saved(), Saved::Done);
    assert!(h.query_by_label_contains("aved on this computer").is_some(), "the save chip says where it saved");
    assert_eq!(h.state().link.recent(), Vec::<PathBuf>::new(), "the open file isn't in its own recent list");
    let names: Vec<_> = std::fs::read_dir(&docs).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, [NEW_NAME], "one file, no .deckcraft, no temporary file");
}

#[test]
fn an_existing_file_opens_and_saves_back_to_itself() {
    let dir = temp_dir("open");
    let path = dir.join("Plan.pptx");
    deck(&path, 2);
    let clock: Clock = Rc::default();
    let mut h = window(&dir, Some(path.clone()), &clock);
    assert_eq!(slides(&h.state().app), 2);
    assert!(h.query_by_label("Plan").is_some(), "the name without .pptx");
    h.state_mut().app.run("slide.new", json!({})).unwrap();
    wait_and_save(&mut h, &clock);
    let again = window(&dir, Some(path.clone()), &clock);
    assert_eq!(slides(&again.state().app), 3, "the saved file has the new slide");
    assert_eq!(crate::localfile::recent(&folders(&dir)).first(), Some(&path), "on the recent list");
}

#[test]
fn a_file_changed_elsewhere_is_kept_and_ours_becomes_a_conflicted_copy() {
    let dir = temp_dir("conflict");
    let path = dir.join("Talk.pptx");
    deck(&path, 1);
    let clock: Clock = Rc::default();
    let mut h = window(&dir, Some(path.clone()), &clock);
    deck(&path, 4); // someone else saves a bigger one
    let theirs = std::fs::read(&path).unwrap();
    h.state_mut().app.run("slide.new", json!({})).unwrap();
    wait_and_save(&mut h, &clock);
    assert_eq!(std::fs::read(&path).unwrap(), theirs, "theirs is untouched");
    let copy = dir.join("Talk (conflicted copy).pptx");
    assert!(std::fs::read(&copy).unwrap_or_default().starts_with(b"PK"), "ours is kept beside it");
    assert_eq!(h.state().link.name(), "Talk (conflicted copy).pptx", "and is open now");
}

#[test]
fn a_deckcraft_file_is_never_saved() {
    let dir = temp_dir("deckcraft");
    let clock: Clock = Rc::default();
    let mut h = window(&dir, None, &clock);
    let save = h.state_mut().app.services.host_save.as_mut().unwrap();
    assert!(save("Talk.deckcraft", b"x", true).is_err(), "Starbase files stay .pptx");
    assert!(!folders(&dir).documents.join("Talk.deckcraft").exists());
}

#[test]
fn the_file_menu_has_open_recent_and_connect() {
    let dir = temp_dir("menu");
    let clock: Clock = Rc::default();
    let mut h = window(&dir, None, &clock);
    h.get_by_label("File").click();
    h.run_steps(3);
    for item in ["New presentation", "Open…", "Open recent", "Connect to a server…"] {
        // A row with a shortcut is named with it ("Open… Ctrl+O").
        assert!(h.query_by_label_contains(item).is_some(), "File › {item}");
    }
    assert!(h.query_by_label("Open from Starbase").is_none(), "the browser's wording is not here");
    let s = h.state_mut();
    s.shell.command(&mut s.app, Some(&s.link as &dyn Drive), "slides.connect", json!({})).unwrap();
    s.shell.command(&mut s.app, Some(&s.link as &dyn Drive), "slides.new", json!({})).unwrap();
    use crate::localfile::Request;
    assert_eq!(s.link.take_requests(), [Request::Connect, Request::New]);
}

// ---- Card 310: the folder icon by the title (a presentation on a Starbase server, and on this computer).
use egui::Event;

/// A pretend Starbase server for [`crate::serverfile::ServerDoc`]: answers by method and path,
/// remembers what was asked (with its If-Match). A move gives the file a new version, so a save
/// that still sends the old one is refused (409) as a real server would.
#[derive(Clone, Default)]
struct FakeServer {
    asked: Rc<std::cell::RefCell<Vec<(String, String, Option<String>)>>>,
    doc: Rc<Vec<u8>>,
    place: Rc<serde_json::Value>,
    listing: Rc<serde_json::Value>,
}

impl crate::serverfile::Api for FakeServer {
    fn call(&self, method: &str, path: &str, _body: Option<&[u8]>, if_match: Option<&str>) -> Result<starbase_connect::Reply, String> {
        // The shared move driver's calls must be absolute (a page under /docs/ or /slides/ resolves a
        // relative url to the HTML fallback, not the API); the app's own calls are made relative to the
        // connected server and are left alone.
        assert!(
            path.starts_with('/')
                || !(path.contains("/place") || path.contains("/move?") || path.starts_with("api/users") || path.starts_with("api/folders")),
            "relative url from the move driver: {path}"
        );
        let path = path.trim_start_matches('/');
        self.asked.borrow_mut().push((method.into(), path.into(), if_match.map(str::to_string)));
        let moved = self.asked.borrow().iter().any(|(m, p, _)| m == "POST" && p.contains("/move?"));
        let json = |status: u16, v: serde_json::Value| starbase_connect::Reply { status, body: v.to_string().into_bytes(), ..Default::default() };
        Ok(match (method, path) {
            ("GET", "api/files/abc") => starbase_connect::Reply {
                status: 200,
                etag: Some("v1".into()),
                name: Some("Report.pptx".into()),
                folder: Some("ada/Work/2026".into()),
                body: (*self.doc).clone(),
            },
            ("GET", "api/files/abc/place") => json(200, (*self.place).clone()),
            ("GET", "api/users") => json(200, json!([{ "username": "bob", "name": "Bob" }])),
            ("GET", "api/files") => json(200, (*self.listing).clone()),
            ("POST", p) if p.starts_with("api/files/abc/move?") => json(200, json!({ "name": "Report.pptx", "version": "v2" })),
            ("PUT", "api/files/abc") if if_match == Some(if moved { "v2" } else { "v1" }) => json(200, json!({ "version": "v3" })),
            ("PUT", _) => json(409, json!({ "error": "changed elsewhere" })),
            ("POST", _) => json(201, json!({ "id": "copy1", "name": "Report (1).pptx", "version": "c1" })),
            _ => json(404, json!({ "error": "no such thing" })),
        })
    }
}

fn place_json(text: &str, can_move: bool) -> serde_json::Value {
    json!({
        "text": text,
        "crumbs": text.split(" \u{203a} ").map(|c| json!({ "label": c })).collect::<Vec<_>>(),
        "can_move": can_move,
        "owner": "ada",
    })
}

fn listing() -> serde_json::Value {
    json!({
        "space": "ada",
        "files": [],
        "folders": ["ada", "ada/Work", "ada/Work/2026", "ada/Home", "~9/Holiday"],
        "folder_info": { "~9/Holiday": { "owner": "bob", "role": "editor" } },
        "shared": { "folders": ["~9/Holiday"] },
        "people": [{ "username": "bob", "name": "Bob" }]
    })
}

/// The window on the server presentation "Report.pptx" in ada/Work/2026.
fn server_window(name: &str, can_move: bool) -> (Harness<'static, Win>, FakeServer, Clock) {
    let dir = temp_dir(name);
    let path = dir.join("Report.pptx");
    deck(&path, 1);
    let fake = FakeServer {
        doc: Rc::new(std::fs::read(&path).unwrap()),
        place: Rc::new(place_json("My files \u{203a} Work \u{203a} 2026", can_move)),
        listing: Rc::new(listing()),
        ..Default::default()
    };
    starbase_design::ui::place_move::reset();
    let clock: Clock = Rc::default();
    let doc = crate::serverfile::ServerDoc::new(Box::new(fake.clone()), "abc", "Report.pptx");
    let c = clock.clone();
    let link = Link::new(Box::new(doc), folders(&dir)).with_clock(move || c.get());
    let mut app = crate::native::make_app(&link, deckcraft_ui_egui::Services::default(), false);
    assert!(link.open(&mut app), "{:?}", link.notice());
    let win = Win { app, shell: crate::shell::Shell::default(), link };
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, w: &mut Win| {
            w.app.logic(ui.ctx());
            w.link.tick(&mut w.app, ui.ctx());
            w.shell.ui(&mut w.app, ui, Some(&w.link));
            w.app.ui(ui);
        },
        win,
    );
    egui_extras::install_image_loaders(&h.ctx);
    h.run_steps(3);
    (h, fake, clock)
}

/// Presses at a control the shell named for the test hook (`slides:move:…`, `bar:place`).
fn press(h: &mut Harness<'static, Win>, name: &str) {
    let t = crate::shell::targets(&h.ctx);
    let at = t[name].as_array().unwrap_or_else(|| panic!("no {name} in {t}"));
    let pos = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    let ev = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([Event::PointerMoved(pos), ev(true), ev(false)]);
    h.run_steps(3);
}

fn place_state() -> serde_json::Value {
    starbase_design::ui::place_move::test_state()
}

#[test]
fn server_deck_folder_icon_opens_the_picker() {
    let (mut h, fake, _) = server_window("place_open", true);
    h.run_steps(3);
    assert_eq!(place_state()["place"], "My files \u{203a} Work \u{203a} 2026", "the place came from the server: {:?}", fake.asked.borrow());
    press(&mut h, "bar:place");
    h.run_steps(3);
    assert_eq!(place_state()["open"], true, "bar:place opens the Move picker");
    assert!(h.query_by_label_contains("Move here").is_some(), "the picker offers Move here");
}

#[test]
fn after_a_move_the_next_save_is_a_put_to_the_same_id() {
    let (mut h, fake, clock) = server_window("place_put", true);
    h.run_steps(3);
    press(&mut h, "bar:place");
    press(&mut h, "slides:move:back");
    press(&mut h, "slides:move:row:Home");
    press(&mut h, "slides:move:main");
    h.run_steps(3);
    assert!(fake.asked.borrow().iter().any(|(m, p, _)| m == "POST" && p.starts_with("api/files/abc/move?")), "moved: {:?}", fake.asked.borrow());
    h.state_mut().app.run("slide.new", json!({})).unwrap();
    wait_and_save(&mut h, &clock);
    let asked = fake.asked.borrow();
    let puts: Vec<_> = asked.iter().filter(|(m, _, _)| m == "PUT").collect();
    assert_eq!(
        puts.last().map(|p| (p.1.as_str(), p.2.as_deref())),
        Some(("api/files/abc", Some("v2"))),
        "a plain save of the same file after the move: {asked:?}"
    );
    assert!(!asked.iter().any(|(m, p, _)| m == "POST" && p.starts_with("api/files?")), "after a move the save never becomes a copy: {asked:?}");
}

#[test]
fn a_viewer_clicking_the_folder_icon_gets_no_move_here() {
    let (mut h, _, _) = server_window("place_viewer", false);
    h.run_steps(3);
    press(&mut h, "bar:place");
    assert_eq!(place_state()["open"], false);
    assert!(h.query_by_label_contains("Move here").is_none(), "a viewer is never offered Move here");
}

#[test]
fn another_owners_folder_asks_change_who_owns_it_first() {
    let (mut h, fake, _) = server_window("place_owner", true);
    h.run_steps(3);
    press(&mut h, "bar:place");
    press(&mut h, "slides:move:back");
    press(&mut h, "slides:move:row:Holiday (shared by Bob)");
    press(&mut h, "slides:move:main");
    assert!(h.query_by_label_contains("Change who owns it?").is_some(), "the owner question shows first");
    assert!(!fake.asked.borrow().iter().any(|(m, p, _)| m == "POST" && p.contains("/move?")), "no move before the answer");
}

#[test]
fn a_file_on_this_computer_says_this_computer_documents() {
    let dir = temp_dir("place_local");
    let docs = dir.join("home/Documents");
    std::fs::create_dir_all(&docs).unwrap();
    let path = docs.join("Letter.pptx");
    deck(&path, 1);
    starbase_design::ui::place_move::reset();
    let clock: Clock = Rc::default();
    let mut h = window(&dir, Some(path), &clock);
    h.run_steps(3);
    assert!(h.query_by_label("Where this file is: This computer \u{203a} Documents").is_some(), "{}", place_state());
    press(&mut h, "bar:place");
    assert_eq!(place_state()["open"], false, "no Move for a file on this computer");
}

/// Card 418: a damaged file is not written over (the empty presentation left on the page is a
/// `.deckcraft`, which is never saved).
#[test]
fn desktop_deck_that_does_not_open_is_never_written_over() {
    let dir = temp_dir("damaged");
    let path = dir.join("Talk.pptx");
    deck(&path, 3);
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    let before = std::fs::read(&path).unwrap();
    let clock: Clock = Rc::default();
    let c = clock.clone();
    let link = Link::new(Box::new(LocalFile::open(path.clone())), folders(&dir)).with_clock(move || c.get());
    let mut app = crate::native::make_app(&link, deckcraft_ui_egui::Services::default(), false);
    assert!(!link.open(&mut app), "control: it does not open");
    let _ = app.run("slide.new", json!({}));
    link.save_now(&mut app);
    assert!(std::fs::read(&path).unwrap() == before, "the file was written over");
}

/// Card 349: windows that make a file of the same name at the same moment each get their own.
#[test]
fn desktop_new_decks_made_at_once_never_share_a_name() {
    use crate::localfile::Store;
    for round in 0..5 {
        let dir = temp_dir(&format!("at-once-{round}"));
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|s| {
            for n in 0..8 {
                let (dir, start) = (dir.clone(), &start);
                s.spawn(move || {
                    let mut f = LocalFile::new_in(dir);
                    start.wait();
                    f.write(NEW_NAME, format!("window {n}").as_bytes()).unwrap();
                });
            }
        });
        let made: std::collections::BTreeSet<Vec<u8>> =
            std::fs::read_dir(&dir).unwrap().map(|e| std::fs::read(e.unwrap().path()).unwrap()).collect();
        assert_eq!(made.len(), 8, "every window's content is in a file of its own");
    }
}

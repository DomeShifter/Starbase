//! The desktop program's local mode, tested natively: our window over a file on disk, driven
//! through egui_kittest as shell_tests.rs drives the web window, with a fake clock for the quiet
//! moment before a save.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui::Event;
use egui_kittest::Harness;
use serde_json::json;
use wordcraft_ui_egui::{Services, WordApp};

use crate::localfile::{Folders, Link, LocalFile, Saved, temp_dir};

struct Win {
    app: WordApp,
    shell: crate::shell::Shell,
    link: Link,
    /// The window title last sent (native.rs's `keep_title`).
    title: String,
    /// Each frame's window titles, in the order sent, for frames that sent any.
    titles: Vec<Vec<String>>,
}

/// A clock the test moves on by hand (milliseconds).
type Clock = Rc<Cell<f64>>;

fn folders(dir: &Path) -> Folders {
    Folders { documents: dir.join("home/Documents/Starbase"), data: dir.join("home/data") }
}

/// The window on `file` (or a new document), as native.rs sets it up.
fn window(dir: &Path, file: Option<PathBuf>, clock: &Clock) -> Harness<'static, Win> {
    window_sized(dir, file, clock, 1400.0)
}

/// [`window`], `width` points wide.
fn window_sized(dir: &Path, file: Option<PathBuf>, clock: &Clock, width: f32) -> Harness<'static, Win> {
    let store: Box<dyn crate::localfile::Store> = match file.clone() {
        Some(f) => Box::new(LocalFile::open(f)),
        None => Box::new(LocalFile::new_in(folders(dir).documents)),
    };
    window_store(dir, store, file.is_some(), clock, width)
}

/// The window on any [`crate::localfile::Store`] (a server document in the card 310 tests).
fn window_store(dir: &Path, store: Box<dyn crate::localfile::Store>, open: bool, clock: &Clock, width: f32) -> Harness<'static, Win> {
    let c = clock.clone();
    let link = Link::new(store, folders(dir)).with_clock(move || c.get());
    let mut app = crate::native::make_app(&link, Services::default(), None);
    app.ui.language = "en".into();
    if open {
        assert!(link.open(&mut app), "{:?}", link.notice());
    }
    let win = Win { app, shell: crate::shell::Shell::default(), link, title: String::new(), titles: Vec::new() };
    let mut h = Harness::builder().with_size(egui::vec2(width, 900.0)).build_ui_state(
        |ui, w: &mut Win| {
            egui_extras::install_image_loaders(ui.ctx());
            crate::native::work(&mut w.app, &mut w.shell, &w.link, ui.ctx());
            crate::native::draw(&mut w.app, &mut w.shell, &w.link, ui);
            crate::native::keep_title(ui.ctx(), &crate::native::title(Some(&w.link.name())), &mut w.title);
        },
        win,
    );
    steps(&mut h, 6);
    h
}

fn steps(h: &mut Harness<'static, Win>, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        let ctx = h.ctx.clone();
        crate::native::drops(&h.state().link, &mut raw);
        h.state_mut().app.raw_input_hook(&ctx, &mut raw);
        *h.input_mut() = raw;
        h.step();
        let titles: Vec<String> = h
            .output()
            .viewport_output
            .values()
            .flat_map(|v| &v.commands)
            .filter_map(|c| match c {
                egui::ViewportCommand::Title(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        if !titles.is_empty() {
            h.state_mut().titles.push(titles);
        }
    }
}

fn type_text(h: &mut Harness<'static, Win>, text: &str) {
    h.input_mut().events.push(Event::Text(text.into()));
    steps(h, 3);
}

/// Lets the quiet moment pass, so the window saves by itself.
fn wait_for_save(h: &mut Harness<'static, Win>, clock: &Clock) {
    clock.set(clock.get() + 3000.0);
    steps(h, 3);
}

fn body_text(h: &Harness<'static, Win>) -> String {
    h.state().app.session.doc.plain_text(wordcraft_doc::StoryRef::Body)
}

/// A Word file holding `text`, as another program would leave it.
fn fixture(path: &Path, text: &str) {
    fixture_zoomed(path, text, None);
}

/// [`fixture`], saved at `zoom` per cent (Word's `w:zoom`).
fn fixture_zoomed(path: &Path, text: &str, zoom: Option<u32>) {
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default())), Services::default());
    app.run("text.insert", json!({ "text": text })).unwrap();
    app.session.doc.settings.zoom = zoom.map(|percent| wordcraft_doc::Zoom { percent, fit: None });
    let bytes = wordcraft_engine::io::save_bytes_with("fixture.docx", &app.session.doc, None, &Default::default()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn typing_saves_back_to_the_file_and_reopening_shows_it() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("Letter.docx");
    fixture(&path, "Fixture text");
    let clock = Clock::default();
    let mut h = window(&dir, Some(path.clone()), &clock);
    assert!(body_text(&h).contains("Fixture text"));
    assert_eq!(h.state().link.name(), "Letter.docx");
    type_text(&mut h, "Typed here ");
    assert!(h.state().app.session.dirty);
    let before = std::fs::read(&path).unwrap();
    wait_for_save(&mut h, &clock);
    assert_eq!(h.state().link.saved(), Saved::Done);
    assert!(!h.state().app.session.dirty);
    assert_ne!(std::fs::read(&path).unwrap(), before, "the file was written");
    // Nothing else beside it: no temporary file, no copy.
    assert_eq!(files_in(&dir), ["Letter.docx", "home"]);
    let again = window(&dir, Some(path), &clock);
    let text = body_text(&again);
    assert!(text.contains("Typed here") && text.contains("Fixture text"), "{text:?}");
    // The file is in the recent list.
    assert_eq!(crate::localfile::recent(&folders(&dir)).first(), Some(&dir.join("Letter.docx")));
}

#[test]
fn a_file_changed_by_another_program_is_kept_and_ours_saved_as_a_copy() {
    let dir = temp_dir("conflict");
    let path = dir.join("Report.docx");
    fixture(&path, "Original");
    let clock = Clock::default();
    let mut h = window(&dir, Some(path.clone()), &clock);
    type_text(&mut h, "Mine ");
    // Another program saves the file meanwhile.
    fixture(&path, "Someone else's much longer version of the report");
    let theirs = std::fs::read(&path).unwrap();
    wait_for_save(&mut h, &clock);
    assert_eq!(std::fs::read(&path).unwrap(), theirs, "never overwritten");
    let name = h.state().link.name();
    assert_eq!(name, "Report (conflicted copy).docx");
    assert!(h.state().link.notice().is_some_and(|n| n.contains("changed elsewhere")));
    assert_eq!(files_in(&dir).len(), 3, "the file, our copy, and home");
    let copy = window(&dir, Some(dir.join(&name)), &clock);
    assert!(body_text(&copy).contains("Mine"));
    // Later saves go on to the copy.
    type_text(&mut h, "More ");
    wait_for_save(&mut h, &clock);
    assert_eq!(h.state().link.name(), name);
    assert_eq!(std::fs::read(&path).unwrap(), theirs);
}

#[test]
fn a_new_document_is_made_in_documents_starbase_on_its_first_save() {
    let dir = temp_dir("newdoc");
    let clock = Clock::default();
    let mut h = window(&dir, None, &clock);
    assert_eq!(h.state().link.name(), "");
    type_text(&mut h, "Shopping list");
    wait_for_save(&mut h, &clock);
    assert_eq!(h.state().link.saved(), Saved::Done);
    let docs = folders(&dir).documents;
    assert_eq!(files_in(&docs), ["Shopping list.docx"]);
    assert_eq!(crate::native::title(Some(&h.state().link.name())), "Shopping list - Starbase Docs");
    assert_eq!(crate::localfile::recent(&folders(&dir)), [docs.join("Shopping list.docx")]);
}

/// File › Make a copy on this computer: what isn't saved yet is saved first, then "Copy of
/// <name>" is made beside the file and opened in a window of its own.
#[test]
fn make_a_copy_copies_the_file_beside_it_and_opens_the_copy() {
    use crate::localfile::Request;
    let dir = temp_dir("makecopy");
    let path = dir.join("Letter.docx");
    fixture(&path, "Dear Sam");
    let clock = Clock::default();
    let mut h = window(&dir, Some(path.clone()), &clock);
    type_text(&mut h, "Unsaved ");
    {
        let Win { app, shell, link, .. } = h.state_mut();
        assert_eq!(shell.test_command(app, Some(link), "stardocs.makeCopy", json!({})), Ok(json!(true)));
    }
    steps(&mut h, 2);
    let copy = dir.join("Copy of Letter.docx");
    assert_eq!(h.state().link.take_requests(), [Request::Open(copy.clone())]);
    assert!(!h.state().app.session.dirty, "saved first");
    assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&path).unwrap(), "the copy is the saved file");
    let again = window(&dir, Some(copy), &clock);
    assert!(body_text(&again).contains("Unsaved"), "with what was typed");
    assert_eq!(h.state().link.name(), "Letter.docx", "this window keeps the document itself");
    // A second copy doesn't overwrite the first.
    let Win { app, shell, link, .. } = h.state_mut();
    shell.test_command(app, Some(link), "stardocs.makeCopy", json!({})).unwrap();
    assert_eq!(link.take_requests(), [Request::Open(dir.join("Copy of Letter (2).docx"))]);
}

#[test]
fn there_is_no_share_button_for_a_local_document() {
    use egui_kittest::kittest::Queryable;
    let dir = temp_dir("share");
    let clock = Clock::default();
    let h = window(&dir, None, &clock);
    assert!(h.query_by_label("Share").is_none());
}

/// Starbase makes no connection by default (docs/privacy.md): launching starts no update check,
/// and Help offers the check (off) and Check for updates now.
#[test]
fn no_update_check_starts_at_launch() {
    use egui_kittest::kittest::{NodeT, Queryable};
    let dir = temp_dir("updates");
    let clock = Clock::default();
    let mut h = window(&dir, None, &clock);
    steps(&mut h, 10);
    assert_eq!(h.state().app.update_checks_started(), 0, "no update check at launch");
    h.get_by_label("Help").click();
    steps(&mut h, 3);
    let by = egui_kittest::kittest::By::new();
    let rows: Vec<String> = h.query_all(by).filter_map(|n| n.accesskit_node().label().map(|l| l.trim().to_string())).collect();
    assert!(rows.iter().any(|l| l == "Check for updates"), "{rows:?}");
    assert!(rows.iter().any(|l| l == "Check for updates now"), "{rows:?}");
    assert_eq!(h.state().app.update_checks_started(), 0, "opening Help starts nothing");
}

/// WordCraft names the window "<name> - WordCraft" whenever its title changes (opening, the
/// first change after a save); the window keeps ours, sent after it in the same frame.
#[test]
fn the_window_title_is_ours_not_wordcrafts() {
    let dir = temp_dir("title");
    let path = dir.join("letter.docx");
    fixture(&path, "Dear Sam");
    let clock = Clock::default();
    let mut h = window(&dir, Some(path), &clock);
    type_text(&mut h, "Hello ");
    wait_for_save(&mut h, &clock);
    type_text(&mut h, "again ");
    let titles = &h.state().titles;
    assert!(titles.iter().flatten().any(|t| t.ends_with("- WordCraft")), "WordCraft sent no title of its own: {titles:?}");
    for frame in titles {
        assert_eq!(frame.last().map(String::as_str), Some("letter - Starbase Docs"), "{titles:?}");
    }
}

/// A file saved at 146 % (python-docx's template) opens at 100 % when the page fits the window,
/// as Google Docs opens every document, and at the page's width when it doesn't.
#[test]
fn a_document_opens_at_100_percent_or_the_page_width() {
    let dir = temp_dir("zoom");
    let path = dir.join("zoomed.docx");
    fixture_zoomed(&path, "Big", Some(146));
    let clock = Clock::default();
    let h = window_sized(&dir, Some(path.clone()), &clock, 1400.0);
    let v = &h.state().app.session.view;
    assert_eq!((v.zoom, v.fit.as_str()), (1.0, ""));
    // A US Letter page is 816 px wide at 100 %: it doesn't fit 700.
    let narrow = window_sized(&dir, Some(path), &clock, 700.0);
    assert_eq!(narrow.state().app.session.view.fit, "pageWidth");
    // A zoom the user picks stays.
    let mut h = h;
    h.state_mut().app.run("view.zoom", json!({ "value": 150 })).unwrap();
    steps(&mut h, 3);
    assert_eq!(h.state().app.session.view.zoom, 1.5);
}

/// Calibri and Cambria are drawn in the bundled Carlito and Caladea (their widths) on a computer
/// without them, not in a fallback serif.
#[test]
fn calibri_and_cambria_resolve_to_carlito_and_caladea() {
    crate::bundled_fonts::add();
    let db = wordcraft_fonts::FontDb::global();
    for (font, twin) in [("Calibri", "Carlito"), ("Cambria", "Caladea")] {
        assert!(db.has_family(twin), "{twin} isn't loaded");
        if db.has_family(font) {
            continue; // the real font is installed here: it is used, as it should be
        }
        for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
            let r = wordcraft_fonts::word::resolve(font, bold, italic);
            assert_eq!(r.face.get().family, twin, "{font} bold={bold} italic={italic}");
            assert!(!r.synth_bold && !r.synth_italic, "{font}: {twin} has its own bold and italic faces");
        }
    }
}

#[test]
fn the_command_line_opens_local_files_or_a_server_document() {
    use crate::native::{Args, parse_args};
    let os = |v: &[&str]| v.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
    let a = parse_args(os(&["--server-file", "abc123", "--name", "Report.docx"])).unwrap();
    assert_eq!(a.server_file, Some(("abc123".to_string(), "Report.docx".to_string())));
    assert!(a.files.is_empty());
    let a = parse_args(os(&["--name", "N.docx", "--server-file", "x"])).unwrap();
    assert_eq!(a.server_file, Some(("x".to_string(), "N.docx".to_string())), "in either order");
    // Absolute on every system (`/tmp/a.docx` isn't on Windows, where it gains a drive letter).
    let (f1, f2) = (std::env::temp_dir().join("a.docx"), std::env::temp_dir().join("b.odt"));
    let a = parse_args(vec![f1.clone().into_os_string(), f2.clone().into_os_string()]).unwrap();
    assert_eq!(a.files, vec![f1, f2]);
    assert_eq!(parse_args(os(&["--version"])).unwrap(), Args { version: true, ..Default::default() });
    assert!(parse_args(os(&["--server-file"])).is_err(), "needs an id");
    assert!(parse_args(os(&["--server-file", ""])).is_err());
    assert!(parse_args(os(&["--bogus"])).is_err());
}

#[test]
fn a_first_start_sizes_the_window_to_80_percent_of_the_screen() {
    use crate::native::first_size;
    assert_eq!(first_size(egui::vec2(1920.0, 1080.0)), egui::vec2(1536.0, 864.0));
    // A small laptop screen: 80 %, never under the smallest size, never over the screen.
    assert!((first_size(egui::vec2(1366.0, 768.0)) - egui::vec2(1092.8, 614.4)).length() < 0.01);
    assert_eq!(first_size(egui::vec2(700.0, 500.0)), egui::vec2(640.0, 480.0));
    assert_eq!(first_size(egui::vec2(600.0, 400.0)), egui::vec2(600.0, 400.0));
}

// ---- Card 310: the folder icon by the title (a document on a Starbase server, and on this computer).
use egui_kittest::kittest::Queryable as _;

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
                name: Some("Report.docx".into()),
                folder: Some("ada/Work/2026".into()),
                body: (*self.doc).clone(),
            },
            ("GET", "api/files/abc/place") => json(200, (*self.place).clone()),
            ("GET", "api/users") => json(200, json!([{ "username": "bob", "name": "Bob" }])),
            ("GET", "api/files") => json(200, (*self.listing).clone()),
            ("POST", p) if p.starts_with("api/files/abc/move?") => json(200, json!({ "name": "Report.docx", "version": "v2" })),
            ("PUT", "api/files/abc") if if_match == Some(if moved { "v2" } else { "v1" }) => json(200, json!({ "version": "v3" })),
            ("PUT", _) => json(409, json!({ "error": "changed elsewhere" })),
            ("POST", _) => json(201, json!({ "id": "copy1", "name": "Report (1).docx", "version": "c1" })),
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

/// The window on the server document "Report.docx" in ada/Work/2026.
fn server_window(name: &str, can_move: bool) -> (Harness<'static, Win>, FakeServer, Clock) {
    let dir = temp_dir(name);
    let path = dir.join("Report.docx");
    fixture(&path, "Server text");
    let fake = FakeServer {
        doc: Rc::new(std::fs::read(&path).unwrap()),
        place: Rc::new(place_json("My files \u{203a} Work \u{203a} 2026", can_move)),
        listing: Rc::new(listing()),
        ..Default::default()
    };
    starbase_design::ui::place_move::reset();
    let clock = Clock::default();
    let doc = crate::serverfile::ServerDoc::new(Box::new(fake.clone()), "abc", "Report.docx");
    let h = window_store(&dir, Box::new(doc), true, &clock, 1280.0);
    (h, fake, clock)
}

/// Presses at a control the shell named for the test hook (`docs:move:…`, `bar:place`).
fn press(h: &mut Harness<'static, Win>, name: &str) {
    let t = crate::shell::targets(&h.ctx);
    let at = t[name].as_array().unwrap_or_else(|| panic!("no {name} in {t}"));
    let pos = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    let ev = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([Event::PointerMoved(pos), ev(true), ev(false)]);
    steps(h, 3);
}

fn place_state() -> serde_json::Value {
    starbase_design::ui::place_move::test_state()
}

#[test]
fn server_doc_folder_icon_opens_the_picker() {
    let (mut h, fake, _) = server_window("place_open", true);
    steps(&mut h, 3);
    assert_eq!(place_state()["place"], "My files \u{203a} Work \u{203a} 2026", "the place came from the server: {:?}", fake.asked.borrow());
    press(&mut h, "bar:place");
    steps(&mut h, 3);
    assert_eq!(place_state()["open"], true, "bar:place opens the Move picker");
    assert!(h.query_by_label_contains("Move here").is_some(), "the picker offers Move here");
}

#[test]
fn after_a_move_the_next_save_is_a_put_to_the_same_id() {
    let (mut h, fake, clock) = server_window("place_put", true);
    steps(&mut h, 3);
    press(&mut h, "bar:place");
    steps(&mut h, 3);
    press(&mut h, "docs:move:back");
    press(&mut h, "docs:move:row:Home");
    press(&mut h, "docs:move:main");
    steps(&mut h, 3);
    assert!(fake.asked.borrow().iter().any(|(m, p, _)| m == "POST" && p.starts_with("api/files/abc/move?")), "moved: {:?}", fake.asked.borrow());
    h.state_mut().app.run("text.insert", json!({ "text": "After the move " })).unwrap();
    steps(&mut h, 2);
    wait_for_save(&mut h, &clock);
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
    steps(&mut h, 3);
    press(&mut h, "bar:place");
    steps(&mut h, 3);
    assert_eq!(place_state()["open"], false);
    assert!(h.query_by_label_contains("Move here").is_none(), "a viewer is never offered Move here");
}

#[test]
fn another_owners_folder_asks_change_who_owns_it_first() {
    let (mut h, fake, _) = server_window("place_owner", true);
    steps(&mut h, 3);
    press(&mut h, "bar:place");
    steps(&mut h, 3);
    press(&mut h, "docs:move:back");
    press(&mut h, "docs:move:row:Holiday (shared by Bob)");
    press(&mut h, "docs:move:main");
    assert!(h.query_by_label_contains("Change who owns it?").is_some(), "the owner question shows first");
    assert!(!fake.asked.borrow().iter().any(|(m, p, _)| m == "POST" && p.contains("/move?")), "no move before the answer");
}

#[test]
fn a_file_on_this_computer_says_this_computer_documents() {
    let dir = temp_dir("place_local");
    let docs = dir.join("home/Documents");
    std::fs::create_dir_all(&docs).unwrap();
    let path = docs.join("Letter.docx");
    fixture(&path, "Local text");
    starbase_design::ui::place_move::reset();
    let clock = Clock::default();
    let mut h = window_sized(&dir, Some(path), &clock, 1280.0);
    steps(&mut h, 3);
    assert!(h.query_by_label("Where this file is: This computer \u{203a} Documents").is_some(), "{}", place_state());
    press(&mut h, "bar:place");
    assert_eq!(place_state()["open"], false, "no Move for a file on this computer");
}

// ---- card 458: a window saves only its own document
#[path = "own_window_tests.rs"]
mod own_window;

// ---- card 457: every type the Open window offers
#[path = "types_window_tests.rs"]
mod types_window;

// ---- a file that does not open, and new names (cards 418 and 349)

/// The window as the program starts it on `file`, whether or not that opens.
fn started_on(dir: &Path, file: &Path, clock: &Clock) -> Harness<'static, Win> {
    let mut h = window_store(dir, Box::new(LocalFile::open(file.to_path_buf())), false, clock, 1400.0);
    let w = h.state_mut();
    w.link.open(&mut w.app);
    steps(&mut h, 3);
    h
}

/// What is typed is in a new document, and `file` is as it was, byte for byte.
fn typing_goes_to_a_new_document(h: &mut Harness<'static, Win>, dir: &Path, file: &Path, clock: &Clock, what: &str) {
    let before = std::fs::read(file).unwrap();
    type_text(h, "Shopping list");
    assert!(body_text(h).contains("Shopping list"), "{what}: the typing did not reach the page");
    wait_for_save(h, clock);
    assert!(std::fs::read(file).unwrap() == before, "{what}: the file was written over");
    let docs = folders(dir).documents;
    assert!(docs.exists(), "{what}: the typing was not saved: {:?}", h.state().link.saved());
    assert_eq!(files_in(&docs), ["Shopping list.docx"], "{what}");
    let again = window(dir, Some(docs.join("Shopping list.docx")), clock);
    assert!(body_text(&again).contains("Shopping list"), "{what}");
}

#[test]
fn desktop_file_that_does_not_open_is_never_written_over() {
    for what in ["cut", "text"] {
        let dir = temp_dir(&format!("damaged-{what}"));
        let path = dir.join("Report.docx");
        fixture(&path, "Everything I wrote this year");
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, if what == "cut" { &whole[..whole.len() / 2] } else { b"Just some notes, not a Word file.\n" }).unwrap();
        let clock = Clock::default();
        let mut h = started_on(&dir, &path, &clock);
        let said = h.state().link.notice().unwrap_or_default();
        assert!(said.contains("Report.docx"), "{what}: it says which file did not open: {said:?}");
        typing_goes_to_a_new_document(&mut h, &dir, &path, &clock, what);
    }
}

/// Docs opened empty, then File › Open on a damaged file: the usual way to meet one.
#[test]
fn desktop_blank_window_says_which_file_did_not_open() {
    let dir = temp_dir("damaged-blank");
    let path = dir.join("Report.docx");
    std::fs::write(&path, b"Just some notes, not a Word file.\n").unwrap();
    let clock = Clock::default();
    let mut h = window(&dir, None, &clock);
    let w = h.state_mut();
    assert!(crate::native::open_here(&mut w.app, &mut w.link, path.clone(), &folders(&dir)));
    steps(&mut h, 3);
    assert!(h.query_by_label_contains("Couldn't open \"Report.docx\"").is_some(), "nothing on the page: {:?}", h.state().link.notice());
    typing_goes_to_a_new_document(&mut h, &dir, &path, &clock, "blank window");
}

/// A Word file that needs the password "pw".
fn locked(path: &Path) {
    let doc = wordcraft_doc::Document::from_text("Secret");
    std::fs::write(path, wordcraft_engine::io::save_bytes_with("a.docx", &doc, Some("pw"), &Default::default()).unwrap()).unwrap();
}

#[test]
fn desktop_locked_file_is_never_written_over_after_cancel() {
    let dir = temp_dir("locked-cancel");
    let path = dir.join("Diary.docx");
    locked(&path);
    let before = std::fs::read(&path).unwrap();
    let clock = Clock::default();
    let mut h = started_on(&dir, &path, &clock);
    assert!(h.state().app.dialog.is_some(), "control: the password is asked for");
    // Ctrl+S reaches the link while the question is open.
    let w = h.state_mut();
    w.link.save_now(&mut w.app);
    steps(&mut h, 2);
    assert!(std::fs::read(&path).unwrap() == before, "saved while the password was asked for");
    h.state_mut().app.dialog = None; // Cancel
    steps(&mut h, 3);
    typing_goes_to_a_new_document(&mut h, &dir, &path, &clock, "cancelled");
}

#[test]
fn desktop_locked_file_is_edited_once_its_password_was_right() {
    let dir = temp_dir("locked-right");
    let path = dir.join("Diary.docx");
    locked(&path);
    let before = std::fs::read(&path).unwrap();
    let clock = Clock::default();
    let mut h = started_on(&dir, &path, &clock);
    // The question's OK button.
    let data = wordcraft_engine::cmd::insert::base64_encode(&before);
    let app = &mut h.state_mut().app;
    app.execute("file.open", json!({ "path": "Diary.docx", "data": data, "password": "pw" })).unwrap();
    app.dialog = None;
    steps(&mut h, 3);
    assert!(body_text(&h).contains("Secret"));
    assert_eq!(h.state().link.location(), Some(path.clone()));
    type_text(&mut h, "More ");
    wait_for_save(&mut h, &clock);
    assert_eq!(h.state().link.saved(), Saved::Done);
    assert!(std::fs::read(&path).unwrap() != before, "saved in the file itself");
    assert!(!folders(&dir).documents.exists(), "and nowhere else");
}

/// Windows that make a file of the same name at the same moment: every one gets its own.
#[test]
fn desktop_new_files_made_at_once_never_share_a_name() {
    use crate::localfile::Store;
    for round in 0..5 {
        for copy in [false, true] {
            let dir = temp_dir(&format!("at-once-{round}-{copy}"));
            let start = std::sync::Barrier::new(8);
            let made: Vec<(PathBuf, Vec<u8>)> = std::thread::scope(|s| {
                let all: Vec<_> = (0..8)
                    .map(|n| {
                        let (dir, start) = (dir.clone(), &start);
                        s.spawn(move || {
                            let bytes = format!("window {n}").into_bytes();
                            let mut f = LocalFile::new_in(dir);
                            start.wait();
                            if copy {
                                f.keep_copy("Notes.docx", &bytes).unwrap()
                            } else {
                                f.write("Notes.docx", &bytes).unwrap()
                            }
                            (f.location().unwrap(), bytes)
                        })
                    })
                    .collect();
                all.into_iter().map(|t| t.join().unwrap()).collect()
            });
            for (path, bytes) in &made {
                assert_eq!(&std::fs::read(path).unwrap(), bytes, "{}: another window's content", path.display());
            }
            assert_eq!(files_in(&dir).len(), 8, "one file each, nothing left behind");
        }
    }
}

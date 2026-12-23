//! Card 458 on the desktop: the window saves only its own document into its file. Another one that
//! the engine puts in front (its New and Open keys, a dropped file, mail merge) never lands there.
use super::*;
use crate::localfile::Request;
use starbase_design::own_doc::{DROPPED_PICTURE, NO_MERGE_HERE, NOT_FOR_DOCS, READ_AGAIN};
use wordcraft_ui_egui::{FileDialogAnswer, FileDialogRequest};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn words(path: &Path) -> String {
    let doc = wordcraft_engine::io::open_bytes("a.docx", &std::fs::read(path).unwrap()).unwrap();
    doc.plain_text(wordcraft_doc::StoryRef::Body).trim().to_string()
}

/// A window on "Report.docx" in a folder of its own.
fn report(tag: &str) -> (Harness<'static, Win>, PathBuf, PathBuf, Clock) {
    let dir = temp_dir(&format!("own-{tag}"));
    let path = dir.join("Report.docx");
    fixture(&path, "Report");
    let clock = Clock::default();
    let h = window(&dir, Some(path.clone()), &clock);
    (h, dir, path, clock)
}

fn press_key(h: &mut Harness<'static, Win>, key: egui::Key, modifiers: egui::Modifiers) {
    let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    h.input_mut().events.extend([ev(true), ev(false)]);
    steps(h, 3);
}

const CTRL: egui::Modifiers = egui::Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };
const CTRL_ALT: egui::Modifiers = egui::Modifiers { alt: true, ..CTRL };

fn open_documents(h: &Harness<'static, Win>) -> usize {
    h.state().app.session.documents().len()
}

fn notice(h: &Harness<'static, Win>) -> String {
    h.state().link.notice().unwrap_or_default()
}

/// The engine opens "Other.docx" beside Report, as its own Open does.
fn engine_opens_another(h: &mut Harness<'static, Win>, dir: &Path) {
    let other = dir.join("Other.docx");
    fixture(&other, "Other");
    h.state_mut().app.run("file.open", json!({ "path": other.to_string_lossy() })).unwrap();
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn drop_file(h: &mut Harness<'static, Win>, dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(path.clone())));
    steps(h, 3);
    path
}

#[test]
fn desktop_new_and_open_keys_never_change_the_open_file() {
    for (what, key, modifiers, asked) in [
        ("ctrl-n", egui::Key::N, CTRL, Request::New),
        ("ctrl-o", egui::Key::O, CTRL, Request::Pick),
        ("ctrl-f12", egui::Key::F12, CTRL, Request::Pick),
        ("ctrl-alt-f2", egui::Key::F2, CTRL_ALT, Request::Pick),
    ] {
        let (mut h, dir, path, clock) = report(what);
        let before = std::fs::read(&path).unwrap();
        press_key(&mut h, key, modifiers);
        h.state_mut().app.dialog = None;
        // What the person types next, wherever it goes, saved by itself.
        type_text(&mut h, "Typed ");
        wait_for_save(&mut h, &clock);
        assert_eq!(words(&path), "Typed Report", "{what}: Report's file");
        assert!(std::fs::read(&path).unwrap() != before, "{what}: control: something was saved");
        assert_eq!(h.state().link.take_requests(), [asked], "{what}: it asks for the program's own");
        assert_eq!(open_documents(&h), 1, "{what}");
        assert_eq!(files_in(&dir), ["Report.docx", "home"], "{what}");
    }
}

#[test]
fn desktop_another_document_is_never_saved_into_the_open_file() {
    for made in ["new", "open"] {
        let (mut h, dir, path, clock) = report(&format!("made-{made}"));
        type_text(&mut h, "Last words ");
        assert!(h.state().app.session.dirty, "{made}: control: typed, not saved");
        if made == "new" {
            h.state_mut().app.run("file.new", json!({})).unwrap();
            h.state_mut().app.run("text.insert", json!({ "text": "New" })).unwrap();
        } else {
            engine_opens_another(&mut h, &dir);
            h.state_mut().app.run("text.insert", json!({ "text": "More " })).unwrap();
        }
        assert!(!body_text(&h).contains("Report"), "{made}: control: the engine put the other one in front");
        steps(&mut h, 3);
        wait_for_save(&mut h, &clock);
        assert_eq!(words(&path), "Last words Report", "{made}: the file has its own document, with its last typing");
        assert_eq!(body_text(&h).trim(), "Last words Report", "{made}: and so has the page");
        assert_eq!(open_documents(&h), 1, "{made}: the other one is closed");
        assert_eq!(notice(&h), NO_MERGE_HERE, "{made}");
        if made == "open" {
            assert_eq!(words(&dir.join("Other.docx")), "Other", "its own file is as it was");
        }
    }
}

/// Ctrl+S, or closing the window, in the moment the other document is in front.
#[test]
fn desktop_a_save_at_once_saves_the_files_own() {
    let (mut h, dir, path, _) = report("at-once");
    type_text(&mut h, "Last words ");
    engine_opens_another(&mut h, &dir);
    let w = h.state_mut();
    w.link.save_now(&mut w.app);
    assert_eq!(words(&path), "Last words Report");
    assert!(!w.link.unsaved(&w.app));
}

/// Closing the window asks [`Link::unsaved`] right after the link's work: it means the file's own.
#[test]
fn desktop_typing_behind_another_document_counts_as_unsaved() {
    let (mut h, dir, ..) = report("behind");
    type_text(&mut h, "Last words ");
    engine_opens_another(&mut h, &dir);
    let ctx = h.ctx.clone();
    let w = h.state_mut();
    assert!(!w.app.session.dirty, "control: the other one in front has nothing to save");
    w.link.tick(&mut w.app, &ctx);
    assert!(w.link.unsaved(&w.app));
}

/// A document the page itself makes while it draws is gone in the same frame: nothing is typed in it.
#[test]
fn desktop_another_document_is_gone_when_the_window_is_drawn() {
    let (mut h, dir, ..) = report("drawn");
    engine_opens_another(&mut h, &dir);
    let ctx = h.ctx.clone();
    let w = h.state_mut();
    ctx.run_ui(egui::RawInput::default(), |ui| crate::native::draw(&mut w.app, &mut w.shell, &w.link, ui)).drop_without_applying_deltas();
    assert_eq!((body_text(&h).trim(), open_documents(&h)), ("Report", 1));
}

#[test]
fn desktop_mail_merge_and_labels_leave_the_letter() {
    for (made, choices) in [("mailings.labels", json!({"text": "Ada"})), ("mailings.finish", json!({"records": "all"}))] {
        let (mut h, _, path, clock) = report(made);
        h.state_mut().app.run("mailings.recipients", json!({"csv": "Name\nAda\nAlan"})).unwrap();
        type_text(&mut h, "Dear ");
        let letter = h.state().app.session.document_id();
        h.state_mut().app.run(made, choices).unwrap();
        assert_ne!(h.state().app.session.document_id(), letter, "control: {made} makes another document");
        wait_for_save(&mut h, &clock);
        wait_for_save(&mut h, &clock);
        assert_eq!(words(&path), "Dear Report", "{made}");
        assert_eq!(notice(&h), NO_MERGE_HERE, "{made}");
    }
}

#[test]
fn desktop_a_dropped_list_or_other_file_changes_nothing_and_says_what_to_do() {
    for name in ["list.csv", "list.tsv", "list.xlsx", "paper.pdf", "noending", "plan.svg"] {
        let (mut h, dir, path, clock) = report(&format!("drop-{name}"));
        let before = std::fs::read(&path).unwrap();
        drop_file(&mut h, &dir, name, b"Name,Town\nAda,London\n");
        wait_for_save(&mut h, &clock);
        assert!(h.state().app.dialog.is_none(), "{name}: a question about it");
        assert_eq!(body_text(&h).trim(), "Report", "{name}");
        let say = if name == "plan.svg" { DROPPED_PICTURE } else { NOT_FOR_DOCS };
        assert_eq!(notice(&h), say, "{name}");
        type_text(&mut h, "Typed ");
        wait_for_save(&mut h, &clock);
        assert!(std::fs::read(&path).unwrap() != before, "{name}: control: the typing is saved");
        assert_eq!(words(&path), "Typed Report", "{name}: nothing else is");
        assert_eq!(open_documents(&h), 1, "{name}");
    }
}

#[test]
fn desktop_a_dropped_document_opens_by_the_program_and_a_picture_goes_in() {
    let (mut h, dir, path, clock) = report("drop-in");
    let before = std::fs::read(&path).unwrap();
    let other = dir.join("Other.docx");
    fixture(&other, "Other");
    let bytes = std::fs::read(&other).unwrap();
    drop_file(&mut h, &dir, "Other.docx", &bytes);
    assert_eq!(h.state().link.take_requests(), [Request::Open(other)]);
    wait_for_save(&mut h, &clock);
    assert!(std::fs::read(&path).unwrap() == before, "Report is as it was");

    drop_file(&mut h, &dir, "photo.png", &wordcraft_engine::cmd::insert::base64_decode(PNG).unwrap());
    assert!(h.state().app.session.dirty, "the picture went in");
    assert_eq!(notice(&h), "");
    wait_for_save(&mut h, &clock);
    assert!(std::fs::read(&path).unwrap() != before, "and is saved");
    assert_eq!(words(&path), "Report");
}

/// The engine's Open command shows the program's dialog; its picture dialog stays its own.
#[test]
fn desktop_the_engines_open_is_the_programs() {
    let dir = temp_dir("own-picker");
    let clock = Clock::default();
    let mut h = window(&dir, None, &clock);
    let asked: Rc<std::cell::RefCell<Vec<String>>> = Rc::default();
    let seen = asked.clone();
    let dialog = move |req: FileDialogRequest| {
        if let FileDialogRequest::Open { purpose } = req {
            seen.borrow_mut().push(purpose);
        }
        std::sync::mpsc::channel::<FileDialogAnswer>().1
    };
    let w = h.state_mut();
    w.app.services.file_dialog = Some(Box::new(dialog));
    w.link.connect(&mut w.app.services);
    let ask = w.app.services.file_dialog.as_ref().unwrap();
    let _ = ask(FileDialogRequest::Open { purpose: "document".into() });
    let _ = ask(FileDialogRequest::Open { purpose: "picture".into() });
    assert_eq!(*asked.borrow(), ["picture"]);
    assert_eq!(w.link.take_requests(), [Request::Pick]);
}

/// Ctrl+W closes the window as its X does, and nothing in it before that. A held key asks once.
#[test]
fn desktop_ctrl_w_closes_the_window_and_loses_nothing() {
    let (mut h, dir, path, _) = report("ctrl-w");
    let in_the_way = dir.join(format!(".Report.docx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    type_text(&mut h, "Last words ");
    let modifiers = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let mut asked = Vec::new();
    for (key, repeat) in [(egui::Key::W, false), (egui::Key::W, true), (egui::Key::F4, false)] {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: true, repeat, modifiers });
        h.step();
        asked.push(h.output().viewport_output.values().flat_map(|v| &v.commands).filter(|c| matches!(c, egui::ViewportCommand::Close)).count());
    }
    assert_eq!(asked, [1, 0, 1]);
    assert_eq!(open_documents(&h), 1);
    let w = h.state_mut();
    assert!(!crate::native::may_close(&mut w.app, &w.link), "it can't be saved: the window stays");
    assert!(w.link.notice().unwrap().contains("couldn't be saved"), "and says so");
    assert!(crate::native::may_close(&mut w.app, &w.link), "closing again quits");
    std::fs::remove_dir(&in_the_way).unwrap();
    assert!(crate::native::may_close(&mut w.app, &w.link), "it can be saved: it closes");
    assert_eq!(words(&path), "Last words Report");
}

fn may_close(h: &mut Harness<'static, Win>) -> bool {
    let w = h.state_mut();
    crate::native::may_close(&mut w.app, &w.link)
}

/// "Close again to quit" is said about one failed save: a later one asks again.
#[test]
fn desktop_a_later_failed_save_asks_again_before_closing() {
    let (mut h, dir, path, clock) = report("asks-again");
    let in_the_way = dir.join(format!(".Report.docx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    type_text(&mut h, "First ");
    assert!(!may_close(&mut h), "the save fails: the window stays");
    std::fs::remove_dir(&in_the_way).unwrap();
    clock.set(clock.get() + 20_000.0);
    steps(&mut h, 3);
    assert_eq!(words(&path), "First Report", "control: the save worked");
    assert!(!h.state().link.unsaved(&h.state().app));

    // The same words, saved again by hand: that save fails.
    std::fs::create_dir(&in_the_way).unwrap();
    let w = h.state_mut();
    w.link.save_now(&mut w.app);
    assert!(!may_close(&mut h), "another failure: it asks again");
    assert!(may_close(&mut h), "closing again quits");

    // Changed after it asked, with no save that worked in between.
    type_text(&mut h, "Second ");
    wait_for_save(&mut h, &clock);
    assert!(!may_close(&mut h), "work it never asked about: it asks again");
    assert!(may_close(&mut h), "closing again quits");
    assert_eq!(words(&path), "First Report", "control: the later saves failed");
}

/// The engine closes the document (its File page can): the file is read again, and stays the window's own.
#[test]
fn desktop_a_closed_file_is_opened_again() {
    let (mut h, dir, path, clock) = report("closed");
    let before = std::fs::read(&path).unwrap();
    h.state_mut().app.run("file.close", json!({})).unwrap();
    steps(&mut h, 3);
    assert_eq!(notice(&h), READ_AGAIN);
    assert_eq!(body_text(&h).trim(), "Report");
    assert_eq!(open_documents(&h), 1);
    wait_for_save(&mut h, &clock);
    assert!(std::fs::read(&path).unwrap() == before, "nothing is saved by that");
    type_text(&mut h, "Typed ");
    wait_for_save(&mut h, &clock);
    assert_eq!(words(&path), "Typed Report");
    assert_eq!(files_in(&dir), ["Report.docx", "home"]);
}

/// The file's own is closed while another document is open: the file comes back alone.
#[test]
fn desktop_a_closed_file_comes_back_without_the_other_one() {
    let (mut h, dir, path, clock) = report("closed-beside");
    let own = h.state().app.session.document_id();
    engine_opens_another(&mut h, &dir);
    h.state_mut().app.session.close_document(own).unwrap();
    steps(&mut h, 3);
    assert_eq!((body_text(&h).trim(), open_documents(&h)), ("Report", 1));
    type_text(&mut h, "Typed ");
    wait_for_save(&mut h, &clock);
    assert_eq!((words(&path), words(&dir.join("Other.docx"))), ("Typed Report".into(), "Other".into()));
}

#[test]
fn desktop_a_new_document_closed_is_a_blank_page_again() {
    let dir = temp_dir("own-closed-new");
    let clock = Clock::default();
    let mut h = window(&dir, None, &clock);
    h.state_mut().app.run("file.close", json!({ "force": true })).unwrap();
    steps(&mut h, 3);
    assert_eq!(notice(&h), "", "there is no file to open again");
    h.state_mut().app.run("text.insert", json!({ "text": "Shopping list" })).unwrap();
    wait_for_save(&mut h, &clock);
    wait_for_save(&mut h, &clock);
    assert_eq!(files_in(&folders(&dir).documents), ["Shopping list.docx"]);
}

/// A save that fails (something stands where the temporary file goes), then the document is closed:
/// the words not saved yet are on the page again, and in the file once saving works.
#[test]
fn desktop_a_closed_document_with_a_save_that_failed_keeps_its_words() {
    let (mut h, dir, path, clock) = report("stuck");
    let in_the_way = dir.join(format!(".Report.docx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    type_text(&mut h, "Last words ");
    wait_for_save(&mut h, &clock);
    assert!(matches!(h.state().link.saved(), Saved::Failed(_)), "control: the save failed");
    assert_eq!(words(&path), "Report");
    h.state_mut().app.run("file.close", json!({ "force": true })).unwrap();
    steps(&mut h, 3);
    assert_eq!(body_text(&h).trim(), "Last words Report");
    std::fs::remove_dir(&in_the_way).unwrap();
    type_text(&mut h, "More ");
    wait_for_save(&mut h, &clock);
    clock.set(clock.get() + 20_000.0);
    steps(&mut h, 3);
    assert!(words(&path).contains("Last words") && words(&path).contains("More"), "{}", words(&path));
    assert_eq!(files_in(&dir), ["Report.docx", "home"]);
}

/// The same with a password, whose question is then cancelled: the empty page is not the file, and
/// the words are saved all the same.
#[test]
fn desktop_a_failed_save_is_not_lost_behind_a_cancelled_password() {
    let (mut h, dir, path, clock, in_the_way) = stuck_diary("stuck-locked");
    h.state_mut().app.dialog = None; // Cancel
    steps(&mut h, 3);
    assert!(notice(&h).contains("Diary.docx"), "{}", notice(&h));
    std::fs::remove_dir(&in_the_way).unwrap();
    type_text(&mut h, "Blank ");
    wait_for_save(&mut h, &clock);
    clock.set(clock.get() + 20_000.0);
    steps(&mut h, 3);
    assert_eq!(locked_words(&path), "Last words Secret");
    assert_eq!(files_in(&dir), ["Diary.docx", "home"]);
    assert_eq!(files_in(&folders(&dir).documents), ["Blank.docx"], "what was typed on the empty page is a new document");
    assert!(notice(&h).contains("new document"), "and it says so: {}", notice(&h));
}

fn locked_words(path: &Path) -> String {
    let doc = wordcraft_engine::io::open_bytes_in("a.docx", &std::fs::read(path).unwrap(), Some("pw"), &Default::default()).unwrap().0;
    doc.plain_text(wordcraft_doc::StoryRef::Body).trim().to_string()
}

/// The window's X, or the Close that Ctrl+W sends. True: the window stays open.
fn x_is_refused(h: &mut Harness<'static, Win>) -> bool {
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    h.step();
    h.output().viewport_output.values().flat_map(|v| &v.commands).any(|c| matches!(c, egui::ViewportCommand::CancelClose))
}

/// A new document whose first save fails (a file stands where its folder goes) has no file yet and
/// counts as saved for the engine: another file never takes its place.
#[test]
fn desktop_a_new_document_not_saved_yet_is_never_replaced() {
    for what in ["words", "picture"] {
        let dir = temp_dir(&format!("own-first-{what}"));
        let docs = folders(&dir).documents;
        std::fs::create_dir_all(docs.parent().unwrap()).unwrap();
        std::fs::write(&docs, b"in the way").unwrap();
        let other = dir.join("Other.docx");
        fixture(&other, "Other");
        let others = std::fs::read(&other).unwrap();
        let clock = Clock::default();
        let mut h = window(&dir, None, &clock);
        if what == "words" {
            type_text(&mut h, "Shopping list");
        } else {
            drop_file(&mut h, &dir, "photo.png", &wordcraft_engine::cmd::insert::base64_decode(PNG).unwrap());
        }
        wait_for_save(&mut h, &clock);
        assert!(matches!(h.state().link.saved(), Saved::Failed(_)) && !h.state().app.session.dirty, "{what}: control: its save failed");
        let page = h.state().app.session.document_id();
        let w = h.state_mut();
        assert!(!crate::native::open_here(&mut w.app, &mut w.link, other.clone(), &folders(&dir)), "{what}: the other one needs a window of its own");
        assert_eq!(h.state().app.session.document_id(), page, "{what}");
        std::fs::remove_file(&docs).unwrap();
        clock.set(clock.get() + 20_000.0);
        steps(&mut h, 3);
        let made = files_in(&docs);
        assert_eq!(made.len(), 1, "{what}: {made:?}");
        let bytes = std::fs::read(docs.join(&made[0])).unwrap();
        if what == "words" {
            assert_eq!(words(&docs.join(&made[0])), "Shopping list");
        } else {
            assert!(bytes.windows(11).any(|b| b == b"word/media/"), "the picture is in it");
        }
        assert!(std::fs::read(&other).unwrap() == others, "{what}");
    }
}

#[test]
fn desktop_a_file_opens_in_a_window_that_holds_nothing_and_in_no_other() {
    let dir = temp_dir("own-here");
    let other = dir.join("Other.docx");
    fixture(&other, "Other");
    let clock = Clock::default();
    for (typed, here) in [("", true), ("Mine ", false)] {
        let mut h = window(&dir, None, &clock);
        if !typed.is_empty() {
            type_text(&mut h, typed);
        }
        let w = h.state_mut();
        assert_eq!(crate::native::open_here(&mut w.app, &mut w.link, other.clone(), &folders(&dir)), here, "{typed:?}");
        assert_eq!(body_text(&h).trim(), if here { "Other" } else { "Mine" });
        assert_eq!(h.state().link.location(), here.then(|| other.clone()));
    }
    let (mut h, dir, ..) = report("here-used");
    let w = h.state_mut();
    assert!(!crate::native::open_here(&mut w.app, &mut w.link, other.clone(), &folders(&dir)), "a window with a file");
    assert_eq!(body_text(&h).trim(), "Report");
}

/// "Diary.docx" (password "pw") with a save that failed, then closed by the engine: its password is
/// asked for again. The answer's last part stands in the way of saving.
fn stuck_diary(tag: &str) -> (Harness<'static, Win>, PathBuf, PathBuf, Clock, PathBuf) {
    let dir = temp_dir(&format!("own-{tag}"));
    let path = dir.join("Diary.docx");
    locked(&path);
    let clock = Clock::default();
    let mut h = started_on(&dir, &path, &clock);
    let data = wordcraft_engine::cmd::insert::base64_encode(&std::fs::read(&path).unwrap());
    let app = &mut h.state_mut().app;
    app.execute("file.open", json!({ "path": "Diary.docx", "data": data, "password": "pw" })).unwrap();
    app.dialog = None;
    steps(&mut h, 3);
    let in_the_way = dir.join(format!(".Diary.docx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    type_text(&mut h, "Last words ");
    wait_for_save(&mut h, &clock);
    assert!(matches!(h.state().link.saved(), Saved::Failed(_)), "control: the save failed: {:?}", h.state().link.saved());
    h.state_mut().app.run("file.close", json!({ "force": true })).unwrap();
    steps(&mut h, 3);
    assert!(h.state().app.dialog.is_some(), "control: the password is asked for: {:?}, {:?}", body_text(&h), notice(&h));
    assert_eq!(locked_words(&path), "Secret", "control: the save failed");
    (h, dir, path, clock, in_the_way)
}

/// Closing the window writes what a failed save still holds, also while the password is asked for
/// and behind the empty page after Cancel, whose own words become a new document.
#[test]
fn desktop_closing_writes_the_words_of_a_failed_save_first() {
    for cancelled in [false, true] {
        let (mut h, dir, path, _, in_the_way) = stuck_diary(&format!("close-{cancelled}"));
        if cancelled {
            h.state_mut().app.dialog = None;
            steps(&mut h, 3);
            type_text(&mut h, "Blank ");
        }
        assert!(x_is_refused(&mut h), "{cancelled}: it still can't be saved: the window stays");
        assert_eq!(locked_words(&path), "Secret", "{cancelled}: control");
        std::fs::remove_dir(&in_the_way).unwrap();
        assert!(!x_is_refused(&mut h), "{cancelled}: it can: the window closes");
        assert_eq!(locked_words(&path), "Last words Secret", "{cancelled}");
        let docs = folders(&dir).documents;
        let made = if docs.exists() { files_in(&docs) } else { Vec::new() };
        assert_eq!(made, if cancelled { vec!["Blank.docx".to_string()] } else { Vec::new() }, "{cancelled}");
    }
}

/// The X of the window itself: what isn't saved is saved; when that fails it stays open, once.
#[test]
fn desktop_the_windows_x_saves_and_stays_open_once_when_that_fails() {
    let (mut h, dir, path, _) = report("x");
    let in_the_way = dir.join(format!(".Report.docx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    type_text(&mut h, "Last words ");
    assert!(x_is_refused(&mut h));
    assert!(notice(&h).contains("Close again to quit without saving"), "{}", notice(&h));
    assert!(!x_is_refused(&mut h), "closing again quits");
    assert_eq!(words(&path), "Report", "control: nothing could be saved");
    std::fs::remove_dir(&in_the_way).unwrap();
    type_text(&mut h, "More ");
    assert!(!x_is_refused(&mut h), "it can be saved: it closes at once");
    assert!(words(&path).contains("Last words") && words(&path).contains("More"));
}

/// File › Download › Word while nothing may be saved: no Save window opens at a later save.
#[test]
fn desktop_a_refused_download_does_not_come_back_later() {
    let dir = temp_dir("own-download");
    let path = dir.join("Diary.docx");
    locked(&path);
    let clock = Clock::default();
    let mut h = started_on(&dir, &path, &clock);
    crate::localfile::ELSEWHERE.set(Some(Vec::new()));
    let w = h.state_mut();
    w.link.download_next();
    w.link.save_now(&mut w.app);
    w.app.dialog = None; // Cancel: a new document
    steps(&mut h, 3);
    type_text(&mut h, "Shopping list");
    wait_for_save(&mut h, &clock);
    assert_eq!(files_in(&folders(&dir).documents), ["Shopping list.docx"], "control: a good save");
    assert_eq!(crate::localfile::ELSEWHERE.take().unwrap().len(), 0, "a Save window nobody asked for");
    // Asked for when it can be saved: one Save window.
    crate::localfile::ELSEWHERE.set(Some(Vec::new()));
    let w = h.state_mut();
    w.link.download_next();
    w.link.save_now(&mut w.app);
    let asked = crate::localfile::ELSEWHERE.take().unwrap();
    assert_eq!(asked.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Shopping list.docx"]);
}

/// An OpenDocument file stays one.
#[test]
fn desktop_an_odt_is_saved_as_an_odt() {
    let dir = temp_dir("own-odt");
    let path = dir.join("Report.odt");
    let odt = |bytes: &[u8]| bytes.windows(39).any(|b| b == b"application/vnd.oasis.opendocument.text");
    std::fs::write(
        &path,
        wordcraft_engine::io::save_bytes_with("a.odt", &wordcraft_doc::Document::from_text("Report"), None, &Default::default()).unwrap(),
    )
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(odt(&before), "control");
    let clock = Clock::default();
    let mut h = window(&dir, Some(path.clone()), &clock);
    type_text(&mut h, "Typed ");
    wait_for_save(&mut h, &clock);
    let after = std::fs::read(&path).unwrap();
    assert!(after != before && odt(&after), "saved, as what it was");
    let doc = wordcraft_engine::io::open_bytes("a.odt", &after).unwrap();
    assert_eq!(doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "Typed Report");
}

/// "Close again to quit" holds as long as the title row says so, not for ever.
#[test]
fn desktop_closing_asks_again_once_the_sentence_has_gone() {
    let (mut h, dir, path, clock) = report("asks-later");
    std::fs::create_dir(dir.join(format!(".Report.docx.{}.tmp", std::process::id()))).unwrap();
    type_text(&mut h, "Last words ");
    assert!(x_is_refused(&mut h));
    clock.set(clock.get() + 19_000.0);
    assert!(notice(&h).contains("Close again"), "control: still said");
    clock.set(clock.get() + 2_000.0);
    assert!(!notice(&h).contains("Close again"), "control: gone");
    assert!(x_is_refused(&mut h), "it asks again");
    assert!(notice(&h).contains("Close again"), "and says so again: {}", notice(&h));
    assert!(!x_is_refused(&mut h), "closing again quits");
    assert_eq!(words(&path), "Report", "control: nothing could be saved");
}

/// The next Save window is answered with `place`.
fn pick(place: Option<PathBuf>) {
    crate::localfile::ELSEWHERE.set(Some(Vec::new()));
    crate::localfile::PICKED.set(place);
}

fn asked_for() -> Vec<String> {
    crate::localfile::ELSEWHERE.take().unwrap().into_iter().map(|(name, _)| name).collect()
}

/// The engine's Save As (its File page): a copy, and the window goes on with its own file.
#[test]
fn desktop_the_engines_save_as_makes_a_copy() {
    for how in ["picked", "cancelled", "failed", "itself"] {
        let (mut h, dir, path, clock) = report(&format!("save-as-{how}"));
        let w = h.state_mut();
        w.app.services.file_dialog =
            Some(Box::new(|asked: FileDialogRequest| -> std::sync::mpsc::Receiver<FileDialogAnswer> { panic!("{asked:?}") }));
        w.link.connect(&mut w.app.services);
        let place = match how {
            "picked" => Some(dir.join("Mine.docx")),
            "failed" => Some(dir.join("no folder/Mine.docx")),
            "itself" => Some(path.clone()),
            _ => None,
        };
        pick(place);
        type_text(&mut h, "Typed ");
        h.state_mut().app.save_as_dialog();
        steps(&mut h, 3);
        assert_eq!(asked_for(), ["Copy of Report.docx"], "{how}");
        let said = notice(&h);
        match how {
            "picked" => {
                assert_eq!(said, "Saved a copy as \"Mine.docx\". \"Report.docx\" is still the file open here.");
                assert_eq!(words(&dir.join("Mine.docx")), "Typed Report");
            }
            "failed" => assert!(said.starts_with("Couldn't save \"Mine.docx\": "), "{said}"),
            "itself" => assert!(said.contains("is the file open in this window"), "{said}"),
            _ => assert_eq!(said, ""),
        }
        assert_eq!(words(&path), "Report", "{how}: not by that");
        assert!(h.state().link.unsaved(&h.state().app), "{how}: a copy is not a save");
        wait_for_save(&mut h, &clock);
        assert_eq!(words(&path), "Typed Report", "{how}: the window's own file");
        let mut wanted = vec!["Report.docx".to_string(), "home".to_string()];
        if how == "picked" {
            wanted.insert(0, "Mine.docx".into());
        }
        assert_eq!(files_in(&dir), wanted, "{how}");
    }
}

/// File › Download and the engine's exports: a file that could not be written is said.
#[test]
fn desktop_a_failed_download_or_export_is_said() {
    let (mut h, dir, path, _) = report("export-fails");
    let before = std::fs::read(&path).unwrap();
    pick(Some(dir.join("no folder/Report.odt")));
    let w = h.state_mut();
    crate::download::download_as(&mut w.app, Some(&w.link), "odt", "").unwrap();
    steps(&mut h, 2);
    assert_eq!(asked_for(), ["Report.odt"]);
    assert!(notice(&h).starts_with("Couldn't save \"Report.odt\": "), "{}", notice(&h));
    // The engine's export has asked for its place already: it is not asked for twice.
    for (to, works) in [("no folder/Report.pdf", false), ("Report.pdf", true)] {
        h.state().link.say(String::new());
        pick(None);
        let r = h.state_mut().app.run("file.exportPdf", json!({ "path": dir.join(to).to_string_lossy() }));
        assert_eq!((r.is_ok(), asked_for().len()), (works, 0), "{to}: {r:?}");
        assert_eq!(notice(&h).starts_with("Couldn't save \"Report.pdf\": "), !works, "{to}: {}", notice(&h));
        assert_eq!(dir.join(to).exists(), works, "{to}");
    }
    assert!(std::fs::read(&path).unwrap() == before);
}

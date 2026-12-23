//! Card 457 on the desktop: every type the Open window offers. A file is saved as what it is, or, when
//! it is only read, as one new Word file beside it. Its own bytes never become another type's.
use super::*;

const IN_PLACE: [&str; 5] = ["docx", "docm", "dotx", "dotm", "odt"];
const ONLY_READ: [&str; 9] = ["doc", "dot", "ott", "fodt", "rtf", "txt", "md", "html", "htm"];

/// "Report" as a file of type `ext`. (Nothing here writes an old .doc: Word opens Rich Text under that
/// name, and so does the engine.)
fn bytes_of(ext: &str, doc: &wordcraft_doc::Document) -> Vec<u8> {
    let ext = if ["doc", "dot"].contains(&ext) { "rtf" } else { ext };
    wordcraft_engine::io::save_bytes_with(&format!("a.{ext}"), doc, None, &Default::default()).unwrap()
}

/// A window on "Report.<ext>" in a folder of its own, and the file's bytes. No Save window opens: one
/// that would is counted ([`save_windows`]).
fn report(tag: &str, ext: &str) -> (Harness<'static, Win>, PathBuf, PathBuf, Clock, Vec<u8>) {
    let dir = temp_dir(&format!("types-{tag}-{ext}"));
    let path = dir.join(format!("Report.{ext}"));
    let before = bytes_of(ext, &wordcraft_doc::Document::from_text("Report"));
    std::fs::write(&path, &before).unwrap();
    crate::localfile::ELSEWHERE.set(Some(Vec::new()));
    let clock = Clock::default();
    let h = window(&dir, Some(path.clone()), &clock);
    assert_eq!(body_text(&h).trim(), "Report", "{ext}: control: its text is on the page");
    (h, dir, path, clock, before)
}

fn save_windows() -> usize {
    crate::localfile::ELSEWHERE.replace(Some(Vec::new())).unwrap().len()
}

/// The file's text, opened as the type its name says.
fn words(path: &Path) -> String {
    let doc = wordcraft_engine::io::open_bytes(&path.to_string_lossy(), &std::fs::read(path).unwrap()).unwrap();
    doc.plain_text(wordcraft_doc::StoryRef::Body).trim().to_string()
}

fn key(h: &mut Harness<'static, Win>, key: egui::Key, modifiers: egui::Modifiers) {
    let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    h.input_mut().events.extend([ev(true), ev(false)]);
    steps(h, 3);
}

fn notice(h: &Harness<'static, Win>) -> String {
    h.state().link.notice().unwrap_or_default()
}

fn save_by(h: &mut Harness<'static, Win>, how: &str, clock: &Clock) {
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let alt = egui::Modifiers { alt: true, ..Default::default() };
    match how {
        "by itself" => wait_for_save(h, clock),
        "Ctrl+S" => key(h, egui::Key::S, ctrl),
        "F12" => key(h, egui::Key::F12, Default::default()),
        "Alt+F2" => key(h, egui::Key::F2, alt),
        "Save As" => {
            // Refused or not, what it leaves is looked at.
            let _ = h.state_mut().app.run("file.saveAs", json!({}));
            steps(h, 3);
        }
        "closing" => {
            let w = h.state_mut();
            assert!(crate::native::may_close(&mut w.app, &w.link), "closing");
            steps(h, 2);
        }
        "a copy" => {
            let w = h.state_mut();
            w.link.make_copy(&mut w.app);
            steps(h, 2);
        }
        other => panic!("{other}"),
    }
}

const WAYS: [&str; 7] = ["by itself", "Ctrl+S", "F12", "Alt+F2", "Save As", "closing", "a copy"];

#[test]
fn desktop_the_open_windows_types_are_all_tested() {
    let mut all: Vec<&str> = IN_PLACE.into_iter().chain(ONLY_READ).collect();
    let mut offered = crate::localfile::DOC_EXTS.to_vec();
    all.sort_unstable();
    offered.sort_unstable();
    assert_eq!(all, offered);
}

#[test]
fn desktop_a_word_or_odt_file_is_saved_as_what_it_is() {
    for ext in IN_PLACE {
        for how in WAYS {
            let (mut h, dir, path, clock, _) = report(&how.replace(' ', "-"), ext);
            type_text(&mut h, "Typed ");
            save_by(&mut h, how, &clock);
            assert_eq!(words(&path), "Typed Report", "{ext}, {how}");
            let now = std::fs::read(&path).unwrap();
            let doc = &h.state().app.session.doc;
            assert!(now == bytes_of(ext, doc), "{ext}, {how}: not a {ext} any more");
            assert!(now != bytes_of(if ext == "docx" { "docm" } else { "docx" }, doc), "{ext}, {how}: control: they differ");
            let made: Vec<_> = files_in(&dir).into_iter().filter(|n| n != "home" && !n.starts_with("Copy of")).collect();
            assert_eq!(made, [format!("Report.{ext}")], "{how}");
            assert_eq!(save_windows(), 0, "{ext}, {how}");
            assert!(!h.state().link.unsaved(&h.state().app), "{ext}, {how}");
        }
    }
}

#[test]
fn desktop_a_file_that_is_only_read_gets_one_word_file_beside_it() {
    for ext in ONLY_READ {
        for how in WAYS {
            let (mut h, dir, path, clock, before) = report(&how.replace(' ', "-"), ext);
            type_text(&mut h, "Typed ");
            save_by(&mut h, how, &clock);
            let file = format!("Report.{ext}");
            let word = dir.join("Report.docx");
            assert!(std::fs::read(&path).unwrap() == before, "{ext}, {how}: the file itself was written");
            assert!(word.exists(), "{ext}, {how}: no Word file: {:?}", files_in(&dir));
            assert_eq!(words(&word), "Typed Report", "{ext}, {how}");
            if how != "a copy" {
                assert_eq!(notice(&h), format!("Saved as \"Report.docx\" beside \"{file}\", which is unchanged."), "{how}");
            }
            assert_eq!(h.state().link.name(), "Report.docx", "{ext}, {how}: the window goes on with it");
            assert_eq!(save_windows(), 0, "{ext}, {how}: a Save window");

            // Everything from now on goes into that one, and that is not said again.
            clock.set(clock.get() + 30_000.0);
            type_text(&mut h, "More ");
            save_by(&mut h, how, &clock);
            wait_for_save(&mut h, &clock);
            assert!(words(&word).contains("Typed") && words(&word).contains("More"), "{ext}, {how}: {}", words(&word));
            assert!(!notice(&h).contains("Saved as"), "{ext}, {how}");
            let mut made: Vec<_> = files_in(&dir).into_iter().filter(|n| n != "home" && !n.starts_with("Copy of")).collect();
            made.sort();
            let mut wanted = vec!["Report.docx".to_string(), file];
            wanted.sort();
            assert_eq!(made, wanted, "{how}");
            assert_eq!(save_windows(), 0, "{ext}, {how}: a Save window");
            assert!(std::fs::read(&path).unwrap() == before, "{ext}, {how}");
            assert!(!h.state().link.unsaved(&h.state().app), "{ext}, {how}");
        }
    }
}

/// Looking makes nothing; nor does saving by hand or closing with nothing changed.
#[test]
fn desktop_a_file_only_looked_at_makes_no_other() {
    for ext in ONLY_READ {
        let (mut h, dir, path, clock, before) = report("look", ext);
        wait_for_save(&mut h, &clock);
        wait_for_save(&mut h, &clock);
        save_by(&mut h, "closing", &clock);
        let mut wanted = vec![format!("Report.{ext}"), "home".to_string()];
        wanted.sort();
        assert_eq!(files_in(&dir), wanted);
        assert!(std::fs::read(&path).unwrap() == before, "{ext}");
        assert_eq!((save_windows(), notice(&h)), (0, String::new()), "{ext}");
        type_text(&mut h, "Typed ");
        wait_for_save(&mut h, &clock);
        assert_eq!(files_in(&dir).len(), 3, "{ext}: control: a change does");
    }
}

/// The folder can't be written: nothing counts as saved, and it is tried again.
#[test]
fn desktop_a_word_file_that_cannot_be_made_is_not_saved() {
    let (mut h, dir, path, clock, before) = report("stuck", "rtf");
    let in_the_way = dir.join(format!(".Report.docx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    type_text(&mut h, "Typed ");
    wait_for_save(&mut h, &clock);
    assert!(matches!(h.state().link.saved(), Saved::Failed(_)), "{:?}", h.state().link.saved());
    assert!(h.state().link.unsaved(&h.state().app));
    assert!(notice(&h).starts_with("Not saved: "), "{}", notice(&h));
    let w = h.state_mut();
    assert!(!crate::native::may_close(&mut w.app, &w.link), "the window stays");
    assert_eq!(
        (save_windows(), files_in(&dir)),
        (0, vec![format!(".Report.docx.{}.tmp", std::process::id()), "Report.rtf".to_string(), "home".to_string()])
    );
    std::fs::remove_dir(&in_the_way).unwrap();
    clock.set(clock.get() + 20_000.0);
    steps(&mut h, 3);
    assert_eq!(words(&dir.join("Report.docx")), "Typed Report");
    assert!(std::fs::read(&path).unwrap() == before);
    assert!(!h.state().link.unsaved(&h.state().app));
}

/// A Word file of that name is someone's already.
#[test]
fn desktop_the_word_file_never_takes_the_place_of_another() {
    let dir = temp_dir("types-taken");
    let (path, taken) = (dir.join("Report.txt"), dir.join("Report.docx"));
    std::fs::write(&path, "Report").unwrap();
    fixture(&taken, "Someone else's");
    let theirs = std::fs::read(&taken).unwrap();
    let clock = Clock::default();
    let mut h = window(&dir, Some(path.clone()), &clock);
    type_text(&mut h, "Typed ");
    wait_for_save(&mut h, &clock);
    assert!(std::fs::read(&taken).unwrap() == theirs);
    assert_eq!(std::fs::read(&path).unwrap(), b"Report");
    assert_eq!(words(&dir.join("Report (2).docx")), "Typed Report");
    assert_eq!(h.state().link.name(), "Report (2).docx");
}

/// A name typed in the title row is for the Word file; the file itself keeps its own.
#[test]
fn desktop_renaming_before_the_first_save_names_the_word_file() {
    let (mut h, dir, path, clock, before) = report("rename", "rtf");
    h.state().link.rename("Plan");
    steps(&mut h, 2);
    assert!(path.exists(), "the file itself was renamed");
    assert!(notice(&h).contains("the original keeps its name"), "{}", notice(&h));
    assert_eq!(h.state().link.name(), "Plan.docx");
    h.state().link.rename("../Elsewhere");
    assert_eq!(h.state().link.name(), "Plan.docx", "not a file name");
    type_text(&mut h, "Typed ");
    wait_for_save(&mut h, &clock);
    assert_eq!(words(&dir.join("Plan.docx")), "Typed Report");
    assert!(std::fs::read(&path).unwrap() == before);
}

/// An export is not a save of the document, though the engine counts one to .rtf as that.
#[test]
fn desktop_an_export_never_counts_as_saved() {
    for new in [false, true] {
        let dir = temp_dir(&format!("types-export-{new}"));
        let path = dir.join("Report.docx");
        fixture(&path, "Report");
        crate::localfile::ELSEWHERE.set(Some(Vec::new()));
        let clock = Clock::default();
        let mut h = window(&dir, (!new).then(|| path.clone()), &clock);
        type_text(&mut h, "Typed ");
        h.state_mut().app.run("file.saveAs", json!({ "path": "Report.rtf" })).unwrap();
        assert_eq!(save_windows(), 1, "{new}: control: it asks where");
        steps(&mut h, 2);
        assert!(h.state().link.unsaved(&h.state().app), "{new}: the Save window was cancelled, and nothing is saved");
        wait_for_save(&mut h, &clock);
        assert_eq!(save_windows(), 0, "{new}: the save by itself is the document's own");
        let saved = if new { folders(&dir).documents.join("Typed.docx") } else { path };
        assert!(words(&saved).starts_with("Typed"), "{new}");
    }
    // One of a document without changes makes none.
    let (mut h, dir, _, clock, _) = report("export-look", "txt");
    h.state_mut().app.run("file.saveAs", json!({ "path": "Report.rtf" })).unwrap();
    steps(&mut h, 2);
    wait_for_save(&mut h, &clock);
    assert_eq!((save_windows(), files_in(&dir)), (1, vec!["Report.txt".to_string(), "home".to_string()]));
}

/// A server's .rtf: the server makes the Word file, and the original is never written.
#[test]
fn desktop_a_servers_rtf_is_saved_as_a_word_file_by_the_server() {
    use crate::localfile::Store;
    use crate::serverfile::{Api, ServerDoc};
    use starbase_connect::Reply;
    type Asked = Rc<std::cell::RefCell<Vec<(String, String, Option<String>)>>>;
    struct Server(Asked, Rc<Cell<&'static str>>);
    impl Api for Server {
        fn call(&self, method: &str, path: &str, body: Option<&[u8]>, if_match: Option<&str>) -> Result<Reply, String> {
            if body.is_some() {
                assert!(body.unwrap().starts_with(b"PK"), "a Word file");
                self.0.borrow_mut().push((method.into(), path.into(), if_match.map(str::to_string)));
            }
            let mut r = Reply { status: 200, ..Default::default() };
            if method == "GET" {
                r.name = Some("Report.rtf".into());
                r.etag = Some("v1".into());
                r.body = bytes_of("rtf", &wordcraft_doc::Document::from_text("Report"));
            } else {
                r.status = if self.1.get().is_empty() { 500 } else { 201 };
                r.body = self.1.get().as_bytes().to_vec();
            }
            Ok(r)
        }
    }
    let made = r#"{"id":"new1","name":"Report (2).docx","folder":"Work","version":"d1","beside":true}"#;
    let (asked, answer) = (Asked::default(), Rc::new(Cell::new("")));
    let dir = temp_dir("types-server");
    let clock = Clock::default();
    let doc = ServerDoc::new(Box::new(Server(asked.clone(), answer.clone())), "abc", "");
    assert!(doc.server_place().is_some(), "control: not known yet to be only read");
    let mut h = window_store(&dir, Box::new(doc), true, &clock, 1400.0);
    let first = ("POST".to_string(), "api/files/abc/docx?name=Report.docx".to_string(), None);

    type_text(&mut h, "Typed ");
    wait_for_save(&mut h, &clock);
    assert!(matches!(h.state().link.saved(), Saved::Failed(_)) && h.state().link.unsaved(&h.state().app), "refused: not saved");
    // An answer that doesn't say where the new file is: the next save must not go to the original.
    answer.set("{}");
    clock.set(clock.get() + 20_000.0);
    steps(&mut h, 3);
    assert!(h.state().link.unsaved(&h.state().app));
    answer.set(made);
    clock.set(clock.get() + 20_000.0);
    steps(&mut h, 3);
    assert_eq!(*asked.borrow(), [first.clone(), first.clone(), first]);
    assert_eq!(notice(&h), "Saved as \"Report (2).docx\" beside \"Report.rtf\", which is unchanged.");
    assert_eq!(h.state().link.name(), "Report (2).docx");
    type_text(&mut h, "More ");
    wait_for_save(&mut h, &clock);
    assert_eq!(asked.borrow().last(), Some(&("PUT".to_string(), "api/files/new1".to_string(), Some("d1".to_string()))));
    assert_eq!(asked.borrow().len(), 4);
}

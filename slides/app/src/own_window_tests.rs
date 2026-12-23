//! Card 458 on the desktop: the window saves only its own presentation into its file. Another one
//! that the engine puts in front (its New and Open, a dropped file) never lands there.
use super::*;
use crate::localfile::Request;
use starbase_design::own_doc::{NOT_FOR_SLIDES, ONE_IN_WINDOW, READ_AGAIN};

const PNG: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0xf8, 0xcf, 0x50,
    0x0f, 0x00, 0x03, 0x86, 0x01, 0x80, 0x5a, 0x34, 0x7d, 0x6b, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// How many slides the file holds.
fn on_disk(path: &Path) -> usize {
    let bytes = std::fs::read(path).unwrap();
    let mut app = SlideApp::new(deckcraft_engine::Session::new(), deckcraft_ui_egui::Services::default());
    app.open_from_host(Some("a.pptx"), &bytes);
    slides(&app)
}

/// A window on "Report.pptx" (2 slides) in a folder of its own.
fn report(tag: &str) -> (Harness<'static, Win>, PathBuf, PathBuf, Clock) {
    let dir = temp_dir(&format!("own-{tag}"));
    let path = dir.join("Report.pptx");
    deck(&path, 2);
    let clock: Clock = Rc::default();
    let h = window(&dir, Some(path.clone()), &clock);
    (h, dir, path, clock)
}

fn press_key(h: &mut Harness<'static, Win>, key: egui::Key) {
    let modifiers = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    h.input_mut().events.extend([ev(true), ev(false)]);
    h.run_steps(3);
}

fn new_slide(h: &mut Harness<'static, Win>) {
    h.state_mut().app.run("slide.new", json!({})).unwrap();
}

fn open_decks(h: &Harness<'static, Win>) -> usize {
    h.state().app.session.documents().len()
}

fn notice(h: &Harness<'static, Win>) -> String {
    h.state().link.notice().unwrap_or_default()
}

fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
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

/// Drops a file, as the program's `raw_input_hook` takes it.
fn drop_file(h: &mut Harness<'static, Win>, path: &Path) {
    let mut raw = egui::RawInput::default();
    raw.dropped_files.push(std::sync::Arc::new(Dropped(path.to_path_buf())));
    let ctx = h.ctx.clone();
    crate::native::drops(&h.state().link, &mut raw);
    h.state_mut().app.raw_input_hook(&ctx, &mut raw);
    h.run_steps(3);
}

#[test]
fn desktop_new_and_open_keys_never_change_the_open_deck() {
    for (key, asked) in [(egui::Key::N, Request::New), (egui::Key::O, Request::Pick)] {
        let (mut h, dir, path, clock) = report(&format!("key-{key:?}"));
        let before = std::fs::read(&path).unwrap();
        press_key(&mut h, key);
        wait_and_save(&mut h, &clock);
        assert!(std::fs::read(&path).unwrap() == before, "{key:?}: nothing was changed");
        // What the person does next, wherever it goes, saved by itself.
        new_slide(&mut h);
        wait_and_save(&mut h, &clock);
        assert_eq!(on_disk(&path), 3, "{key:?}: Report has its own new slide");
        assert_eq!(h.state().link.take_requests(), [asked], "{key:?}: it asks for the program's own");
        assert_eq!(open_decks(&h), 1, "{key:?}");
        assert_eq!(names(&dir), ["Report.pptx", "home"], "{key:?}");
    }
}

#[test]
fn desktop_another_deck_is_never_saved_into_the_open_file() {
    for made in ["new", "open"] {
        let (mut h, dir, path, clock) = report(&format!("made-{made}"));
        new_slide(&mut h);
        assert!(crate::localfile::dirty(&h.state().app), "{made}: control: a change that is not saved");
        let other = dir.join("Other.pptx");
        deck(&other, 6);
        let others = std::fs::read(&other).unwrap();
        if made == "new" {
            h.state_mut().app.run("file.new", json!({})).unwrap();
        } else {
            h.state_mut().app.open_path(&other.to_string_lossy()).unwrap();
            assert_eq!(slides(&h.state().app), 6, "control: the engine put the other one in front");
        }
        new_slide(&mut h);
        wait_and_save(&mut h, &clock);
        wait_and_save(&mut h, &clock);
        assert_eq!(on_disk(&path), 3, "{made}: the file has its own presentation, with its change");
        assert_eq!(slides(&h.state().app), 3, "{made}: and so has the window");
        assert_eq!(open_decks(&h), 1, "{made}: the other one is closed");
        assert_eq!(notice(&h), ONE_IN_WINDOW, "{made}");
        assert!(std::fs::read(&other).unwrap() == others, "{made}: its own file is as it was");
    }
}

/// Ctrl+S, or closing the window, in the moment the other presentation is in front.
#[test]
fn desktop_a_save_at_once_saves_the_files_own() {
    let (mut h, dir, path, _) = report("at-once");
    new_slide(&mut h);
    let other = dir.join("Other.pptx");
    deck(&other, 6);
    let w = h.state_mut();
    w.app.open_path(&other.to_string_lossy()).unwrap();
    w.link.save_now(&mut w.app);
    assert_eq!(on_disk(&path), 3);
    assert!(!w.link.unsaved(&w.app));
}

/// The link's work, and the drawing, each leave the file's own in front.
#[test]
fn desktop_another_deck_is_gone_within_the_frame() {
    for drawing in [false, true] {
        let (mut h, dir, ..) = report(&format!("frame-{drawing}"));
        let other = dir.join("Other.pptx");
        deck(&other, 6);
        let ctx = h.ctx.clone();
        let w = h.state_mut();
        w.app.open_path(&other.to_string_lossy()).unwrap();
        assert_eq!(slides(&w.app), 6, "control: the other one is in front");
        if drawing {
            ctx.run_ui(egui::RawInput::default(), |ui| crate::native::draw(&mut w.app, &mut w.shell, &w.link, ui)).drop_without_applying_deltas();
        } else {
            w.link.tick(&mut w.app, &ctx);
        }
        assert_eq!((slides(&h.state().app), open_decks(&h)), (2, 1), "drawing: {drawing}");
    }
}

/// A file that opens only as a new presentation without a name (an outline) is not the window's own.
#[test]
fn desktop_an_outline_opened_as_slides_is_never_saved_over_it() {
    let dir = temp_dir("own-outline");
    let path = dir.join("notes.txt");
    std::fs::write(&path, "First\nSecond\n").unwrap();
    let link = Link::new(Box::new(LocalFile::open(path.clone())), folders(&dir));
    let mut app = crate::native::make_app(&link, deckcraft_ui_egui::Services::default(), false);
    let empty = app.session.active().unwrap().uid;
    assert!(!link.open(&mut app));
    assert_ne!(app.session.active().unwrap().uid, empty, "control: slides were made from it");
    let save = app.services.host_save.as_mut().unwrap();
    assert!(save("notes.pptx", b"slides", false).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"First\nSecond\n");
}

#[test]
fn desktop_a_dropped_file_that_does_not_belong_changes_nothing_and_says_what_to_do() {
    for name in ["Other.deckcraft", "Other.odp", "Other.ppt", "paper.pdf", "letter.docx"] {
        let (mut h, dir, path, clock) = report(&format!("drop-{name}"));
        let before = std::fs::read(&path).unwrap();
        let other = dir.join(name);
        let doc = h.state().app.session.active().unwrap().doc.clone();
        std::fs::write(&other, deckcraft_engine::cmd::file::save_bytes(&doc, "deckcraft").unwrap()).unwrap();
        drop_file(&mut h, &other);
        wait_and_save(&mut h, &clock);
        assert!(std::fs::read(&path).unwrap() == before, "{name}: Report's file, byte for byte");
        assert_eq!(notice(&h), NOT_FOR_SLIDES, "{name}");
        assert_eq!(open_decks(&h), 1, "{name}");
        new_slide(&mut h);
        wait_and_save(&mut h, &clock);
        assert_eq!(on_disk(&path), 3, "{name}: work goes on in Report");
    }
}

#[test]
fn desktop_a_dropped_deck_opens_by_the_program_and_a_picture_goes_in() {
    let (mut h, dir, path, clock) = report("drop-in");
    let before = std::fs::read(&path).unwrap();
    let other = dir.join("Other.pptx");
    deck(&other, 6);
    drop_file(&mut h, &other);
    assert_eq!(h.state().link.take_requests(), [Request::Open(other)]);
    wait_and_save(&mut h, &clock);
    assert!(std::fs::read(&path).unwrap() == before, "Report is as it was");

    let photo = dir.join("photo.png");
    std::fs::write(&photo, PNG).unwrap();
    drop_file(&mut h, &photo);
    assert!(crate::localfile::dirty(&h.state().app), "the picture went in");
    assert_eq!(notice(&h), "");
    wait_and_save(&mut h, &clock);
    assert!(std::fs::read(&path).unwrap() != before, "and is saved");
    assert_eq!(on_disk(&path), 2);
}

/// The engine's Open command shows the program's dialog; its picture dialog stays its own.
#[test]
fn desktop_the_engines_open_is_the_programs() {
    let (mut h, ..) = report("picker");
    let asked: Rc<std::cell::RefCell<Vec<String>>> = Rc::default();
    let seen = asked.clone();
    let w = h.state_mut();
    w.app.services.pick_open = Some(Box::new(move |purpose: &str| {
        seen.borrow_mut().push(purpose.into());
        None
    }));
    w.link.connect(&mut w.app.services);
    w.app.run("app.openDialog", json!({})).unwrap();
    let pick = w.app.services.pick_open.as_mut().unwrap();
    assert_eq!(pick("picture"), None);
    assert_eq!(*asked.borrow(), ["picture"]);
    assert_eq!(w.link.take_requests(), [Request::Pick]);
}

/// Ctrl+W closes the window as its X does, and nothing in it before that. A held key asks once.
#[test]
fn desktop_ctrl_w_closes_the_window_and_loses_nothing() {
    let (mut h, dir, path, _) = report("ctrl-w");
    let in_the_way = dir.join(format!(".Report.pptx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    new_slide(&mut h);
    let modifiers = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let mut asked = Vec::new();
    for (key, repeat) in [(egui::Key::W, false), (egui::Key::W, true), (egui::Key::F4, false)] {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: true, repeat, modifiers });
        h.step();
        asked.push(h.output().viewport_output.values().flat_map(|v| &v.commands).filter(|c| matches!(c, egui::ViewportCommand::Close)).count());
    }
    assert_eq!(asked, [1, 0, 1]);
    assert_eq!(open_decks(&h), 1);
    let w = h.state_mut();
    assert!(!crate::native::may_close(&mut w.app, &w.link), "it can't be saved: the window stays");
    assert!(w.link.notice().unwrap().contains("couldn't be saved"), "and says so");
    assert!(crate::native::may_close(&mut w.app, &w.link), "closing again quits");
    std::fs::remove_dir(&in_the_way).unwrap();
    assert!(crate::native::may_close(&mut w.app, &w.link), "it can be saved: it closes");
    assert_eq!(on_disk(&path), 3);
}

#[test]
fn desktop_ctrl_w_does_nothing_during_a_slideshow() {
    let (mut h, ..) = report("ctrl-w-show");
    h.state_mut().app.start_show(0, false);
    let modifiers = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    h.input_mut().events.push(Event::Key { key: egui::Key::W, physical_key: None, pressed: true, repeat: false, modifiers });
    h.step();
    assert!(!h.output().viewport_output.values().flat_map(|v| &v.commands).any(|c| matches!(c, egui::ViewportCommand::Close)));
    assert!(h.state().app.show.is_some() && open_decks(&h) == 1);
}

fn may_close(h: &mut Harness<'static, Win>) -> bool {
    let w = h.state_mut();
    crate::native::may_close(&mut w.app, &w.link)
}

/// "Close again to quit" is said about one failed save: a later one asks again.
#[test]
fn desktop_a_later_failed_save_asks_again_before_closing() {
    let (mut h, dir, path, clock) = report("asks-again");
    let in_the_way = dir.join(format!(".Report.pptx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    new_slide(&mut h);
    assert!(!may_close(&mut h), "the save fails: the window stays");
    std::fs::remove_dir(&in_the_way).unwrap();
    clock.set(clock.get() + 20_000.0);
    h.run_steps(3);
    assert_eq!(on_disk(&path), 3, "control: the save worked");
    assert!(!h.state().link.unsaved(&h.state().app));

    // The same words, saved again by hand: that save fails.
    std::fs::create_dir(&in_the_way).unwrap();
    let w = h.state_mut();
    w.link.save_now(&mut w.app);
    assert!(!may_close(&mut h), "another failure: it asks again");
    assert!(may_close(&mut h), "closing again quits");

    // Changed after it asked, with no save that worked in between.
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert!(!may_close(&mut h), "work it never asked about: it asks again");
    assert!(may_close(&mut h), "closing again quits");
    assert_eq!(on_disk(&path), 3, "control: the later saves failed");
}

/// The engine closes the presentation (its File page can): the file is read again, and stays the window's own.
#[test]
fn desktop_a_closed_deck_is_opened_again() {
    let (mut h, dir, path, clock) = report("closed");
    let before = std::fs::read(&path).unwrap();
    h.state_mut().app.run("file.close", json!({})).unwrap();
    h.run_steps(3);
    assert_eq!(notice(&h), READ_AGAIN);
    assert_eq!((slides(&h.state().app), open_decks(&h)), (2, 1));
    wait_and_save(&mut h, &clock);
    assert!(std::fs::read(&path).unwrap() == before, "nothing is saved by that");
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert_eq!(on_disk(&path), 3);
    assert_eq!(names(&dir), ["Report.pptx", "home"]);
}

/// The file's own is closed while another presentation is open: the file comes back alone.
#[test]
fn desktop_a_closed_deck_comes_back_without_the_other_one() {
    let (mut h, dir, path, clock) = report("closed-beside");
    let other = dir.join("Other.pptx");
    deck(&other, 6);
    let app = &mut h.state_mut().app;
    app.open_path(&other.to_string_lossy()).unwrap();
    app.session.close_document(0);
    assert_eq!((slides(app), app.session.documents().len()), (6, 1), "control: only the other one is left");
    h.run_steps(3);
    assert_eq!((slides(&h.state().app), open_decks(&h)), (2, 1));
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert_eq!((on_disk(&path), on_disk(&other)), (3, 6));
}

#[test]
fn desktop_a_new_deck_closed_is_an_empty_one_again() {
    let dir = temp_dir("own-closed-new");
    let clock: Clock = Rc::default();
    let mut h = window(&dir, None, &clock);
    h.state_mut().app.run("file.close", json!({})).unwrap();
    h.run_steps(3);
    assert_eq!(notice(&h), "", "there is no file to open again");
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert_eq!(names(&folders(&dir).documents), [NEW_NAME]);
}

/// A save that fails (something stands where the temporary file goes), then the presentation is
/// closed: the work not saved yet is in the window again, and in the file once saving works.
#[test]
fn desktop_a_closed_deck_with_a_save_that_failed_keeps_its_work() {
    let (mut h, dir, path, clock) = report("stuck");
    let in_the_way = dir.join(format!(".Report.pptx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert!(matches!(h.state().link.saved(), Saved::Failed(_)), "control: the save failed");
    assert_eq!(on_disk(&path), 2);
    h.state_mut().app.run("file.close", json!({})).unwrap();
    h.run_steps(3);
    assert_eq!(slides(&h.state().app), 3);
    std::fs::remove_dir(&in_the_way).unwrap();
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    clock.set(clock.get() + 20_000.0);
    h.run_steps(3);
    assert_eq!(on_disk(&path), 4);
    assert_eq!(names(&dir), ["Report.pptx", "home"]);
}

/// A damaged file: the empty presentation shown instead is not the file, whatever its name.
#[test]
fn desktop_the_empty_deck_shown_for_a_damaged_file_is_never_saved() {
    let dir = temp_dir("own-damaged");
    let path = dir.join("Report.pptx");
    deck(&path, 2);
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    let before = std::fs::read(&path).unwrap();
    let clock: Clock = Rc::default();
    let c = clock.clone();
    let link = Link::new(Box::new(LocalFile::open(path.clone())), folders(&dir)).with_clock(move || c.get());
    let mut app = crate::native::make_app(&link, deckcraft_ui_egui::Services::default(), false);
    assert!(!link.open(&mut app), "control: it does not open");
    let mut h = drawn(app, link);
    new_slide(&mut h);
    let w = h.state_mut();
    let save = w.app.services.host_save.as_mut().unwrap();
    assert!(save("Report.pptx", b"the empty one", false).is_err(), "refused under the file's own name too");
    wait_and_save(&mut h, &clock);
    assert!(std::fs::read(&path).unwrap() == before, "the file, byte for byte");
}

/// The window's X, or the Close that Ctrl+W sends. True: the window stays open.
fn x_is_refused(h: &mut Harness<'static, Win>) -> bool {
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    h.step();
    let commands: Vec<_> = h.output().viewport_output.values().flat_map(|v| v.commands.clone()).collect();
    let stays = commands.contains(&egui::ViewportCommand::CancelClose);
    // DeckCraft's own question, drawn in this very frame, finds nothing to save (it counts a failed
    // save as saved) and closes the window.
    assert!(!stays || !commands.contains(&egui::ViewportCommand::Close), "told to stay open and to close: the work is lost");
    stays
}

/// A new presentation whose first save fails (a file stands where its folder goes) has no file yet
/// and counts as saved for the engine: another file never takes its place.
#[test]
fn desktop_a_new_deck_not_saved_yet_is_never_replaced() {
    let dir = temp_dir("own-first");
    let docs = folders(&dir).documents;
    std::fs::create_dir_all(docs.parent().unwrap()).unwrap();
    std::fs::write(&docs, b"in the way").unwrap();
    let other = dir.join("Other.pptx");
    deck(&other, 6);
    let clock: Clock = Rc::default();
    let mut h = window(&dir, None, &clock);
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert!(matches!(h.state().link.saved(), Saved::Failed(_)) && !crate::localfile::dirty(&h.state().app), "control: its save failed");
    let w = h.state_mut();
    assert!(!crate::native::open_here(&mut w.app, &mut w.link, other.clone(), &folders(&dir)), "the other one needs a window of its own");
    assert_eq!(slides(&h.state().app), 2);
    std::fs::remove_file(&docs).unwrap();
    clock.set(clock.get() + 20_000.0);
    h.run_steps(3);
    assert_eq!(names(&docs), [NEW_NAME]);
    assert_eq!((on_disk(&docs.join(NEW_NAME)), on_disk(&other)), (2, 6));
}

#[test]
fn desktop_a_file_opens_in_a_window_that_holds_nothing_and_in_no_other() {
    let dir = temp_dir("own-here");
    let other = dir.join("Other.pptx");
    deck(&other, 6);
    let clock: Clock = Rc::default();
    for (changed, here) in [(false, true), (true, false)] {
        let mut h = window(&dir, None, &clock);
        if changed {
            new_slide(&mut h);
        }
        let w = h.state_mut();
        assert_eq!(crate::native::open_here(&mut w.app, &mut w.link, other.clone(), &folders(&dir)), here, "changed: {changed}");
        assert_eq!(slides(&h.state().app), if here { 6 } else { 2 });
        assert_eq!(h.state().link.location(), here.then(|| other.clone()));
    }
    let (mut h, dir, ..) = report("here-used");
    let w = h.state_mut();
    assert!(!crate::native::open_here(&mut w.app, &mut w.link, other.clone(), &folders(&dir)), "a window with a file");
    assert_eq!(slides(&h.state().app), 2);
}

/// "Report.pptx" with a save of a third slide that failed, and an empty presentation in its place
/// (what the failed save holds could not be shown), with a fourth slide on it. The answer's last
/// part stands in the way of saving.
fn stuck_behind_an_empty_one(tag: &str) -> (Harness<'static, Win>, PathBuf, PathBuf, Clock, PathBuf) {
    let (mut h, dir, path, clock) = report(tag);
    let in_the_way = dir.join(format!(".Report.pptx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert!(matches!(h.state().link.saved(), Saved::Failed(_)), "control: the save failed");
    h.state().link.stands_in(&h.state().app);
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert_eq!(on_disk(&path), 2, "control");
    (h, dir, path, clock, in_the_way)
}

/// Once the failed save is written, by itself or when the window closes, what stands in its place is
/// a new presentation, and is saved too.
#[test]
fn desktop_work_on_the_empty_deck_becomes_a_new_one_once_the_file_is_saved() {
    for closing in [false, true] {
        let (mut h, dir, path, clock, in_the_way) = stuck_behind_an_empty_one(&format!("empty-{closing}"));
        if closing {
            assert!(x_is_refused(&mut h), "it still can't be saved: the window stays");
        }
        std::fs::remove_dir(&in_the_way).unwrap();
        if closing {
            assert!(!x_is_refused(&mut h), "it can: the window closes");
        } else {
            clock.set(clock.get() + 20_000.0);
            h.run_steps(3);
            wait_and_save(&mut h, &clock);
        }
        assert_eq!(on_disk(&path), 3, "closing: {closing}: the file has its own work");
        let docs = folders(&dir).documents;
        assert!(docs.exists(), "closing: {closing}: the other work is not saved");
        assert_eq!(names(&docs), [NEW_NAME], "closing: {closing}");
        assert_eq!(on_disk(&docs.join(NEW_NAME)), 4, "closing: {closing}");
        assert!(notice(&h).contains("new presentation"), "closing: {closing}: it says so: {}", notice(&h));
        assert_eq!(open_decks(&h), 1);
    }
}

/// The X of the window itself: what isn't saved is saved; when that fails it stays open, once.
#[test]
fn desktop_the_windows_x_saves_and_stays_open_once_when_that_fails() {
    let (mut h, dir, path, _) = report("x");
    let in_the_way = dir.join(format!(".Report.pptx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    new_slide(&mut h);
    assert!(x_is_refused(&mut h));
    // Nor does it close by itself a moment later.
    for frame in 0..5 {
        h.step();
        let closes = h.output().viewport_output.values().flat_map(|v| &v.commands).any(|c| matches!(c, egui::ViewportCommand::Close));
        assert!(!closes, "frame {frame}: the window closes by itself and the work is lost");
        assert!(h.state().app.dialog.is_none(), "frame {frame}: a second question");
    }
    assert!(notice(&h).contains("Close again to quit without saving"), "{}", notice(&h));
    assert!(!x_is_refused(&mut h), "closing again quits");
    assert_eq!(on_disk(&path), 2, "control: nothing could be saved");
    std::fs::remove_dir(&in_the_way).unwrap();
    new_slide(&mut h);
    assert!(!x_is_refused(&mut h), "it can be saved: it closes at once");
    assert_eq!(on_disk(&path), 4);
}

/// The engine's Save As (its File page) makes a copy, and the window goes on saving its own file.
#[test]
fn desktop_the_engines_save_as_makes_a_copy() {
    for picked in ["Report.deckcraft", "Kept.pptx"] {
        let (mut h, dir, path, clock) = report(&format!("save-as-{picked}"));
        let place = dir.join(picked);
        let w = h.state_mut();
        let to = place.to_string_lossy().into_owned();
        w.app.services.pick_save = Some(Box::new(move |_: &str| Some(to.clone())));
        w.link.connect(&mut w.app.services);
        crate::localfile::ELSEWHERE.set(Some(Vec::new()));
        new_slide(&mut h);
        let app = &mut h.state_mut().app;
        if picked.ends_with("pptx") {
            app.save_as_dialog("pptx");
        } else {
            app.run("app.saveAsDialog", json!({})).unwrap();
        }
        h.run_steps(3);
        assert!(!place.exists(), "{picked}: written past the program");
        let asked = crate::localfile::ELSEWHERE.take().unwrap();
        assert_eq!(asked.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Copy of Report.pptx"], "{picked}: one copy asked for");
        let copy = dir.join("home/copy.pptx");
        std::fs::create_dir_all(dir.join("home")).unwrap();
        std::fs::write(&copy, &asked[0].1).unwrap();
        assert_eq!(on_disk(&copy), 3, "{picked}: as it is now");
        new_slide(&mut h);
        wait_and_save(&mut h, &clock);
        assert_eq!(on_disk(&path), 4, "{picked}: the window's own file, with all of it");
        assert_eq!(h.state().link.saved(), Saved::Done, "{picked}");
        // An export asks where, as before.
        let pick = h.state_mut().app.services.pick_save.as_mut().unwrap();
        assert_eq!(pick("Report.pdf"), Some(place.to_string_lossy().into_owned()), "{picked}");
    }
}

/// A template or a slideshow file stays one.
#[test]
fn desktop_a_potx_or_ppsx_is_saved_as_what_it_was() {
    for ext in ["potx", "ppsx"] {
        let dir = temp_dir(&format!("own-{ext}"));
        let path = dir.join(format!("Report.{ext}"));
        let made = dir.join("made.pptx");
        deck(&made, 2);
        let mut app = SlideApp::new(deckcraft_engine::Session::new(), deckcraft_ui_egui::Services::default());
        app.open_from_host(Some("made.pptx"), &std::fs::read(&made).unwrap());
        let doc = app.session.active().unwrap().doc.clone();
        std::fs::write(&path, deckcraft_engine::cmd::file::save_bytes(&doc, ext).unwrap()).unwrap();
        let clock: Clock = Rc::default();
        let mut h = window(&dir, Some(path.clone()), &clock);
        new_slide(&mut h);
        wait_and_save(&mut h, &clock);
        assert_eq!(on_disk(&path), 3, "{ext}: control: saved");
        let doc = h.state().app.session.active().unwrap().doc.clone();
        let bytes = |format| deckcraft_engine::cmd::file::save_bytes(&doc, format).unwrap();
        assert!(bytes(ext) != bytes("pptx"), "{ext}: control: they differ");
        assert!(std::fs::read(&path).unwrap() == bytes(ext), "{ext}: saved as what it was");
    }
}

/// Closing during a slideshow: when that is refused the show ends, or the sentence is behind it.
#[test]
fn desktop_a_close_refused_during_a_slideshow_ends_the_show() {
    let (mut h, dir, path, _) = report("x-show");
    let in_the_way = dir.join(format!(".Report.pptx.{}.tmp", std::process::id()));
    std::fs::create_dir(&in_the_way).unwrap();
    new_slide(&mut h);
    h.state_mut().app.start_show(0, false);
    h.step();
    assert!(h.state().app.show.is_some(), "control: the show runs");
    assert!(x_is_refused(&mut h));
    assert!(h.state().app.show.is_none(), "the sentence is behind the show");
    assert!(notice(&h).contains("Close again to quit without saving"), "{}", notice(&h));
    std::fs::remove_dir(&in_the_way).unwrap();
    h.state_mut().app.start_show(0, false);
    h.step();
    assert!(!x_is_refused(&mut h), "it can be saved: the window closes, show or not");
    assert_eq!(on_disk(&path), 3);
}

/// "Close again to quit" holds as long as the title row says so, not for ever.
#[test]
fn desktop_closing_asks_again_once_the_sentence_has_gone() {
    let (mut h, dir, path, clock) = report("asks-later");
    std::fs::create_dir(dir.join(format!(".Report.pptx.{}.tmp", std::process::id()))).unwrap();
    new_slide(&mut h);
    assert!(x_is_refused(&mut h));
    clock.set(clock.get() + 19_000.0);
    assert!(notice(&h).contains("Close again"), "control: still said");
    clock.set(clock.get() + 2_000.0);
    assert!(!notice(&h).contains("Close again"), "control: gone");
    assert!(x_is_refused(&mut h), "it asks again");
    assert!(notice(&h).contains("Close again"), "and says so again: {}", notice(&h));
    assert!(!x_is_refused(&mut h), "closing again quits");
    assert_eq!(on_disk(&path), 2, "control: nothing could be saved");
}

/// The next Save window is answered with `place`.
fn pick(place: Option<PathBuf>) {
    crate::localfile::ELSEWHERE.set(Some(Vec::new()));
    crate::localfile::PICKED.set(place);
}

fn asked_for() -> Vec<String> {
    crate::localfile::ELSEWHERE.take().unwrap().into_iter().map(|(name, _)| name).collect()
}

#[test]
fn desktop_a_copy_says_how_it_went_and_never_replaces_the_open_file() {
    for how in ["picked", "cancelled", "failed", "itself"] {
        let (mut h, dir, path, clock) = report(&format!("copy-{how}"));
        let w = h.state_mut();
        w.app.services.pick_save = Some(Box::new(|name: &str| panic!("{name}")));
        w.link.connect(&mut w.app.services);
        pick(match how {
            "picked" => Some(dir.join("Mine.pptx")),
            "failed" => Some(dir.join("no folder/Mine.pptx")),
            "itself" => Some(path.clone()),
            _ => None,
        });
        new_slide(&mut h);
        h.state_mut().app.save_as_dialog("pptx");
        h.run_steps(3);
        assert_eq!(asked_for(), ["Copy of Report.pptx"], "{how}");
        let said = notice(&h);
        match how {
            "picked" => {
                assert_eq!(said, "Saved a copy as \"Mine.pptx\". \"Report.pptx\" is still the file open here.");
                assert_eq!(on_disk(&dir.join("Mine.pptx")), 3);
            }
            "failed" => assert!(said.starts_with("Couldn't save \"Mine.pptx\": "), "{said}"),
            "itself" => assert!(said.contains("is the file open in this window"), "{said}"),
            _ => assert_eq!(said, ""),
        }
        assert_eq!(on_disk(&path), 2, "{how}: not by that");
        wait_and_save(&mut h, &clock);
        assert_eq!(on_disk(&path), 3, "{how}: the window's own file");
        assert!(!names(&dir).iter().any(|n| n.contains("conflicted")), "{how}: {:?}", names(&dir));
    }
}

/// File › Download, and DeckCraft's own exports: a file that could not be written is said, and the
/// open file is never the place.
#[test]
fn desktop_a_failed_download_or_export_is_said() {
    let (mut h, dir, path, _) = report("export-fails");
    let before = std::fs::read(&path).unwrap();
    pick(Some(dir.join("no folder/Report.pdf")));
    h.state_mut().app.services.download.as_mut().unwrap()("Report.pdf", b"%PDF");
    h.run_steps(2);
    assert_eq!(asked_for(), ["Report.pdf"]);
    assert!(notice(&h).starts_with("Couldn't save \"Report.pdf\": "), "{}", notice(&h));

    for (to, said) in
        [(dir.join("no folder/Out.pdf"), "Couldn't export: "), (path.clone(), "\"Report.pptx\" is the file open"), (dir.join("Out.pdf"), "")]
    {
        h.state().link.say(String::new());
        let w = h.state_mut();
        let place = to.to_string_lossy().into_owned();
        w.app.services.pick_save = Some(Box::new(move |_: &str| Some(place.clone())));
        w.link.connect(&mut w.app.services);
        let got = w.app.export_as("pdf", json!({}));
        h.run_steps(2);
        assert_eq!(got, said.is_empty(), "{}", to.display());
        assert!(if said.is_empty() { notice(&h).is_empty() } else { notice(&h).starts_with(said) }, "{}: {}", to.display(), notice(&h));
    }
    assert!(dir.join("Out.pdf").exists());
    assert!(std::fs::read(&path).unwrap() == before, "the open file");
}

/// The Open window offers three types, each saved as what it is (`desktop_a_potx_or_ppsx…`). A file of
/// another type can only come from the command line: nothing is ever written into it.
#[test]
fn desktop_a_file_of_another_type_is_never_written() {
    assert_eq!(crate::localfile::SLIDE_EXTS, ["pptx", "potx", "ppsx"]);
    let (h, dir, path, _) = report("types");
    let doc = h.state().app.session.active().unwrap().doc.clone();
    for ext in ["ppt", "odp", "pptm", "txt", "md", "rtf", "deckcraft"] {
        let file = dir.join(format!("Old.{ext}"));
        let bytes = match ext {
            "txt" | "md" => b"One\n\tTwo\n".to_vec(),
            "rtf" | "deckcraft" => deckcraft_engine::cmd::file::save_bytes(&doc, ext).unwrap(),
            // Really a presentation, under a name of a type that is not written.
            _ => std::fs::read(&path).unwrap(),
        };
        std::fs::write(&file, &bytes).unwrap();
        let clock: Clock = Rc::default();
        let c = clock.clone();
        let link = Link::new(Box::new(LocalFile::open(file.clone())), folders(&dir)).with_clock(move || c.get());
        let mut app = crate::native::make_app(&link, deckcraft_ui_egui::Services::default(), false);
        let opened = link.open(&mut app);
        let mut h = drawn(app, link);
        new_slide(&mut h);
        wait_and_save(&mut h, &clock);
        press_key(&mut h, egui::Key::S);
        assert!(std::fs::read(&file).unwrap() == bytes, "{ext} (opened: {opened}): its bytes changed");
        assert_ne!(h.state().link.saved(), Saved::Done, "{ext}: nothing was saved, so it isn't said");
    }
    // Control: the same steps do write a .pptx.
    let clock: Clock = Rc::default();
    let mut h = window(&dir, Some(path.clone()), &clock);
    new_slide(&mut h);
    wait_and_save(&mut h, &clock);
    assert_eq!(on_disk(&path), 3);
}

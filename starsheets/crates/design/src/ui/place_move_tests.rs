#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::cell::Cell;
use std::cell::Cell as Cell2;

fn info(text: &str, can_move: bool) -> PlaceInfo {
    PlaceInfo { crumbs: text.split(" \u{203a} ").map(|c| (c.to_string(), None)).collect(), text: text.into(), can_move, owner: "ada".into() }
}

fn files() -> Json {
    serde_json::json!({
        "space": "ada",
        "files": [],
        "folders": ["ada", "ada/Work", "ada/Work/2026", "ada/Home"]
    })
}

type Targets = std::rc::Rc<Cell2<Vec<(String, egui::Rect)>>>;

/// The header's folder icon and the dialog, as the shell wires them (shell.rs title_and_menus).
fn app(saved: bool) -> (Harness<'static, ()>, Targets, std::rc::Rc<Cell<bool>>) {
    let targets = std::rc::Rc::new(Cell2::new(Vec::new()));
    let saved_flag = std::rc::Rc::new(Cell::new(saved));
    let (t, f) = (targets.clone(), saved_flag.clone());
    let h = Harness::builder().with_size(egui::vec2(1000.0, 800.0)).allow_missing_glyphs().build_ui(move |ui| {
        let mut out = crate::header::Out::default();
        if let Some(p) = place() {
            let pl = crate::header::Place { crumbs: &p.crumbs, text: &p.text, can_move: p.can_move };
            crate::header::place_button(ui, Look::pick(false), &pl, &mut out);
        }
        if out.place {
            click();
        }
        super::ui(ui.ctx(), f.get(), &host());
        let all = out.targets.iter().map(|(n, r)| (n.to_string(), *r)).collect::<Vec<_>>();
        t.set(all);
    });
    (h, targets, saved_flag)
}

fn press(h: &mut Harness<'_, ()>, at: egui::Pos2) {
    h.event(egui::Event::PointerMoved(at));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
}

fn target(t: &Cell2<Vec<(String, egui::Rect)>>, name: &str) -> egui::Rect {
    let v = t.take();
    let own = v.iter().find(|(n, _)| n == name).map(|(_, r)| *r);
    t.set(v);
    own.or_else(|| TG.with(|g| g.borrow().get(name).copied()))
        .unwrap_or_else(|| panic!("no target {name}; drawn: {:?}", TG.with(|g| g.borrow().keys().cloned().collect::<Vec<_>>())))
}

thread_local! { static TG: std::cell::RefCell<HashMap<String, egui::Rect>> = Default::default(); }

fn record(_: &egui::Context, n: &str, r: egui::Rect) {
    TG.with(|g| g.borrow_mut().insert(n.to_string(), r));
}

fn show(ctx: &egui::Context) -> bool {
    Host::bar_show(ctx, Look::pick(false), &record)
}

fn host() -> Host<'static> {
    Host { look: Look::pick(false), icon: &|_, _| None, target: &record, modal: &|_| {}, say: &Host::bar_say, show: &show }
}

fn open_with_file(h: &mut Harness<'_, ()>) {
    reset();
    sync("sheets", "", Some(("f1", "Budget.xlsx", "ada/Work/2026")));
    assert_eq!(take_requests(), vec![Net::Place("f1".into())], "the place is asked for on open");
    apply(&h.ctx, Reply::Place(Ok(info("My files \u{203a} Work \u{203a} 2026", true))));
    h.run();
}

/// Done when 1: a click on `bar:place` opens "Move "Budget"".
#[test]
fn click_on_the_folder_icon_opens_move() {
    let (mut h, t, _) = app(true);
    open_with_file(&mut h);
    press(&mut h, target(&t, "bar:place").center());
    assert_eq!(take_requests(), vec![Net::List], "the click asks for the folders");
    apply(&h.ctx, Reply::List(Ok(files())));
    h.run();
    assert!(h.query_by_label("Move \u{201c}Budget\u{201d}").is_some(), "the picker opens");
    assert!(h.query_by_label("Move here").is_some(), "Move here is on when saved");
}

/// Done when 2: with unsaved edits Move reads "Saving first…" and moves nothing.
#[test]
fn unsaved_edits_make_move_wait() {
    let (mut h, t, _) = app(false);
    open_with_file(&mut h);
    press(&mut h, target(&t, "bar:place").center());
    take_requests();
    apply(&h.ctx, Reply::List(Ok(files())));
    h.run();
    assert!(h.query_by_label("Saving first\u{2026}").is_some(), "the button says why");
    let main = target(&t, "sheets:move:main");
    press(&mut h, main.center());
    assert!(take_requests().iter().all(|n| !matches!(n, Net::Move { .. })), "no move while saving");
}

/// Moving into a folder sends the move with `from=`, then shows "Moved to …" with Undo; Undo goes back.
#[test]
fn move_then_undo() {
    let (mut h, t, _) = app(true);
    open_with_file(&mut h);
    press(&mut h, target(&t, "bar:place").center());
    take_requests();
    apply(&h.ctx, Reply::List(Ok(files())));
    h.run();
    // Up from 2026's parent (Work) to My files, then into Home.
    press(&mut h, target(&t, "sheets:move:back").center());
    h.run();
    press(&mut h, target(&t, "sheets:move:row:Home").center());
    h.run();
    press(&mut h, target(&t, "sheets:move:main").center());
    assert_eq!(take_requests(), vec![Net::Move { id: "f1".into(), to: "ada/Home".into(), from: "ada/Work/2026/Budget.xlsx".into() }]);
    apply(&h.ctx, Reply::Moved(Ok(Moved { name: "Budget.xlsx".into(), folder: "ada/Home".into(), version: None })));
    h.run();
    assert!(h.query_by_label("Moved to Home").is_some(), "the toast says where");
    assert_eq!(take_requests(), vec![Net::Place("f1".into())], "the place is read again");
    press(&mut h, target(&t, "snackbar:action").center());
    assert_eq!(
        take_requests(),
        vec![Net::Undo { id: "f1".into(), to: "ada/Work/2026".into(), from: "ada/Home/Budget.xlsx".into(), name: "Budget.xlsx".into() }]
    );
}

/// The browser run's order: pick a row, the folder list answers again (a refresh), then Move
/// here. The pick survives, the move is asked for at once (a repaint, so the web app sends it
/// without another mouse move), and `from` is the file's own path, which the server's
/// still-there check compares with (a folder there made the real move fail with 409).
#[test]
fn move_after_a_refresh_sends_the_files_own_path() {
    let (mut h, t, _) = app(true);
    open_with_file(&mut h);
    press(&mut h, target(&t, "bar:place").center());
    take_requests();
    apply(&h.ctx, Reply::List(Ok(files())));
    h.run();
    press(&mut h, target(&t, "sheets:move:back").center());
    h.run();
    press(&mut h, target(&t, "sheets:move:row:Home").center());
    h.run();
    apply(&h.ctx, Reply::List(Ok(files())));
    h.run();
    press(&mut h, target(&t, "sheets:move:main").center());
    let sent = take_requests();
    assert_eq!(sent, vec![Net::Move { id: "f1".into(), to: "ada/Home".into(), from: "ada/Work/2026/Budget.xlsx".into() }]);
}

/// Card 310 data review (slice 4): ada's Budget into bob's shared "Holiday" sends no move
/// until she answers "Change who owns it?"; Cancel moves nothing, Move sends it.
#[test]
fn another_owners_folder_asks_before_any_move() {
    let shared = serde_json::json!({
        "space": "ada",
        "files": [],
        "folders": ["ada", "ada/Work", "ada/Work/2026", "ada/Home", "~9/Holiday"],
        "folder_info": { "~9/Holiday": { "owner": "bob", "role": "editor" } },
        "shared": { "folders": ["~9/Holiday"] },
        "people": [{ "username": "bob", "name": "Bob" }]
    });
    for answer in ["sheets:move:owner:cancel", "sheets:move:owner:move"] {
        let (mut h, t, _) = app(true);
        open_with_file(&mut h);
        press(&mut h, target(&t, "bar:place").center());
        take_requests();
        apply(&h.ctx, Reply::Users([("bob".to_string(), "Bob Smith".to_string())].into()));
        apply(&h.ctx, Reply::List(Ok(shared.clone())));
        h.run();
        press(&mut h, target(&t, "sheets:move:back").center());
        h.run();
        press(&mut h, target(&t, "sheets:move:row:Holiday (shared by Bob)").center());
        h.run();
        press(&mut h, target(&t, "sheets:move:main").center());
        h.run();
        assert!(take_requests().iter().all(|n| !matches!(n, Net::Move { .. })), "no move request before the answer");
        assert!(h.query_by_label_contains("Change who owns it?").is_some(), "the owner question shows");
        assert!(
            test_state()["owner_ask"].as_str().is_some_and(|q| q.contains("Bob Smith") && !q.contains("bob")),
            "names the display name, not the username"
        );
        press(&mut h, target(&t, answer).center());
        h.run();
        let moves: Vec<Net> = take_requests().into_iter().filter(|n| matches!(n, Net::Move { .. })).collect();
        if answer.ends_with("cancel") {
            assert!(moves.is_empty(), "Cancel moves nothing");
            assert!(test_state()["open"] == false, "and closes the dialog");
        } else {
            assert_eq!(
                moves,
                vec![Net::Move { id: "f1".into(), to: "~9/Holiday".into(), from: "ada/Work/2026/Budget.xlsx".into() }],
                "Move sends it"
            );
        }
    }
}

/// A move reply that comes after another file was opened is ignored (no Undo for the wrong file).
#[test]
fn a_late_move_reply_for_another_file_is_ignored() {
    let (mut h, _, _) = app(true);
    open_with_file(&mut h);
    sync("sheets", "", Some(("f2", "Other.xlsx", "ada/Home")));
    take_requests();
    apply(&h.ctx, Reply::Moved(Ok(Moved { name: "Budget.xlsx".into(), folder: "ada/Home".into(), version: None })));
    h.run();
    assert_eq!(test_state()["undo"], false, "no Undo");
    assert!(h.query_by_label("Moved to Home").is_none(), "no toast");
}

/// Done when 3: after a `Moved{folder}` (another tab, or ours) the hover shows the new place.
#[test]
fn a_live_move_updates_the_hover_text() {
    let (mut h, _, _) = app(true);
    open_with_file(&mut h);
    assert_eq!(place().map(|p| p.text).as_deref(), Some("My files \u{203a} Work \u{203a} 2026"));
    sync("sheets", "", Some(("f1", "Budget.xlsx", "ada/Home")));
    assert_eq!(take_requests(), vec![Net::Place("f1".into())], "the folder changed: ask where it is now");
    apply(&h.ctx, Reply::Place(Ok(info("My files \u{203a} Home", true))));
    assert_eq!(place().map(|p| p.text).as_deref(), Some("My files \u{203a} Home"));
}

/// A viewer's click opens nothing (no Move).
#[test]
fn a_viewer_gets_no_move() {
    let (mut h, t, _) = app(true);
    open_with_file(&mut h);
    apply(&h.ctx, Reply::Place(Ok(info("Shared with me", false))));
    h.run();
    press(&mut h, target(&t, "bar:place").center());
    assert!(take_requests().is_empty(), "no folder list, no dialog");
}

#[test]
fn every_server_call_is_an_absolute_url() {
    // A page under /docs/ or /slides/ resolves a relative url to the HTML fallback, never the API.
    let all = [
        Net::Place("a b".into()),
        Net::List,
        Net::Move { id: "i".into(), to: "t".into(), from: "f".into() },
        Net::Undo { id: "i".into(), to: "t".into(), from: "f".into(), name: "n".into() },
        Net::NewFolder("p".into()),
    ];
    let mut count = 0;
    for n in &all {
        for (_, url) in calls(n) {
            count += 1;
            assert!(url.starts_with("/api/"), "relative url from the move driver: {url}");
        }
    }
    assert_eq!(count, 6, "every call of every request was checked");
}

/// Card 340 S2d: a `.doc`/`.rtf` open in Docs before its first Save. Its folder icon reads the
/// original's place, but Move never moves the original (it once did, and the next save made
/// `Letter.rtf.xlsx`): it only picks where that first save goes, handed to the app with the
/// `.docx` name. A person who may not move the original (here `can_move: false`) still picks.
#[test]
fn before_the_first_save_move_only_picks_where_it_goes() {
    let (mut h, t, _) = app(true);
    reset();
    sync_first_save("sheets", "ada", ("f1", "Letter.docx", "ada/Work/2026"), true);
    assert_eq!(take_requests(), vec![Net::Place("f1".into())], "the original's place is asked for");
    apply(&h.ctx, Reply::Place(Ok(info("My files \u{203a} Work \u{203a} 2026", false))));
    h.run();
    assert_eq!(test_state()["first_save"], true);
    press(&mut h, target(&t, "bar:place").center());
    assert_eq!(take_requests(), vec![Net::List], "the click opens Move although the original can't be moved");
    apply(&h.ctx, Reply::List(Ok(files())));
    h.run();
    assert!(h.query_by_label("Move \u{201c}Letter\u{201d}").is_some(), "the picker names the new file");
    press(&mut h, target(&t, "sheets:move:back").center());
    h.run();
    press(&mut h, target(&t, "sheets:move:row:Home").center());
    h.run();
    press(&mut h, target(&t, "sheets:move:main").center());
    h.run();
    let asked = take_requests();
    assert!(asked.iter().all(|n| !matches!(n, Net::Move { .. } | Net::Undo { .. })), "nothing moves on the server: {asked:?}");
    assert_eq!(take_moved(), Some(Moved { name: "Letter.docx".into(), folder: "ada/Home".into(), version: None }), "the app gets the folder");
    assert!(h.query_by_label("Its first save goes to Home; the original stays where it is").is_some(), "the toast says so");
    assert_eq!(place().map(|p| p.text), Some("Home".to_string()), "the icon shows the picked folder");
    // The app passes the picked folder back each frame: nothing is asked again, and a late reply
    // about the original's place does not draw over the pick.
    sync_first_save("sheets", "ada", ("f1", "Letter.docx", "ada/Home"), true);
    assert!(take_requests().is_empty());
    apply(&h.ctx, Reply::Place(Ok(info("My files \u{203a} Work \u{203a} 2026", false))));
    assert_eq!(place().map(|p| p.text), Some("Home".to_string()), "the pick stays drawn");
    // The first save made the .docx: a plain sync, even with the same id, starts over (a later
    // Move is a real move of the new file).
    sync("sheets", "ada", Some(("f1", "Letter.docx", "ada/Home")));
    assert_eq!(test_state()["first_save"], false);
    assert_eq!(take_requests(), vec![Net::Place("f1".into())], "the file's own place is read");
}

/// Card 340 S2d: someone who may only view a `.doc`/`.rtf` makes no first save, so the folder icon
/// offers no pick, even when their role is known only after the icon was drawn or clicked.
#[test]
fn a_viewer_picks_no_folder_for_a_first_save() {
    let (mut h, t, _) = app(true);
    reset();
    let file = ("f1", "Letter.docx", "ada/Work/2026");
    sync_first_save("sheets", "bob", file, true);
    apply(&h.ctx, Reply::Place(Ok(info("Shared with me", false))));
    h.run();
    press(&mut h, target(&t, "bar:place").center());
    assert!(take_requests().contains(&Net::List), "control: a pick is offered while the role is unknown");
    sync_first_save("sheets", "bob", file, false);
    apply(&h.ctx, Reply::List(Ok(files())));
    h.run();
    assert_eq!(test_state()["open"], false, "the picker does not open for a viewer");
    press(&mut h, target(&t, "bar:place").center());
    assert!(take_requests().is_empty(), "a viewer's click asks for nothing");
    assert_eq!(take_moved(), None);
}

/// Card 349: a page before the server answered with a "yes": nothing was moved, made or put back.
#[test]
fn s349j_a_page_that_says_yes_moved_nothing() {
    let page = || Ok((200, b"<html>Sign in</html>".to_vec()));
    let place = Ok((200, br#"{"folder":"ada/Home","name":"Budget.xlsx"}"#.to_vec()));
    let (id, name, from) = ("f1".to_string(), "Budget.xlsx".to_string(), "ada/Work/2026/Budget.xlsx".to_string());
    let to = "ada/Home".to_string();
    for n in [
        Net::Move { id: id.clone(), to: to.clone(), from: from.clone() },
        Net::Undo { id, to: to.clone(), from, name },
        Net::NewFolder(to),
    ] {
        let words = format!("{n:?}");
        let got = format!("{:?}", replies(n, vec![page(), place.clone(), page()]));
        assert!(got.contains(FOREIGN) && !got.contains("Ok("), "{words}: {got}");
    }
}

/// An Undo such a page answered: the file is still where it was moved to, and Undo is there again.
#[test]
fn s349j_an_undo_a_page_answered_is_offered_again() {
    let (mut h, t, _) = app(true);
    open_with_file(&mut h);
    press(&mut h, target(&t, "bar:place").center());
    take_requests();
    apply(&h.ctx, Reply::List(Ok(files())));
    h.run();
    press(&mut h, target(&t, "sheets:move:back").center());
    h.run();
    press(&mut h, target(&t, "sheets:move:row:Home").center());
    h.run();
    press(&mut h, target(&t, "sheets:move:main").center());
    apply(&h.ctx, Reply::Moved(Ok(Moved { name: "Budget.xlsx".into(), folder: "ada/Home".into(), version: None })));
    h.run();
    let undo = Net::Undo { id: "f1".into(), to: "ada/Work/2026".into(), from: "ada/Home/Budget.xlsx".into(), name: "Budget.xlsx".into() };
    for _ in 0..2 {
        take_requests();
        press(&mut h, target(&t, "snackbar:action").center());
        assert_eq!(take_requests(), std::slice::from_ref(&undo), "the same Undo");
        apply(&h.ctx, Reply::Undone(Err(FOREIGN.into())));
        h.run();
        assert!(h.query_by_label_contains("Couldn't undo: something other than Starbase answered").is_some());
        assert_eq!(take_requests(), vec![Net::Place("f1".into())], "asked again where it is");
    }
    press(&mut h, target(&t, "snackbar:action").center());
    apply(&h.ctx, Reply::Undone(Ok(())));
    h.run();
    assert!(h.query_by_label("Moved back").is_some());
}

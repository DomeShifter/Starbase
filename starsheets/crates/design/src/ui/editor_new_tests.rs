//! Card 293 S8: File > New inside an open file (tests 23 and 24, the editor-independent halves).

use super::*;
use crate::ui::new_dialog::{OFFLINE, OFFLINE_SAVE, STILL_SAVING, STILL_SAVING_DOCUMENT, TEMPLATE_LINE};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn no_icon(_: &str, _: Color32) -> Option<egui::Image<'static>> {
    None
}

struct T {
    n: EditorNew,
    folders: Vec<String>,
    files: Vec<(String, String)>,
    outs: Vec<EditorOut>,
}

fn harness(n: EditorNew) -> Harness<'static, T> {
    let t =
        T { n, folders: vec!["ann/Home projects".into(), "ann/Home projects/Garden".into(), "ann/Tax".into()], files: Vec::new(), outs: Vec::new() };
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, t: &mut T| {
            let l = EditorListing { folders: &t.folders, files: &t.files };
            let o = t.n.show(ui.ctx(), Look::pick(false), &no_icon, &l);
            if o != EditorOut::Nothing {
                t.outs.push(o);
            }
        },
        t,
    );
    for _ in 0..4 {
        h.step();
    }
    h
}

/// 23: File > New opens the popup saving in the open file's folder, with "Opens in a new tab".
#[test]
fn t23_popup_saves_in_the_open_files_folder_and_says_new_tab() {
    let h = harness(EditorNew::open(NewKind::Spreadsheet, "ann/Home projects", "ann", "tok"));
    h.get_by_label("New spreadsheet");
    h.get_by_label_contains("Home projects");
    h.get_by_label(crate::ui::new_dialog::NEW_TAB);
    assert_eq!(h.state().n.full_folder(), "ann/Home projects");
}

/// 23: Create asks for the FULL folder path and the popup's token; Cancel makes nothing.
#[test]
fn t23_create_sends_full_folder_and_cancel_makes_nothing() {
    let mut h = harness(EditorNew::open(NewKind::Document, "ann/Home projects", "ann", "tok1"));
    h.get_by_label("Create").click();
    for _ in 0..4 {
        h.step();
    }
    match h.state().outs.as_slice() {
        [EditorOut::Create(a)] => {
            assert_eq!((a.kind, a.folder.as_str(), a.token.as_str()), (NewKind::Document, "ann/Home projects", "tok1"));
            assert!(a.query().starts_with("api/new?kind=doc&name=Untitled%20document&folder=ann%2FHome%20projects"), "{}", a.query());
        }
        o => panic!("{o:?}"),
    }
    let mut h = harness(EditorNew::open(NewKind::Document, "ann", "ann", "t"));
    h.get_by_label("Cancel").click();
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(h.state().outs, vec![EditorOut::Cancel]);
}

/// 23: Change… browses the editor's own folder list.
#[test]
fn t23_change_lists_the_folders_inside() {
    let mut h = harness(EditorNew::open(NewKind::Spreadsheet, "ann", "ann", "t"));
    h.get_by_label("Change…").click();
    for _ in 0..4 {
        h.step();
    }
    // The picker's rows are painted, not labelled: walk them through the picker's own model.
    let t = h.state_mut();
    let b = t.n.state.picker.as_mut().expect("the picker is open");
    let Some(Ask::Browse { at, .. }) = b.enter(1) else { panic!("second folder opens") };
    assert_eq!(at, "Tax");
    let back = b.up().expect("up to the top");
    let l = EditorListing { folders: &t.folders, files: &t.files };
    t.n.answer(back, &l);
    let b = t.n.state.picker.as_mut().unwrap();
    let Some(Ask::Browse { at, .. }) = b.enter(0) else { panic!("first folder opens") };
    assert_eq!(at, "Home projects");
}

/// 23: a name already in the folder shows the "(2)" note, from the editor's file list.
#[test]
fn t23_clash_note_uses_the_files_in_that_folder() {
    let mut h = harness(EditorNew::open(NewKind::Spreadsheet, "ann", "ann", "t"));
    h.state_mut().files.push(("ann".into(), "Untitled spreadsheet.xlsx".into()));
    for _ in 0..4 {
        h.step();
    }
    h.get_by_label_contains("Untitled spreadsheet (2)");
}

/// 24: the old `?new=1&folder=F` links go to Drive's `?new=<kind>&dir=F`.
#[test]
fn t24_old_new_links_redirect_to_drive() {
    assert_eq!(old_new_redirect("?new=1&folder=ann%2FTax", "doc").as_deref(), Some("?new=doc&dir=ann%2FTax"));
    assert_eq!(old_new_redirect("?new=1", "sheet").as_deref(), Some("?new=sheet"));
    assert_eq!(old_new_redirect("?folder=x&new=1", "doc").as_deref(), Some("?new=doc&dir=x"));
    assert_eq!(old_new_redirect("?file=abc", "doc"), None);
    assert_eq!(old_new_redirect("?new=sheet&dir=x", "sheet"), None);
    assert_eq!(old_new_redirect("", "sheet"), None);
}

/// Follow-up to 293 S8: Create is single-shot. After the popup gave up waiting (30 s), a second
/// Create is not sent while the first request is still out; once it failed for real, Create works again.
#[test]
fn a_second_create_is_not_sent_while_the_first_is_on_its_way() {
    let mut h = harness(EditorNew::open(NewKind::Document, "ann", "ann", "t"));
    h.get_by_label("Create").click();
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(h.state().outs.len(), 1, "the first press sends");
    h.state_mut().n.state.failed(OFFLINE);
    for _ in 0..4 {
        h.step();
    }
    h.get_by_label("Create").click();
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(h.state().outs.len(), 1, "no second request while the first is out: {:?}", h.state().outs);
    h.state_mut().n.failed("Could not reach Starbase.");
    for _ in 0..4 {
        h.step();
    }
    h.get_by_label("Create").click();
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(h.state().outs.len(), 2, "after a real failure the person can try again");
}

/// Follow-up to 293 S8 (spec test 30): a blocked new tab leaves the "Made … Open" bar.
#[test]
fn a_blocked_tab_leaves_a_made_bar_with_an_open_button() {
    let clicked = std::rc::Rc::new(std::cell::Cell::new(false));
    let c = clicked.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui(move |ui| {
        let ctx = ui.ctx().clone();
        crate::ui::message_bar::show(&ctx, Look::pick(true));
        if made_open_clicked(&ctx) {
            c.set(true);
        }
    });
    for _ in 0..2 {
        h.step();
    }
    say_made(&h.ctx, "Garden jobs.xlsx");
    for _ in 0..4 {
        h.step();
    }
    h.get_by_label_contains("Made \u{201c}Garden jobs\u{201d}.");
    h.get_by_label("Open").click();
    for _ in 0..4 {
        h.step();
    }
    assert!(clicked.get(), "Open was heard");
}

fn steps(h: &mut Harness<'_, T>) {
    for _ in 0..4 {
        h.step();
    }
}

fn asked(h: &Harness<'_, T>) -> NewAsk {
    match h.state().outs.last() {
        Some(EditorOut::Create(a)) => a.clone(),
        o => panic!("{o:?}"),
    }
}

/// Card 629: File > Save as template. Beside the open file when that is mine, else in My files; no tab.
#[test]
fn save_as_template_saves_beside_my_file_and_opens_no_tab() {
    let mut h = harness(EditorNew::save_template("ann/Tax", "ann", "tok", "f1", "Club v1.2.docx"));
    h.get_by_label("Save as template");
    h.get_by_label(TEMPLATE_LINE);
    assert!(h.query_by_label(crate::ui::new_dialog::NEW_TAB).is_none() && h.query_by_label("Start from").is_none());
    h.get_by_label("Save").click();
    steps(&mut h);
    let a = asked(&h);
    assert_eq!((a.name.as_str(), a.folder.as_str(), a.template.as_str(), a.as_template), ("Club v1.2", "ann/Tax", "file:f1", true));
    // Nothing answered: the words name the button that is there.
    let now = h.ctx.input(|i| i.time);
    h.input_mut().time = Some(now + GIVE_UP_AFTER + 1.0);
    steps(&mut h);
    h.get_by_label(OFFLINE_SAVE);
    for folder in ["bob/Shared", "drives/team", "annabel", ""] {
        assert_eq!(EditorNew::save_template(folder, "ann", "t", "f1", "A.docx").full_folder(), "ann", "{folder}");
    }
    assert_eq!(EditorNew::save_template("Tax", "", "t", "f1", "A.docx").full_folder(), "Tax", "without sign-in every folder is mine");
}

/// From an open template: that one card, in My files, in a new tab.
#[test]
fn a_document_from_the_open_template_goes_in_my_files() {
    let mut h = harness(EditorNew::from_template("ann", "tok", "f1", "Club letter.dotx"));
    h.get_by_label("New document");
    h.get_by_label(crate::ui::new_dialog::NEW_TAB);
    assert!(h.query_by_label("Blank").is_none());
    h.get_by_label("Create").click();
    steps(&mut h);
    let a = asked(&h);
    assert_eq!((a.name.as_str(), a.folder.as_str(), a.template.as_str(), a.as_template), ("Club letter", "ann", "file:f1", false));
}

fn listed(id: &str, folder: &str, name: &str) -> (String, String, String) {
    (id.into(), folder.into(), name.into())
}

/// File > New document offers my own templates after the built-in ones: mine only, and once.
#[test]
fn new_document_offers_my_own_templates() {
    let mut n = EditorNew::open(NewKind::Document, "ann", "ann", "tok");
    let built_in = n.choices.len();
    let files = [
        listed("1", "ann/Tax", "Zebra.DOTX"),
        listed("2", "ann", "Club letter.dotx"),
        listed("3", "ann", "Club letter.docx"),
        listed("4", "bob", "Bob's.dotx"),
        listed("5", "annabel", "Hers.dotx"),
    ];
    n.offer(&files);
    n.offer(&[listed("6", "ann", "Later.dotx")]);
    let own: Vec<(&str, &str)> = n.choices[built_in..].iter().map(|c| (c.key.as_str(), c.name.as_str())).collect();
    assert_eq!(own, [("file:2", "Club letter"), ("file:1", "Zebra")]);
    let mut h = harness(n);
    h.get_by_label("Club letter").click();
    steps(&mut h);
    h.get_by_label("Create").click();
    steps(&mut h);
    let a = asked(&h);
    assert_eq!((a.name.as_str(), a.template.as_str(), a.as_template), ("Club letter", "file:2", false));
    let mut sheet = EditorNew::open(NewKind::Spreadsheet, "ann", "ann", "t");
    let before = sheet.choices.len();
    sheet.offer(&files);
    assert_eq!(sheet.choices.len(), before, "a Word file is no start for a spreadsheet");
}

/// With many templates only the cards scroll: the buttons stay in the window, and a card further down can be used.
#[test]
fn many_templates_leave_the_buttons_in_the_window() {
    let mut n = EditorNew::open(NewKind::Document, "ann", "ann", "tok");
    n.offer(&(0..40).map(|i| listed(&format!("t{i:02}"), "ann", &format!("Letter {i:02}.dotx"))).collect::<Vec<_>>());
    let mut h = harness(n);
    steps(&mut h);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
    for b in ["Create", "Cancel", "Close"] {
        assert!(window.contains_rect(h.get_by_label(b).rect()), "{b}: {:?}", h.get_by_label(b).rect());
    }
    let at = h.get_by_label("Blank").rect().center();
    let far = |h: &Harness<'_, T>| h.get_by_label("Letter 20").rect().top();
    let before = far(&h);
    h.hover_at(at);
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        source: egui::MouseWheelSource::Unknown,
        delta: egui::vec2(0.0, -300.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    for _ in 0..30 {
        h.step();
    }
    assert!(far(&h) < before - 200.0, "the cards scroll: {before} -> {}", far(&h));
}

/// An answer is for the popup that asked: not for the next one, nor after a request that was never sent.
#[test]
fn an_answer_is_only_for_the_popup_that_asked() {
    let mut h = harness(EditorNew::open(NewKind::Document, "ann", "ann", "first"));
    assert!(!h.state().n.answers("first"), "nothing asked yet");
    h.get_by_label("Create").click();
    steps(&mut h);
    assert!(h.state().n.answers("first") && !h.state().n.answers("second"));
    // The host gave up before sending: Create sends one again.
    let t = h.state_mut();
    t.n.state.failed(OFFLINE);
    t.n.not_sent();
    assert!(!t.n.answers("first"));
    steps(&mut h);
    h.get_by_label("Create").click();
    steps(&mut h);
    assert_eq!(h.state().outs.len(), 2);
}

/// The document's own save was slow: it says that, not that Starbase can't be reached, and names the button that is there.
#[test]
fn a_request_that_waited_for_the_save_too_long_says_so() {
    for (n, button, words) in [
        (EditorNew::save_template("ann", "ann", "tok", "f1", "Club.docx"), "Save", STILL_SAVING_DOCUMENT),
        (EditorNew::from_template("ann", "tok", "f1", "Club.dotx"), "Create", STILL_SAVING),
    ] {
        let mut h = harness(n);
        h.get_by_label(button).click();
        steps(&mut h);
        let now = h.ctx.input(|i| i.time);
        h.input_mut().time = Some(now + GIVE_UP_AFTER + 1.0);
        steps(&mut h);
        h.state_mut().n.not_sent();
        steps(&mut h);
        h.get_by_label(words);
        h.get_by_label(button).click();
        steps(&mut h);
        assert_eq!(h.state().outs.len(), 2, "{button} sends it again");
    }
}

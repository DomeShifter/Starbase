//! Card 293 S8: File > New inside an open file (tests 23 and 24, the editor-independent halves).

use super::*;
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

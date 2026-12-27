//! Card 578: plain words show the arrow, words meant to be copied the text cursor, buttons never a hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{CursorIcon, Rect, Ui, vec2};
use egui_kittest::Harness;

use super::message_bar::{Message, message_bar};
use super::pointer_check::{last_copied, mark, over, pointer_check, press_cut};
use super::{Look, arrow_over_words, copyable};

fn show(mut ui: impl FnMut(&mut Ui) + 'static) -> Harness<'static> {
    let mut h = Harness::builder().with_size(vec2(700.0, 500.0)).with_step_dt(1.0 / 60.0).build_ui(move |u| {
        arrow_over_words(u.ctx());
        ui(u);
    });
    h.run_steps(3);
    h
}

#[test]
fn s578_plain_words_show_the_arrow_and_marked_words_can_be_copied() {
    let mut h = show(|ui| {
        ui.label("A title");
        ui.add(copyable("ABC-123"));
    });
    assert_eq!(over(&mut h, "A title"), CursorIcon::Default);
    assert_eq!(over(&mut h, "ABC-123"), CursorIcon::Text);
}

/// Dark and light: the rule holds in both looks, also after the look changes.
#[test]
fn s578_the_rule_holds_in_the_dark_look_too() {
    let mut h = show(|ui| drop(ui.label("A title")));
    h.ctx.set_theme(egui::Theme::Dark);
    h.run_steps(3);
    assert_eq!(over(&mut h, "A title"), CursorIcon::Default);
}

#[test]
fn s578_what_went_wrong_and_a_warning_can_be_copied() {
    use super::inline_message::{MessageTone, inline_message};
    let mut h = show(|ui| {
        inline_message(ui, &Look::LIGHT, MessageTone::Problem, "The disk is full");
        inline_message(ui, &Look::LIGHT, MessageTone::Warning, "Twelve pictures come off");
        super::pages::error_page(ui, &Look::LIGHT, None, "Couldn't open this", "The server said 500", None);
    });
    assert_eq!(over(&mut h, "The disk is full"), CursorIcon::Text);
    assert_eq!(over(&mut h, "Twelve pictures come off"), CursorIcon::Text);
    assert_eq!(over(&mut h, "The server said 500"), CursorIcon::Text);
    assert!(
        pointer_check(&mut h, Rect::EVERYTHING, &["The disk is full", "Twelve pictures come off", "The server said 500", "Couldn't open this"])
            .contains(&"Try again".to_string())
    );
}

/// A message that stays until it is closed says what went wrong; one that goes by itself doesn't.
#[test]
fn s578_a_message_that_stays_can_be_copied() {
    for (until, icon) in [(f64::INFINITY, CursorIcon::Text), (1e9, CursorIcon::Default)] {
        let mut msg = Some(Message { until, ..Message::new(0.0, "t", "Couldn't save the file", Some("Undo")) });
        let mut h = show(move |ui| {
            let _ = message_bar(ui.ctx(), &Look::LIGHT, &mut msg);
        });
        assert_eq!(over(&mut h, "Couldn't save the file"), icon, "until {until}");
        assert!(pointer_check(&mut h, Rect::EVERYTHING, &["Couldn't save the file"]).contains(&"Undo".to_string()));
    }
}

/// Sentences can be copied without being marked; titles, labels and notes show the arrow.
#[test]
fn s578_sentences_can_be_copied_and_titles_labels_and_notes_not() {
    let mut h = show(|ui| {
        let look = &Look::LIGHT;
        super::page_title(ui, look, "Backups");
        super::section_title(ui, look, "Kept copies");
        super::sentence(ui, look, "The disk is full, so nothing was saved.");
        super::notice_strip(ui, look, None, "You can view this folder.");
    });
    for title in ["Backups", "Kept copies"] {
        assert_eq!(over(&mut h, title), CursorIcon::Default, "{title}");
    }
    for words in ["The disk is full, so nothing was saved.", "You can view this folder."] {
        assert_eq!(over(&mut h, words), CursorIcon::Text, "{words}");
    }
}

#[test]
fn s578_a_questions_sentence_can_be_copied_and_its_title_not() {
    let mut h = show(|ui| {
        super::confirm_dialog(ui.ctx(), &Look::LIGHT, "t", "Delete forever?", "Two files go for good.", "Delete");
    });
    assert_eq!(over(&mut h, "Two files go for good."), CursorIcon::Text);
    assert_eq!(over(&mut h, "Delete forever?"), CursorIcon::Default);
}

fn mouse(h: &mut Harness<'_>, at: egui::Pos2, pressed: bool) {
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
    h.run_steps(1);
}

/// A click on words marks nothing; a drag or a double click does, and a click beside them ends it.
#[test]
fn s578_words_are_selected_after_a_drag_or_a_double_click_not_after_a_click() {
    use egui_kittest::kittest::Queryable;
    let mut h = show(|ui| {
        ui.add(copyable("ABC-123 and some more words"));
    });
    let r = h.get_by_label("ABC-123 and some more words").rect();
    let on = |h: &Harness<'_>| super::words_selected(&h.ctx);
    assert!(!on(&h));
    mouse(&mut h, r.center(), true);
    mouse(&mut h, r.center(), false);
    assert!(!on(&h), "a click only points");
    mouse(&mut h, r.center(), true);
    mouse(&mut h, r.center(), false);
    assert!(on(&h), "a double click marks a word");
    mouse(&mut h, r.right_bottom() + vec2(100.0, 100.0), true);
    mouse(&mut h, r.right_bottom() + vec2(100.0, 100.0), false);
    h.run_steps(2);
    assert!(!on(&h), "a click beside them ends it");
    mouse(&mut h, r.left_center() + vec2(1.0, 0.0), true);
    h.event(egui::Event::PointerMoved(r.center()));
    h.run_steps(1);
    mouse(&mut h, r.center(), false);
    assert!(on(&h), "a drag marks them");
    // The browser's way to the clipboard runs as the pass ends, and must find them there.
    h.event(egui::Event::Copy);
    h.step();
    let copied = h.ctx.plugin::<super::marked_words::Marks>().lock().copied.clone();
    assert!(copied.is_some_and(|t| t.starts_with("ABC-123")), "the copied words are there to hand out");
}

/// What an upload, a copy or a move says about itself, and each file it left out and why.
#[test]
fn s578_a_jobs_words_and_what_it_refused_can_be_copied() {
    use super::job_bar::{JobBar, JobRow, JobState, job_bar_in};
    let bar = JobBar {
        title: "Moved 3 of 4".into(),
        detail: Some("One could not be moved".into()),
        rows: vec![JobRow { label: "Big to Games".into(), status: "Waiting to move".into(), action: Some("Cancel".into()) }],
        close: false,
        refused: vec![("notes.txt".into(), "It is open elsewhere".into())],
        state: JobState::Finished,
        warn: true,
        action: None,
        progress: None,
        sweep: false,
    };
    let mut h = show(move |ui| drop(job_bar_in(ui, 480.0, &bar)));
    for words in ["One could not be moved", "Big to Games", "Waiting to move", "notes.txt", "It is open elsewhere"] {
        assert_eq!(over(&mut h, words), CursorIcon::Text, "{words}");
    }
    assert_eq!(over(&mut h, "Cancel"), CursorIcon::Default);
}

#[test]
fn s578_why_the_folders_did_not_load_can_be_copied() {
    use super::folder_picker::{PickView, folder_picker};
    let mut search = String::new();
    let mut h = show(move |ui| {
        let view = PickView {
            title: "Move",
            now_in: "My files",
            here: "My files",
            can_back: false,
            rows: &[],
            close: false,
            loading: false,
            main: "Move here",
            main_on: false,
            new_folder: false,
            error: Some("The server said 500"),
            note: None,
        };
        folder_picker(ui.ctx(), &Look::LIGHT, &mut search, &view, &|_, _| None);
    });
    assert_eq!(over(&mut h, "The server said 500"), CursorIcon::Text);
    assert_eq!(over(&mut h, "Try again"), CursorIcon::Default);
}

/// Ctrl+X while words are marked copies them, and takes nothing out of the text box that has the cursor. With
/// nothing marked, and once the window with the marked words is gone, the box cuts as always.
#[test]
fn s578_ctrl_x_with_words_marked_leaves_the_text_box_alone() {
    use std::{cell::RefCell, rc::Rc};
    const WORDS: &str = "ABC-123 and more";
    for (marked, gone) in [(true, false), (false, false), (true, true)] {
        let state = Rc::new(RefCell::new(("typed".to_string(), true)));
        let (inside, id) = (state.clone(), egui::Id::unique("box"));
        let mut h = show(move |ui| {
            let (text, open) = &mut *inside.borrow_mut();
            let name = ui.label("Box");
            ui.add(egui::TextEdit::singleline(text).id(id)).labelled_by(name.id);
            if *open {
                egui::Area::new(egui::Id::unique("window")).fixed_pos(egui::pos2(100.0, 200.0)).show(ui.ctx(), |ui| ui.add(copyable(WORDS)));
            }
        });
        if marked {
            mark(&mut h, WORDS);
            assert!(super::words_selected(&h.ctx));
        }
        state.borrow_mut().1 = !gone;
        h.ctx.memory_mut(|m| m.request_focus(id));
        h.run_steps(2);
        let all = egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        h.event(all);
        h.step();
        press_cut(&mut h, crate::copy_out::begin);
        let theirs = marked && !gone;
        assert_eq!(state.borrow().0, if theirs { "typed" } else { "" }, "marked {marked}, their window gone {gone}");
        assert_eq!(last_copied(&h).as_deref(), Some(if theirs { WORDS } else { "typed" }), "marked {marked}, gone {gone}");
    }
}

use super::*;
use egui_kittest::{Harness, kittest::Queryable};

struct T {
    form: SpellingForm,
    words: Vec<String>,
    kept: WordsKept,
    busy: bool,
    acts: Vec<SpellingAct>,
}

fn harness(words: &[&str], kept: WordsKept) -> Harness<'static, T> {
    let t = T { form: SpellingForm::default(), words: words.iter().map(|w| w.to_string()).collect(), kept, busy: false, acts: vec![] };
    let mut h = Harness::builder().with_size(vec2(700.0, 900.0)).build_ui_state(
        |ui, t: &mut T| {
            let parts = SpellingParts {
                look: Look::LIGHT,
                tick: |ui, on, l| crate::ui::tick_box(ui, &Look::LIGHT, on, l),
                language: |ui, k, l| {
                    if let (Some(i), _) = crate::ui::segmented(ui, &Look::LIGHT, l, *k, &[]) {
                        *k = i;
                    }
                },
                target: |_, _, _| {},
            };
            form_style(ui, &Look::LIGHT, Look::LIGHT.accent);
            let error = (t.kept == WordsKept::Unread).then_some("the server can't be reached");
            let view =
                SpellingView { on: true, grammar: true, us: false, words: &t.words, kept: t.kept, error, can_retry: error.is_some(), busy: t.busy };
            let acts = spelling_section(ui, &parts, &mut t.form, &view);
            t.acts.extend(acts);
        },
        t,
    );
    h.run();
    h
}

#[test]
fn s574_remove_offers_undo_and_undo_waits_for_the_server() {
    let mut h = harness(&["kanban", "zed"], WordsKept::Account);
    h.get_by_label("Remove zed").click();
    h.run();
    assert_eq!(h.state().acts, [SpellingAct::Remove("zed".into())]);
    h.state_mut().words.retain(|w| w != "zed");
    h.state_mut().busy = true;
    h.run();
    h.get_by_label("Undo").click();
    h.run();
    assert_eq!(h.state().acts.len(), 1, "Undo waits while the removal is on its way");
    h.state_mut().busy = false;
    h.run();
    h.get_by_label("Undo").click();
    h.run();
    assert_eq!(h.state().acts[1..], [SpellingAct::Add("zed".into())]);
    assert!(h.query_by_label("Undo").is_none(), "once");
}

/// A list that is not known is never shown as empty, and can't be changed.
#[test]
fn s574_words_that_could_not_be_read_are_not_no_words() {
    for kept in [WordsKept::Unread, WordsKept::Loading] {
        let mut h = harness(&[], kept);
        assert!(h.query_by_label("No words yet.").is_none(), "{kept:?}");
        assert!(h.query_by_label("Add").is_none() && h.query_by_label("Import").is_none(), "{kept:?}");
        assert_eq!(h.query_by_label("Try again").is_some(), kept == WordsKept::Unread);
        if kept == WordsKept::Unread {
            h.get_by_label("Try again").click();
            h.run();
            assert_eq!(h.state().acts, [SpellingAct::TryAgain]);
        }
    }
    assert!(harness(&[], WordsKept::Account).query_by_label("No words yet.").is_some());
}

#[test]
fn s574_a_long_list_draws_only_what_is_in_view_and_can_be_searched() {
    let words: Vec<String> = (0..900).map(|i| format!("word{i:03}")).collect();
    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let mut h = harness(&refs, WordsKept::Account);
    assert!(h.query_by_label("Remove word000").is_some() && h.query_by_label("Remove word777").is_none());
    h.state_mut().form.find = "RD777".into();
    h.run();
    assert!(h.query_by_label("Remove word777").is_some() && h.query_by_label("Remove word000").is_none());
}

/// The words show (and Undo works) as soon as the answer is there, without moving the mouse.
#[test]
fn s574_an_answer_on_its_way_is_looked_for_again() {
    let soon = |h: &Harness<'static, T>| h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay < std::time::Duration::from_secs(1);
    assert!(soon(&harness(&[], WordsKept::Loading)));
    let mut h = harness(&["kanban"], WordsKept::Account);
    assert!(!soon(&h), "nothing to wait for");
    h.state_mut().busy = true;
    h.step();
    assert!(soon(&h));
}

/// In the Settings window the pane around the section scrolls: the list still shows three whole words.
#[test]
fn s574_the_list_keeps_its_height_in_a_scrolling_pane() {
    let words: Vec<String> = (0..6).map(|i| format!("word{i}")).collect();
    let mut h = Harness::builder().with_size(vec2(700.0, 420.0)).build_ui(move |ui| {
        let parts = SpellingParts {
            look: Look::LIGHT,
            tick: |ui, on, l| crate::ui::tick_box(ui, &Look::LIGHT, on, l),
            language: |_, _, _| {},
            target: |ctx, name, r| {
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique(name), r));
            },
        };
        form_style(ui, &Look::LIGHT, Look::LIGHT.accent);
        let view =
            SpellingView { on: true, grammar: true, us: false, words: &words, kept: WordsKept::Account, error: None, can_retry: false, busy: false };
        egui::ScrollArea::vertical().show(ui, |ui| spelling_section(ui, &parts, &mut SpellingForm::default(), &view));
    });
    h.run();
    // Only rows in view (and one more) are drawn: the fifth is there at the full height, not at two rows'.
    let drawn = |name: &str| h.ctx.data(|d| d.get_temp::<Rect>(egui::Id::unique(name))).is_some();
    assert!(drawn("spell:remove:word0") && drawn("spell:remove:word4"), "the list is squeezed");
}

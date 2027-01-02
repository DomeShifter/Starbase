use super::*;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

const NAMES: [&str; 2] = ["British English (UK)", "American English (US)"];

struct T {
    place: SpellingIn<'static>,
    on: bool,
    form: SpellingForm,
    dictionary: String,
    failed: bool,
    old: Vec<String>,
    languages: Vec<String>,
    acts: Vec<SpellingAct>,
}

fn harness() -> Harness<'static, T> {
    let t = T {
        place: SpellingIn::SheetsAndDocs,
        on: true,
        form: SpellingForm::default(),
        dictionary: "12 words that are never marked, in any app".into(),
        failed: false,
        old: vec![],
        languages: NAMES.map(String::from).to_vec(),
        acts: vec![],
    };
    let mut h = Harness::builder().with_size(vec2(700.0, 900.0)).build_ui_state(
        |ui, t: &mut T| {
            let parts = SpellingParts {
                look: Look::LIGHT,
                tick: |ui, on, l| crate::ui::tick_box(ui, &Look::LIGHT, on, l),
                language: |ui, k, l| {
                    let r = crate::ui::house_dropdown(ui, &Look::LIGHT, "lang", 300.0, true, RichText::new(l[*k]), |ui| {
                        for (i, name) in l.iter().enumerate() {
                            ui.selectable_value(k, i, *name);
                        }
                    });
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "The languages"));
                },
                target: |_, _, _| {},
            };
            form_style(ui, &Look::LIGHT, Look::LIGHT.accent);
            let error = t.failed.then_some("the word list could not be read");
            let languages: Vec<&str> = t.languages.iter().map(String::as_str).collect();
            let view = SpellingView {
                place: t.place,
                on: t.on,
                grammar: true,
                languages: &languages,
                language: 0,
                dictionary: &t.dictionary,
                error,
                old: &t.old,
            };
            let acts = spelling_section(ui, &parts, &mut t.form, &view);
            t.acts.extend(acts);
        },
        t,
    );
    h.run_steps(3);
    h
}

#[test]
fn s634_the_dictionary_has_one_button_and_a_line_about_it() {
    let mut h = harness();
    assert!(h.query_by_label("12 words that are never marked, in any app").is_some());
    h.get_by_label("Open My dictionary").click();
    h.run_steps(3);
    assert_eq!(h.state().acts, [SpellingAct::Dictionary]);
    let at = h.get_by_label("Open My dictionary").rect();
    // The line changes when the answer comes, and what is under the pointer stays there.
    h.state_mut().dictionary = "Your dictionary could not be read".into();
    h.state_mut().failed = true;
    h.run_steps(3);
    assert!(h.query_by_label("the word list could not be read").is_some());
    assert_eq!(h.get_by_label("Open My dictionary").rect(), at);
    let soon = h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(soon < std::time::Duration::from_secs(1), "an answer shows without moving the mouse");
}

/// Words of an older version have no owner: they are shown to pick from, and nothing is asked for before a button is pressed.
#[test]
fn s634_words_without_an_owner_are_listed_to_add_or_to_forget() {
    let list = |l: &[&str]| l.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let mut h = harness();
    assert!(h.query_by_label("Words found in this browser").is_none(), "nothing found, nothing said");
    h.state_mut().old = list(&["alpha", "Beta", "gamma"]);
    h.run_steps(3);
    // They may be another person's: only how many, until somebody asks to see them.
    assert!(h.query_by_label("Words found in this browser").is_some());
    assert!(h.query_by_label_contains("3 words").is_some() && h.query_by_label_contains("another person's").is_some());
    for hidden in ["alpha", "Beta", "gamma"] {
        assert!(h.query_by_label_contains(hidden).is_none(), "{hidden} is on the screen");
    }
    assert!(h.query_by_label_contains("all words found").is_none(), "nothing to press before they are seen");
    h.get_by_label("Show words").click();
    h.run_steps(3);
    assert!(h.query_by_label("Show words").is_none() && h.query_by_label("alpha").is_some() && h.state().acts.is_empty());
    h.get_by_label("Add Beta").click();
    h.run_steps(3);
    h.get_by_label("Forget gamma").click();
    h.run_steps(3);
    assert_eq!(h.state().acts, [SpellingAct::AddOld(list(&["Beta"])), SpellingAct::ForgetOld(list(&["gamma"]))]);
    h.state_mut().old = list(&["alpha", "omega"]);
    h.run_steps(3);
    h.get_by_label("Add all words found in this browser").click();
    h.run_steps(3);
    h.get_by_label("Forget all words found in this browser").click();
    h.run_steps(3);
    assert_eq!(h.state().acts[2..], [SpellingAct::AddOld(list(&["alpha", "omega"])), SpellingAct::ForgetOld(list(&["alpha", "omega"]))]);
    // All of them are gone: Undo is still there, for everything that was forgotten.
    h.state_mut().old.clear();
    h.run_steps(3);
    h.get_by_label("Undo forgetting").click();
    h.run_steps(3);
    assert_eq!(h.state().acts[4..], [SpellingAct::PutBackOld(list(&["gamma", "alpha", "omega"]))]);
    assert!(h.query_by_label("Undo forgetting").is_none(), "once");
    // Others that turn up later are hidden again.
    h.state_mut().old = list(&["omega"]);
    h.run_steps(3);
    assert!(h.query_by_label_contains("1 word ").is_some() && h.query_by_label_contains("omega").is_none());
}

/// The languages come from the table: a new row there is a new choice here.
#[test]
fn s634_every_language_of_the_table_can_be_chosen() {
    let mut h = harness();
    h.state_mut().languages.extend((3..=12).map(|i| format!("Language {i}")));
    h.run_steps(3);
    h.get_by_role(egui::accesskit::Role::ComboBox).click();
    h.run_steps(3);
    h.get_by_label("Language 7").click();
    h.run_steps(3);
    assert_eq!(h.state().acts, [SpellingAct::Choices { on: true, grammar: true, language: 6 }]);
}

/// Everything the section says now.
fn said(h: &Harness<'static, T>) -> String {
    h.query_all_by(|n| n.label().is_some() || n.value().is_some())
        .map(|n| n.accesskit_node().label().or_else(|| n.value()).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

const NEXT: &str = "until you open it again";

/// Card 639: what the section says is true in the app it is open in.
#[test]
fn s639_slides_says_only_what_is_true_in_slides() {
    let mut h = harness();
    let words = said(&h);
    for there in ["These choices apply straight away", "Language for new documents", "Grammar check (Docs)"] {
        assert!(words.contains(there), "Sheets and Docs say what they said: {there}");
    }
    h.state_mut().place = SpellingIn::Slides { still_marked: false, locked: None };
    h.run_steps(3);
    let words = said(&h);
    for untrue in ["Docs", "Grammar", "new documents", "cells", "These choices apply straight away", NEXT] {
        assert!(!words.contains(untrue), "{untrue} is in: {words}");
    }
    assert!(words.contains("Turning it off works from the next time you open a presentation."), "{words}");
    h.state_mut().place = SpellingIn::Slides { still_marked: true, locked: None };
    h.state_mut().on = false;
    h.run_steps(3);
    assert!(said(&h).contains(NEXT), "said at the moment it is turned off");
}

/// Card 639: nothing can be chosen while the account's choice isn't known, and the reason is on the screen.
#[test]
fn s639_nothing_is_chosen_while_it_is_locked() {
    let mut h = harness();
    for (locked, acts) in [(Some("not read yet"), 0), (None, 1)] {
        h.state_mut().place = SpellingIn::Slides { still_marked: false, locked };
        h.run_steps(3);
        assert_eq!(said(&h).contains("not read yet"), locked.is_some());
        h.get_by_label("Check spelling while typing").click();
        h.run_steps(3);
        assert_eq!(h.state().acts.len(), acts, "{locked:?}");
    }
    assert_eq!(h.state().acts, [SpellingAct::Choices { on: false, grammar: true, language: 0 }]);
}

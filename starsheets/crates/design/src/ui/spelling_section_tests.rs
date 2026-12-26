use super::*;
use egui_kittest::{Harness, kittest::Queryable};

const NAMES: [&str; 2] = ["British English (UK)", "American English (US)"];

struct T {
    form: SpellingForm,
    words: Vec<String>,
    kept: WordsKept,
    busy: bool,
    damaged: bool,
    failed: bool,
    old: Vec<String>,
    languages: Vec<String>,
    acts: Vec<SpellingAct>,
}

fn harness(words: &[&str], kept: WordsKept) -> Harness<'static, T> {
    let t = T {
        form: SpellingForm::default(),
        words: words.iter().map(|w| w.to_string()).collect(),
        kept,
        busy: false,
        damaged: false,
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
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Language for new documents"));
                },
                target: |_, _, _| {},
            };
            form_style(ui, &Look::LIGHT, Look::LIGHT.accent);
            let error = (t.failed || t.kept == WordsKept::Unread).then_some("the server can't be reached");
            let languages: Vec<&str> = t.languages.iter().map(String::as_str).collect();
            let view = SpellingView {
                on: true,
                grammar: true,
                languages: &languages,
                language: 0,
                words: &t.words,
                kept: t.kept,
                error,
                can_retry: error.is_some(),
                damaged: t.damaged,
                old: &t.old,
                busy: t.busy,
            };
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
    assert_eq!(h.state().acts[1..], [SpellingAct::Undo]);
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

/// In the Settings window itself, in a low browser window: the list keeps its height (egui gave it
/// only what was left of the pane: two rows). Rows in view and one more are drawn, so five here.
#[test]
fn s574_the_list_keeps_its_height_in_the_settings_window() {
    use crate::settings_catalogue::{App, Where};
    use crate::ui::{Extra, FrameCfg, settings_frame};
    let words: Vec<String> = (0..9).map(|i| format!("word{i}")).collect();
    let mut h = Harness::builder().with_size(vec2(1200.0, 700.0)).build_ui(move |ui| {
        let parts = SpellingParts {
            look: Look::LIGHT,
            tick: |ui, on, l| crate::ui::tick_box(ui, &Look::LIGHT, on, l),
            language: |_, _, _| {},
            target: |_, _, _| {},
        };
        let view = SpellingView {
            on: true,
            grammar: true,
            languages: &NAMES,
            language: 0,
            words: &words,
            kept: WordsKept::Account,
            error: None,
            can_retry: false,
            damaged: false,
            old: &[],
            busy: false,
        };
        let extra = Extra { id: "spelling", title: "Spelling", after: "appearance", words: SPELLING_WORDS };
        let cfg = FrameCfg { here: App::Docs, owner: false, on: Where::Web, extras: &[extra], pending: &[] };
        settings_frame(ui.ctx(), &Look::LIGHT, &cfg, "spelling", &mut String::new(), 0, |ui, _| {
            form_style(ui, &Look::LIGHT, Look::LIGHT.accent);
            spelling_section(ui, &parts, &mut SpellingForm::default(), &view)
        });
    });
    h.run();
    assert!(h.query_by_label("Remove word0").is_some(), "the list is there");
    assert!(h.query_by_label("Remove word4").is_some(), "the list is squeezed");
}

/// Card 632: signed in, but the account's list can't be read: never "you are not signed in".
#[test]
fn s632_words_kept_here_meanwhile_say_why() {
    let mut h = harness(&["kanban"], WordsKept::BrowserMeanwhile);
    h.run();
    assert!(h.query_by_label("My words (kept in this browser until your account's list can be read)").is_some());
    assert!(h.query_by_label_contains("not signed in").is_none());
    assert!(h.query_by_label("Remove kanban").is_some());
}

/// Card 634: a damaged file has a way out, and only a damaged one.
#[test]
fn s634_only_a_damaged_dictionary_can_be_started_again() {
    for kept in [WordsKept::Unread, WordsKept::BrowserMeanwhile] {
        let mut h = harness(&[], kept);
        assert!(h.query_by_label("Start a new dictionary").is_none(), "waiting may help");
        h.state_mut().damaged = true;
        h.run();
        h.get_by_label("Start a new dictionary").click();
        h.run();
        assert_eq!(h.state().acts, [SpellingAct::StartNew]);
    }
}

/// What failed comes and goes by itself (it is tried again): nobody's click may land beside Undo, or
/// on another word's Remove, because of it.
#[test]
fn s632_a_failure_moves_nothing_under_the_pointer() {
    for kept in [WordsKept::Account, WordsKept::BrowserMeanwhile] {
        let mut h = harness(&["kanban", "starbase", "zed"], kept);
        h.get_by_label("Remove zed").click();
        h.run();
        h.state_mut().words.retain(|w| w != "zed");
        h.run();
        let places = |h: &Harness<'static, T>| ["Undo", "Add", "Remove kanban", "Remove starbase"].map(|l| h.get_by_label(l).rect());
        let before = places(&h);
        h.state_mut().failed = true;
        h.run();
        assert!(h.query_by_label("the server can't be reached").is_some() && h.query_by_label("Try again").is_some(), "{kept:?}: it is said");
        assert_eq!(places(&h), before, "{kept:?}");
        h.state_mut().failed = false;
        h.run();
        assert_eq!(places(&h), before, "{kept:?}: gone again");
    }
}

/// Words of an older version have no owner: they are shown to pick from, only next to the account's
/// own list, and nothing is asked for before a button is pressed.
#[test]
fn s634_words_without_an_owner_are_listed_to_add_or_to_forget() {
    let list = |l: &[&str]| l.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let mut h = harness(&["kanban"], WordsKept::Account);
    assert!(h.query_by_label("Words found in this browser").is_none(), "nothing found, nothing said");
    h.state_mut().old = list(&["alpha", "Beta", "gamma"]);
    h.run();
    // They may be another person's: only how many, until somebody asks to see them.
    assert!(h.query_by_label("Words found in this browser").is_some());
    assert!(h.query_by_label_contains("3 words").is_some() && h.query_by_label_contains("another person's").is_some());
    for hidden in ["alpha", "Beta", "gamma"] {
        assert!(h.query_by_label_contains(hidden).is_none(), "{hidden} is on the screen");
    }
    assert!(h.query_by_label_contains("all words found").is_none(), "nothing to press before they are seen");
    h.get_by_label("Show words").click();
    h.run();
    assert!(h.query_by_label("Show words").is_none() && h.query_by_label("alpha").is_some() && h.state().acts.is_empty());
    h.get_by_label("Add Beta").click();
    h.run();
    h.get_by_label("Forget gamma").click();
    h.run();
    assert_eq!(h.state().acts, [SpellingAct::AddOld(list(&["Beta"])), SpellingAct::ForgetOld(list(&["gamma"]))]);
    h.state_mut().old = list(&["alpha", "omega"]);
    h.run();
    h.get_by_label("Add all words found in this browser").click();
    h.run();
    h.get_by_label("Forget all words found in this browser").click();
    h.run();
    assert_eq!(h.state().acts[2..], [SpellingAct::AddOld(list(&["alpha", "omega"])), SpellingAct::ForgetOld(list(&["alpha", "omega"]))]);
    // All of them are gone: Undo is still there, for everything that was forgotten.
    h.state_mut().old.clear();
    h.run();
    h.get_by_label("Undo forgetting").click();
    h.run();
    assert_eq!(h.state().acts[4..], [SpellingAct::PutBackOld(list(&["gamma", "alpha", "omega"]))]);
    assert!(h.query_by_label("Undo forgetting").is_none(), "once");
    // Others that turn up later are hidden again.
    h.state_mut().old = list(&["omega"]);
    h.run();
    assert!(h.query_by_label_contains("1 word ").is_some() && h.query_by_label_contains("omega").is_none());
    for kept in [WordsKept::Loading, WordsKept::Unread, WordsKept::BrowserMeanwhile, WordsKept::ThisBrowser, WordsKept::ThisVisit] {
        let mut h = harness(&["kanban"], kept);
        h.state_mut().old = list(&["alpha"]);
        h.run();
        assert!(h.query_by_label("Add alpha").is_none(), "{kept:?}: there is no dictionary to add them to now");
        assert!(h.query_by_label("Show words").is_none(), "{kept:?}");
    }
}

/// The languages come from the table: a new row there is a new choice here.
#[test]
fn s634_every_language_of_the_table_can_be_chosen() {
    let mut h = harness(&[], WordsKept::Account);
    h.state_mut().languages.extend((3..=12).map(|i| format!("Language {i}")));
    h.run();
    h.get_by_role(egui::accesskit::Role::ComboBox).click();
    h.run();
    h.get_by_label("Language 7").click();
    h.run();
    assert_eq!(h.state().acts, [SpellingAct::Choices { on: true, grammar: true, language: 6 }]);
}

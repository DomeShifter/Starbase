//! Card 396 slice 1: a sentence for each menu item, found by Search the menus (Alt+/).
//! Coverage (every menu path has a sentence or sits in the shrinking PENDING list), no dead
//! keys, and the real search box: "totals" is in no menu name, so the rows found for it were found
//! by their sentence, and a row that shows a sentence is 54 px tall, a plain row 36 px.

use std::collections::BTreeSet;

use egui_kittest::kittest::Queryable;
use gridcraft_ui_egui::{Services, SheetApp};

use crate::menu_help::{PENDING, all, describe};
use crate::shell::entries;
use crate::shortcuts::Help;

fn paths() -> Vec<String> {
    entries().into_iter().map(|e| e.path).collect()
}

#[test]
fn every_menu_path_has_a_sentence_or_is_listed_as_pending() {
    let have: BTreeSet<&str> = all().iter().map(|(k, _)| *k).collect();
    let pending: BTreeSet<&str> = PENDING.iter().copied().collect();
    let missing: Vec<String> = paths().into_iter().filter(|p| !have.contains(p.as_str()) && !pending.contains(p.as_str())).collect();
    assert!(missing.is_empty(), "menu items with no sentence and not in PENDING: {missing:?}");
}

#[test]
fn the_pending_list_only_shrinks_and_holds_real_paths() {
    let real: BTreeSet<String> = paths().into_iter().collect();
    let have: BTreeSet<&str> = all().iter().map(|(k, _)| *k).collect();
    let both: Vec<&&str> = PENDING.iter().filter(|p| have.contains(**p)).collect();
    assert!(both.is_empty(), "now has a sentence, remove from PENDING: {both:?}");
    let dead: Vec<&&str> = PENDING.iter().filter(|p| !real.contains(**p)).collect();
    assert!(dead.is_empty(), "PENDING paths that are not menu items (renamed?): {dead:?}");
    // These two do nothing useful in the browser (nothing opens), so no true sentence can be written
    // until they are fixed. Every other row has one.
    assert_eq!(PENDING, ["Tools › Spelling › Spell check", "Tools › Accessibility"]);
}

#[test]
fn every_sentence_key_is_a_real_menu_path_once_and_reads_as_one_plain_line() {
    let real: BTreeSet<String> = paths().into_iter().collect();
    let mut seen = BTreeSet::new();
    for (k, v) in all() {
        assert!(real.contains(*k), "sentence for {k:?}, which is no menu path (label renamed? a dead sentence blanks the row)");
        assert!(seen.insert(*k), "two sentences for {k:?}");
        assert!(!v.trim().is_empty() && v.chars().count() <= 90 && v.ends_with('.') && !v.contains('\n'), "{k:?}: {v:?}");
        assert_eq!(describe(k), Some(*v));
    }
    assert_eq!(describe("Nothing › At all"), None);
}

fn app() -> SheetApp {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), Services::default());
    app.session.execute("file.new", serde_json::json!({})).unwrap();
    app.fonts_ready = true;
    app
}

/// Alt+/ open over a sheet, as the real Help drives it.
fn search_box() -> egui_kittest::Harness<'static, (SheetApp, Help)> {
    let mut help = Help::default();
    help.palette.open(starbase_cmdsearch::Mode::Search);
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 700.0)).allow_missing_glyphs().build_ui_state(
        |ui, (app, help): &mut (SheetApp, Help)| {
            let ctx = ui.ctx().clone();
            let _ = help.ui(app, &ctx);
        },
        (app(), help),
    );
    h.run();
    h
}

fn typed(q: &str) -> egui_kittest::Harness<'static, (SheetApp, Help)> {
    let mut h = search_box();
    h.get_by_role(egui::accesskit::Role::TextInput).type_text(q);
    h.run_steps(4);
    h
}

fn row_y(h: &egui_kittest::Harness<'static, (SheetApp, Help)>, i: usize) -> f32 {
    let name = format!("cmdsearch:row:{i}");
    starbase_cmdsearch::targets(&h.ctx).into_iter().find(|(n, _, _)| *n == name).unwrap_or_else(|| panic!("no {name}")).2
}

#[test]
fn a_word_only_in_a_sentence_finds_the_command_and_shows_the_sentence() {
    // Positive control for the negative claim: "totals" is in no menu name at all.
    assert!(!paths().iter().any(|p| p.to_lowercase().contains("totals")), "pick another word: a menu name has it");
    let h = typed("totals");
    let s = starbase_cmdsearch::last_state(&h.ctx);
    assert_eq!(s.query, "totals");
    assert!(s.results.iter().any(|r| r == "Insert › Function › SUM"), "{:?}", s.results);
    assert!(s.results.iter().any(|r| r == "Insert › Pivot table"), "{:?}", s.results);
    let at = s.results.iter().position(|r| r == "Insert › Function › SUM").unwrap();
    assert_eq!(s.hints[at], describe("Insert › Function › SUM").unwrap());
    assert!(s.hints.iter().all(|x| !x.is_empty()), "every row found by 'totals' shows its sentence: {:?}", s.hints);
    // 54 px between rows that show a sentence.
    assert!(s.results.len() >= 2);
    assert!((row_y(&h, 1) - row_y(&h, 0) - 54.0).abs() < 0.6, "{} vs {}", row_y(&h, 1), row_y(&h, 0));
}

#[test]
fn a_word_in_the_name_keeps_the_plain_36_px_row_and_shows_no_sentence() {
    let h = typed("pivot");
    let s = starbase_cmdsearch::last_state(&h.ctx);
    assert!(s.results.iter().any(|r| r == "Insert › Pivot table"), "{:?}", s.results);
    // "Pivot table" has a sentence, but the name itself matched: nothing extra shown.
    let at = s.results.iter().position(|r| r == "Insert › Pivot table").unwrap();
    assert_eq!(s.hints[at], "");
    assert!(s.results.len() >= 2);
    assert!((row_y(&h, 1) - row_y(&h, 0) - 36.0).abs() < 0.6);
    // Calculate now has neither "pivot" in its name nor in its sentence, so it is not found.
    assert!(!s.results.iter().any(|r| r.contains("Calculate now")));
}

#[test]
fn nonsense_finds_nothing() {
    let h = typed("qqzzxx");
    assert!(starbase_cmdsearch::last_state(&h.ctx).results.is_empty());
    assert!(h.query_by_label_contains("Nothing matches.").is_some() || h.query_by_label("Nothing matches.").is_some());
}

#[test]
fn names_that_match_come_before_sentences_that_match() {
    // "sums" is in the sentence of Pivot table ("Sums a table up") and in no name; "sum" is in the SUM
    // name (and in the sentence of Pivot table as part of "Sums"): the name match leads.
    let cmds = Help::commands(&app(), &egui::Context::default());
    let found = starbase_cmdsearch::filter(&cmds, &[], "sum", starbase_cmdsearch::Mode::Search);
    let labels: Vec<&str> = found.iter().map(|c| c.label.as_str()).collect();
    let sum = labels.iter().position(|l| *l == "Insert › Function › SUM").expect("SUM found");
    let pivot = labels.iter().position(|l| *l == "Insert › Pivot table").expect("Pivot table found by its sentence");
    assert!(sum < pivot, "{labels:?}");
    // A recent command still leads everything.
    let pivot_id = cmds.iter().find(|c| c.label == "Insert › Pivot table").unwrap().id.clone();
    let first = starbase_cmdsearch::filter(&cmds, &[pivot_id.clone()], "sum", starbase_cmdsearch::Mode::Search);
    assert_eq!(first[0].id, pivot_id);
}

#[test]
fn the_sentence_is_looked_up_by_the_raw_path_before_row_and_column_words_are_filled_in() {
    let cmds = Help::commands(&app(), &egui::Context::default());
    let c = cmds.iter().find(|c| c.id == entries().iter().position(|e| e.path == "View › Freeze › Up to row {row}").unwrap().to_string()).unwrap();
    assert_eq!(c.hint, "Keeps every row down to and including the one you are on in view while you scroll.");
    assert!(!c.label.contains("{row}"), "{}", c.label);
}

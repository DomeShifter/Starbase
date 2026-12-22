//! Card 392 slice 2: File > Settings > Suggestions has two more tick boxes, "Complete what I type
//! from the column" (the engine's `options.autoComplete`) and "Suggest functions and names in
//! formulas" (`options.formulaSuggest`), each on by default and each kept on the account.
use egui_kittest::kittest::{NodeT, Queryable};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::{Value, json};
use starbase_design::scheme;
use starbase_design::settings_ask::{Step, asked_rows, asked_value, plan_rows};
use starbase_design::settings_sync::Local;
use starbase_design::settings_view::{FORMULA_OFF_KEY, VALUE_OFF_KEY, clear_here, here_with, read_with, to_account, write_with};

use crate::settings::SettingsWindow;
use crate::smartfill::{self, SmartFill};

const VALUE: &str = "Complete what I type from the column switch";
const FORMULA: &str = "Suggest functions and names in formulas switch";
const VALUE_NAME: &str = "sheets.value_complete_off";
const FORMULA_NAME: &str = "sheets.formula_suggest_off";

struct State {
    app: SheetApp,
    win: SettingsWindow,
    smart: SmartFill,
}

fn state() -> State {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), Services::default());
    app.session.execute("file.new", json!({})).unwrap();
    app.session.execute("selection.set", json!({"range": "A2"})).unwrap();
    State { app, win: SettingsWindow::default(), smart: SmartFill::default() }
}

/// The app's frame as the shell runs it (Smart Fill, then the Settings window), Settings opened
/// on the first frame when `open`.
fn harness(open: bool) -> egui_kittest::Harness<'static, State> {
    let mut h = raw_harness(open);
    if open {
        // Card 397: Suggestions is its own section of the Settings window; a person clicks it.
        h.run_steps(3);
        h.get_by_role_and_label(egui::Role::Tab, "Suggestions").click();
        h.run_steps(3);
    }
    h
}

fn raw_harness(open: bool) -> egui_kittest::Harness<'static, State> {
    let mut first = open;
    egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 1600.0)).with_accessibility_check(false).build_ui_state(
        move |ui, s: &mut State| {
            let ctx = ui.ctx().clone();
            let ctx = &ctx;
            ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            if std::mem::take(&mut first) {
                ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::settings::REQUEST), true));
            }
            s.smart.ui(&mut s.app, ctx);
            s.win.ui(&mut s.app, ctx);
        },
        state(),
    )
}

/// Wheel-scrolls the Settings window (as a person does) until `label` is on the screen.
fn scroll_to(h: &mut egui_kittest::Harness<'static, State>, label: &str) {
    for _ in 0..30 {
        if h.get_by_label(label).rect().bottom() < 1100.0 {
            return;
        }
        h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(450.0, 800.0)));
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -200.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(2);
    }
    panic!("{label} never scrolled into view");
}

fn ticked(h: &egui_kittest::Harness<'static, State>, label: &str) -> bool {
    format!("{:?}", h.get_by_label(label).accesskit_node().toggled()) == "Some(True)"
}

/// The engine's two switches: (complete values, formula list).
fn engine(h: &egui_kittest::Harness<'static, State>) -> (bool, bool) {
    (h.state().app.ui.autocomplete, h.state().app.ui.formula_suggest)
}

/// Clicks `label`, then checks over several frames that the engine shows `want` on every one.
fn click_and_hold(h: &mut egui_kittest::Harness<'static, State>, label: &str, want: (bool, bool)) {
    scroll_to(h, label);
    h.get_by_label(label).click();
    for frame in 0..6 {
        h.run_steps(1);
        assert_eq!(engine(h), want, "after clicking {label:?}, frame {frame}");
    }
    let tick = if label == VALUE { want.0 } else { want.1 };
    assert_eq!(ticked(h, label), tick, "{label:?} shows the switch");
}

#[test]
fn s392b_both_boxes_are_ticked_by_default_and_the_engine_switches_are_on() {
    let mut h = harness(true);
    h.run();
    for frame in 0..6 {
        assert_eq!(engine(&h), (true, true), "opening Settings changes nothing (frame {frame})");
        assert!(ticked(&h, VALUE) && ticked(&h, FORMULA), "ticked, frame {frame}");
        h.run_steps(1);
    }
    assert!(!smartfill::value_off() && !smartfill::formula_off());
    for help in [
        "Offers the rest of a word when what you type matches a value already in the column.",
        "Shows matching functions and named ranges while you type a formula.",
    ] {
        assert!(h.query_by_label(help).is_some(), "{help}");
    }
    // An engine switch left off by an older visit (the browser's saved ui) is put back on.
    h.state_mut().app.ui.autocomplete = false;
    h.state_mut().app.ui.formula_suggest = false;
    h.run_steps(1);
    assert_eq!(engine(&h), (true, true), "the kept choice wins over the engine's own copy");
}

#[test]
fn s392b_complete_from_the_column_unticks_and_reticks() {
    let mut h = harness(true);
    h.run();
    click_and_hold(&mut h, VALUE, (false, true));
    assert!(smartfill::value_off() && !smartfill::formula_off(), "only its own setting");
    assert_eq!(scheme::stored(VALUE_OFF_KEY), Some("1".into()));
    click_and_hold(&mut h, VALUE, (true, true));
    assert!(!smartfill::value_off());
    assert_eq!(scheme::stored(VALUE_OFF_KEY), Some("0".into()));
}

#[test]
fn s392b_formula_suggestions_untick_and_retick() {
    let mut h = harness(true);
    h.run();
    click_and_hold(&mut h, FORMULA, (true, false));
    assert!(smartfill::formula_off() && !smartfill::value_off(), "only its own setting");
    assert_eq!(scheme::stored(FORMULA_OFF_KEY), Some("1".into()));
    click_and_hold(&mut h, FORMULA, (true, true));
    assert!(!smartfill::formula_off());
    assert_eq!(scheme::stored(FORMULA_OFF_KEY), Some("0".into()));
}

#[test]
fn s392b_both_choices_survive_closing_and_reopening() {
    let mut h = harness(true);
    h.run();
    click_and_hold(&mut h, VALUE, (false, true));
    click_and_hold(&mut h, FORMULA, (false, false));
    drop(h);
    // A new visit: a fresh app (engine switches on, as GridCraft starts) and Settings closed.
    let mut h = harness(false);
    for frame in 0..4 {
        h.run_steps(1);
        assert_eq!(engine(&h), (false, false), "kept off on the next visit, frame {frame}");
    }
    drop(h);
    let mut h = harness(true);
    h.run();
    assert!(!ticked(&h, VALUE) && !ticked(&h, FORMULA), "reopened Settings shows both off");
    click_and_hold(&mut h, VALUE, (true, false));
    click_and_hold(&mut h, FORMULA, (true, true));
}

fn read(owner: &str, settings: Value) -> Local {
    let mut l = Local::new(owner);
    l.fetched(&settings).unwrap();
    l
}

fn ann() -> Local {
    read("ann", json!({"drive.view": {"v": "list", "t": 5}}))
}

#[test]
fn s392b_account_each_switch_round_trips_and_is_on_when_missing() {
    for (key, name) in [(VALUE_OFF_KEY, VALUE_NAME), (FORMULA_OFF_KEY, FORMULA_NAME)] {
        let mut l = ann();
        assert_eq!(read_with(&l, false, key, None), Some(None), "{name}: never chosen = on");
        assert_eq!(write_with(&mut l, false, key, "1", 10), Some(None), "{name}: off goes to the account");
        assert_eq!(read_with(&l, false, key, None), Some(Some("1".into())));
        // The account wins over what this browser holds.
        assert_eq!(read_with(&l, false, key, Some("0")), Some(Some("1".into())), "{name}: the account wins");
        assert_eq!(write_with(&mut l, false, key, "0", 20), Some(None));
        assert_eq!(read_with(&l, false, key, None), Some(Some("0".into())));
        assert_eq!(starbase_design::settings::check(name, &json!(true)), Ok(()));
        assert!(starbase_design::settings::check(name, &json!("1")).is_err(), "{name}: only true/false is kept");
        assert_eq!(read_with(&Local::new("ann"), false, key, None), None, "{name}: not read yet");
        assert_eq!(read_with(&ann(), true, key, None), None, "{name}: held while the question waits");
        for junk in ["", "yes", "off", "true"] {
            assert_eq!(to_account(key, junk), None, "{name} {junk:?}");
        }
        assert_eq!(to_account(key, "1"), Some(json!(true)));
        assert_eq!(to_account(key, "0"), Some(json!(false)));
    }
}

#[test]
fn s392b_account_each_switch_has_its_own_name_and_follows_the_person() {
    let mut a = ann();
    write_with(&mut a, false, VALUE_OFF_KEY, "1", 10).unwrap();
    let changes = a.save_due(u64::MAX / 2, true).expect("sent")["changes"].clone();
    assert_eq!(changes[VALUE_NAME]["v"], json!(true));
    assert!(changes.get(FORMULA_NAME).is_none(), "the other switch is untouched");
    let b = read("ann", changes);
    assert_eq!(read_with(&b, false, VALUE_OFF_KEY, None), Some(Some("1".into())), "off on the other computer too");
    assert_eq!(read_with(&b, false, FORMULA_OFF_KEY, None), Some(None), "the formula list stays on");
    let mut a = ann();
    write_with(&mut a, false, FORMULA_OFF_KEY, "1", 10).unwrap();
    let changes = a.save_due(u64::MAX / 2, true).expect("sent")["changes"].clone();
    assert_eq!(changes[FORMULA_NAME]["v"], json!(true));
    assert!(changes.get(VALUE_NAME).is_none());
}

#[test]
fn s392b_account_old_browser_keys_are_offered_once_and_a_new_account_gets_the_defaults() {
    smartfill::set_value_off(&mut SheetApp::new(gridcraft_engine::Session::new(), Services::default()), true);
    let here = here_with(scheme::stored);
    assert_eq!(here.get(VALUE_NAME), Some(&json!(true)));
    assert_eq!(here.get(FORMULA_NAME), None, "never chosen here: nothing offered");
    let l = ann();
    let rows: Vec<String> = asked_rows(Some(&asked_value(&[]))).into_iter().filter(|n| n != VALUE_NAME).collect();
    let Step::Ask(d) = plan_rows(&l, &rows, &here) else { panic!("asked") };
    assert_eq!(d.iter().map(|d| (d.name, d.here_words(), d.account_words())).collect::<Vec<_>>(), vec![(VALUE_NAME, "Off".into(), "On".into())]);
    clear_here(&[]);
    assert_eq!(scheme::stored(VALUE_OFF_KEY), Some("1".into()), "not asked about yet: kept");
    clear_here(&[VALUE_NAME.to_string()]);
    assert_eq!(scheme::stored(VALUE_OFF_KEY), None, "asked: cleared");
    // A brand-new account holds nothing: the defaults (both on), never this computer's off.
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), Services::default());
    smartfill::set_value_off(&mut app, true);
    smartfill::set_formula_off(&mut app, true);
    let here = here_with(scheme::stored);
    let Step::Defaults(d) = plan_rows(&read("bob", json!({})), &[], &here) else { panic!("defaults") };
    assert_eq!(d.get(VALUE_NAME), Some(&json!(false)));
    assert_eq!(d.get(FORMULA_NAME), Some(&json!(false)));
}

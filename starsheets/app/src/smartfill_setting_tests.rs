//! Card 392: File > Settings has a tick box "Show Smart Fill suggestions", the same switch as
//! Tools > Suggestion controls > "Turn off Smart Fill suggestions".
use egui_kittest::kittest::{NodeT, Queryable};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use crate::settings::SettingsWindow;
use crate::smartfill::{self, SmartFill};

const TICK: &str = "Show Smart Fill suggestions";

struct State {
    app: SheetApp,
    win: SettingsWindow,
    smart: SmartFill,
}

/// A column with a pattern: the active cell B3 gets a suggestion.
fn state() -> State {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), Services::default());
    app.session.execute("file.new", json!({})).unwrap();
    for (cell, v) in [("A1", "Ada Lovelace"), ("A2", "Alan Turing"), ("A3", "Grace Hopper"), ("B1", "Ada"), ("B2", "Alan")] {
        app.session.execute("cell.set", json!({"cell": cell, "input": v})).unwrap();
    }
    app.session.execute("selection.set", json!({"range": "B3"})).unwrap();
    State { app, win: SettingsWindow::default(), smart: SmartFill::default() }
}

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
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 1600.0)).with_accessibility_check(false).build_ui_state(
        move |ui, s: &mut State| {
            let ctx = ui.ctx().clone();
            let ctx = &ctx;
            // The test fonts lack a few of the app's arrows: draw them as boxes.
            ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            if std::mem::take(&mut first) {
                ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::settings::REQUEST), true));
            }
            s.smart.ui(&mut s.app, ctx);
            s.win.ui(&mut s.app, ctx);
        },
        state(),
    );
    h
}

/// Wheel-scrolls the Settings window (as a person does) until the tick box is on the screen.
fn scroll_to_tick(h: &mut egui_kittest::Harness<'static, State>) {
    for _ in 0..30 {
        let r = h.get_by_label(TICK).rect();
        if r.bottom() < 1100.0 {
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
    panic!("the tick box never scrolled into view");
}

/// Whether the tick box is ticked (as the page's accessibility tree says).
fn ticked(h: &egui_kittest::Harness<'static, State>) -> bool {
    format!("{:?}", h.get_by_label(TICK).accesskit_node().toggled()) == "Some(True)"
}

fn menu_text() -> String {
    crate::menuactions::label(&gridcraft_engine::Session::new(), "Turn off Smart Fill suggestions")
}

#[test]
fn s392_the_tick_box_is_in_settings_and_reflects_the_switch() {
    assert!(!smartfill::off(), "suggestions are on until someone turns them off");
    let mut h = harness(true);
    h.run();
    for frame in 0..6 {
        assert!(!smartfill::off(), "opening Settings changes nothing (frame {frame})");
        assert!(ticked(&h), "ticked, frame {frame}");
        h.run_steps(1);
    }
    // "Suggestions" is both the list entry (a Tab) and the section title: look at the title only.
    assert!(
        h.query_all_by_label("Suggestions").any(|n| n.accesskit_node().role() != egui::Role::Tab),
        "the section title"
    );
    assert!(h.query_by_label("Offers to fill the rest of a column when it sees a pattern.").is_some(), "the help line");
    assert!(h.query_by_label("These choices apply straight away.").is_some(), "one line for all three boxes (slice 2)");
    assert_eq!(ticked(&h), true, "on by default");
    smartfill::set_off(true);
    h.run_steps(2);
    assert_eq!(ticked(&h), false, "off in the Tools menu: unticked here");
}

#[test]
fn s392_unticking_hides_the_suggestion_and_flips_the_menu_wording() {
    let mut h = harness(true);
    h.run();
    assert!(h.state().smart.shown.is_some(), "a pattern: Smart Fill offers the rest");
    assert_eq!(menu_text(), "Turn off Smart Fill suggestions");
    scroll_to_tick(&mut h);
    h.get_by_label(TICK).click();
    h.run();
    assert!(smartfill::off(), "one switch");
    assert!(h.state().smart.shown.is_none(), "the card goes at once");
    assert_eq!(menu_text(), "Turn on Smart Fill suggestions");
    assert_eq!(ticked(&h), false);
    scroll_to_tick(&mut h);
    h.get_by_label(TICK).click();
    h.run();
    assert!(!smartfill::off());
    assert!(h.state().smart.shown.is_some(), "ticked again: the suggestion is back");
    assert_eq!(menu_text(), "Turn off Smart Fill suggestions");
}

#[test]
fn s392_the_menu_item_flips_the_tick_box() {
    let mut h = harness(true);
    h.run();
    // Tools > Suggestion controls > Turn off: the shell runs set_off(!off()).
    smartfill::set_off(!smartfill::off());
    h.run_steps(3);
    assert_eq!(ticked(&h), false);
    assert!(h.state().smart.shown.is_none());
    smartfill::set_off(!smartfill::off());
    h.run_steps(3);
    assert_eq!(ticked(&h), true);
    assert!(h.state().smart.shown.is_some());
}

#[test]
fn s392_the_old_browser_key_keeps_suggestions_off() {
    // A browser that held the old key "1" and no account answer: off, and the tick box shows it.
    starbase_design::settings_view::smart_off_save(true);
    assert_eq!(starbase_design::scheme::stored(starbase_design::settings_view::SMART_OFF_KEY), Some("1".into()));
    assert!(smartfill::off(), "the old key is read when the account has not answered");
    let mut h = harness(false);
    h.state_mut().win = SettingsWindow::default();
    smartfill::set_off(true);
    h.run_steps(2);
    assert!(h.state().smart.shown.is_none());
    smartfill::set_off(false);
}

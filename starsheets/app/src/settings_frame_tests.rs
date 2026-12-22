//! Card 397 slice 1b: File > Settings in Sheets is the shared frame (mockups 1-2): a grouped list on
//! the left, the chosen section on the right, the unsaved count and Cancel / Save at the bottom.
use egui_kittest::kittest::{NodeT, Queryable};
use gridcraft_ui_egui::{Services, SheetApp};
use starbase_design::settings_catalogue::with_state;

use crate::settings::{APP_TAB, REQUEST, SettingsWindow};

struct State {
    app: SheetApp,
    win: SettingsWindow,
    /// What the account part does when handed the window (it is not in these tests): None = shows
    /// nothing yet; the test plays its Cancel / Save / hand back.
    account: Option<&'static str>,
    pending_cancel: bool,
    pending_save: bool,
    back: bool,
    /// The owner closed Backups (its own Save / Close).
    backups_closed: bool,
    /// The row targets drawn in the latest frame (`settings:row:<id>`).
    rows: std::collections::HashMap<String, egui::Rect>,
    /// The window's own parts drawn in the latest frame (`settings:<part>`).
    parts: std::collections::HashMap<&'static str, egui::Rect>,
}

const PARTS: [&str; 6] = ["window", "search", "close", "scroll", "cancel", "save"];

fn harness() -> egui_kittest::Harness<'static, State> {
    harness_of(egui::vec2(1280.0, 800.0))
}

fn harness_of(size: egui::Vec2) -> egui_kittest::Harness<'static, State> {
    let mut first = true;
    let state = State {
        app: SheetApp::new(gridcraft_engine::Session::new(), Services::default()),
        win: SettingsWindow::default(),
        account: None,
        pending_cancel: false,
        pending_save: false,
        back: false,
        backups_closed: false,
        rows: Default::default(),
        parts: Default::default(),
    };
    let mut h = egui_kittest::Harness::builder().with_size(size).with_accessibility_check(false).build_ui_state(
        move |ui, s: &mut State| {
            let ctx = ui.ctx().clone();
            ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            if std::mem::take(&mut first) {
                ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), true));
            }
            // The account part: takes the window over for its sections, ends it as the person says.
            if let Some(label) = starbase_design::ui::take_settings_request(&ctx, &["Appearance", "Photos", "Folders"]) {
                s.account = Some(if label == "Appearance" { "Appearance" } else { "other" });
            }
            if std::mem::take(&mut s.pending_cancel) {
                with_state(&ctx, |st| st.cancel());
                s.account = None;
            }
            if std::mem::take(&mut s.pending_save) {
                with_state(&ctx, |st| st.save());
                s.account = None;
            }
            if std::mem::take(&mut s.backups_closed) {
                crate::settings::backups_closed(&ctx);
                s.account = None;
            }
            if std::mem::take(&mut s.back) {
                starbase_design::ui::request_settings_tab(&ctx, APP_TAB);
                s.account = None;
            }
            s.win.ui(&mut s.app, &ctx);
            s.rows.clear();
            s.parts = PARTS.iter().filter_map(|p| Some((*p, crate::house::target_rect(&ctx, &format!("settings:{p}"))?))).collect();
            for st in starbase_design::settings_catalogue::SECTIONS.iter().flat_map(|c| c.settings) {
                if let Some(r) = crate::house::target_rect(&ctx, &format!("settings:row:{}", st.id)) {
                    s.rows.insert(st.id.to_string(), r);
                }
            }
        },
        state,
    );
    h.run_steps(3);
    h
}

fn tab<'a>(h: &'a egui_kittest::Harness<'static, State>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(egui::Role::Tab, label)
}

fn pick_us_locale(h: &mut egui_kittest::Harness<'static, State>) {
    h.get_by_label_contains("English (United Kingdom)").click();
    h.run_steps(3);
    h.get_by_label_contains("English (United States)").click();
    h.run_steps(3);
}

/// Mockup 1: the list shows this app's sections, then the shared ones, all on screen; Backups (owner
/// only) is not listed to a member; the window opens on "Formats for new sheets".
#[test]
fn s397b_the_window_opens_on_formats_and_lists_every_section() {
    let h = harness();
    for l in ["Formats for new sheets", "Suggestions", "Toolbar", "Spelling", "Appearance", "Photos", "Folders"] {
        let r = tab(&h, l).rect();
        assert!(r.bottom() < 800.0 && r.top() > 0.0, "{l} is on the screen without scrolling: {r:?}");
    }
    assert!(h.query_by_role_and_label(egui::Role::Tab, "Backups").is_none(), "owner-only: not for a member");
    assert!(h.query_by_label("Locale").is_some(), "the first section is shown");
    assert!(h.query_by_label("Search settings").is_some() || h.query_by_label("Settings").is_some());
    assert!(h.query_by_label("Show Smart Fill suggestions").is_none(), "Suggestions is another section");
}

/// Suggestions is one click away, and shows its three tick boxes.
#[test]
fn s397b_suggestions_is_one_click_away() {
    let mut h = harness();
    tab(&h, "Suggestions").click();
    h.run_steps(3);
    for l in ["Show Smart Fill suggestions", "Complete what I type from the column", "Suggest functions and names in formulas"] {
        assert!(h.query_by_label(l).is_some(), "{l}");
    }
    assert!(h.query_by_label("Locale").is_none());
}

/// Review of 1a / risk R1: a choice made in Formats is not dropped by visiting another section, is
/// counted at the bottom, and Save keeps it.
#[test]
fn s397b_a_waiting_choice_survives_another_section_and_save_keeps_it() {
    let _turn = crate::settings::LocaleTurn::take();
    let mut h = harness();
    assert!(h.query_by_label_contains("waiting for Save").is_none());
    pick_us_locale(&mut h);
    assert!(h.query_by_label("1 change waiting for Save").is_some(), "counted");
    // To a section the account part draws, and back.
    tab(&h, "Appearance").click();
    h.run_steps(3);
    assert_eq!(h.state().account, Some("Appearance"), "handed to the account part");
    assert!(h.query_by_role_and_label(egui::Role::Tab, "Suggestions").is_none(), "this window waits behind it");
    h.state_mut().back = true;
    h.run_steps(3);
    assert!(h.query_by_label("1 change waiting for Save").is_some(), "still waiting after coming back");
    assert!(h.query_by_label_contains("English (United States)").is_some(), "the choice is still picked");
    h.get_by_label("Save").click();
    h.run_steps(3);
    assert!(h.query_by_role_and_label(egui::Role::Tab, "Suggestions").is_none(), "closed");
    assert_eq!(crate::settings::default_codes().0, "m/d/yyyy", "Save applied the US formats");
}

/// Cancel, the X and the other part's Cancel all drop the waiting choice (nothing is saved later).
#[test]
fn s397b_cancel_and_the_x_drop_waiting_choices() {
    let _turn = crate::settings::LocaleTurn::take();
    for how in ["Cancel", "X", "other part"] {
        let mut h = harness();
        pick_us_locale(&mut h);
        match how {
            "Cancel" => h.get_by_label("Cancel").click(),
            "X" => h.get_by_label("Close settings").click(),
            _ => {
                tab(&h, "Appearance").click();
                h.run_steps(3);
                h.state_mut().pending_cancel = true;
            }
        }
        h.run_steps(4);
        assert!(h.query_by_role_and_label(egui::Role::Tab, "Toolbar").is_none(), "{how}: closed");
        assert_eq!(with_state(&h.ctx, |s| s.unsaved()), 0, "{how}: nothing waits");
        assert_eq!(crate::settings::default_codes().0, "dd/mm/yyyy", "{how}: not saved");
        // The next opening starts clean.
        h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), true));
        h.run_steps(3);
        assert!(h.query_by_label_contains("English (United Kingdom)").is_some(), "{how}: the old choice");
        assert!(h.query_by_label_contains("waiting for Save").is_none(), "{how}: no count");
    }
}

/// The other part's Save reaches a choice parked behind it.
#[test]
fn s397b_the_other_parts_save_keeps_a_parked_choice() {
    let _turn = crate::settings::LocaleTurn::take();
    let mut h = harness();
    pick_us_locale(&mut h);
    tab(&h, "Folders").click();
    h.run_steps(3);
    h.state_mut().pending_save = true;
    h.run_steps(4);
    assert_eq!(crate::settings::default_codes().0, "m/d/yyyy");
}

/// Search finds a setting by its words and opens its section.
#[test]
fn s397b_search_opens_the_section_of_a_hit() {
    let mut h = harness();
    h.get_by_role(egui::accesskit::Role::TextInput).click();
    h.run_steps(2);
    for ch in "smart fill".chars() {
        h.input_mut().events.push(egui::Event::Text(ch.to_string()));
        h.run_steps(1);
    }
    h.run_steps(3);
    let typed = h.get_by_role(egui::accesskit::Role::TextInput).value();
    assert!(
        h.query_by_label("Show Smart Fill suggestions").is_some(),
        "the hit is listed (box holds {typed:?}, search state {:?})",
        with_state(&h.ctx, |s| s.search.clone())
    );
    h.get_by_label("Show Smart Fill suggestions").click();
    h.run_steps(3);
    assert!(h.query_by_label("Complete what I type from the column").is_some(), "its section opened");
}

/// An account-part Save with no Sheets choice waiting must not leave the parked draft behind: the
/// next hand-back would reuse an old draft and base.
#[test]
fn s397b_the_account_save_with_nothing_waiting_drops_the_parked_draft() {
    let _turn = crate::settings::LocaleTurn::take();
    let mut h = harness();
    tab(&h, "Appearance").click();
    h.run_steps(3);
    assert!(h.state().win.has_parked_draft(), "parked behind the account part");
    h.state_mut().pending_save = true;
    h.run_steps(4);
    assert!(!h.state().win.has_parked_draft(), "the Save ended the visit: no old draft is kept");
}

/// Cancel (or the X) pressed in the account part while a Sheets choice is parked behind it drops the
/// parked draft: handing the window back must not bring the old choice back, and nothing is saved.
#[test]
fn s397b_a_cancel_elsewhere_drops_the_parked_choice_for_good() {
    let _turn = crate::settings::LocaleTurn::take();
    for how in ["Cancel", "X"] {
        let mut h = harness();
        pick_us_locale(&mut h);
        tab(&h, "Appearance").click();
        h.run_steps(3);
        assert!(h.state().win.has_parked_draft(), "{how}: parked behind the account part");
        // The account part's Cancel and its X both end in the shared cancel.
        h.state_mut().pending_cancel = true;
        h.run_steps(4);
        assert!(!h.state().win.has_parked_draft(), "{how}: the parked draft is dropped");
        assert_eq!(with_state(&h.ctx, |s| s.unsaved()), 0, "{how}: nothing waits");
        assert_eq!(crate::settings::default_codes().0, "dd/mm/yyyy", "{how}: nothing saved");
        h.state_mut().back = true;
        h.run_steps(3);
        assert!(h.query_by_label("1 change waiting for Save").is_none(), "{how}: the old choice did not come back");
    }
}

/// The owner presses Backups' own Save or Close: the window the Sheets choices wait behind is not
/// the Settings window's Save or Cancel, so they are neither saved nor dropped: the Sheets part
/// gets its window back with the choices still waiting.
#[test]
fn s397b_closing_backups_keeps_the_choices_waiting_in_sheets() {
    let _turn = crate::settings::LocaleTurn::take();
    let mut h = harness();
    pick_us_locale(&mut h);
    tab(&h, "Appearance").click();
    h.run_steps(3);
    h.state_mut().backups_closed = true;
    h.run_steps(4);
    assert_eq!(with_state(&h.ctx, |s| s.unsaved()), 1, "the choice still waits");
    assert!(h.query_by_label("1 change waiting for Save").is_some(), "Sheets' window is back, counting it");
    assert!(h.query_by_label_contains("English (United States)").is_some(), "still picked");
    assert_eq!(crate::settings::default_codes().0, "dd/mm/yyyy", "nothing was saved behind the person's back");
}

/// Card 397 slice 1c (carried from 1b): the owner closes Backups with nothing of Sheets waiting. The
/// draft parked behind it is dropped, so a later hand-back never reuses its old base.
#[test]
fn s397c_closing_backups_with_nothing_waiting_drops_the_parked_draft() {
    let mut h = harness();
    tab(&h, "Appearance").click();
    h.run_steps(3);
    assert!(h.state().win.has_parked_draft(), "positive control: the draft waits behind Appearance");
    h.state_mut().backups_closed = true;
    h.run_steps(4);
    assert!(!h.state().win.has_parked_draft(), "nothing waited: the draft is gone");
    // A hand-back now opens a fresh window on what is saved.
    h.state_mut().back = true;
    h.run_steps(4);
    assert!(h.query_by_label("Locale").is_some(), "Sheets' window is back, fresh");
    assert_eq!(with_state(&h.ctx, |s| s.unsaved()), 0);
}

/// Card 397 slice 1c: every section's rows are drawn from the catalogue: one row target per
/// setting, in catalogue order, each tall enough to hold its control as well as its label and
/// sentence (a setting with no control arm would be a bare two-line row).
#[test]
fn s397c_each_section_shows_one_row_per_setting() {
    use starbase_design::settings_catalogue::{Control, SECTIONS, Where};
    let mut h = harness();
    for id in ["sheets.formats", "sheets.suggest", "sheets.toolbar"] {
        let sec = SECTIONS.iter().find(|s| s.id == id).unwrap();
        tab(&h, sec.title).click();
        h.run_steps(3);
        let (mut last_bottom, mut last) = (0.0, None);
        for s in sec.settings.iter().filter(|s| s.on.shows_on(Where::Web)) {
            let r = *h.state().rows.get(s.id).unwrap_or_else(|| panic!("a row for {}", s.id));
            // Settings that share a row (Date, Time, Numbers) stand beside each other instead.
            let beside_last = s.row.is_some() && s.row == last;
            assert!(beside_last || r.top() >= last_bottom - 0.5, "{} follows the one before", s.id);
            (last_bottom, last) = (r.bottom(), s.row);
            // A shared row's sentence stands above all of its settings, not in each one.
            let two_lines = if s.row.is_some() { 14.0 } else { 14.0 + 12.0 };
            let beside = matches!(s.control, Control::Tick | Control::TickOff | Control::Button);
            assert!(r.height() > if beside { two_lines } else { two_lines + 30.0 }, "{} has its control: {r:?}", s.id);
            assert!(h.query_by_label(s.label).is_some(), "{} label", s.id);
            assert!(h.query_by_label(s.row.map_or(s.sentence, |r| r.sentence)).is_some(), "{} sentence", s.id);
        }
    }
}

/// The rule for what Sheets does when Backups ends (the account part, browser only, calls it): a
/// waiting Sheets choice hands the window back, anything else (nothing, or another part's choice)
/// drops the parked draft. Both outcomes are looked at, so a mutant that always picks one fails.
#[test]
fn s397c_after_backups_hands_back_only_for_a_waiting_sheets_choice() {
    use crate::settings::{AfterBackups, after_backups};
    assert_eq!(after_backups(vec!["sheets.formats.locale"]), AfterBackups::HandBack);
    assert_eq!(after_backups(vec!["sheets.toolbar.colour", "photos.order"]), AfterBackups::HandBack);
    assert_eq!(after_backups(vec![]), AfterBackups::DropDraft);
    assert_eq!(after_backups(vec!["photos.order"]), AfterBackups::DropDraft);
}

/// Mockup 1 at 1200 x 800: Date, Time and Numbers stand side by side, equally wide, under one label
/// and sentence, and all five settings are on screen with nothing to scroll.
#[test]
fn s397c_all_five_formats_settings_fit_at_1200_by_800() {
    let h = harness_of(egui::vec2(1200.0, 800.0));
    let (rows, scroll) = (&h.state().rows, h.state().parts["scroll"]);
    let row = |id: &str| rows[&format!("sheets.formats.{id}")];
    for id in ["locale", "date", "time", "number", "separators"] {
        assert!(scroll.expand(0.5).contains_rect(row(id)), "{id} is on screen: {:?} in {scroll:?}", row(id));
    }
    let (d, t, n) = (row("date"), row("time"), row("number"));
    assert!(d.top() == t.top() && t.top() == n.top(), "one line: {d:?} {t:?} {n:?}");
    assert!((d.width() - 210.0).abs() < 0.5 && (t.width() - 210.0).abs() < 0.5 && (n.width() - 210.0).abs() < 0.5, "{d:?} {t:?} {n:?}");
    assert!(d.right() < t.left() && t.right() < n.left(), "Date, Time, Numbers: {d:?} {t:?} {n:?}");
    assert!(h.query_by_label("Default formats").is_some());
    assert!(h.query_by_label("New dates, times and numbers you type get these formats; cells already formatted keep theirs.").is_some());
    // Nothing to scroll: the wheel moves nothing.
    let mut h = h;
    let before = h.state().rows["sheets.formats.separators"];
    h.hover_at(scroll.center());
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -200.0),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(20);
    assert_eq!(h.state().rows["sheets.formats.separators"], before, "the section does not scroll");
}

/// Mockup 1's measures: the search box starts at the dividing line (230 from the window's left), the
/// section's content 28 further; the list is in the mockup's order.
#[test]
fn s397c_the_window_is_laid_out_as_the_mockup() {
    let h = harness_of(egui::vec2(1200.0, 800.0));
    let p = &h.state().parts;
    let win = p["window"];
    assert_eq!((win.left(), win.top(), win.width(), win.height()), (130.0, 70.0, 940.0, 660.0));
    let s = p["search"];
    assert!((s.left() - win.left() - 230.0).abs() < 0.5 && (s.width() - 320.0).abs() < 1.0 && (s.center().y - win.top() - 36.0).abs() < 1.0, "{s:?}");
    let words = h.get_by_role(egui::accesskit::Role::TextInput).rect();
    assert!((words.center().y - s.center().y).abs() < 1.0, "the words are centred in the search box: {words:?} in {s:?}");
    for l in ["Locale", "Default formats", "Numbers are written"] {
        assert!((h.get_by_label(l).rect().left() - win.left() - 258.0).abs() < 1.0, "{l}: {:?}", h.get_by_label(l).rect());
    }
    assert!((h.state().rows["sheets.formats.locale"].width() - 646.0).abs() < 0.5);
    let order = ["Formats for new sheets", "Suggestions", "Toolbar", "Appearance", "Spelling", "Folders", "Photos"];
    let tops: Vec<f32> = order.iter().map(|l| tab(&h, l).rect().top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
}

fn search_for(h: &mut egui_kittest::Harness<'static, State>, words: &str) {
    h.get_by_role(egui::accesskit::Role::TextInput).click();
    h.run_steps(2);
    for ch in words.chars() {
        h.input_mut().events.push(egui::Event::Text(ch.to_string()));
        h.run_steps(1);
    }
    h.run_steps(3);
}

/// Date, Time and Numbers are found one by one, and picking one opens Formats with it on screen,
/// also in a browser too short to show the whole section.
#[test]
fn s397c_search_finds_each_shared_setting_and_scrolls_to_it() {
    for (words, label, id) in [
        ("month", "Date", "date"),
        ("clock", "Time", "time"),
        ("new numbers", "Numbers", "number"),
        ("thousands", "Numbers are written", "separators"),
    ] {
        let mut h = harness_of(egui::vec2(1200.0, 460.0));
        let id = format!("sheets.formats.{id}");
        assert!(!h.state().parts["scroll"].expand(0.5).contains_rect(h.state().rows[&id]), "{label}: positive control, out of view at first");
        search_for(&mut h, words);
        h.get_by_role_and_label(egui::Role::Button, label).click();
        h.run_steps(60);
        let (r, scroll) = (h.state().rows[&id], h.state().parts["scroll"]);
        assert!(scroll.expand(0.5).contains_rect(r), "{label} is on screen: {r:?} in {scroll:?}");
    }
}

/// The keyboard goes Date, Time, Numbers.
#[test]
fn s397c_tab_goes_date_time_numbers() {
    let mut h = harness();
    let want = ["date", "time", "number", "separators"].map(|k| h.state().rows[&format!("sheets.formats.{k}")]);
    let mut seen = Vec::new();
    for _ in 0..30 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        if let Some(r) = h.ctx.memory(|m| m.focused()).and_then(|f| h.ctx.read_response(f)).map(|r| r.rect) {
            seen.extend(want.iter().position(|w| w.contains(r.center())));
        }
    }
    seen.dedup();
    assert!(seen.starts_with(&[0, 1, 2, 3]), "the order Tab visits them: {seen:?}");
}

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
}

fn harness() -> egui_kittest::Harness<'static, State> {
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
    };
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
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
        let mut last_bottom = 0.0;
        for s in sec.settings.iter().filter(|s| s.on.shows_on(Where::Web)) {
            let r = *h.state().rows.get(s.id).unwrap_or_else(|| panic!("a row for {}", s.id));
            assert!(r.top() >= last_bottom - 0.5, "{} follows the one before", s.id);
            last_bottom = r.bottom();
            let two_lines = 14.0 + 12.0;
            let beside = matches!(s.control, Control::Tick | Control::TickOff | Control::Button);
            assert!(r.height() > if beside { two_lines } else { two_lines + 30.0 }, "{} has its control: {r:?}", s.id);
            assert!(h.query_by_label(s.label).is_some() && h.query_by_label(s.sentence).is_some(), "{} label and sentence", s.id);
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

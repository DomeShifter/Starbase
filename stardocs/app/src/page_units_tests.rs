//! Card 631 (0c): paper and unit from the account's English, never under an open window.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;
use wordcraft_engine::Region;

use crate::shell_tests::{Win, run, steps, window};

type H = egui_kittest::Harness<'static, Win>;

fn region(browser: &Region, english: &str) -> Region {
    let mut r = browser.clone();
    crate::account_region::set(&mut r, english);
    r
}

fn look(browser: &str, english: &str) -> (&'static str, String, char) {
    let r = region(&Region::from_tag(browser), english);
    (r.paper().0, format!("{:?}", r.units()), r.decimal())
}

#[test]
fn the_account_wins_over_an_english_browser_only() {
    let (cm, inch) = ("Centimeters".to_string(), "Inches".to_string());
    assert_eq!(look("en-US", "en-GB"), ("A4", cm.clone(), '.'));
    assert_eq!(look("en-GB", "en-US"), ("Letter", inch, '.'));
    assert_eq!(look("", "en-GB"), ("A4", cm.clone(), '.'), "the browser says nothing");
    for other in ["de-DE", "pl-PL", "es-MX", "fr-CA"] {
        for english in ["en-GB", "en-US"] {
            assert_eq!(region(&Region::from_tag(other), english), Region::from_tag(other), "{other} keeps its own");
        }
    }
    let za = Region::from_tag("en-ZA").decimal();
    assert_eq!(look("en-ZA", "en-GB"), ("A4", cm, za), "the decimal sign stays the browser's");
}

#[test]
fn a_choice_of_ones_own_wins() {
    let mut h = window(1280.0);
    h.state_mut().app.session.prefs.region = Some("en-US".into());
    h.state_mut().shell.region.want("en-GB");
    steps(&mut h, 2);
    assert!(!h.state().app.session.system_region.uses_letter(), "control: it was taken");
    assert!(h.state().app.session.region().uses_letter());
}

/// "1.00" in a window that shows inches stays an inch: the unit changes after the window closed.
#[test]
fn the_unit_waits_for_an_open_window() {
    let mut h = window(1280.0);
    let units = |h: &mut H| {
        steps(h, 2);
        format!("{:?}", h.state().app.session.units())
    };
    assert_eq!(units(&mut h), "Inches", "control");
    run(&mut h, "ui.dialog", json!({"name": "pageSetup"}));
    steps(&mut h, 2);
    h.state_mut().shell.region.want("en-GB");
    assert_eq!(units(&mut h), "Inches", "Page setup is open");
    run(&mut h, "view.altTextPane", json!({"value": true}));
    h.key_press(egui::Key::Escape);
    steps(&mut h, 2);
    assert!(!h.state().shell.page_setup.is_open());
    assert_eq!(units(&mut h), "Inches", "a panel is open");
    h.state_mut().app.ui.backstage = true;
    h.state_mut().app.ui.backstage_page = "print".into();
    run(&mut h, "view.altTextPane", json!({"value": false}));
    assert_eq!(units(&mut h), "Inches", "Print is open");
    h.state_mut().app.ui.backstage = false;
    assert_eq!(units(&mut h), "Centimeters");
}

/// The document on the page is not touched; Docs' own empty page gets 2 cm on A4 and an inch on Letter.
#[test]
fn only_new_pages_follow() {
    let mut h = window(1280.0);
    let before = h.state().app.session.doc.last_section.clone();
    h.state_mut().shell.region.want("en-GB");
    steps(&mut h, 2);
    assert!(!h.state().app.session.region().uses_letter(), "control: it was taken");
    let now = &h.state().app.session.doc.last_section;
    assert_eq!((now.page_w, now.margin_left), (before.page_w, before.margin_left));
    let mut new = h.state().app.session.blank_document();
    crate::shell::docs_look(&mut new);
    let s = &new.last_section;
    assert!((s.page_w - 595.28).abs() < 0.1, "A4");
    for m in [s.margin_top, s.margin_bottom, s.margin_left, s.margin_right] {
        assert!((m / 72.0 * 2.54 - 2.0).abs() < 0.01, "2 cm, not {m} pt");
    }
    let mut letter = wordcraft_engine::blank_document(&Region::from_tag("en-US"));
    crate::shell::docs_look(&mut letter);
    assert_eq!(letter.last_section.margin_left, 72.0);
}

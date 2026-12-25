//! Card 631 (0c): paper and unit from the account's English, never under an open window.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;
use wordcraft_engine::Region;

use crate::page_units::{PageUnits, region};
use crate::shell_tests::{run, steps, window};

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
    PageUnits::new(Region::from_tag("en-US")).frame(&mut h.state_mut().app, false);
    let mut p = PageUnits::new(Region::from_tag("en-US"));
    p.say("en-GB");
    p.frame(&mut h.state_mut().app, false);
    assert!(!h.state().app.session.system_region.uses_letter(), "control: it was taken");
    assert!(h.state().app.session.region().uses_letter());
}

/// "1.00" in a window that shows inches stays an inch: the unit changes after the window closed.
#[test]
fn the_unit_waits_for_an_open_window() {
    let mut h = window(1280.0);
    assert_eq!(format!("{:?}", h.state().app.session.units()), "Inches", "control");
    run(&mut h, "ui.dialog", json!({"name": "pageSetup"}));
    let mut p = PageUnits::new(Region::from_tag("en-US"));
    p.say("en-GB");
    let mut frame = |h: &mut egui_kittest::Harness<'static, crate::shell_tests::Win>| {
        let ctx = h.ctx.clone();
        let w = h.state_mut();
        let busy = w.shell.busy(&w.app, &ctx);
        p.frame(&mut w.app, busy);
        format!("{:?}", w.app.session.units())
    };
    assert_eq!(frame(&mut h), "Inches", "Page setup is open");
    h.state_mut().app.dialog = None;
    steps(&mut h, 2);
    run(&mut h, "view.altTextPane", json!({"value": true}));
    assert_eq!(frame(&mut h), "Inches", "a panel is open");
    run(&mut h, "view.altTextPane", json!({"value": false}));
    h.state_mut().app.ui.backstage = true;
    h.state_mut().app.ui.backstage_page = "print".into();
    assert_eq!(frame(&mut h), "Inches", "Print is open");
    h.state_mut().app.ui.backstage = false;
    assert_eq!(frame(&mut h), "Centimeters");
}

/// The document on the page is not touched; Docs' own empty page gets 2 cm on A4 and an inch on Letter.
#[test]
fn only_new_pages_follow() {
    let mut h = window(1280.0);
    let before = h.state().app.session.doc.last_section.clone();
    let mut p = PageUnits::new(Region::from_tag("en-US"));
    p.say("en-GB");
    p.frame(&mut h.state_mut().app, false);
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

//! Card 631 (0c): paper and unit from the account's English, never under an open window.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui_kittest::kittest::Queryable;
use serde_json::json;
use starbase_design::units::{Units, choose, chosen};
use wordcraft_engine::Region;
use wordcraft_geom::Unit;

use crate::shell_tests::{Win, click, click_target, keys, run, steps, type_text, window};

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

// ----- Card 627: centimetres or inches of one's own -----

fn tick(h: &mut H, unit: Units) {
    choose(unit);
    steps(h, 2);
}

/// Paper, unit and decimal sign, as every window of Docs asks for them.
fn seen(h: &H) -> (&'static str, Unit, char) {
    let s = &h.state().app.session;
    (s.region().paper().0, s.units(), s.region().decimal())
}

const BROWSERS: [&str; 5] = ["en-GB", "en-US", "de-DE", "es-MX", ""];

#[test]
fn an_own_unit_changes_the_unit_only_and_in_every_browser() {
    let mut h = window(1200.0);
    for browser in BROWSERS {
        for english in ["en-GB", "en-US"] {
            tick(&mut h, Units::Auto);
            h.state_mut().app.session.system_region = Region::from_tag(browser);
            h.state_mut().shell.region.want(english);
            steps(&mut h, 2);
            let auto = seen(&h);
            let american = english == "en-US";
            let want = match browser {
                "de-DE" => ("A4", Unit::Centimeters, ','),
                "es-MX" => ("Letter", Unit::Centimeters, '.'),
                _ if american => ("Letter", Unit::Inches, '.'),
                _ => ("A4", Unit::Centimeters, '.'),
            };
            assert_eq!(auto, want, "{browser} {english}, automatic");
            for (own, unit) in [(Units::Cm, Unit::Centimeters), (Units::In, Unit::Inches)] {
                tick(&mut h, own);
                assert_eq!(seen(&h), (auto.0, unit, auto.2), "{browser} {english}, {own:?}");
            }
        }
    }
}

#[test]
fn back_to_automatic_is_what_it_was() {
    let mut h = window(1200.0);
    for browser in BROWSERS {
        for own in [Units::In, Units::Cm] {
            h.state_mut().app.session.system_region = Region::from_tag(browser);
            h.state_mut().shell.region.want("en-GB");
            tick(&mut h, Units::Auto);
            let before = (h.state().app.session.region(), seen(&h));
            tick(&mut h, own);
            assert_eq!(seen(&h).1 == Unit::Inches, own == Units::In, "control: it was in use");
            tick(&mut h, Units::Auto);
            assert_eq!((h.state().app.session.region(), seen(&h)), before, "{browser} {own:?}");
        }
    }
}

#[test]
fn the_paper_follows_the_english_and_the_own_unit_stays() {
    let mut h = window(1200.0);
    h.state_mut().shell.region.want("en-GB");
    tick(&mut h, Units::In);
    assert_eq!(seen(&h), ("A4", Unit::Inches, '.'));
    h.state_mut().shell.region.want("en-US");
    steps(&mut h, 2);
    assert_eq!(seen(&h), ("Letter", Unit::Inches, '.'));
    h.state_mut().shell.region.want("en-GB");
    steps(&mut h, 2);
    assert_eq!(seen(&h), ("A4", Unit::Inches, '.'));
    tick(&mut h, Units::Auto);
    assert_eq!(seen(&h), ("A4", Unit::Centimeters, '.'), "automatic knows the English chosen meanwhile");
}

/// "1.00" typed in Page setup is an inch, also when the account's centimetres arrive before Save.
#[test]
fn a_number_typed_in_page_setup_keeps_its_unit() {
    let mut h = window(1400.0);
    let left = |h: &H| h.state().app.session.doc.last_section.margin_left;
    click(&mut h, "File");
    click(&mut h, "Page setup");
    click_target(&mut h, "page:margins");
    click_target(&mut h, "page:margins:Custom");
    let write = |h: &mut H, text: &str| {
        click_target(h, "page:Left");
        keys(h, egui::Modifiers::COMMAND, egui::Key::A);
        type_text(h, text);
    };
    write(&mut h, "2.00");
    tick(&mut h, Units::Cm);
    assert_eq!(seen(&h).1, Unit::Inches, "the window is open");
    click_target(&mut h, "page:save");
    assert_eq!(left(&h), 144.0, "two inches");
    steps(&mut h, 2);
    assert_eq!(seen(&h).1, Unit::Centimeters, "after the window");
    // The control: the same typing is centimetres now.
    click(&mut h, "File");
    click(&mut h, "Page setup");
    write(&mut h, "2.00");
    click_target(&mut h, "page:save");
    assert!((left(&h) - 144.0 / 2.54).abs() < 0.1, "{}", left(&h));
}

#[test]
fn an_own_unit_waits_for_everything_with_lengths() {
    let mut h = window(1280.0);
    run(&mut h, "insert.table", json!({"rows": 2, "cols": 2}));
    steps(&mut h, 2);
    let mut waits = |what: &str, open: &dyn Fn(&mut H), close: &dyn Fn(&mut H)| {
        tick(&mut h, Units::Auto);
        assert_eq!(seen(&h).1, Unit::Inches, "control");
        open(&mut h);
        steps(&mut h, 2);
        tick(&mut h, Units::Cm);
        assert_eq!(seen(&h).1, Unit::Inches, "{what} is open");
        close(&mut h);
        steps(&mut h, 2);
        assert_eq!(seen(&h).1, Unit::Centimeters, "{what} is closed");
    };
    waits("Table properties", &|h| run(h, "ui.dialog", json!({"name": "tableProperties"})), &|h| h.state_mut().app.dialog = None);
    waits(
        "Print",
        &|h| {
            h.state_mut().app.ui.backstage = true;
            h.state_mut().app.ui.backstage_page = "print".into();
        },
        &|h| h.state_mut().app.ui.backstage = false,
    );
    waits("Picture sizes", &|h| h.state_mut().app.session.view.format_shape_pane = true, &|h| {
        h.state_mut().app.session.view.format_shape_pane = false
    });
    waits("A side panel", &|h| run(h, "view.altTextPane", json!({"value": true})), &|h| run(h, "view.altTextPane", json!({"value": false})));
}

#[test]
fn a_change_of_unit_leaves_the_document_alone() {
    let mut h = window(1200.0);
    type_text(&mut h, "The garden survey");
    h.state_mut().app.session.dirty = false;
    let file = |h: &H| {
        let bytes = wordcraft_engine::io::save_bytes("a.docx", &h.state().app.session.doc).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        ["word/document.xml", "word/styles.xml", "word/settings.xml"].map(|name| {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut z.by_name(name).unwrap(), &mut text).unwrap();
            text
        })
    };
    let state = |h: &H| (h.state().app.session.rev(), h.state().app.session.dirty);
    let (before, was) = (file(&h), state(&h));
    for own in [Units::Cm, Units::In, Units::Auto, Units::Cm] {
        tick(&mut h, own);
        assert_eq!(state(&h), was, "{own:?}: not marked as changed");
        assert!(file(&h) == before, "{own:?}: another file");
    }
    assert_eq!(seen(&h).1, Unit::Centimeters, "control: the unit did change");
}

#[test]
fn a_unit_kept_in_the_browser_gives_way_to_the_account() {
    let mut h = window(1200.0);
    crate::prefs::restore(&mut h.state_mut().app, Some(r#"{"editing": {"measurementUnits": "inches"}}"#));
    assert_eq!(h.state().app.session.prefs.units, None);
    tick(&mut h, Units::Cm);
    assert_eq!(seen(&h).1, Unit::Centimeters);
}

/// Settings > Editing > Measurements, by clicks. The page changes when Settings closes, and the word
/// behind Automatic is right at once, also just after another English was chosen.
#[test]
fn the_row_in_settings() {
    let mut h = window(1400.0);
    let open = |h: &mut H| {
        click(h, "File");
        click(h, "Settings");
    };
    open(&mut h);
    let has = |h: &H, label: &str| h.query_by_label(label).is_some();
    assert!(has(&h, "Measurements") && has(&h, "Rulers, margins and sizes. The document stays the same."));
    assert!(has(&h, "Automatic (inches)") && has(&h, "Centimetres") && has(&h, "Inches"));
    h.state_mut().shell.region.want("en-GB");
    steps(&mut h, 2);
    assert!(has(&h, "Automatic (centimetres)"), "the English waits for Settings to close, its name does not");
    click_target(&mut h, "settings:units-in");
    assert_eq!(chosen(), Units::In);
    assert!(has(&h, "Automatic (centimetres)"), "the word is about Automatic, not about the own choice");
    click(&mut h, "Close settings");
    assert_eq!(seen(&h), ("A4", Unit::Inches, '.'));
    open(&mut h);
    click_target(&mut h, "settings:units-cm");
    assert_eq!((chosen(), seen(&h).1), (Units::Cm, Unit::Inches), "Settings is still open");
    click(&mut h, "Close settings");
    assert_eq!(seen(&h).1, Unit::Centimeters);
    open(&mut h);
    click_target(&mut h, "settings:units-auto");
    click(&mut h, "Close settings");
    assert_eq!((chosen(), seen(&h)), (Units::Auto, ("A4", Unit::Centimeters, '.')));
}

#[test]
fn settings_finds_the_row_by_other_words() {
    for word in ["inch", "cm", "metric", "ruler", "margin"] {
        let mut h = window(1400.0);
        click(&mut h, "File");
        click(&mut h, "Settings");
        click_target(&mut h, "settings:search");
        type_text(&mut h, word);
        click_target(&mut h, "settings:hit:docs.editing.units");
        assert!(h.query_by_label("Measurements").is_some(), "{word}");
    }
}

//! Card 691: what is typed in a validation rule means the same as in a cell, in every Locale.

use super::*;
use crate::testregion::{GERMANY, UK, US, region};
use gridcraft_engine::Session;

fn draft(crit: Crit, v1: &str, v2: &str) -> Draft {
    let mut d = Draft::new("B2:B9".into());
    d.crit = CRITERIA.iter().position(|x| x.1 == crit).unwrap();
    d.v1 = v1.into();
    d.v2 = v2.into();
    d
}

fn bounds(d: &Draft) -> (String, String) {
    let p = &commands(d).unwrap()[0].1;
    let text = |k: &str| p[k].as_str().unwrap_or_default().to_string();
    (text("formula1"), text("formula2"))
}

/// The rule as a file keeps it, and the editor opened on it.
fn reopened(d: &Draft) -> (Validation, Draft) {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    for (cmd, p) in commands(d).unwrap() {
        s.execute(cmd, p).unwrap();
    }
    let bytes = gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap();
    let (file, _) = gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap();
    let dv = file.active().unwrap().validations[0].clone();
    let d = draft_from(&dv, &[], &file.theme, None);
    (dv, d)
}

#[test]
fn a_typed_date_follows_the_locale() {
    for (at, first, last, want) in [
        (US, "3/4/2026", "12/31/2026", ("46085", "46387")),
        (UK, "3/4/2026", "31/12/2026", ("46115", "46387")),
        (GERMANY, "3.4.2026", "31.12.2026", ("46115", "46387")),
        (US, "2026-04-03", "2026-12-31", ("46115", "46387")),
    ] {
        let _l = region(at).enter();
        let got = bounds(&draft(Crit::Date("between"), first, last));
        assert_eq!((got.0.as_str(), got.1.as_str()), want, "{first} in locale {at}");
    }
}

#[test]
fn a_rule_is_shown_as_it_is_read() {
    for (at, date, number) in [(US, "3/4/2026", "1.5"), (UK, "03/04/2026", "1.5"), (GERMANY, "03.04.2026", "1,5")] {
        let _l = region(at).enter();
        for (crit, typed) in [(Crit::Date("less"), date), (Crit::Number("greater"), number)] {
            let d = draft(crit, typed, "");
            let (_, back) = reopened(&d);
            assert_eq!(back.v1, typed, "in locale {at}");
            assert_eq!(bounds(&back), bounds(&d), "in locale {at}");
        }
    }
}

#[test]
fn a_typed_number_follows_the_locale() {
    let _l = region(GERMANY).enter();
    assert_eq!(bounds(&draft(Crit::Number("between"), "1,5", "1.234,5")), ("1.5".into(), "1234.5".into()));
    assert_eq!(bounds(&draft(Crit::Number("greater"), "=C1", "")).0, "=C1");
}

/// Made in the United Kingdom, opened elsewhere: the same day and number, written the reader's way.
#[test]
fn a_saved_rule_keeps_its_meaning() {
    let made = |crit, v1: &str, v2: &str| {
        let _l = region(UK).enter();
        reopened(&draft(crit, v1, v2)).0
    };
    let theme = gridcraft_engine::model::Theme::default();
    for (dv, shown) in [
        (
            made(Crit::Date("between"), "03/04/2026", "25/12/2026"),
            [("03/04/2026", "25/12/2026"), ("4/3/2026", "12/25/2026"), ("03.04.2026", "25.12.2026")],
        ),
        (made(Crit::Number("between"), "1.5", "2.25"), [("1.5", "2.25"), ("1.5", "2.25"), ("1,5", "2,25")]),
    ] {
        for (at, want) in [UK, US, GERMANY].into_iter().zip(shown) {
            let _l = region(at).enter();
            let d = draft_from(&dv, &[], &theme, None);
            assert_eq!((d.v1.as_str(), d.v2.as_str()), want, "in locale {at}");
            assert_eq!(bounds(&d), (dv.f1.clone(), dv.f2.clone().unwrap_or_default()), "in locale {at}");
        }
    }
}

#[test]
fn a_changed_locale_keeps_the_open_rule() {
    let (uk, us) = (region(UK), region(US));
    let mut d = {
        let _l = uk.enter();
        draft(Crit::Date("between"), "03/04/2026", "05/06/2026")
    };
    let _l = us.enter();
    d.follow_locale();
    assert_eq!((d.v1.as_str(), d.v2.as_str()), ("4/3/2026", "6/5/2026"));
}

/// Excel's kinds the panel has no words for ("whole number", "text length") are shown as a number
/// rule. Looking at one, with Done or a changed Locale, must not turn it into that, and leaving the
/// page asks nothing; after a change it asks.
#[test]
fn a_rule_only_looked_at_stays_as_it_is() {
    use egui_kittest::kittest::Queryable;
    for kind in ["whole", "textLength"] {
        let uk = region(UK).enter();
        let mut app = SheetApp::new(Session::new(), gridcraft_ui_egui::Services::default());
        app.fonts_ready = true;
        app.session.execute("file.new", json!({})).unwrap();
        let rule = json!({ "range": "B2:B9", "type": kind, "operator": "between", "formula1": "1.5", "formula2": "10", "errorMessage": "Mine" });
        app.session.execute("data.validation", rule).unwrap();
        let rules = |app: &SheetApp| app.session.active().unwrap().wb.active().unwrap().validations.clone();
        let was = rules(&app);
        // What the page's own question goes by: words on the tab's list, or a step not saved yet.
        app.session.sync_log = Some(Vec::new());
        let asks = |app: &SheetApp| {
            starbase_design::half_written::half_written().is_some() || app.session.sync_log.as_ref().is_some_and(|steps| !steps.is_empty())
        };
        app.grid.edit_validation = Some(gridcraft_engine::core::CellRef::new(2, 1));
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(500.0, 700.0))
            .allow_missing_glyphs()
            .with_accessibility_check(false)
            .build_ui_state(
                |ui, (app, panel): &mut (SheetApp, DvPanel)| {
                    let ctx = ui.ctx().clone();
                    panel.intercept(app, &ctx);
                    panel.ui(app, ui);
                },
                (app, DvPanel::default()),
            );
        h.run();
        assert!(h.state().1.writing(), "{kind}: open in the editor");
        assert_eq!(rules(&h.state().0), was, "{kind}: opened");
        assert!(!asks(&h.state().0), "{kind}: nothing to lose, only opened");
        drop(uk);
        let _l = region(GERMANY).enter();
        h.run();
        assert_eq!(rules(&h.state().0), was, "{kind}: the Locale changed");
        h.get_by_label("Done").click();
        h.run();
        assert!(!h.state().1.writing(), "{kind}: Done closed it");
        assert_eq!(rules(&h.state().0), was, "{kind}: Done");
        assert!(!asks(&h.state().0), "{kind}: nothing to lose after Done");
        // A change is still applied.
        let (app, panel) = h.state_mut();
        app.grid.edit_validation = Some(gridcraft_engine::core::CellRef::new(2, 1));
        panel.intercept(app, &egui::Context::default());
        panel.draft.as_mut().unwrap().v2 = "20".into();
        h.run();
        assert_eq!(rules(&h.state().0)[0].f2.as_deref(), Some("20"), "{kind}: changed");
        assert!(asks(&h.state().0), "{kind}: a change can be lost");
    }
}

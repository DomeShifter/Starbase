//! Card 309: every panel and dialog is readable in the dark look and the light one.
//!
//! The root cause James saw ("more colours not working in dark mode") was a pattern, not one
//! bug: text coloured with the FIXED light constants (`theme::TEXT`, `TEXT_DIM`, `BOX`,
//! `DIVIDER`, `PAGE`, `MENU_HOVER`) on a fill that follows the mode (`card()`, `panel_frame()`,
//! `dialog_frame()`), so the dark look got dark text on a dark card. Two guards:
//! 1. a source scan that fails on any new use of those constants outside the theme module and an
//!    allow-list of white-sheet spots (cell-style previews drawn on the cell's own light fill);
//! 2. kittests that render each panel in both looks and measure every drawn text against the
//!    fill painted under it.

use egui::{Color32, Rect, Shape, epaint::ClippedShape};

/// The fixed light-only colours. Their mode-aware twins are `text()`, `text_dim()`, `edge()`,
/// `divider()`, `page()` and `menu_hover()`.
const FIXED: [&str; 6] = ["TEXT", "TEXT_DIM", "BOX", "DIVIDER", "PAGE", "MENU_HOVER"];

/// Files that may still use a fixed constant, how many times, and why.
const ALLOWED: [(&str, usize, &str); 5] = [
    // The "Formatting style" preview, preset grid, colour-scale preview and rule chips show what a
    // CELL will look like: they are painted on the cell's own fill (white when the rule sets none),
    // and the sheet stays white in both looks, so the text keeps the sheet's dark ink.
    ("cfpanel.rs", 5, "cell-style previews on the cell's own (white-sheet) fill"),
    // A list chip's ink on a light chip colour; the dark-chip branch uses white.
    ("shell.rs", 1, "list chip ink, already chosen by the chip fill's lightness"),
    // Already branches on photo_dark(): MENU_HOVER is only used in the light look.
    ("home/photo_edit/mod.rs", 1, "branches on the look itself"),
    // Owned by other cards' branches right now (do not touch, avoids merge clashes):
    // card 306 fixes Smart Fill, card 308 removes the error tip's fixed text.
    ("smartfill.rs", 3, "card 306 (sheets-smartfill-contrast-306) owns this file"),
    ("errortip.rs", 1, "card 308 removes this text"),
];

fn uses(src: &str) -> usize {
    let mut n = 0;
    for name in FIXED {
        let pat = format!("theme::{name}");
        let mut from = 0;
        while let Some(i) = src[from..].find(&pat) {
            let end = from + i + pat.len();
            let next = src[end..].chars().next();
            if !next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                n += 1;
            }
            from = end;
        }
    }
    n
}

fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, String)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, root, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, std::fs::read_to_string(&p).unwrap()));
        }
    }
}

/// Root-cause guard: no fixed light colour outside the theme module and the allow-list.
/// Also scans Docs and Slides (they have no such constants today; the scan keeps it so).
#[test]
fn no_fixed_light_colour_on_a_mode_aware_fill() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut bad = Vec::new();
    let mut scanned = 0;
    for (app, root) in
        [("sheets", manifest.join("src")), ("docs", manifest.join("../../stardocs/app/src")), ("slides", manifest.join("../../slides/app/src"))]
    {
        let mut files = Vec::new();
        walk(&root, &root, &mut files);
        if app == "sheets" {
            assert!(files.len() > 50, "the scan must see the app's sources");
        }
        for (rel, src) in files {
            scanned += 1;
            if app == "sheets" && (rel == "theme.rs" || rel == "dark_colours_tests.rs") {
                continue;
            }
            let n = uses(&src);
            let allowed = ALLOWED.iter().find(|(f, ..)| app == "sheets" && *f == rel).map_or(0, |(_, k, _)| *k);
            if n > allowed {
                bad.push(format!(
                    "{app}/{rel}: {n} fixed light colour(s), {allowed} allowed: use theme::text()/text_dim()/edge()/divider()/page()/menu_hover()"
                ));
            }
        }
    }
    assert!(scanned > 50);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The scan's counter finds a use and ignores a mode-aware call (rule 7: self-test the meter).
#[test]
fn the_scan_counts_fixed_uses_only() {
    assert_eq!(uses("x.color(theme::TEXT); y(theme::TEXT_DIM); z(crate::theme::DIVIDER)"), 3);
    assert_eq!(uses("x.color(theme::text()); theme::TEXTURE; theme::text_dim()"), 0);
}

fn ratio(a: Color32, b: Color32) -> f32 {
    starbase_design::contrast(u32::from_be_bytes([0, a.r(), a.g(), a.b()]), u32::from_be_bytes([0, b.r(), b.g(), b.b()]))
}

/// Every drawn text with the opaque fill painted last under its centre: (text, size, fg, bg).
fn text_pairs(shapes: &[ClippedShape], base: Color32) -> Vec<(String, f32, Color32, Color32)> {
    fn flat<'a>(s: &'a Shape, out: &mut Vec<&'a Shape>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
            s => out.push(s),
        }
    }
    let mut all = Vec::new();
    for c in shapes {
        flat(&c.shape, &mut all);
    }
    let mut fills: Vec<(Rect, Color32)> = Vec::new();
    let mut out = Vec::new();
    for s in all {
        match s {
            Shape::Rect(r) if r.fill.a() == 255 => fills.push((r.rect, r.fill)),
            Shape::Text(t) => {
                let text = t.galley.text().trim().to_string();
                // "⚠" is egui's own missing-glyph marker (the test fonts lack emoji); not app text.
                if text.is_empty() || text.starts_with('\u{26a0}') {
                    continue;
                }
                let at = t.galley.rect.translate(t.pos.to_vec2()).center();
                let bg = fills.iter().rev().find(|(r, _)| r.contains(at)).map_or(base, |(_, c)| *c);
                let sec = t.galley.job.sections.first();
                let mut fg = t.override_text_color.or(sec.map(|s| s.format.color)).unwrap_or(t.fallback_color);
                if fg == Color32::PLACEHOLDER {
                    fg = t.fallback_color;
                }
                if fg.a() < 255 {
                    continue; // fading in or out; measured once settled
                }
                let size = sec.map_or(14.0, |s| s.format.font_id.size);
                out.push((text, size, fg, bg));
            }
            _ => {}
        }
    }
    out
}

/// Renders `show` in one look and returns every text pair.
fn render(dark: bool, mut show: impl FnMut(&mut egui::Ui)) -> Vec<(String, f32, Color32, Color32)> {
    render_on(dark, None, show)
}

/// Like `render`, with the colour behind any text that has no opaque rect under it (`base`; the
/// white sheet's cells are not an opaque rect shape, so without it such text is measured on the
/// dark panel: the 2026-12-07 blind spot that hid the unreadable add-rows line).
fn render_on(dark: bool, base: Option<Color32>, mut show: impl FnMut(&mut egui::Ui)) -> Vec<(String, f32, Color32, Color32)> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1280.0, 900.0))
        .allow_missing_glyphs()
        .with_accessibility_check(false)
        .build_ui(|ui| show(ui));
    crate::theme::set_photo_dark(!dark);
    crate::theme::sync_dark(&h.ctx, dark);
    h.run_steps(8);
    let base = base.unwrap_or(h.ctx.global_style().visuals.panel_fill);
    let pairs = text_pairs(&h.output().shapes, base);
    drop(h);
    crate::theme::set_photo_dark(false);
    pairs
}

/// Body text ≥ 4.5:1; large text (≥ 18 px) and one-glyph icons ≥ 3:1.
fn failures(pairs: &[(String, f32, Color32, Color32)]) -> Vec<String> {
    pairs
        .iter()
        .filter_map(|(t, size, fg, bg)| {
            let need = if *size >= 18.0 || t.chars().count() == 1 { 3.0 } else { 4.5 };
            let r = ratio(*fg, *bg);
            (r < need).then(|| format!("{t:?} {r:.2}:1 (needs {need}) fg {fg:?} on {bg:?}"))
        })
        .collect()
}

/// Rule 7: the meter must catch the bug this card fixes: fixed TEXT on a dark card is ~1.1:1.
#[test]
fn the_meter_catches_dark_text_on_a_dark_card() {
    let bad = render(true, |ui| {
        egui::Frame::NONE.fill(crate::theme::card()).inner_margin(8).show(ui, |ui| {
            ui.label(egui::RichText::new("Fixed ink").color(crate::theme::TEXT));
        });
    });
    let hit = bad.iter().find(|p| p.0 == "Fixed ink").expect("the label is measured");
    assert!(ratio(hit.2, hit.3) < 1.5, "fixed TEXT on dark card measured {:.2}", ratio(hit.2, hit.3));
    assert_eq!(failures(&bad).len(), 1);
    let good = render(true, |ui| {
        egui::Frame::NONE.fill(crate::theme::card()).inner_margin(8).show(ui, |ui| {
            ui.label(egui::RichText::new("Mode ink").color(crate::theme::text()));
        });
    });
    assert!(failures(&good).is_empty(), "{:?}", failures(&good));
}

fn app() -> gridcraft_ui_egui::SheetApp {
    use serde_json::json;
    let mut app = gridcraft_ui_egui::SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default());
    app.session.execute("file.new", json!({})).unwrap();
    for (cell, v) in [("A1", "Name"), ("A2", "Ada"), ("A3", "Bo"), ("B1", "Score"), ("B2", "3"), ("B3", "9")] {
        app.session.execute("cell.set", json!({"cell": cell, "input": v})).unwrap();
    }
    app.session.execute("selection.set", json!({"range": "A1:B3"})).unwrap();
    app.fonts_ready = true;
    app
}

/// Renders one surface in both looks; it must draw its words (0 measured = fail) and every one
/// must pass.
fn check(name: &str, must_show: &str, mut show: impl FnMut(&mut gridcraft_ui_egui::SheetApp, &mut egui::Ui, bool)) {
    for dark in [false, true] {
        let mut a = app();
        let mut first = true;
        let pairs = render(dark, |ui| {
            show(&mut a, ui, first);
            first = false;
        });
        assert!(
            pairs.iter().any(|p| p.0.contains(must_show)),
            "{name} dark={dark}: {must_show:?} not drawn; saw {:?}",
            pairs.iter().map(|p| &p.0).collect::<Vec<_>>()
        );
        let f = failures(&pairs);
        if !f.is_empty() {
            eprintln!("panicked FAINT {name} dark={dark}: {}", f.join(" || "));
        }
        assert!(f.is_empty(), "{name} dark={dark}: {} of {} texts too faint:\n{}", f.len(), pairs.len(), f.join("\n"));
    }
}

#[test]
fn conditional_format_panel_reads_in_both_looks() {
    let mut p = crate::cfpanel::CfPanel::default();
    check("conditional format", "Conditional format rules", |app, ui, first| {
        if first {
            p.open(app);
        }
        p.ui(app, ui);
    });
}

#[test]
fn data_validation_panel_reads_in_both_looks() {
    let mut p = crate::dvpanel::DvPanel::default();
    check("data validation", "Data validation", |app, ui, first| {
        if first {
            p.open(app, false);
        }
        p.ui(app, ui);
    });
}

#[test]
fn alternating_colours_panel_reads_in_both_looks() {
    let mut p = crate::altcolours::AltColoursPanel::default();
    check("alternating colours", "Alternating colours", |app, ui, first| {
        if first {
            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(crate::altcolours::REQUEST), true));
        }
        let ctx = ui.ctx().clone();
        p.intercept(app, &ctx);
        p.ui(app, ui);
    });
}

#[test]
fn shortcuts_dialog_reads_in_both_looks() {
    let mut help = crate::shortcuts::Help::default();
    check("keyboard shortcuts", "Copy", |app, ui, first| {
        if first {
            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(crate::shortcuts::SHORTCUTS_REQUEST), true));
        }
        let ctx = ui.ctx().clone();
        help.ui(app, &ctx);
    });
}

/// The white sheet area: the "Add [1000] more rows at the bottom" line sits on the sheet's own
/// white in both looks, so its button, number box and words must read on white.
#[test]
fn add_rows_line_below_the_last_row_reads_in_both_looks() {
    for dark in [false, true] {
        let mut a = app();
        let mut first = true;
        // Measured on white: the sheet's cells are not an opaque rect shape, so the generic meter
        // would measure this line on the dark panel (the blind spot that hid the real bug).
        let pairs = render_on(dark, Some(Color32::WHITE), |ui| {
            if first {
                a.session.execute("home.deleteRows", serde_json::json!({"rows": "21:2000"})).unwrap();
                first = false;
            }
            a.ui(ui);
        });
        let line: Vec<_> = pairs.iter().filter(|p| ["Add", "1000", "more rows at the bottom"].contains(&p.0.as_str())).cloned().collect();
        assert_eq!(
            line.len(),
            3,
            "dark={dark}: the add-rows line draws Add, 1000 and its words; saw {:?}",
            pairs.iter().map(|p| &p.0).collect::<Vec<_>>()
        );
        let f = failures(&line);
        assert!(f.is_empty(), "dark={dark}: add-rows line unreadable:\n{}", f.join("\n"));
        // The number box is a light box on the white sheet, not a dark one with white text.
        let n = line.iter().find(|p| p.0 == "1000").unwrap();
        assert!(ratio(n.3, Color32::WHITE) < 1.5, "dark={dark}: number box fill {:?} is not light", n.3);
    }
}

/// The filter menu is a popup on the mode-aware menu fill: its links, counts, headings, list
/// values and hover must read in both looks.
#[test]
fn filter_menu_reads_in_both_looks() {
    check("filter menu", "Displaying", |app, ui, first| {
        if first {
            app.ui.menu_look = Some(crate::shell::MENU_LOOK);
            app.session.execute("home.deleteRows", serde_json::json!({"rows": "21:2000"})).unwrap();
            app.session.execute("data.filter", serde_json::json!({"range": "A1:B3"})).unwrap();
            app.grid.filter_menu = Some((0, 0, egui::pos2(500.0, 120.0)));
        }
        app.ui(ui);
    });
}

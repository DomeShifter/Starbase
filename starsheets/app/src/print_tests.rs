//! Card 648: the print screen of a spreadsheet, on the page as web.rs draws it.

use super::print_key::{ctrl_p, fonts_are_there, fonts_come, let_go, printing, waiting_for_a_font};
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

use gridcraft_engine::cmd::print::PrintDefaults;
use starbase_design::ui::message_bar;

type Got = Rc<RefCell<Vec<Vec<u8>>>>;
type Saved = Rc<RefCell<Vec<(String, Vec<u8>)>>>;

const HIDDEN_NOTE: &str = "Hidden rows and columns are left out.";

/// The page with a small table, and what it gave to print.
fn table(columns: u32) -> (Sheets, Got) {
    let (mut h, got) = printing();
    let row = |r: u32| (0..columns).map(|c| if r == 0 { format!("Head{c}") } else { format!("v{r}x{c}") }).collect::<Vec<_>>();
    run(&mut h, "range.setValues", json!({"range": "A1", "values": (0..8).map(row).collect::<Vec<_>>()}));
    select(&mut h, "A1");
    (h, got)
}

fn run(h: &mut Sheets, id: &str, params: serde_json::Value) {
    h.state_mut().app.session.execute(id, params).unwrap_or_else(|e| panic!("{id}: {e}"));
}

fn open(h: &mut Sheets) {
    ctrl_p(h, false);
    h.run_steps(5);
    let_go(h);
    assert!(h.state().print.is_open());
}

fn state(h: &Sheets) -> serde_json::Value {
    h.state().print.state()
}

fn push(h: &mut Sheets, name: &str) {
    let at = spot(h, &format!("print:{name}")).unwrap_or_else(|| panic!("the screen has {name}")).center();
    click(h, at);
    h.run_steps(5);
}

fn pick(h: &mut Sheets, field: &str, choice: &str) {
    h.query_all_by_label_contains(&format!("{field}: ")).next().unwrap_or_else(|| panic!("no field {field}")).click();
    h.run_steps(3);
    h.query_all_by_label(choice).last().unwrap_or_else(|| panic!("{field} has no {choice}")).click();
    h.run_steps(4);
}

/// The tick box, not a label with the same words.
fn tick(h: &mut Sheets, name: &str) {
    h.query_all_by_label(name).last().unwrap_or_else(|| panic!("no {name}")).click();
    h.run_steps(4);
}

fn shows(h: &Sheets, field: &str, choice: &str) -> bool {
    h.query_by_label(&format!("{field}: {choice}")).is_some()
}

fn says(h: &Sheets, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

fn pages_in(pdf: &[u8]) -> usize {
    let text: Vec<u8> = pdf.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
    text.windows(11).filter(|w| w.starts_with(b"/Type/Page") && w[10] != b's').count()
}

/// The words of a PDF of the tests' window: it brings no fonts along, so they stand there as they are.
fn holds(pdf: &[u8], words: &str) -> bool {
    pdf.windows(words.len()).any(|w| w == words.as_bytes())
}

/// The letters painted on the page in view, in the order they are painted, without spaces.
fn on_the_page(h: &Sheets) -> String {
    fn letters(s: &egui::Shape, on: egui::Rect, out: &mut String) {
        match s {
            egui::Shape::Vec(all) => all.iter().for_each(|s| letters(s, on, out)),
            egui::Shape::Text(t) if on.contains(t.pos) => out.push_str(t.galley.text()),
            _ => {}
        }
    }
    let on = spot(h, "print:sheet").expect("a page is in view");
    let mut out = String::new();
    h.output().shapes.iter().for_each(|s| letters(&s.shape, on, &mut out));
    out
}

fn saving(h: &mut Sheets) -> Saved {
    let saved = Saved::default();
    let keep = saved.clone();
    h.state_mut().app.services.download = Some(Box::new(move |name: &str, pdf: &[u8]| keep.borrow_mut().push((name.into(), pdf.to_vec()))));
    saved
}

fn doc(h: &Sheets) -> &gridcraft_engine::DocState {
    h.state().app.session.active().unwrap()
}

fn file(h: &Sheets) -> Vec<u8> {
    gridcraft_engine::io::save_bytes(&doc(h).wb, "Plan.xlsx").unwrap()
}

#[test]
fn menu_toolbar_and_ctrl_p_open_the_same_screen() {
    let ways: [(&str, fn(&mut Sheets)); 3] = [
        ("Ctrl+P", |h| ctrl_p(h, false)),
        ("the menu", |h| {
            let ctx = h.ctx.clone();
            crate::shell::run_entry(&mut h.state_mut().app, &ctx, "file.print");
        }),
        ("the toolbar", |h| {
            let at = spot(h, "toolbar:print").unwrap().center();
            click(h, at);
        }),
    ];
    for (name, way) in ways {
        let (mut h, got) = table(3);
        way(&mut h);
        h.run_steps(5);
        assert!(h.state().print.is_open(), "{name}");
        assert_eq!((state(&h)["pages"].clone(), got.borrow().len()), (json!(1), 0), "{name}: nothing prints by itself");
        assert!(says(&h, "1 page will print") && shows(&h, "Size", "Fit the width"), "{name}");
    }
}

/// James, 27 Dec: a sheet whose file says nothing starts with "Fit the width".
#[test]
fn a_sheet_that_says_nothing_has_all_its_columns_on_the_paper() {
    let (mut h, got) = table(20);
    open(&mut h);
    assert!(shows(&h, "Size", "Fit the width"));
    let scale = state(&h)["scale"][0].as_f64().unwrap();
    assert!((10.0..60.0).contains(&scale), "20 columns are made smaller: {scale}");
    assert_eq!(state(&h)["pages"], 1);
    let page = on_the_page(&h);
    assert!(page.contains("Head0") && page.contains("Head19"), "the first and the last column: {page}");
    push(&mut h, "print");
    assert_eq!(pages_in(&got.borrow()[0]), 1);
    // By itself the same sheet took several pages.
    pick(&mut h, "Size", "Actual size");
    assert_eq!(state(&h)["scale"], json!([100.0, 100.0]));
    assert!(state(&h)["pages"].as_u64().unwrap() > 1, "control");
}

/// A table that is narrower than the paper is not made larger.
#[test]
fn five_columns_stand_on_one_page_at_their_own_size() {
    let (mut h, _) = table(5);
    open(&mut h);
    assert_eq!((state(&h)["pages"].clone(), state(&h)["scale"].clone()), (json!(1), json!([100.0, 100.0])));
    assert!(!says(&h, "Printed at"));
}

/// What the file has is what the screen starts with, every one of it, and nothing of ours.
#[test]
fn a_sheet_with_settings_starts_with_exactly_those() {
    let cases = [
        (json!({"scale": 80}), "Size", "As in the file (80%)"),
        // Chosen by somebody, though it is what most sheets have.
        (json!({"scale": 100}), "Size", "Actual size"),
        (json!({"fitToPage": true}), "Size", "Fit on one page"),
        (json!({"fitWidth": 2, "fitHeight": 0}), "Size", "As in the file (2 pages wide)"),
        (json!({"scale": 100, "paper": "A5"}), "Paper", "As in the file (A5)"),
        (json!({"scale": 100, "paper": "Legal"}), "Paper", "Legal"),
        (json!({"scale": 100, "orientation": "landscape"}), "Direction", "Landscape"),
        (json!({"scale": 100, "margins": {"left": 0.25, "right": 0.25}}), "Margins", "Narrow"),
        (json!({"scale": 100, "margins": {"left": 0.4}}), "Margins", "As in the file"),
        (json!({"scale": 100, "titleRows": "1:1"}), "Repeat at the top of every page", "First row"),
        (json!({"scale": 100, "titleRows": "2:3"}), "Repeat at the top of every page", "As in the file (rows 2-3)"),
    ];
    for (settings, field, choice) in cases {
        let (mut h, _) = table(20);
        run(&mut h, "pageLayout.pageSetup", settings.clone());
        // As it comes back from the server.
        let back = gridcraft_engine::io::open_bytes("Plan.xlsx", &file(&h)).unwrap().0;
        assert_eq!(back.active().unwrap().print, doc(&h).wb.active().unwrap().print, "{settings}: kept in the file");
        open(&mut h);
        assert!(shows(&h, field, choice), "{settings}: {field} says {choice}");
        assert_eq!(shows(&h, "Size", "Fit the width"), false, "{settings}");
        let before = file(&h);
        push(&mut h, "back");
        assert!(file(&h) == before, "{settings}: the file keeps them");
    }
}

/// Download as PDF doesn't go through the screen, and starts as the screen does.
#[test]
fn download_as_pdf_starts_as_the_screen_does() {
    let (mut h, _) = table(20);
    let saved = saving(&mut h);
    let ctx = h.ctx.clone();
    crate::shell::run_entry(&mut h.state_mut().app, &ctx, "file.exportPdf");
    h.run_steps(3);
    open(&mut h);
    push(&mut h, "save");
    let saved = saved.borrow();
    assert_eq!(saved.len(), 2);
    assert_eq!((pages_in(&saved[0].1), &saved[0]), (1, &saved[1]), "the same PDF with the same name");
}

#[test]
fn the_pdf_has_the_pages_the_screen_says() {
    let (mut h, got) = table(20);
    let saved = saving(&mut h);
    open(&mut h);
    for size in ["Actual size", "Fit on one page", "Fit the width"] {
        pick(&mut h, "Size", size);
        for direction in ["Landscape", "Portrait"] {
            pick(&mut h, "Direction", direction);
            let pages = state(&h)["pages"].as_u64().unwrap() as usize;
            push(&mut h, "print");
            push(&mut h, "save");
            assert_eq!(pages_in(got.borrow().last().unwrap()), pages, "{size}, {direction}");
            assert_eq!(pages_in(&saved.borrow().last().unwrap().1), pages, "{size}, {direction}");
        }
    }
    assert!(saved.borrow().iter().all(|(name, _)| *name == format!("{}.pdf", doc(&h).display_title())), "{:?}", saved.borrow()[0].0);
}

/// Preview and paper, on what goes wrong most easily: a chart, merged cells, a filter, a hidden column.
#[test]
fn what_is_seen_is_what_is_printed() {
    let (mut h, got) = printing();
    let rows = json!([["Fruit", "Secret", "Count"], ["Apples", "s1", "3"], ["Pears", "s2", "4"], ["Plums", "s3", "5"], ["Together", "", "12"]]);
    run(&mut h, "range.setValues", json!({"range": "A1", "values": rows}));
    run(&mut h, "range.setValues", json!({"range": "B3", "values": [["s2"]]}));
    run(&mut h, "home.mergeCells", json!({"range": "A5:B5", "force": true}));
    run(&mut h, "home.hideColumns", json!({"cols": "B:B"}));
    run(&mut h, "home.hideRows", json!({"rows": "4:4"}));
    run(&mut h, "insert.chart", json!({"range": "A1:C3", "title": "Harvest"}));
    open(&mut h);
    push(&mut h, "print");
    let page = on_the_page(&h);
    let got = got.borrow();
    for (words, there) in [("Fruit", true), ("Pears", true), ("Together", true), ("s1", false), ("Plums", false)] {
        assert_eq!((page.contains(words), holds(&got[0], words)), (there, there), "{words} on the page and in the PDF: {page}");
    }
}

/// Opening, choosing, printing and going back: no change, no save, no step to undo.
#[test]
fn printing_and_going_back_change_nothing() {
    let (mut h, _) = table(20);
    let mark = |h: &Sheets| {
        let d = doc(h);
        (d.revision, d.uid, d.undo.len(), d.redo.len(), d.is_dirty(), d.selection.clone(), std::sync::Arc::as_ptr(&d.wb))
    };
    let (before, bytes) = (mark(&h), file(&h));
    open(&mut h);
    push(&mut h, "back");
    assert!(!h.state().print.is_open());
    assert_eq!(mark(&h), before, "only looked at");
    open(&mut h);
    assert!(!says(&h, "has changed"));
    pick(&mut h, "Size", "Actual size");
    pick(&mut h, "Paper", "Legal");
    tick(&mut h, "Lines between cells");
    push(&mut h, "print");
    press(&mut h, Key::Escape);
    h.run_steps(3);
    assert!(!h.state().print.is_open());
    assert_eq!(mark(&h), before, "and with choices");
    assert!(file(&h) == bytes);
}

#[test]
fn choices_stay_until_another_spreadsheet_is_open() {
    let (mut h, _) = table(20);
    h.state_mut().file = Some("one".into());
    open(&mut h);
    pick(&mut h, "Direction", "Landscape");
    pick(&mut h, "Size", "Actual size");
    push(&mut h, "back");
    open(&mut h);
    assert!(shows(&h, "Direction", "Landscape") && shows(&h, "Size", "Actual size"), "the same spreadsheet");
    push(&mut h, "back");
    h.state_mut().file = Some("two".into());
    open(&mut h);
    assert!(shows(&h, "Direction", "Portrait") && shows(&h, "Size", "Fit the width"), "another one");
}

/// Pages 2-3 of one sheet are not those of the next.
#[test]
fn chosen_pages_are_forgotten_on_another_sheet() {
    let (mut h, _) = table(20);
    open(&mut h);
    pick(&mut h, "Size", "Actual size");
    pick(&mut h, "Pages", "Some");
    type_text(&mut h, "2");
    h.run_steps(3);
    assert_eq!(state(&h)["pages"], 1);
    push(&mut h, "back");
    run(&mut h, "home.insertSheet", json!({}));
    put(&mut h, "A1", "other");
    open(&mut h);
    assert!(shows(&h, "Pages", "All pages") && shows(&h, "Size", "Actual size"));
}

#[test]
fn only_the_pages_asked_for_print() {
    let (mut h, got) = table(20);
    open(&mut h);
    pick(&mut h, "Size", "Actual size");
    let all = state(&h)["pages"].as_u64().unwrap();
    pick(&mut h, "Pages", "Some");
    type_text(&mut h, "2");
    h.run_steps(3);
    assert!(!on_the_page(&h).contains("Head0"), "the second page is in view");
    type_text(&mut h, "99");
    h.run_steps(3);
    assert!(state(&h)["pages"].is_null(), "no page 299: {}", state(&h));
    push(&mut h, "print");
    assert_eq!(got.borrow().len(), 0, "and nothing prints");
    pick(&mut h, "Pages", "All pages");
    pick(&mut h, "Pages", "Some");
    h.run_steps(2);
    press(&mut h, Key::End);
    press(&mut h, Key::Backspace);
    press(&mut h, Key::Backspace);
    h.run_steps(3);
    assert_eq!(state(&h)["pages"], 1, "{}", state(&h));
    push(&mut h, "print");
    assert!(all > 1 && pages_in(&got.borrow()[0]) == 1 && !holds(&got.borrow()[0], "Head0"));
}

#[test]
fn a_change_underneath_waits_for_refresh() {
    let (mut h, got) = table(3);
    open(&mut h);
    put(&mut h, "A2", "theirs");
    h.run_steps(3);
    assert!(says(&h, "The spreadsheet has changed."));
    push(&mut h, "print");
    assert!(!holds(&got.borrow()[0], "theirs"), "what is seen is what prints");
    push(&mut h, "refresh");
    assert!(!says(&h, "The spreadsheet has changed.") && on_the_page(&h).contains("theirs"));
    push(&mut h, "print");
    assert!(holds(&got.borrow()[1], "theirs"));
}

/// Somebody else's command, as the server passes it on.
fn arrives(h: &mut Sheets, sheet: usize, id: &str, params: serde_json::Value) {
    let (sel, locale) = (doc(h).selection.clone(), starsheets_sync::InputLocale::current());
    let change = starsheets_sync::Change::Cmd { sheet, sel, id: id.into(), params, locale, fp: String::new() };
    starsheets_sync::apply(&mut h.state_mut().app.session, &change).unwrap();
    h.run_steps(3);
}

/// Two sheets with something on them; the first is in view.
fn two_sheets() -> (Sheets, Got) {
    let (mut h, got) = table(3);
    run(&mut h, "home.insertSheet", json!({}));
    run(&mut h, "range.setValues", json!({"range": "A1", "values": [["Elsewhere", "Elsewhere"], ["Elsewhere", "Elsewhere"]]}));
    h.state_mut().app.session.active_mut().unwrap().wb.set_active_sheet(0);
    select(&mut h, "A1:B2");
    (h, got)
}

/// Applying a change from another sheet makes that sheet the active one for a moment.
#[test]
fn a_change_on_another_sheet_leaves_mine_on_the_paper() {
    let ways: [(&str, &[(&str, &str)]); 3] =
        [("as opened", &[]), ("selected cells", &[("What to print", "Selected cells")]), ("a choice made afterwards", &[("Direction", "Landscape")])];
    for (name, choices) in ways {
        let (mut h, got) = two_sheets();
        let saved = saving(&mut h);
        open(&mut h);
        arrives(&mut h, 1, "cell.set", json!({"cell": "A5", "input": "theirs"}));
        assert!(says(&h, "The spreadsheet has changed."), "{name}");
        for (field, choice) in choices {
            pick(&mut h, field, choice);
        }
        push(&mut h, "print");
        push(&mut h, "save");
        push(&mut h, "refresh");
        push(&mut h, "print");
        let page = on_the_page(&h);
        assert!(page.contains("Head0") && !page.contains("Elsewhere"), "{name}: {page}");
        let (got, saved) = (got.borrow(), saved.borrow());
        for (what, pdf) in [("print", &got[0]), ("save", &saved[0].1), ("print after Refresh", &got[1])] {
            assert_eq!((holds(pdf, "Head0"), holds(pdf, "Elsewhere")), (true, false), "{name}, {what}: mine and not the other sheet");
        }
        assert_eq!(doc(&h).wb.active_sheet(), 0, "{name}");
    }
}

/// With all sheets a ticked box can stand for "some have it": it can be taken off and put on for every sheet.
#[test]
fn a_tick_that_some_sheets_have_can_be_put_on_for_all() {
    let (mut h, got) = two_sheets();
    run(&mut h, "pageLayout.pageSetup", json!({"gridlines": true}));
    open(&mut h);
    pick(&mut h, "What to print", "All sheets");
    push(&mut h, "print");
    tick(&mut h, "Lines between cells");
    push(&mut h, "print");
    tick(&mut h, "Lines between cells");
    push(&mut h, "print");
    push(&mut h, "back");
    // The file itself says so for both.
    h.state_mut().app.session.active_mut().unwrap().wb.set_active_sheet(1);
    run(&mut h, "pageLayout.pageSetup", json!({"gridlines": true}));
    h.state_mut().file = Some("another".into());
    open(&mut h);
    pick(&mut h, "What to print", "All sheets");
    push(&mut h, "print");
    let got = got.borrow();
    assert!(got[0] != got[1] && got[0] != got[3], "control: on one sheet, on none and on both differ");
    assert!(got[2] == got[3], "on for all");
}

#[test]
fn a_pdf_that_cannot_be_handed_over_is_said() {
    let (mut h, _) = table(3);
    h.state_mut().app.services.print = None;
    open(&mut h);
    push(&mut h, "print");
    assert_eq!(message_bar::current(&h.ctx).unwrap().text, starbase_design::browser_print::FAILED);
    push(&mut h, "save");
    assert_eq!(message_bar::current(&h.ctx).unwrap().text, "Couldn't make the PDF, try again");
}

#[test]
fn a_sheet_with_nothing_on_it_prints_no_blank_page() {
    let (mut h, got) = printing();
    run(&mut h, "home.insertSheet", json!({}));
    open(&mut h);
    assert!(says(&h, "There is nothing to print on this sheet"));
    push(&mut h, "print");
    press(&mut h, Key::Enter);
    h.run_steps(4);
    assert_eq!(got.borrow().len(), 0);
    pick(&mut h, "What to print", "All sheets");
    assert_eq!(state(&h)["pages"], 1, "the other sheet has something");
}

#[test]
fn selected_cells_print_alone() {
    let (mut h, got) = table(5);
    select(&mut h, "B2:C4");
    open(&mut h);
    pick(&mut h, "What to print", "Selected cells");
    assert!(says(&h, "Prints B2:C4."));
    push(&mut h, "print");
    let got = got.borrow();
    assert!(holds(&got[0], "v1x1") && holds(&got[0], "v3x2") && !holds(&got[0], "Head1") && !holds(&got[0], "v1x3"));
}

/// The file's own print area is said, and can be left aside for this print.
#[test]
fn a_print_area_is_said_and_can_be_left_aside() {
    let (mut h, got) = table(5);
    run(&mut h, "pageLayout.pageSetup", json!({"printArea": "A1:B3"}));
    open(&mut h);
    assert!(says(&h, "Only A1:B3 prints, as the file says."));
    push(&mut h, "print");
    tick(&mut h, "Print the whole sheet");
    assert!(!says(&h, "Only A1:B3 prints"));
    push(&mut h, "print");
    let got = got.borrow();
    assert_eq!([holds(&got[0], "Head4"), holds(&got[1], "Head4")], [false, true]);
    assert_eq!(doc(&h).wb.active().unwrap().print.print_area.map(|a| a.a1()), Some("A1:B3".into()), "the file keeps it");
}

#[test]
fn frozen_rows_can_come_back_on_every_page() {
    let (mut h, got) = printing();
    let rows: Vec<Vec<String>> = (0..200).map(|r| vec![if r == 0 { "Heading".into() } else { format!("row{r}") }]).collect();
    run(&mut h, "range.setValues", json!({"range": "A1", "values": rows}));
    run(&mut h, "view.freezeTopRow", json!({}));
    open(&mut h);
    assert!(shows(&h, "Repeat at the top of every page", "Nothing"));
    push(&mut h, "print");
    pick(&mut h, "Repeat at the top of every page", "Frozen row 1");
    push(&mut h, "print");
    push(&mut h, "next");
    assert!(on_the_page(&h).starts_with("Heading"), "{}", on_the_page(&h));
    let times = |pdf: &[u8]| pdf.windows(7).filter(|w| w == b"Heading").count();
    let got = got.borrow();
    assert_eq!((times(&got[0]), times(&got[1])), (1, pages_in(&got[1])));
}

/// Sixty columns: how small they get is said, and what helps.
#[test]
fn sixty_columns_say_that_the_letters_are_small() {
    let (mut h, _) = table(60);
    open(&mut h);
    let small = state(&h)["scale"][0].as_f64().unwrap().floor();
    assert_eq!(state(&h)["pages"], 1);
    assert!(
        says(&h, &format!("Printed at {small}%. The letters are very small. Landscape or Actual size makes them larger.")),
        "{}",
        state(&h)["words"]
    );
    pick(&mut h, "Direction", "Landscape");
    assert!(state(&h)["scale"][0].as_f64().unwrap() > small);
    assert!(says(&h, "The letters are very small. Actual size makes them larger, on more pages."));
    pick(&mut h, "Size", "Actual size");
    assert!(!says(&h, "very small"));
}

/// Nothing is made smaller than a tenth, so the widest sheets take more than one page across; that is said.
#[test]
fn a_sheet_too_wide_for_one_page_says_so() {
    let (mut h, _) = table(150);
    open(&mut h);
    assert_eq!(state(&h)["scale"], json!([10.0, 10.0]));
    let pages = state(&h)["pages"].as_u64().unwrap();
    assert!(pages > 1 && says(&h, &format!("The sheet is too wide for one page: it takes {pages} beside each other.")), "{}", state(&h)["words"]);
}

#[test]
fn a_font_that_is_coming_is_waited_for_and_one_that_never_comes_is_named() {
    let (mut h, got) = waiting_for_a_font();
    open(&mut h);
    assert!(says(&h, "Preparing to print…"));
    push(&mut h, "print");
    assert_eq!(got.borrow().len(), 0, "not in another font");
    fonts_come(&mut h);
    h.run_steps(20);
    assert_eq!(state(&h)["pages"], 1);
    push(&mut h, "print");
    assert_eq!(got.borrow().len(), 1);

    let (mut h, got) = waiting_for_a_font();
    // The tests' window prints in the usual fonts: with its own it knows which ones it wanted.
    h.state_mut().app.services.own_print_fonts = true;
    open(&mut h);
    h.run_steps(660);
    assert_eq!(state(&h)["pages"], 1, "ten seconds, and not for ever");
    push(&mut h, "print");
    assert_eq!(got.borrow().len(), 1);
    assert!(message_bar::current(&h.ctx).is_some_and(|m| m.text.contains("Georgia")), "{:?}", message_bar::current(&h.ctx).map(|m| m.text));
}

/// It isn't on these pages.
#[test]
fn a_font_that_somebody_adds_meanwhile_is_not_waited_for() {
    let (mut h, _) = waiting_for_a_font();
    open(&mut h);
    assert_eq!(state(&h)["waiting"], true);
    let mine = h.state().app.used_fonts();
    arrives(&mut h, 0, "home.fontName", json!({"range": "C9", "name": "Lobster"}));
    let fonts = h.state().waits.1.clone();
    fonts.ask("Lobster");
    fonts_are_there(&fonts, &mine);
    h.run_steps(30);
    assert_eq!(state(&h)["waiting"], false);
}

/// The browser takes dropped files itself (web.rs) and asks here first.
#[test]
fn a_file_dropped_on_the_screen_is_refused() {
    let (mut h, _) = table(3);
    let refused = |h: &Sheets| h.state().print.refuses_drop(&h.ctx);
    assert!(!refused(&h), "control: on the cells it is opened");
    open(&mut h);
    assert!(refused(&h));
    assert_eq!(message_bar::current(&h.ctx).unwrap().text, crate::print::NOT_ADDED);
    push(&mut h, "back");
    assert!(!refused(&h));
}

/// Everything typed after Ctrl+P is the screen's, and nothing under it.
#[test]
fn keys_in_the_screen_never_reach_the_cells() {
    let (mut h, _) = table(3);
    let before = file(&h);
    ctrl_p(&mut h, false);
    h.step();
    push_key_and_letters(&mut h);
    h.run_steps(5);
    push_key_and_letters(&mut h);
    h.run_steps(3);
    assert!(h.state().print.is_open() && file(&h) == before);
    press(&mut h, Key::Escape);
    h.run_steps(3);
    assert!(!h.state().print.is_open() && file(&h) == before);
    super::press(&mut h, Key::Delete);
    h.run_steps(2);
    assert!(file(&h) != before, "control: on the cells Delete works");
}

/// A click on a cell while the screen is on its way: it is not for the sheet any more.
/// (Ctrl+P itself waits one frame, for the letters typed with it: until then the sheet is still in use.)
#[test]
fn a_click_while_the_screen_comes_selects_nothing() {
    let cell = egui::pos2(500.0, 500.0);
    for after in [2, 3] {
        let (mut h, _) = table(3);
        let before = doc(&h).selection.clone();
        ctrl_p(&mut h, false);
        h.run_steps(after);
        click(&mut h, cell);
        h.run_steps(5);
        assert!(h.state().print.is_open(), "{after} frames later");
        assert_eq!(doc(&h).selection, before, "{after} frames later");
        h.state_mut().print.close();
        h.run_steps(2);
        click(&mut h, cell);
        assert_ne!(doc(&h).selection, before, "control: without the screen it selects");
    }
}

/// files.rs reads Ctrl+O on every page.
#[test]
fn ctrl_o_opens_no_other_file_under_the_screen() {
    let (mut h, _) = table(3);
    let key = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
    let left = |h: &Sheets| {
        let mut events = vec![key(Key::O), key(Key::P)];
        h.state().print.keep_from_the_sheet(&mut events);
        events.len()
    };
    assert_eq!(left(&h), 2, "control: on the cells it opens a file");
    open(&mut h);
    assert_eq!(left(&h), 1);
}

fn push_key_and_letters(h: &mut Sheets) {
    super::push(h, Key::Delete, Modifiers::NONE);
    h.input_mut().events.push(Event::Text("x".into()));
}

/// The preview is made for a page and kept, not for every frame.
#[test]
fn the_preview_is_drawn_when_it_changes_and_not_every_frame() {
    let (mut h, _) = table(20);
    open(&mut h);
    h.run_steps(20);
    assert_eq!(state(&h)["drawn"], 1);
    pick(&mut h, "Size", "Actual size");
    push(&mut h, "next");
    assert_eq!(state(&h)["drawn"], 3);
    assert!(says(&h, HIDDEN_NOTE));
}

/// The words for what is not there, and for what is left out.
#[test]
fn what_is_left_out_is_said() {
    let (mut h, _) = printing();
    run(&mut h, "home.insertSheet", json!({"name": "Two"}));
    put(&mut h, "A1", "two");
    run(&mut h, "pageLayout.pageSetup", json!({"printArea": "A1:A1"}));
    run(&mut h, "selection.set", json!({"range": "A1:A1,C3:D4"}));
    open(&mut h);
    pick(&mut h, "What to print", "Selected cells");
    assert!(says(&h, "Only the last block you selected prints: C3:D4."));
    pick(&mut h, "What to print", "All sheets");
    assert!(says(&h, "Some sheets print only the cells their file names."));
    push(&mut h, "back");
    run(&mut h, "file.new", json!({}));
    open(&mut h);
    pick(&mut h, "What to print", "All sheets");
    assert!(says(&h, "There is nothing to print in this spreadsheet"));
}

/// How long the parts take, for the record: `cargo test twenty_thousand_rows -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn twenty_thousand_rows_measured() {
    use gridcraft_engine::cmd::print::PrintJob;
    let (mut h, _) = printing();
    let rows: Vec<Vec<String>> = (0..20_000).map(|r| (0..10).map(|c| format!("r{r}c{c}")).collect()).collect();
    run(&mut h, "range.setValues", json!({"range": "A1", "values": rows}));
    h.state_mut().app.session.print_defaults = PrintDefaults { paper: Some("A4".into()), fit_width: true };
    let app = &h.state().app;
    let t = std::time::Instant::now();
    let o = app.session.print_options(&json!({}), "file.print").unwrap();
    let mut job = PrintJob::new(&doc(&h).wb, &o, "t", "");
    let infos = (0..job.page_count()).filter_map(|i| job.page_info(&doc(&h).wb, i)).count();
    println!("{infos} pages laid out in {:?}", t.elapsed());
    let t = std::time::Instant::now();
    let page = job.page(&doc(&h).wb, 0).unwrap();
    println!("a page drawn in {:?}", t.elapsed());
    drop(page);
    let t = std::time::Instant::now();
    let (bytes, _) = job.pdf(&doc(&h).wb);
    println!("PDF of {} bytes in {:?}", bytes.len(), t.elapsed());
    open(&mut h);
    let t = std::time::Instant::now();
    h.run_steps(60);
    println!("60 frames with the screen open in {:?}", t.elapsed());
}

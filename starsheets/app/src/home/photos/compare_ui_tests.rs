//! Card 319 S11b: the Look-alikes Compare details pop-up, on the screen (kittest, by label). The
//! scene is S11a's (compare_model_tests.rs `scene`): James's 11 Dec group in the server's v3
//! shape. A best.jpg (version best, Keep, 1 file), B same.jpg (Bin, 2 files, lost at people),
//! C c.jpg (best of the other version, Keep), D small.jpg (Bin, 3 files, lost at picture size).
use super::super::PhotoMode;
use super::super::compare_model::{
    Mark, Model,
    tests::{NEW_ORDER, scene, scene_412, scene_bens_file, scene_copies, scene_nothing_moves, scene_own_date, scene_s1, scene_s2, scene_split},
};
use super::super::lookalikes::LGroup;
use super::{cell_words, head_words};
use crate::store::{Backend, Done, Method, Store};
use egui::vec2;
use egui_kittest::kittest::Queryable;
use std::cell::RefCell;
use std::rc::Rc;

/// A store that answers nothing and writes down every request (url) sent through it.
#[derive(Default)]
struct Rec(RefCell<Vec<String>>);

impl Store for Rec {
    fn call(&self, _: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, _: Done) {
        self.0.borrow_mut().push(url.to_string());
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
}

fn open(width: f32) -> (egui_kittest::Harness<'static, PhotoMode>, Rc<Rec>) {
    open_group(width, scene())
}

fn open_group(width: f32, group: LGroup) -> (egui_kittest::Harness<'static, PhotoMode>, Rc<Rec>) {
    let rec = Rc::new(Rec::default());
    let store = Backend(rec.clone());
    let mut p = PhotoMode::default();
    p.dups.tab = 1;
    p.dups.asked = Some(super::super::dups::ALL.into());
    p.dups.look.asked = Some(super::super::dups::ALL.into());
    // The group as S11a's scene parses it (`Looks::take` of the server-shaped reply), and the
    // flags that same reply sets.
    p.dups.look.groups = Rc::new(vec![group]);
    p.dups.look.loaded = true;
    p.dups.look.enabled = true;
    p.dups.look.compare = Some((0, Default::default()));
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(width, 2400.0))
        .with_accessibility_check(false)
        .build_ui_state(move |ui, p: &mut PhotoMode| p.dups_ui(ui, &store, ""), p);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    crate::theme::install(&h.ctx);
    h.run_steps(4);
    (h, rec)
}

#[test]
fn kittest_compare_opens_with_the_card_headers_numbers() {
    let (h, _) = open(1280.0);
    // The card's own link has the same words, so: the title and the link.
    assert!(h.query_all_by_label("Compare details").count() >= 1, "the dialog's title");
    assert!(h.query_by_label("1 \u{b7} Why this one is kept").is_some(), "the pop-up is open");
    let g = scene();
    let (keep, bin) = (g.v3_files() - g.v3_bin().len() as u64, g.v3_bin().len() as u64);
    assert_eq!((keep, bin), (2, 5), "the scene's own header numbers");
    assert!(h.query_all_by_label("Keep 2 files").count() >= 2, "Keep box = the card header (the header has the same words)");
    assert!(h.query_all_by_label("Bin 5 files").count() >= 1, "Bin box = the card header");
    assert!(h.query_by_label_contains("they go to the Bin; you can restore them").is_some());
    assert!(h.query_by_label_contains("Look-alike copies \u{b7} 2 versions \u{b7} 7 files").is_some(), "subtitle");
    // Each number sits in its own box: Keep's in the Keep box, Bin's in the Bin box.
    let (kb, bb) = (drawn(&h.ctx, "look:cmp:keepbox").unwrap(), drawn(&h.ctx, "look:cmp:binbox").unwrap());
    assert!(kb.right() <= bb.left(), "Keep box left of the Bin box: {kb:?} {bb:?}");
    assert!(h.query_all_by_label("Keep 2 files").any(|n| kb.contains_rect(n.rect())), "Keep 2 files in the Keep box");
    assert!(h.query_all_by_label("Bin 5 files").any(|n| bb.contains_rect(n.rect())), "Bin 5 files in the Bin box");
}

#[test]
fn kittest_only_differing_checks_until_show_all() {
    let (mut h, _) = open(1280.0);
    assert!(h.query_by_label("2) Picture size").is_some(), "a differing row");
    assert!(h.query_by_label("5) People tags or rating").is_some(), "the deciding row");
    assert!(h.query_by_label("10) Earliest date taken").is_none(), "a row the same everywhere is folded");
    assert!(h.query_by_label_contains("The same in every version:").is_some(), "the fold line names it");
    h.get_by_label("Show all 10 checks").click();
    h.run_steps(3);
    assert!(h.query_by_label("10) Earliest date taken").is_some(), "Show all 10 checks shows the rest");
    assert!(h.query_by_label("1) Yours").is_some());
}

#[test]
fn kittest_a_bin_column_says_where_it_lost_and_unrecorded_values_say_so() {
    let (h, _) = open(1280.0);
    assert!(h.query_by_label("lost at check 5").is_some(), "B's heading");
    assert!(h.query_by_label("lost at check 2").is_some(), "D's heading");
    assert_eq!(h.query_all_by_label("lost here").count(), 2, "one outlined cell per Bin column");
    assert!(h.query_all_by_label("Not recorded in this file").count() >= 1);
    // Picture size in version 2 (C beats D) and people in version 1 (A has Ann, B none).
    assert_eq!(h.query_all_by_label("wins").count(), 2, "a tick only where the copies of a version differ");
    assert!(h.query_all_by_label("Best copy").count() >= 1 && h.query_all_by_label("Best of version 3").count() >= 1, "both version bests");
}

#[test]
fn kittest_section_two_lists_every_file_with_keep_or_bin() {
    let (h, _) = open(1280.0);
    let m = Model::build(&scene(), false).unwrap();
    let files = m.files.clone().expect("the scene sends every file");
    assert_eq!(files.len(), 7);
    for f in &files {
        assert!(h.query_all_by_label(&f.folder).count() >= 1, "folder {} listed", f.folder);
    }
    let keeps = files.iter().filter(|f| f.keep).count();
    // Card 368 S1: every file row says what Keep does with it; every copy heading how many.
    assert_eq!(h.query_all_by_label("stays").count(), keeps, "one per file that stays");
    assert_eq!(h.query_all_by_label("to the Bin").count(), files.len() - keeps, "one per file that goes");
    for (ci, words) in ["Keep \u{b7} 1 file", "Bin \u{b7} 2 files", "Keep \u{b7} 1 file", "Bin \u{b7} 3 files"].iter().enumerate() {
        assert!(copy_heading_says(&h, ci, words), "copy {ci}: {words}");
    }
}

#[test]
fn kittest_nothing_in_the_popup_saves_bins_or_sends() {
    let (mut h, rec) = open(1280.0);
    // Positive control: this recorder does see what the page sends (the opening frames ask).
    let before = rec.0.borrow().len();
    assert!(before > 0, "the recorder sees requests: {:?}", rec.0.borrow());
    for word in ["Save", "OK", "Apply", "Cancel"] {
        assert!(h.query_by_label(word).is_none(), "no {word} button");
    }
    let ticks: Vec<bool> = h.state().dups.look.groups[0].pics.iter().map(|p| p.ticked).collect();
    h.get_by_label("Show all 10 checks").click();
    h.run_steps(3);
    h.get_by_label("Close").click();
    h.run_steps(3);
    assert!(h.state().dups.look.compare.is_none(), "Close closes it");
    assert!(h.query_by_label("Show all 10 checks").is_none());
    let after: Vec<String> = rec.0.borrow()[before..].to_vec();
    assert!(after.iter().all(|u| !u.contains("keep") && !u.contains("bin") && !u.contains("choose")), "no write sent: {after:?}");
    let now: Vec<bool> = h.state().dups.look.groups[0].pics.iter().map(|p| p.ticked).collect();
    assert_eq!(ticks, now, "no tick changed");
    assert!(h.state().dups.look.groups[0].choose.is_empty(), "no choice stored");
}

#[test]
fn kittest_section_three_shows_what_keep_writes() {
    let (h, _) = open(1280.0);
    let m = Model::build(&scene(), false).unwrap();
    let date = m.details.iter().find(|d| d.field.id() == "date").unwrap();
    // The model (S11a: the server's `arriving`, the rule Keep runs) says the date comes from B.
    assert!(matches!(&date.kept[0].source, super::super::compare_model::Source::From(_, n) if n == "same.jpg"));
    assert!(h.query_by_label("3 \u{b7} Details for the copy you keep").is_some());
    assert!(h.query_by_label_contains("from same.jpg").is_some(), "the arriving date names its copy");
    assert!(h.query_by_label("Wed 1 May 2024, 10:00").is_some(), "B's date, as Keep writes it");
    assert!(h.query_by_label("the kept copy had no date taken").is_some());
}

#[test]
fn kittest_at_960_the_dialog_fits_and_the_table_stays_inside() {
    let (h, _) = open(960.0);
    let head = h.get_by_label("1 \u{b7} Why this one is kept").rect();
    assert!(head.left() >= 32.0, "the dialog keeps the page's edge: {head:?}");
    let table = h.get_by_label("2) Picture size").rect();
    assert!(table.left() >= 32.0, "the table starts inside the dialog: {table:?}");
    let close = h.get_by_label("Close").rect();
    assert!(close.right() <= 960.0, "footer inside the window: {close:?}");
}

#[test]
fn kittest_the_dialog_settles_at_once_on_a_tall_window() {
    // The cause of the old Close/Show-all misses: the dialog grew one footer-height per frame,
    // so a button moved between the frame the pointer aimed at and the frame it pressed.
    let (mut h, _) = open(1280.0);
    let a = (h.get_by_label("Close").rect(), h.get_by_label("Show all 10 checks").rect());
    h.step();
    let b = (h.get_by_label("Close").rect(), h.get_by_label("Show all 10 checks").rect());
    assert_eq!(a, b, "Close and the switch stay put from one frame to the next");
}

/// Where a named part was drawn in the latest frame (`house::targets` + `target_sizes`).
pub(super) fn drawn(ctx: &egui::Context, name: &str) -> Option<egui::Rect> {
    let c = crate::house::targets(ctx).get(name).cloned()?;
    let s = crate::house::target_sizes(ctx).get(name).cloned()?;
    let (cx, cy, w, h) = (c[0].as_f64()? as f32, c[1].as_f64()? as f32, s[0].as_f64()? as f32, s[1].as_f64()? as f32);
    Some(egui::Rect::from_center_size(egui::pos2(cx, cy), vec2(w, h)))
}

#[test]
fn kittest_each_copy_heading_has_its_picture() {
    let (h, _) = open(1280.0);
    let m = Model::build(&scene(), false).unwrap();
    assert!(m.columns.len() >= 4, "the scene has four copies");
    for c in &m.columns {
        let th = drawn(&h.ctx, &format!("look:cmp:thumb:{}", c.index)).expect("a picture in the heading");
        let head = drawn(&h.ctx, &format!("look:cmp:col:{}", c.index)).expect("the heading");
        assert!(head.contains_rect(th), "copy {} picture inside its heading: {th:?} in {head:?}", c.index);
        assert_eq!((th.width(), th.height()), (54.0, 36.0), "design v3 size");
    }
    // The pinned best copy's heading words start right of its picture.
    let low = m.columns.iter().map(|c| c.version).min().unwrap();
    let pinned = m.columns.iter().find(|c| c.best && c.version == low).unwrap().index;
    let head = drawn(&h.ctx, &format!("look:cmp:col:{pinned}")).unwrap();
    let th = drawn(&h.ctx, &format!("look:cmp:thumb:{pinned}")).unwrap();
    let words: Vec<egui::Rect> = h.query_all_by_label("Best copy").map(|n| n.rect()).filter(|r| head.contains_rect(*r)).collect();
    assert_eq!(words.len(), 1, "one Best copy heading in the pinned column");
    assert!(words[0].left() >= th.right(), "the words sit right of the picture: {:?} vs {th:?}", words[0]);
}

// Section 3, one test per Source (the text is exactly what the card shows).

#[test]
fn kittest_section_three_own_value_stays_and_names_the_other_copy() {
    let (h, _) = open_group(1280.0, scene_own_date());
    assert!(h.query_by_label("Sun 1 Jan 2023, 09:00").is_some(), "the kept copy's own date is the value");
    assert!(h.query_by_label_contains("from same.jpg").is_none(), "nothing arrives");
    assert!(h.query_by_label("the kept copy's own date taken stays. same.jpg says Wed 1 May 2024, 10:00; it is not moved.").is_some());
}

#[test]
fn kittest_section_three_nothing_moves_says_it_is_not_moved() {
    let (h, _) = open_group(1280.0, scene_nothing_moves());
    assert!(h.query_by_label("Not recorded in the kept copy").is_some(), "the value line");
    assert!(h.query_by_label("same.jpg says Wed 1 May 2024, 10:00; it is not moved.").is_some(), "the dim line");
    assert!(h.query_by_label_contains("from same.jpg").is_none(), "nothing arrives");
}

#[test]
fn kittest_section_three_unsure_says_it_is_worked_out_on_keep() {
    let mut g = scene();
    g.pics[1].ticked = false; // the person kept B
    let (h, _) = open_group(1280.0, g);
    assert!(h.query_by_label("Worked out when you press Keep").is_some(), "the value line");
    assert!(h.query_by_label("you changed a tick, so what moves is decided then").is_some(), "the dim line");
}

// A 6-copy group: four columns fit, the best copy stays pinned, the rest scroll.

fn col_rect(h: &egui_kittest::Harness<'static, PhotoMode>, i: usize) -> egui::Rect {
    drawn(&h.ctx, &format!("look:cmp:col:{i}")).unwrap_or_else(|| panic!("copy {i} drawn"))
}

#[test]
fn kittest_six_copies_show_four_columns_and_two_more() {
    let (h, _) = open_group(1280.0, scene_copies(6));
    let table = drawn(&h.ctx, "look:cmp:table").expect("the table");
    let inside: Vec<usize> = (0..6).filter(|&i| table.contains_rect(col_rect(&h, i)) && col_rect(&h, i).left() < table.right() - 1.0).collect();
    let visible: Vec<usize> = inside.into_iter().filter(|&i| col_rect(&h, i).right() <= table.right() + 0.5).collect();
    assert_eq!(visible, vec![0, 1, 2, 3], "exactly four columns fit at 1280");
    assert!(h.query_by_label("2 more \u{203a}").is_some(), "the chip counts the two hidden copies");
    assert!(h.query_by_label("Showing 3 of 5 copies beside the pinned best copy").is_some());
}

#[test]
fn kittest_the_best_copy_stays_pinned_while_the_others_scroll() {
    let (mut h, _) = open_group(1280.0, scene_copies(6));
    let table = drawn(&h.ctx, "look:cmp:table").expect("the table");
    let (best, second) = (col_rect(&h, 0), col_rect(&h, 1));
    assert!(
        best.left() < second.left() && (best.left() - table.left() - 188.0 - super::GAP).abs() < 1.0,
        "the best copy is the first column: {best:?}"
    );
    let chip = drawn(&h.ctx, "look:cmp:more").expect("the more chip");
    h.get_by_label("2 more \u{203a}").click();
    let _ = chip;
    h.run_steps(5);
    assert_eq!(col_rect(&h, 0), best, "the best copy did not move");
    assert!(col_rect(&h, 1).left() < second.left() - 1.0, "the others did scroll: {:?} vs {second:?}", col_rect(&h, 1));
    assert!(col_rect(&h, 5).right() <= table.right() + 0.5, "the last copy is now in view");
}

// A 412-file group: the per-folder table shows exact counts.

#[test]
fn kittest_a_412_file_group_shows_exact_counts_per_folder() {
    let g = scene_412();
    let m = Model::build(&g, false).unwrap();
    assert!(m.files.is_none() && m.folders_agree);
    let (h, _) = open_group(1280.0, g);
    assert!(h.query_by_label_contains("416 files in 6 folders, most files first").is_some(), "the line over the table");
    let th = starbase_design::ui::thousands;
    let mut checked = 0;
    for f in m.folders.iter().take(5) {
        let name = drawn(&h.ctx, &format!("look:cmp:folder:{}", f.folder)).expect("the folder row");
        let mut last = name.right();
        for v in [f.files, f.keep, f.bin] {
            let n = h
                .query_all_by_label(&th(v))
                .map(|n| n.rect())
                .find(|r| (r.center().y - name.center().y).abs() < 6.0 && r.left() >= last)
                .unwrap_or_else(|| panic!("{} in the row of {}", th(v), f.folder));
            last = n.right() - 1.0;
        }
        checked += 1;
    }
    assert_eq!(checked, 5);
    let d = m.folders.iter().find(|f| f.folder == "ann/Pics/D").unwrap();
    assert_eq!((d.files, d.bin), (300, 300), "the big folder's exact numbers");
    assert_eq!((h.query_all_by_label("300").count(), h.query_all_by_label("112").count()), (2, 2), "files and Bin of each big folder");
    assert!(h.query_by_label("All 6 folders").is_some());
    assert_eq!(h.query_all_by_label("416").count(), 1, "the All row's total");
    assert_eq!(h.query_all_by_label("414").count(), 1, "the All row's Bin");
}

// ---------------------------------------------------------------- card 368 S1

/// Section 2: the heading just above copy `ci`'s first file row has these words (the tiles
/// behind the pop-up may use the same ones).
fn copy_heading_says(h: &egui_kittest::Harness<'static, PhotoMode>, ci: usize, words: &str) -> bool {
    let first = drawn(&h.ctx, &format!("look:cmp:file:{ci}:0")).expect("the copy's first file row");
    h.query_all_by_label(words).any(|n| {
        let y = n.rect().center().y;
        y < first.top() && first.top() - y < 40.0
    })
}

pub(super) fn open_all(group: LGroup) -> egui_kittest::Harness<'static, PhotoMode> {
    let (mut h, _) = open_group(1280.0, group);
    h.get_by_label("Show all 10 checks").click();
    h.run_steps(3);
    h
}

#[test]
fn kittest_rows_are_numbered_with_a_bracket() {
    let h = open_all(scene());
    assert!(h.query_by_label("1) Yours").is_some(), "the number, then a bracket");
    assert!(h.query_by_label("1 Yours").is_none(), "never the bare number");
    assert!(h.query_by_label("10) Earliest date taken").is_some());
}

#[test]
fn rows_are_numbered_by_position_and_named_by_id() {
    // The checks arrive in James's new order (file size, id 9, is 5th): the rows are numbered
    // by their place, named by their id, and "lost at check N" uses the same number.
    let g = scene_s1(&NEW_ORDER);
    let h = open_all(g.clone());
    for row in ["4) Camera original", "5) File size", "6) People tags or rating", "10) Earliest date taken"] {
        assert!(h.query_by_label(row).is_some(), "{row}");
    }
    assert!(h.query_by_label("9) File size").is_none());
    let m = Model::build(&g, true).unwrap();
    assert_eq!(m.columns[3].lost_at, Some(9), "D lost at file size (id 9)");
    assert!(head_words(&g, &m.columns[3], 1).1.ends_with("lost at check 5"), "{:?}", head_words(&g, &m.columns[3], 1));
    assert!(h.query_by_label("lost at check 5").is_some() && h.query_by_label("lost at check 9").is_none());
    // The same answer in the old order keeps the old numbers.
    let old: Vec<u8> = (1..=10).collect();
    let h = open_all(scene_s1(&old));
    assert!(h.query_by_label("9) File size").is_some() && h.query_by_label("lost at check 9").is_some());
}

#[test]
fn kittest_no_wins_on_a_missing_value() {
    let g = scene_s1(&NEW_ORDER);
    let h = open_all(g.clone());
    // By hand: camera original (A), file size (C), earliest date taken (A only: card 368
    // S13f-1, one winner across versions; C taken 2014 has no tick).
    assert_eq!(h.query_all_by_label("wins").count(), 3);
    let m = Model::build(&g, true).unwrap();
    // No tick beside "Not the camera original" or "Not recorded in this file".
    let wins: Vec<egui::Rect> = h.query_all_by_label("wins").map(|n| n.rect()).collect();
    let mut seen = 0;
    for row in &m.rows {
        for ci in 0..m.columns.len() {
            let cell = drawn(&h.ctx, &format!("look:cmp:cell:{}:{ci}", row.check)).expect("every cell is drawn");
            let (words, _) = cell_words(row.check, &row.cells[ci], 1);
            if words == "Not the camera original" || words == "Not recorded in this file" {
                seen += 1;
                // The tick sits at the top right of its cell, on the line of the cell's words.
                let col = col_rect(&h, ci);
                let here = |w: &egui::Rect| col.x_range().contains(w.center().x) && (w.top() - cell.top()).abs() < 12.0;
                assert!(!wins.iter().any(here), "{words}: row {} column {ci}", row.check);
            }
        }
    }
    assert!(seen >= 3, "the scene has such cells: {seen}");
    assert_eq!(h.query_all_by_label("lost here").count(), 2, "B at camera original, D at file size");
}

#[test]
fn kittest_the_word_best_is_never_in_a_cell() {
    let h = open_all(scene_s1(&NEW_ORDER));
    assert_eq!(h.query_all_by_label("best").count(), 0, "\"best\" only ever means the best copy");
    assert!(h.query_all_by_label("wins").count() > 0, "the tick's word is \"wins\"");
    assert!(
        h.query_by_label_contains("\u{201c}wins\u{201d} mark the copy that wins that check inside its version; a quiet \u{201c}same\u{201d} shows where a version\u{2019}s copies are equal on a check another version wins").is_some()
    );
}

#[test]
fn kittest_oldest_file_never_says_moves() {
    // James's point 2: the Bin copy B is the older file (Better on "Earliest date taken").
    let mut g = scene_s1(&NEW_ORDER);
    {
        let cells = &mut g.pics[1].v3.as_mut().unwrap().compare.cells;
        cells[9].out = super::super::compare_model::Out::Better;
        cells[9].value = serde_json::json!("2013-05-16T14:01:00Z");
    }
    let h = open_all(g);
    assert_eq!(h.query_all_by_label_contains("moves to the kept copy").count(), 0);
    // Card 368 S13f-1 (delta review of #1352): the row's ONE tick is on the copy Keep keeps (A),
    // never on the Bin copy B, even when B was saved earlier the same day.
    let (a, b) = (drawn(&h.ctx, "look:cmp:cell:10:0").unwrap(), drawn(&h.ctx, "look:cmp:cell:10:1").unwrap());
    let on_row: Vec<egui::Rect> = h.query_all_by_label("wins").map(|n| n.rect()).filter(|w| (w.top() - a.top()).abs() < 12.0).collect();
    let in_col = |i: usize| on_row.iter().any(|w| col_rect(&h, i).x_range().contains(w.center().x));
    assert!(in_col(0) && !in_col(1), "{on_row:?} a {a:?} b {b:?}");
}

#[test]
fn equal_days_show_the_time() {
    let g = scene_s1(&NEW_ORDER);
    let m = Model::build(&g, true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 10).unwrap();
    let words: Vec<String> = row.cells.iter().map(|c| cell_words(10, c, 1).0).collect();
    // Card 368 S13b: the value is the date taken (no "saved").
    assert_eq!(words, ["16 May 2013, 14:02:07", "16 May 2013, 14:02:55", "9 Jun 2014", "2 Feb 2016"]);
}

#[test]
fn a_bigger_file_says_bigger() {
    let g = scene_s1(&NEW_ORDER);
    let m = Model::build(&g, true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 9).unwrap();
    let sub = |i: usize| cell_words(9, &row.cells[i], 1).1;
    assert!(sub(1).starts_with("0.9% bigger"), "B has more bytes than A: {}", sub(1));
    assert_eq!(sub(3), "10.5% smaller", "D has fewer bytes than C");
    assert_eq!((sub(0), sub(2)), (String::new(), String::new()), "a version's best says nothing");
}

#[test]
fn under_2_percent_says_it_does_not_count_and_has_no_tick() {
    use super::super::compare_model::Mark;
    let g = scene_s1(&NEW_ORDER);
    let m = Model::build(&g, true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 9).unwrap();
    assert_eq!(cell_words(9, &row.cells[1], 1).1, "0.9% bigger\nunder 2%: does not count");
    assert!(row.cells[0].mark != Mark::Best && row.cells[1].mark != Mark::Best, "no tick in version 1");
    // 2% and over counts: no such line (D, 10.5%), and its version's best has the tick.
    assert!(!cell_words(9, &row.cells[3], 1).1.contains("does not count"));
    assert_eq!(row.cells[2].mark, Mark::Best);
}

#[test]
fn a_copy_heading_uses_the_tiles_reason_words_and_was_the_best_copy_only_when_it_was() {
    let mut g = scene();
    let m = Model::build(&g, true).unwrap();
    // B lost at people: the tile's own words for it; never "Was the best copy" (it never was).
    assert_eq!(head_words(&g, &m.columns[1], 1).0, super::super::lookalikes::lost_words("lost.no_people_tags"));
    // "Make this the best copy" on B: A was its version's best.
    g.make_best_v3(1);
    let m = Model::build(&g, true).unwrap();
    assert_eq!(head_words(&g, &m.columns[0], 1).0, "Was the best copy");
    assert_eq!(head_words(&g, &m.columns[1], 1).0, "Best copy");
}

#[test]
fn kittest_each_file_says_stays_to_the_bin_or_whose_and_the_header_counts_them_all() {
    let g = scene_bens_file();
    let (h, _) = open_group(1280.0, g.clone());
    // 7 files = Keep 3 (A, C and Ben's file in the Bin copy B) + Bin 4.
    assert!(h.query_all_by_label_contains("7 files").count() >= 1);
    assert!(h.query_all_by_label("Keep 3 files").count() >= 1 && h.query_all_by_label("Bin 4 files").count() >= 1);
    assert!(h.query_by_label_contains("1 file is not yours, so it is kept").is_some(), "the Keep box counts Ben's file");
    assert_eq!(h.query_all_by_label("stays (Ben's)").count(), 1);
    assert_eq!(h.query_all_by_label("stays").count(), 2, "A's and C's file");
    assert_eq!(h.query_all_by_label("to the Bin").count(), 4);
    // B's heading counts only the file that goes.
    assert!(copy_heading_says(&h, 1, "Bin \u{b7} 1 file"));
    assert!(!copy_heading_says(&h, 1, "Bin \u{b7} 2 files"), "positive control: the heading is read, not any label on the page");
    // A file the tick leaves whose owner the answer does not name: no guessed name.
    let mut g = scene_bens_file();
    g.pics[1].files[0].owner = None;
    let (h, _) = open_group(1280.0, g);
    assert_eq!(h.query_all_by_label("stays (can't be binned)").count(), 1);
    assert_eq!(h.query_all_by_label("stays (Ben's)").count(), 0);
}

// ---------------------------------------------------------------- card 368 S2 (layout)

type Shown = egui_kittest::Harness<'static, PhotoMode>;

/// The labels saying exactly `words` that start inside copy `ci`'s heading (a line that spills
/// out under the heading is still found; the picture row below is not).
fn head_labels(h: &Shown, ci: usize, words: &str) -> Vec<egui::Rect> {
    let head = col_rect(h, ci);
    let rects = h.query_all_by_label(words).map(|n| n.rect());
    rects.filter(|r| head.x_range().contains(r.center().x) && r.top() >= head.top() - 1.0 && r.top() < head.bottom()).collect()
}

fn low_version(m: &Model) -> i64 {
    m.columns.iter().map(|c| c.version).min().unwrap()
}

#[test]
fn kittest_the_pinned_versions_band_is_one_band_across_its_columns_with_no_seam() {
    for width in [1280.0, 960.0] {
        let g = scene_s2();
        let (h, _) = open_group(width, g.clone());
        let whole = g.version_labels(&[0, 1, 2, 3])[0].clone().expect("the first copy names its version");
        let short = format!("{} (continued)", whole.split(" \u{b7} ").next().unwrap());
        // ONE band text over the pinned copy and B together (the tiles behind the pop-up use the
        // same label, so only the ones inside the table's band row count).
        let table = drawn(&h.ctx, "look:cmp:table").unwrap();
        let in_band = |r: &egui::Rect| r.top() >= table.top() && r.bottom() <= table.top() + 30.0;
        assert_eq!(h.query_all_by_label(&whole).map(|n| n.rect()).filter(in_band).count(), 1, "at {width}: '{whole}' once in the band row");
        assert_eq!(h.query_all_by_label(&short).count(), 0, "at {width}: nothing is cut off, so no 'continued'");
        // One block holds both columns: its left is the pinned copy's, its right B's: no seam.
        let block = drawn(&h.ctx, "look:cmp:block:1").expect("version 1's block");
        let (a, b) = (col_rect(&h, 0), col_rect(&h, 1));
        assert!((block.left() - a.left()).abs() < 1.0 && (block.right() - b.right()).abs() < 1.0, "at {width}: {block:?} spans {a:?} and {b:?}");
        let (s0, s1) = (drawn(&h.ctx, "look:cmp:band:0").unwrap(), drawn(&h.ctx, "look:cmp:band:1").unwrap());
        assert!((s0.right() - s1.left()).abs() < 1.0, "at {width}: the band runs on without a gap: {s0:?} {s1:?}");
    }
}

#[test]
fn kittest_a_stack_picture_never_reaches_the_heading_text() {
    use starbase_design::ui::photo_stack::back_bounds;
    let g = scene_s2();
    let m = Model::build(&g, false).unwrap();
    // At 960 the fourth copy is scrolled out of view, so only B is measured there.
    for (width, copies) in [(1280.0, vec![1usize, 3]), (960.0, vec![1])] {
        let (h, _) = open_group(width, g.clone());
        for ci in copies {
            let files = g.pics[ci].files_total;
            let (th, head) = (drawn(&h.ctx, &format!("look:cmp:thumb:{ci}")).unwrap(), col_rect(&h, ci));
            let reach = back_bounds(th, files);
            assert!(files > 1 && reach.right() > th.right() + 5.0, "copy {ci} is a stack whose back cards stick out: {reach:?} vs {th:?}");
            let title = head_words(&g, &m.columns[ci], low_version(&m)).0;
            let words = head_labels(&h, ci, &title);
            assert_eq!(words.len(), 1, "at {width}: copy {ci}'s title '{title}' in its heading");
            assert!(words[0].left() >= th.right() + 12.0, "at {width}: copy {ci}: text starts 12 px after the picture: {:?} vs {th:?}", words[0]);
            assert!(!reach.intersects(words[0]), "at {width}: copy {ci}: the back cards stay off the text: {reach:?} vs {:?}", words[0]);
            assert!(head.contains_rect(reach), "at {width}: copy {ci}: the whole stack inside its heading: {reach:?} in {head:?}");
        }
    }
}

#[test]
fn kittest_heading_lines_fit_the_heading() {
    // B's heading in two groups: a short title with the longest "lost at" line, and S1's
    // "Not the camera original", a title that needs two lines (so the heading must grow).
    for (width, g, lost) in [(1280.0, scene_s2(), 10), (960.0, scene_s2(), 10), (1280.0, scene_s1(&NEW_ORDER), 4), (960.0, scene_s1(&NEW_ORDER), 4)] {
        let m = Model::build(&g, false).unwrap();
        let title = head_words(&g, &m.columns[1], low_version(&m)).0;
        let (h, _) = open_group(width, g.clone());
        let head = col_rect(&h, 1);
        let line = |w: &str| {
            let r = head_labels(&h, 1, w);
            assert_eq!(r.len(), 1, "at {width}: one '{w}' line in B's heading");
            r[0]
        };
        let lines = [line(&title), line("2 files \u{b7} Bin"), line(&format!("lost at check {lost}"))];
        for r in lines {
            assert!(head.contains_rect(r), "at {width}: every line inside the heading: {r:?} in {head:?}");
            assert!((r.left() - lines[0].left()).abs() < 0.5, "at {width}: the lines share a left edge: {lines:?}");
        }
        assert!(lines[0].bottom() <= lines[1].top() + 0.5 && lines[1].bottom() <= lines[2].top() + 0.5, "at {width}: one under the other: {lines:?}");
        assert!(lines[2].height() <= lines[1].height() + 0.5, "at {width}: 'lost at check 10' is one line: {lines:?}");
    }
}

#[test]
fn kittest_a_heading_grows_to_hold_a_note_of_several_lines() {
    // A copy the server keeps for a reason (its word "second_name") has a note under its title,
    // a sentence of several lines beside the picture: more than the usual 68 px heading holds.
    for width in [1280.0, 652.0] {
        let mut g = scene_s1(&NEW_ORDER);
        g.pics[1].v3.as_mut().expect("the page has versions").hard = Some("second_name".into());
        let m = Model::build(&g, false).unwrap();
        let (title, _, note) = head_words(&g, &m.columns[1], low_version(&m));
        let note = note.expect("a kept-for-a-reason copy has its note");
        let (h, _) = open_group(width, g.clone());
        let head = col_rect(&h, 1);
        let line = |w: &str| {
            let r = head_labels(&h, 1, w);
            assert_eq!(r.len(), 1, "at {width}: one '{w}' line in B's heading");
            r[0]
        };
        let lines = [line(&title), line(&note)];
        assert!(lines[1].height() > lines[0].height() * 2.5, "at {width}: the case is real, the note takes three lines or more: {lines:?}");
        // The heading holds its words: at least the picture's top margin down to the note's end.
        let text = lines[1].bottom() - lines[0].top();
        assert!(text > 68.0, "at {width}: the case is real, the words alone are taller than the usual heading: {text}");
        assert!(head.height() >= text + 6.0, "at {width}: the heading is as tall as its words and margin: {head:?} for {text}");
        for r in lines {
            assert!(head.contains_rect(r), "at {width}: every line inside the heading: {r:?} in {head:?}");
        }
        // Every column's heading is that tall, and the rows start under it.
        assert_eq!(col_rect(&h, 0).height(), head.height(), "at {width}: one heading height for the table");
        let first = drawn(&h.ctx, &format!("look:cmp:cell:{}:1", m.rows[0].check)).expect("B's first check cell");
        assert!(
            first.top() >= head.bottom() && first.top() >= lines[1].bottom(),
            "at {width}: the rows start under the heading's words: {first:?} vs {head:?}"
        );
    }
}

#[test]
fn kittest_at_960_the_columns_stay_wide_and_the_table_stays_in_the_dialog() {
    let (h, _) = open_group(960.0, scene_s2());
    let (dialog, table) = (drawn(&h.ctx, "look:cmp").unwrap(), drawn(&h.ctx, "look:cmp:table").unwrap());
    assert!(dialog.right() <= 960.0 && dialog.contains_rect(table), "the table inside the dialog: {table:?} in {dialog:?}");
    for i in 0..4 {
        assert!(col_rect(&h, i).width() >= 200.0, "copy {i}'s column is not squeezed: {:?}", col_rect(&h, i));
    }
    let whole: Vec<usize> = (0..4).filter(|&i| col_rect(&h, i).right() <= table.right() + 0.5).collect();
    assert_eq!(whole, vec![0, 1, 2], "three copies show whole; the fourth scrolls");
    assert!(h.query_by_label("1 more \u{203a}").is_some(), "and the chip says one more is to the right");
}

#[test]
fn kittest_the_keep_and_bin_boxes_are_a_pair_inside_the_dialog() {
    for width in [1280.0, 960.0] {
        // Ben's file makes the Keep box's line long enough to wrap at 960.
        let (h, _) = open_group(width, scene_bens_file());
        let part = |n: &str| drawn(&h.ctx, n).unwrap_or_else(|| panic!("{n} drawn"));
        let (keep, bin, dialog) = (part("look:cmp:keepbox"), part("look:cmp:binbox"), part("look:cmp"));
        assert!(
            (keep.height() - bin.height()).abs() < 0.5 && (keep.top() - bin.top()).abs() < 0.5,
            "at {width}: same height, side by side: {keep:?} {bin:?}"
        );
        assert!((keep.width() - bin.width()).abs() < 0.5 && keep.right() < bin.left(), "at {width}: same width, no overlap: {keep:?} {bin:?}");
        assert!(dialog.contains_rect(keep) && dialog.contains_rect(bin), "at {width}: both inside the dialog {dialog:?}: {keep:?} {bin:?}");
        // Each box: its title, and its line under the title from the same left edge.
        for (b, title, line) in [(keep, "Keep 3 files", "1 file is not yours, so it is kept"), (bin, "Bin 4 files", "you can restore them")] {
            let inside = |r: &egui::Rect| b.contains_rect(*r);
            let t: Vec<egui::Rect> = h.query_all_by_label(title).map(|n| n.rect()).filter(inside).collect();
            let l: Vec<egui::Rect> = h.query_all_by_label_contains(line).map(|n| n.rect()).filter(inside).collect();
            assert_eq!((t.len(), l.len()), (1, 1), "at {width}: '{title}' and its line inside the box {b:?}");
            assert!(
                l[0].top() >= t[0].bottom() - 0.5 && (l[0].left() - t[0].left()).abs() < 0.5,
                "at {width}: the line is under '{title}': {:?} {:?}",
                t[0],
                l[0]
            );
        }
    }
}

#[test]
fn under_2_percent_is_said_only_when_the_server_calls_the_sizes_the_same() {
    // D is 1.9% smaller than C and the server's outcome is "worse": the check counted.
    let m = Model::build(&scene_s2(), true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 9).unwrap();
    assert_eq!(cell_words(9, &row.cells[3], 1).1, "1.9% smaller");
    // Positive control: S1's B is 0.9% bigger and the server's outcome is "same".
    let m = Model::build(&scene_s1(&NEW_ORDER), true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 9).unwrap();
    assert_eq!(cell_words(9, &row.cells[1], 1).1, "0.9% bigger\nunder 2%: does not count");
}

#[test]
fn kittest_the_boxes_stay_one_height_whichever_line_wraps_more() {
    // Narrowing the window wraps one box's line before the other's. Both orders must be met
    // here (the test counts them), and in every case the two boxes are the same height.
    let (mut keep_more, mut bin_more) = (0, 0);
    for (g, widths) in [(scene_bens_file(), [1280.0, 960.0, 880.0, 800.0, 720.0]), (scene(), [700.0, 660.0, 620.0, 580.0, 540.0])] {
        for width in widths {
            let (h, _) = open_group(width, g.clone());
            let part = |n: &str| drawn(&h.ctx, n).unwrap_or_else(|| panic!("{n} drawn"));
            let (keep, bin) = (part("look:cmp:keepbox"), part("look:cmp:binbox"));
            let line_in = |b: egui::Rect, words: &str| {
                let l: Vec<egui::Rect> = h.query_all_by_label(words).map(|n| n.rect()).filter(|r| b.contains_rect(*r)).collect();
                assert_eq!(l.len(), 1, "at {width}: one line with '{words}' inside its box {b:?}");
                l[0].height()
            };
            // The boxes' own lines, word for word (the page behind uses some of the same words).
            let (_, keep_line, _, bin_line) = super::box_words(&Model::build(&g, false).unwrap());
            let (kl, bl) = (line_in(keep, &keep_line), line_in(bin, &bin_line));
            keep_more += (kl > bl + 1.0) as u32;
            bin_more += (bl > kl + 1.0) as u32;
            assert!((keep.height() - bin.height()).abs() < 0.5, "at {width}: one height (lines {kl} and {bl} tall): {keep:?} {bin:?}");
            assert!((keep.top() - bin.top()).abs() < 0.5 && keep.right() < bin.left(), "at {width}: side by side: {keep:?} {bin:?}");
        }
    }
    assert!(keep_more >= 1 && bin_more >= 1, "the case is real: Keep's line was the taller {keep_more} times, Bin's {bin_more} times");
}

// ---------------------------------------------------------------- card 368 S12 (versions as blocks)

/// The version label over copy `ci` in `h`: the band label whose centre is over its band slice.
fn band_label(h: &Shown, ci: usize, words: &str) -> bool {
    let band = drawn(&h.ctx, &format!("look:cmp:band:{ci}")).unwrap_or_else(|| panic!("copy {ci} has a band"));
    h.query_all_by_label(words).any(|n| band.x_range().contains(n.rect().left() + 1.0) && band.y_range().contains(n.rect().center().y))
}

fn blocks(h: &Shown, names: &[&str]) -> Vec<egui::Rect> {
    names.iter().map(|n| drawn(&h.ctx, &format!("look:cmp:block:{n}")).unwrap_or_else(|| panic!("block {n} drawn"))).collect()
}

#[test]
fn kittest_s12_every_column_sits_under_its_versions_band_in_its_own_block() {
    let g = scene();
    let runs = g.version_runs(&[0, 1, 2, 3]);
    let (h, _) = open_group(1280.0, g.clone());
    let [check, v1, v2] = blocks(&h, &["check", "1", "2"])[..] else { unreachable!() };
    // Twelve px between neighbouring blocks, all pairs the same.
    assert_eq!((v1.left() - check.right()).round(), super::GAP, "{check:?} {v1:?}");
    assert_eq!((v2.left() - v1.right()).round(), super::GAP, "{v1:?} {v2:?}");
    // The band names the version over EVERY column of it, the second ones too (James 19 Dec).
    for (ci, run) in [(0, &runs[0]), (1, &runs[0]), (2, &runs[1]), (3, &runs[1])] {
        let slice = drawn(&h.ctx, &format!("look:cmp:band:{ci}")).expect("a band over every column");
        let block = if run.version == 1 { v1 } else { v2 };
        assert!(block.contains_rect(slice.shrink(0.5)), "copy {ci}'s band lies in its version's block: {slice:?} in {block:?}");
        assert!(slice.top() <= block.top() + 31.0 && slice.bottom() > block.top() + 20.0, "{slice:?}");
    }
    assert!(band_label(&h, 0, &runs[0].label) && band_label(&h, 2, &runs[1].label), "the whole labels, once per block");
    assert_eq!(h.query_all_by_label(&runs[1].label).filter(|n| n.rect().top() > check.top() && n.rect().top() < check.top() + 30.0).count(), 1);
    // Every row starts at the same y in every column, and every cell's words 10 px in.
    let check_no = Model::build(&g, false).unwrap().rows[0].check;
    let cells: Vec<egui::Rect> = (0..4).map(|ci| drawn(&h.ctx, &format!("look:cmp:cell:{check_no}:{ci}")).unwrap()).collect();
    for (ci, c) in cells.iter().enumerate() {
        assert_eq!(c.top(), cells[0].top(), "row top in copy {ci}");
        assert_eq!(c.left(), col_rect(&h, ci).left() + 10.0, "copy {ci}'s words start 10 px in");
    }
}

#[test]
fn kittest_s12_a_version_with_more_columns_names_itself_over_each_and_cut_says_continued() {
    let g = scene_copies(6);
    let runs = g.version_runs(&[0, 1, 2, 3, 4, 5]);
    assert_eq!(runs.iter().map(|r| (r.first, r.last)).collect::<Vec<_>>(), vec![(0, 1), (2, 5)]);
    let (mut h, _) = open_group(1280.0, g.clone());
    let whole = &runs[1].label;
    // Four columns fit: version 2 shows C and D under its one whole band.
    for ci in [2, 3] {
        assert!(drawn(&h.ctx, &format!("look:cmp:band:{ci}")).is_some(), "copy {ci} has a band");
    }
    assert!(band_label(&h, 2, whole), "C: the version's whole label");
    let short = format!("{} (continued)", whole.split(" \u{b7} ").next().unwrap());
    assert_eq!(h.query_all_by_label(&short).count(), 0, "C is in the version's first stretch: no continued yet");
    let first_short = format!("{} (continued)", runs[0].label.split(" \u{b7} ").next().unwrap());
    assert_eq!(h.query_all_by_label(&first_short).count(), 0, "B is under the pinned copy's one band: nothing says continued");
    let whole1 = &runs[0].label;
    let table = drawn(&h.ctx, "look:cmp:table").unwrap();
    let in_band = |r: &egui::Rect| r.top() >= table.top() && r.bottom() <= table.top() + 30.0;
    assert_eq!(h.query_all_by_label(whole1).map(|n| n.rect()).filter(in_band).count(), 1, "one band text per fully visible version (1)");
    assert_eq!(h.query_all_by_label(whole).map(|n| n.rect()).filter(in_band).count(), 1, "one band text per fully visible version (2)");
    // Scrolled to the end: version 2's start is out of view, so its visible part says so, over
    // the visible columns E and F as well.
    h.get_by_label("2 more \u{203a}").click();
    h.run_steps(6);
    let sh = short.clone();
    assert_eq!(h.query_all_by_label(&sh).count(), 1, "the cut version names itself again at its visible left edge");
    for ci in [4, 5] {
        let slice = drawn(&h.ctx, &format!("look:cmp:band:{ci}")).expect("a band over every visible column");
        let b = drawn(&h.ctx, "look:cmp:block:2").unwrap();
        assert!(b.contains_rect(slice.shrink(0.5)), "{slice:?} in {b:?}");
    }
    let label = h.query_all_by_label(&sh).next().unwrap().rect();
    let block = drawn(&h.ctx, "look:cmp:block:2").unwrap();
    assert!((label.left() - (block.left() + 8.0)).abs() < 2.0, "at the visible part's own left edge: {label:?} vs {block:?}");
}

#[test]
fn kittest_s12_a_narrow_table_shows_one_column_and_continued_only_when_cut() {
    let g = scene_copies(6);
    let runs = g.version_runs(&[0, 1, 2, 3, 4, 5]);
    let (mut h, _) = open_group(760.0, g);
    let t = drawn(&h.ctx, "look:cmp:table").unwrap();
    assert!(t.width() < 700.0);
    assert!(drawn(&h.ctx, "look:cmp:band:1").is_some(), "B has its band");
    let short = format!("{} (continued)", runs[1].label.split(" \u{b7} ").next().unwrap());
    assert_eq!(h.query_all_by_label(&short).count(), 0, "nothing is cut off yet");
    // Sideways, by the chip, until version 2's first copy has gone out of view on the left.
    let mut seen = None;
    for _ in 0..6 {
        if h.query_all_by_label_contains("more \u{203a}").next().is_none() {
            break;
        }
        h.query_all_by_label_contains("more \u{203a}").next().unwrap().click();
        h.run_steps(5);
        if h.query_all_by_label(&short).count() > 0 {
            seen = Some(h.query_all_by_label(&short).next().unwrap().rect());
            break;
        }
    }
    let label = seen.expect("'(continued)' appears once the version is cut off on the left");
    let vl = col_rect(&h, 0).right();
    let block =
        (1..).map(|n| drawn(&h.ctx, &format!("look:cmp:block:2:{n}"))).next().flatten().or_else(|| drawn(&h.ctx, "look:cmp:block:2")).unwrap();
    assert!((label.left() - (vl + 8.0)).abs() < 2.0, "the label sits at the visible part's left edge: {label:?} vs {vl}");
    assert!(block.left() >= vl - 0.5, "the registered block is the visible part: {block:?}");
}

#[test]
fn kittest_s12_a_version_split_by_another_is_grouped_into_one_block() {
    // Behaviour changed on purpose (lead decision 19 Dec): copies arrive V1, V2, V1, V2; the table
    // puts each version's copies side by side under ONE band, so no '(continued)' at full width.
    let g = scene_split();
    let arrival = g.version_runs(&[0, 1, 2, 3]);
    assert_eq!(arrival.iter().map(|r| r.version).collect::<Vec<_>>(), vec![1, 2, 1, 2], "arrival order is split");
    let runs = g.version_runs(&[0, 2, 1, 3]);
    assert_eq!(runs.iter().map(|r| (r.version, r.continued)).collect::<Vec<_>>(), vec![(1, false), (2, false)]);
    let (h, _) = open_group(1280.0, g);
    // Grouped order left to right: 0, 2 (version 1), then 1, 3 (version 2).
    let xs: Vec<f32> = [0, 2, 1, 3].iter().map(|&i| col_rect(&h, i).left()).collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "grouped order {xs:?}");
    let [v1, v2] = blocks(&h, &["1", "2"])[..] else { unreachable!() };
    assert_eq!((v2.left() - v1.right()).round(), super::GAP, "12 px between the two blocks: {v1:?} {v2:?}");
    assert!(drawn(&h.ctx, "look:cmp:block:1:1").is_none() && drawn(&h.ctx, "look:cmp:block:2:1").is_none(), "no second blocks");
    for (ci, block) in [(0, v1), (2, v1), (1, v2), (3, v2)] {
        let slice = drawn(&h.ctx, &format!("look:cmp:band:{ci}")).expect("a band over every column");
        assert!(block.contains_rect(slice.shrink(0.5)), "copy {ci}: {slice:?} in {block:?}");
    }
    let table = drawn(&h.ctx, "look:cmp:table").unwrap();
    let in_band = |r: &egui::Rect| r.top() >= table.top() && r.bottom() <= table.top() + 30.0;
    let n = |t: &str| h.query_all_by_label(t).map(|x| x.rect()).filter(in_band).count();
    assert_eq!(n(&runs[0].label), 1);
    assert_eq!(n(&runs[1].label), 1);
    assert_eq!(h.query_all_by_label_contains("(continued)").count(), 0, "nothing says continued");
    // The list below the table keeps the arrival order of the files (their ticks too).
    let pos = |i: usize| {
        let m = Model::build(&scene_split(), false).unwrap();
        m.columns.iter().position(|c| c.index == i).unwrap()
    };
    assert_eq!((0..4).map(pos).collect::<Vec<_>>(), vec![0, 1, 2, 3], "the model's own order is untouched");
}

#[test]
fn order_others_groups_by_version_pinned_version_first() {
    // (index, version, passes the chip filter)
    let c = |v: &[i64]| v.iter().enumerate().map(|(i, &x)| (i, x, i % 2 == 1)).collect::<Vec<_>>();
    assert_eq!(super::order_others(&c(&[0, 1, 0]), 0, 0, false), vec![2, 1], "[v0,v1,v0] pinned v0");
    assert_eq!(super::order_others(&c(&[1, 0, 0]), 0, 1, false), vec![1, 2], "[v1,v0,v0] pinned v1 (index 0)");
    assert_eq!(super::order_others(&c(&[1, 0, 0]), 1, 0, false), vec![2, 0], "[v1,v0,v0] pinned v0");
    assert_eq!(super::order_others(&c(&[0, 2, 1, 2, 1, 0]), 0, 0, false), vec![5, 2, 4, 1, 3], "ascending versions, stable inside");
    // The chip filter applies first: only copies 1 and 3 pass.
    assert_eq!(super::order_others(&c(&[0, 1, 0, 1, 0]), 0, 0, true), vec![1, 3]);
    assert_eq!(super::order_others(&c(&[0, 2, 1, 0]), 0, 0, true), vec![3, 1], "chip keeps copies 1 and 3; pinned version first");
}

#[test]
fn kittest_s12_more_lands_on_a_copys_edge_with_the_twelve_px_gaps() {
    for (copies, width) in [(5, 1280.0), (6, 1280.0), (7, 1280.0), (6, 1000.0), (7, 900.0)] {
        let (mut h, _) = open_group(width, scene_copies(copies));
        let mut clicks = 0;
        loop {
            let table = drawn(&h.ctx, "look:cmp:table").unwrap();
            let vl = col_rect(&h, 0).right();
            for i in 1..copies {
                let c = col_rect(&h, i);
                // The band's target is what is in view: a whole copy has its whole width.
                if let Some(b) = drawn(&h.ctx, &format!("look:cmp:band:{i}")) {
                    assert!(
                        b.width() >= c.width() - 1.0,
                        "{copies} copies at {width}, after {clicks} clicks: copy {i} is cut: in view {b:?} of {c:?} (pinned edge {vl}, table {table:?})"
                    );
                }
            }
            // The gaps between neighbouring copies: 12 px at the version change (B|C), else none.
            for i in 1..copies - 1 {
                let gap = (col_rect(&h, i + 1).left() - col_rect(&h, i).right()).round();
                assert_eq!(gap, if i == 1 { super::GAP } else { 0.0 }, "gap after copy {i}");
            }
            if h.query_all_by_label_contains("more \u{203a}").next().is_none() || clicks >= 6 {
                break;
            }
            h.query_all_by_label_contains("more \u{203a}").next().unwrap().click();
            h.run_steps(5);
            clicks += 1;
        }
        assert!(h.query_all_by_label_contains("more \u{203a}").next().is_none(), "{copies} at {width}: the chip runs out");
    }
}

#[test]
fn kittest_s12_more_at_scroll_offset_zero_lands_on_a_column_edge() {
    // The pinned copy is alone in its version, so the first scrolled copy starts one gap in (not
    // at 0): at offset 0 the view must still end on a whole copy, never show a sliver of the next.
    for width in 900..908 {
        let mut g = scene_copies(6);
        g.pics[1].v3.as_mut().unwrap().version = g.pics[2].v3.as_ref().unwrap().version;
        let (mut h, _) = open_group(width as f32, g);
        let vl = col_rect(&h, 0).right();
        let mut seen = 0;
        for i in 1..6 {
            let c = col_rect(&h, i);
            if let Some(b) = drawn(&h.ctx, &format!("look:cmp:band:{i}")) {
                seen += 1;
                assert!(b.width() >= c.width() - 1.0, "width {width}, offset 0: copy {i} is cut: in view {b:?} of {c:?} (pinned edge {vl})");
            }
        }
        assert!(seen >= 1, "width {width}: some scrolled copy is in view");
        h.query_all_by_label_contains("more \u{203a}").next().expect("a 'more' chip").click();
        h.run_steps(5);
        for i in 1..6 {
            let c = col_rect(&h, i);
            if let Some(b) = drawn(&h.ctx, &format!("look:cmp:band:{i}")) {
                assert!(b.width() >= c.width() - 1.0, "width {width}, after 'more': copy {i} is cut: {b:?} of {c:?}");
            }
        }
    }
}

/// Card 368 S12 A2: "same" is drawn dim where "wins" would be, on the same baseline, 8 px from
/// the column's right edge, with no tick; James's group (scene) has two of them on picture size.
#[test]
fn kittest_same_sits_where_wins_would_and_has_no_tick() {
    let g = scene();
    let h = open_all(g.clone());
    let m = Model::build(&g, true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 2).unwrap();
    let marks: Vec<Mark> = row.cells.iter().map(|c| c.mark).collect();
    assert_eq!(marks, vec![Mark::Same, Mark::Same, Mark::Best, Mark::LostHere]);
    assert_eq!(h.query_all_by_label("same").count(), 2, "only the two equal version-1 copies");
    let wins = drawn(&h.ctx, "look:cmp:wins:2:2").expect("the winner draws wins");
    for ci in 0..2 {
        let s = drawn(&h.ctx, &format!("look:cmp:same:2:{ci}")).expect("same is drawn");
        let col = col_rect(&h, ci);
        assert!((col.right() - 8.0 - s.right()).abs() < 1.5, "8 px in: col {} same {}", col.right(), s.right());
        assert!((s.center().y - wins.center().y).abs() < 1.0, "one baseline: same {s:?} wins {wins:?}");
    }
    assert!((col_rect(&h, 2).right() - 8.0 - wins.right()).abs() < 1.5, "wins is 8 px in too");
    // A "same" cell has no wins label of its own.
    assert!(drawn(&h.ctx, "look:cmp:wins:2:0").is_none() && drawn(&h.ctx, "look:cmp:wins:2:1").is_none());
}

/// Card 368 S13b: row 10 is the date TAKEN; a copy with none says "No date taken" (the server
/// sends null + recorded "none"), never "Not recorded in this file".
#[test]
fn row10_null_value_shows_no_date_taken() {
    use super::super::compare_model::Rec;
    let mut g = scene_s1(&NEW_ORDER);
    {
        let c = g.pics[3].v3.as_mut().unwrap().compare.cells.iter_mut().find(|c| c.check == 10).unwrap();
        (c.value, c.rec) = (serde_json::Value::Null, Rec::NotRecorded);
    }
    let m = Model::build(&g, true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 10).unwrap();
    assert_eq!(cell_words(10, &row.cells[3], 1).0, "No date taken");
    assert_eq!(cell_words(10, &row.cells[2], 1).0, "9 Jun 2014", "a dated copy shows its date taken");
    // Another row with nothing recorded keeps its own words.
    let mut c = row.cells[3].clone();
    c.rec = Rec::NotRecorded;
    assert_eq!(cell_words(6, &c, 1).0, "Not recorded in this file");
}

/// Card 368 S13b: a copy that lost at check 10 says why with the SERVER's key: "Taken later"
/// when the date taken decided, "Newer file" when the save time did (same day or no date).
#[test]
fn row10_lost_words_follow_the_server_key() {
    let mut g = scene_s1(&NEW_ORDER);
    g.pics[1].v3.as_mut().unwrap().compare.decided = Some(10);
    g.pics[1].why = "lost.later_taken".into();
    let m = Model::build(&g, true).unwrap();
    assert_eq!(m.columns[1].lost_at, Some(10), "the scene's B is a Bin copy");
    assert_eq!(head_words(&g, &m.columns[1], 1).0, "Taken later");
    // Owner 20 Dec: a copy that lost only on the neutral pick says so plainly, never "Newer file".
    g.pics[1].v3.as_mut().unwrap().compare.decided = None;
    g.pics[1].why = "lost.no_difference".into();
    let m = Model::build(&g, true).unwrap();
    assert_eq!(head_words(&g, &m.columns[1], 1).0, "No difference between these copies");
    assert_eq!(super::super::lookalikes::lost_words("lost.later_taken"), "Taken later");
}

/// Card 368 S13b (owner, 20 Dec): when nothing tells the copies apart (the server's best copy
/// says `kept.no_difference`), Compare says "No difference between these copies" under the
/// table. Control: the same scene where a check decided has no such line.
#[test]
fn kittest_a_full_tie_says_no_difference_between_these_copies() {
    let words = super::NO_DIFFERENCE;
    let g = scene_s1(&NEW_ORDER);
    let best = Model::build(&g, true).unwrap().columns.iter().find(|c| c.best).unwrap().index;
    let h = open_all(g.clone());
    assert!(h.query_all_by_label_contains("Earliest date taken").count() >= 1, "control: the table is drawn");
    assert_eq!(h.query_all_by_label(words).count(), 0, "a check decided: no 'No difference' line");
    let mut g = g;
    g.pics[best].why = "kept.no_difference".into();
    let mut h = open_all(g);
    // Two: the line in Compare, and the best tile's own reason on the group card behind it.
    assert!(h.query_by_label("10) Earliest date taken").is_some(), "control: Compare is open");
    assert_eq!(h.query_all_by_label(words).count(), 2, "Compare's line and the tile's reason");
    h.state_mut().dups.look.compare = None;
    h.run_steps(3);
    assert!(h.query_by_label("10) Earliest date taken").is_none(), "control: Compare is closed");
    assert_eq!(h.query_all_by_label(words).count(), 1, "Compare closed: only the tile's reason, so Compare drew its line once");
}

/// Card 368 S13b: a date that could not be read is "Date not readable" (a tie for good), never
/// "Still reading"; other rows still say "Still reading" while a value is on its way.
#[test]
fn row10_an_unreadable_date_says_date_not_readable() {
    let g = scene_s1(&NEW_ORDER);
    let m = Model::build(&g, true).unwrap();
    let row = m.rows.iter().find(|r| r.check == 10).unwrap();
    let mut c = row.cells[0].clone();
    c.rec = super::super::compare_model::Rec::Reading;
    assert_eq!(cell_words(10, &c, 1).0, "Date not readable");
    assert_eq!(cell_words(6, &c, 1).0, "Still reading");
}

/// Card 368 S13b (owner, 20 Dec): "Save time is removed from Compare altogether": the files
/// list names each file, with no "saved <day>". Control: the file names are drawn.
#[test]
fn kittest_compare_shows_no_save_time() {
    let (h, _) = open(1280.0);
    let files = Model::build(&scene(), false).unwrap().files.expect("the scene sends every file");
    assert!(h.query_all_by_label(&files[0].name).count() >= 1, "control: the files are listed");
    // Row 9's hint says "saved again only": that is a kind of copy, not a save time.
    let saved: Vec<String> = h
        .query_all_by_label_contains("saved ")
        .filter_map(|n| egui_kittest::kittest::NodeT::accesskit_node(&n).label().map(|l| l.to_string()))
        .filter(|l| !l.contains("saved again"))
        .collect();
    assert_eq!(saved, Vec::<String>::new(), "no save time anywhere in Compare");
}

/// Card 578: a copy's folder and name can be copied, the headings show the arrow.
#[test]
fn s578_compare_folders_and_names_can_be_copied() {
    use crate::pointer_check::{over, pointer_at};
    let (mut h, _) = open(1280.0);
    let m = Model::build(&scene(), false).unwrap();
    let file = m.files.as_ref().and_then(|f| f.first()).expect("the scene lists its files").clone();
    // The list of files is at the bottom of the window: scrolled to, as a person does.
    for words in [&file.folder, &file.name] {
        h.get_all_by_label(words).last().unwrap().scroll_to_me();
        h.run_steps(20);
        let at = h.get_all_by_label(words).last().unwrap().rect().center();
        assert_eq!(pointer_at(&mut h, at), egui::CursorIcon::Text, "{words}");
    }
    h.get_by_label("1 \u{b7} Why this one is kept").scroll_to_me();
    h.run_steps(20);
    assert_eq!(over(&mut h, "1 \u{b7} Why this one is kept"), egui::CursorIcon::Default);
}

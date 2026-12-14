//! Card 319 S11b: the Look-alikes Compare details pop-up, on the screen (kittest, by label). The
//! scene is S11a's (compare_model_tests.rs `scene`): James's 11 Dec group in the server's v3
//! shape. A best.jpg (version best, Keep, 1 file), B same.jpg (Bin, 2 files, lost at people),
//! C c.jpg (best of the other version, Keep), D small.jpg (Bin, 3 files, lost at picture size).
use super::super::PhotoMode;
use super::super::compare_model::{
    Model,
    tests::{scene, scene_412, scene_copies, scene_nothing_moves, scene_own_date},
};
use super::super::lookalikes::LGroup;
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
    assert!(h.query_by_label("2 Picture size").is_some(), "a differing row");
    assert!(h.query_by_label("5 People tags or rating").is_some(), "the deciding row");
    assert!(h.query_by_label("10 Oldest file").is_none(), "a row the same everywhere is folded");
    assert!(h.query_by_label_contains("The same in every version:").is_some(), "the fold line names it");
    h.get_by_label("Show all 10 checks").click();
    h.run_steps(3);
    assert!(h.query_by_label("10 Oldest file").is_some(), "Show all 10 checks shows the rest");
    assert!(h.query_by_label("1 Yours").is_some());
}

#[test]
fn kittest_a_bin_column_says_where_it_lost_and_unrecorded_values_say_so() {
    let (h, _) = open(1280.0);
    assert!(h.query_by_label("lost at check 5").is_some(), "B's heading");
    assert!(h.query_by_label("lost at check 2").is_some(), "D's heading");
    assert_eq!(h.query_all_by_label("lost here").count(), 2, "one outlined cell per Bin column");
    assert!(h.query_all_by_label("Not recorded in this file").count() >= 1);
    assert!(h.query_all_by_label("best").count() >= 4, "ticks on the best values");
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
    // "Keep"/"Bin" words: one per file row + one per copy heading.
    assert!(h.query_all_by_label("Keep").count() >= keeps + 2, "Keep per file and per kept copy");
    assert!(h.query_all_by_label("Bin").count() >= files.len() - keeps + 2, "Bin per file and per binned copy");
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
    let table = h.get_by_label("2 Picture size").rect();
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
fn drawn(ctx: &egui::Context, name: &str) -> Option<egui::Rect> {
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
    assert!(best.left() < second.left() && (best.left() - table.left() - 188.0).abs() < 1.0, "the best copy is the first column: {best:?}");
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

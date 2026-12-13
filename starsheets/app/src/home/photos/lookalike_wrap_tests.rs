//! Card 319 S7b: columns wrap and are never clipped (James FEEDBACK 3), the fold button is
//! coloured and changes nothing that is ticked, and a stack says "N files in N folders" under its
//! name (FEEDBACK 2). Scenes are the real server reply cut to 9 versions (scene E shape).
use super::header_tests::{page, reply, shaped};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

type H = egui_kittest::Harness<'static, super::super::PhotoMode>;

fn nine() -> serde_json::Value {
    reply(|g| shaped(g, &[1, 2, 2, 2, 2, 2, 2, 2, 2], json!({ "lost.no_difference": 8 })))
}

fn resize(h: &mut H, w: f32) {
    h.set_size(egui::vec2(w, 6000.0));
    h.run_steps(4);
}

/// Every tile's picture rect (+ its PAD) and tick box lies inside the screen horizontally.
fn assert_inside(h: &H, w: f32, what: &str) {
    let pics: Vec<_> = h.query_all_by_label_contains("Open ").collect();
    assert!(!pics.is_empty(), "{what}: no tiles found");
    for n in &pics {
        let r = n.rect();
        assert!(r.left() >= 0.0 && r.right() + starbase_design::ui::photo_stack::PAD <= w + 0.5, "{what}: tile {r:?} outside {w} px");
    }
    for n in h.query_all_by_label_contains("Bin this copy") {
        let r = n.rect();
        assert!(r.left() >= 0.0 && r.right() <= w + 0.5, "{what}: tick {r:?} outside {w} px");
    }
}

#[test]
fn kittest_v3_wrap_every_column_is_inside_the_screen_at_three_widths() {
    for w in [1280.0, 960.0, 600.0] {
        let mut h = page(&nine());
        resize(&mut h, w);
        h.get_by_label("Show all 9 versions").click();
        resize(&mut h, w);
        assert_eq!(h.query_all_by_label_contains("Open ").count(), 9, "{w}: every one of the 9 columns is drawn");
        assert_inside(&h, w, &format!("{w} px"));
        let fold = h.get_by_label("Show fewer versions").rect();
        assert!(fold.right() <= w + 0.5, "{w}: the fold button {fold:?} is inside too");
    }
}

#[test]
fn kittest_v3_wrap_the_folded_row_is_inside_the_screen_too() {
    for w in [1280.0, 960.0, 600.0] {
        let mut h = page(&nine());
        resize(&mut h, w);
        assert_inside(&h, w, &format!("folded, {w} px"));
        let fold = h.get_by_label("Show all 9 versions").rect();
        assert!(fold.right() <= w + 0.5, "{w}: the fold button {fold:?} is inside");
    }
}

#[test]
fn kittest_v3_wrap_the_fold_opens_and_closes_and_changes_no_tick() {
    let mut h = page(&nine());
    resize(&mut h, 960.0);
    let sent = |h: &H| h.state().dups.look.groups[0].bin_ids();
    let ticks = |h: &H| h.state().dups.look.groups[0].pics.iter().map(|p| p.ticked).collect::<Vec<_>>();
    let (t0, b0) = (ticks(&h), sent(&h));
    let few = h.query_all_by_label_contains("Open ").count();
    assert!(few < 9, "folded: only the columns that fit ({few})");
    h.get_by_label("Show all 9 versions").click();
    h.run_steps(4);
    assert_eq!(h.query_all_by_label_contains("Open ").count(), 9, "open: all 9");
    assert!(h.query_by_label("Show fewer versions").is_some());
    assert_eq!((ticks(&h), sent(&h)), (t0.clone(), b0.clone()), "opening changes no tick and no Keep list");
    h.get_by_label("Show fewer versions").click();
    h.run_steps(4);
    assert_eq!(h.query_all_by_label_contains("Open ").count(), few, "closed again");
    assert_eq!((ticks(&h), sent(&h)), (t0, b0), "closing changes no tick and no Keep list");
}

#[test]
fn kittest_v3_wrap_the_fold_button_is_coloured_not_grey() {
    let look = crate::theme::look();
    let (fill, text) = starbase_design::ui::fold_button_colours(look);
    assert_ne!(fill, look.card, "a tinted fill, not the card's own");
    assert_eq!(text, look.accent, "accent text");
}

#[test]
fn kittest_v3_wrap_a_stack_says_files_in_folders_under_its_name() {
    let h = page(&reply(|_| {}));
    let name = h.query_all_by_label("same.jpg").next().expect("name line").rect();
    let line = h.get_by_label("2 files in 2 folders").rect();
    assert!(line.top() >= name.bottom() - 1.0 && line.top() - name.bottom() < 12.0, "right under the name: {name:?} / {line:?}");
    assert_eq!(h.query_all_by_label("2 files in 2 folders").count(), 1, "said once, not lower down too");
}

#[test]
fn kittest_v3_wrap_title_and_action_rows_wrap_on_a_tiny_screen() {
    // Tiny screens need not be good, but nothing may be silently cut off (FEEDBACK 3): every named
    // thing on the page, the title row's chips and the Keep button included, ends inside the screen.
    for w in [420.0, 320.0] {
        let mut h = page(&nine());
        resize(&mut h, w);
        for n in h.query_all_by_label_contains("") {
            let r = n.rect();
            assert!(r.width() > 4000.0 || r.right() <= w + 0.5, "{w} px: {:?} ends at {} (outside)", n.accesskit_node().label(), r.right());
        }
        assert!(h.query_all_by_label_contains("frees ").count() > 0, "the chips are still there");
        assert_inside(&h, w, &format!("tiny {w} px"));
    }
}

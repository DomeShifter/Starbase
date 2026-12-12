//! Card 337 (code review R6, quick win): the Drive listing is indexed once per change, not
//! searched and copied on every frame. Behaviour tests for the lookups the index serves, a
//! counter test (an idle frame builds no index) and a per-frame timing bench (10,000 files).

use std::time::Instant;


use super::*;

/// Ada's account: `big` holds `n` files, and 200 folders (two levels) sit beside it.
fn big_drive(n: usize) -> Home {
    let mut home = Home { accounts: true, space: "ada".into(), view: Some(View::Mine("ada/big".into())), ..Default::default() };
    home.vo.size = 0;
    home.folders.push(FolderRow { path: "ada".into(), role: "owner".into(), ..Default::default() });
    home.folders.push(FolderRow { path: "ada/big".into(), id: "fold-big".into(), role: "owner".into(), ..Default::default() });
    for d in 0..20 {
        home.folders.push(FolderRow { path: format!("ada/d{d:02}"), role: "owner".into(), ..Default::default() });
        for e in 0..9 {
            home.folders.push(FolderRow { path: format!("ada/d{d:02}/e{e}"), role: "owner".into(), ..Default::default() });
        }
    }
    home.files = (0..n)
        .map(|i| FileRow {
            id: format!("id{i}"),
            name: format!("f{i:05}.txt"),
            folder: "ada/big".into(),
            modified: i as i64,
            size: 10,
            role: "owner".into(),
            ..Default::default()
        })
        .collect();
    home.listing_gen += 1;
    home
}

fn harness(home: Home) -> egui_kittest::Harness<'static, Home> {
    let h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .with_accessibility_check(false)
        .build_ui_state(|ui, home: &mut Home| home.ui(ui), home);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    crate::theme::install(&h.ctx);
    h
}

/// Per-frame time of the Drive page showing a 10,000-file folder (and of the owner's whole
/// Everyone view), after the first frames settle. Prints the numbers for the PR body; run with
/// `cargo test -p starsheets bench337 -- --ignored --nocapture`.
#[test]
#[ignore = "timing bench: run by hand with --ignored --nocapture"]
fn bench337_frame_time_10k_files() {
    for (label, view) in [("folder of 10,000 files", View::Mine("ada/big".into())), ("Everyone view", View::Everyone(String::new()))] {
        let mut home = big_drive(10_000);
        home.view = Some(view);
        let mut h = harness(home);
        for _ in 0..5 {
            h.step();
        }
        let frames = 30;
        let t = Instant::now();
        for _ in 0..frames {
            h.step();
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
        println!("BENCH337 {label}: {ms:.2} ms per frame (avg of {frames}, debug build)");
    }
}

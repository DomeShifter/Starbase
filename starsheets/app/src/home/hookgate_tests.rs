//! Card 339 step 2: the test hook's snapshots are built only while a test or kit is attached.
//! A counter test (a normal user's frame builds none), the attached path still fills the snapshot,
//! and a per-frame timing bench (10,000 files, detached vs attached).

use std::time::Instant;

use super::*;

/// Ada's Drive folder `big` with `n` files.
fn drive(n: usize) -> Home {
    let mut home = Home { accounts: true, space: "ada".into(), view: Some(View::Mine("ada/big".into())), ..Default::default() };
    home.vo.size = 0;
    home.folders.push(FolderRow { path: "ada".into(), role: "owner".into(), ..Default::default() });
    home.folders.push(FolderRow { path: "ada/big".into(), id: "fold-big".into(), role: "owner".into(), ..Default::default() });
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
        .build_ui_state(|ui, home: &mut Home| home.frame_for_test(ui), home);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    crate::theme::install(&h.ctx);
    h
}

/// With no test attached, a frame builds no snapshot (a normal user pays nothing).
#[test]
fn a_frame_with_no_test_attached_builds_zero_snapshots() {
    crate::hookgate::detach();
    assert!(!crate::hookgate::on());
    let mut h = harness(drive(50));
    let before = crate::hookgate::built_count();
    for _ in 0..10 {
        h.step();
    }
    assert_eq!(crate::hookgate::built_count() - before, 0, "snapshots built with nothing attached");
    assert!(h.state().head_shown.as_object().is_none_or(|o| o.is_empty()), "head snapshot filled with nothing attached");
}

/// Attached (the kittest default, and `?test` in the browser): the same state is there as before.
#[test]
fn a_frame_with_a_test_attached_still_builds_its_snapshot() {
    assert!(crate::hookgate::on(), "kittests start attached");
    let mut h = harness(drive(50));
    let before = crate::hookgate::built_count();
    for _ in 0..10 {
        h.step();
    }
    assert!(crate::hookgate::built_count() > before, "no snapshot built while attached");
    let head = &h.state().head_shown;
    assert_eq!(head["title"], "big");
    assert!(head["count"].as_str().is_some_and(|c| c.contains("50")), "count line: {head}");
}

/// Per-frame time of the Drive page with 10,000 files, detached vs attached. Prints for the PR
/// body; run with `cargo test -p starsheets bench339 -- --ignored --nocapture`.
#[test]
#[ignore = "timing bench: run by hand with --ignored --nocapture"]
fn bench339_frame_time_10k_files() {
    for attached in [false, true, false, true] {
        if attached {
            crate::hookgate::attach();
        } else {
            crate::hookgate::detach();
        }
        let mut h = harness(drive(10_000));
        for _ in 0..5 {
            h.step();
        }
        let frames = 60;
        let t = Instant::now();
        for _ in 0..frames {
            h.step();
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
        println!("BENCH339 attached={attached}: {ms:.3} ms per frame (avg of {frames}, test profile)");
    }
}

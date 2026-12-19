//! Card 328 slice 2a: where the time goes when the slow sheet (many formatting-only cells) opens,
//! split into the steps the web app runs on a file reply (files.rs `Reply::Opened`): read the
//! file, of which storing the cells, the engine's open command, the host recalc, after_engine,
//! then the first frames (layout). Plus the cell store's meter. A made-up copy of the sheet's
//! shape only (starsheets_sync::slowsheet), never James's file.
//!
//! Timing, so ignored in normal runs. Run it in release on an idle box:
//! `cargo test --release -p starsheets --bin starsheets slowsheet_profile -- --ignored --nocapture --test-threads 1`

use std::time::Instant;

use egui::vec2;
use egui_kittest::Harness;
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::Cell;
use gridcraft_engine::model::store::CellStore;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;
use starsheets_sync::slowsheet;

const ROWS: u32 = 50_500;
const RUNS: usize = 7;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn report(name: &str, v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let (lo, hi) = (v[v.len() / 4], v[v.len() * 3 / 4]);
    println!(
        "PROFILE328 {name:<22} median {:>8.1} ms  IQR {lo:.1}-{hi:.1}  min {:.1} max {:.1}  n={}",
        v[v.len() / 2],
        v[0],
        v[v.len() - 1],
        v.len()
    );
    v[v.len() / 2]
}

#[test]
#[ignore = "timing profile: run by hand in release (see the file's top)"]
fn slowsheet_profile() {
    let wb = slowsheet::shape(ROWS, 2000);
    let m = slowsheet::meter(&wb);
    assert_eq!(m.entries, ROWS as usize * 36 + 2000, "the meter counts every cell of the made-up sheet");
    assert_eq!(m.formatting_only, ROWS as usize * 36);
    let bytes = gridcraft_engine::io::save_bytes(&wb, "slow.xlsx").unwrap();
    println!(
        "PROFILE328 file {} bytes; {} entries ({} formatting only); store estimate {} bytes = {:.1} per entry; size_of Cell {}",
        bytes.len(),
        m.entries,
        m.formatting_only,
        m.bytes,
        m.bytes as f64 / m.entries as f64,
        std::mem::size_of::<Cell>()
    );
    let cells: Vec<Vec<(CellRef, Cell)>> = wb.sheets.iter().map(|sh| sh.cells.iter().map(|(p, c)| (p, c.clone())).collect()).collect();
    drop(wb);

    let names = [
        "read (open_bytes)",
        "  store inserts",
        "  drop workbook",
        "base64",
        "file.open command",
        "from_host_recalc",
        "after_engine",
        "frame 1",
        "frame 2",
        "frame 3",
    ];
    let mut t: Vec<Vec<f64>> = vec![Vec::new(); names.len()];
    for _ in 0..RUNS {
        // 1. The read the open command does, alone.
        let s0 = Instant::now();
        let (read, _) = gridcraft_engine::io::open_bytes("slow.xlsx", &bytes).unwrap();
        t[0].push(ms(s0));
        assert_eq!(slowsheet::meter(&read), m, "read back every cell");
        // 1a. Of the read: putting the same cells into an empty store, in reading order.
        let s0 = Instant::now();
        let stores: Vec<CellStore> = cells
            .iter()
            .map(|list| {
                let mut st = CellStore::new();
                for (p, c) in list {
                    st.set(*p, c.clone());
                }
                st
            })
            .collect();
        t[1].push(ms(s0));
        assert_eq!(stores.iter().map(CellStore::len).sum::<usize>(), m.entries);
        drop(stores);
        let s0 = Instant::now();
        drop(read);
        t[2].push(ms(s0));

        // 2. What files.rs does on Reply::Opened, step by step, then the first frames.
        let mut session = Session::new();
        session.new_workbook();
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
            |ui, app: &mut SheetApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            SheetApp::new(session, Services::default()),
        );
        h.run_steps(2);
        let app = h.state_mut();
        let s0 = Instant::now();
        let b64 = gridcraft_engine::io::base64_encode(&bytes);
        t[3].push(ms(s0));
        let s0 = Instant::now();
        app.run("file.open", json!({ "name": "slow.xlsx", "base64": b64 })).unwrap();
        t[4].push(ms(s0));
        let s0 = Instant::now();
        starsheets_sync::from_host_recalc(&mut app.session);
        t[5].push(ms(s0));
        let s0 = Instant::now();
        if let Some(d) = app.session.active_mut() {
            d.saved = d.wb.clone();
        }
        app.after_engine();
        t[6].push(ms(s0));
        assert_eq!(slowsheet::meter(&app.session.active().unwrap().wb), m, "the open document holds every cell");
        for slot in t.iter_mut().skip(7) {
            let s0 = Instant::now();
            h.step();
            slot.push(ms(s0));
        }
        assert_eq!(h.state().session.active().unwrap().wb.sheets[0].name, "Big", "the frames drew the slow sheet");
    }
    let mut total = 0.0;
    for (i, (name, v)) in names.iter().zip(&mut t).enumerate() {
        let med = report(name, v);
        if !matches!(i, 1 | 2) {
            total += med;
        }
    }
    println!("PROFILE328 open path total (medians, read counted once inside file.open: minus read) {:.1} ms", total - t[0][RUNS / 2]);
}

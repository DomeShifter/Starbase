//! Card 328 slice 2b: where the opening parse goes, split by stage. Slice 2a measured the slow
//! sheet's open (read 924 ms of 1088 ms, storing cells ~187 ms of that); this splits the read.
//!
//! The reader (the engine fork's xlsx crate) has no timers, so each stage is run here on the same
//! bytes with the same library calls the reader makes, and what is left over is printed as the
//! "rest" (the reader's own bookkeeping: style lookup, row assembly, the other parts). The sheet is
//! the made-up one of `starsheets_sync::slowsheet` (never James's file). A second part times
//! 100k cells of each kind (formatting only / number / text / formula) to get a cost per cell kind
//! (value conversion, formula text parsing), and a third counts the allocations of one open.
//!
//! Timing, so ignored in normal runs. Run it in release on an idle box:
//! `cargo test --release -p starsheets --bin starsheets slowsheet_parse_profile -- --ignored --nocapture --test-threads 1`

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use gridcraft_engine::core::{CellRef, Value};
use gridcraft_engine::model::store::CellStore;
use gridcraft_engine::model::{Cell, Formula, Sheet, StyleId, Workbook};
use quick_xml::Reader;
use quick_xml::events::Event;
use starsheets_sync::slowsheet;

const ROWS: u32 = 50_500;
const RUNS: usize = 12;

/// Counts allocations while `COUNTING` is set (one open, never the timed runs).
struct Counting;
static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards to the system allocator unchanged; only adds relaxed counters.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(l.size(), Ordering::Relaxed);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(n.saturating_sub(l.size()), Ordering::Relaxed);
        }
        unsafe { System.realloc(p, l, n) }
    }
}
#[global_allocator]
static A: Counting = Counting;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// Median and quartiles of `v` (sorted in place).
fn stats(v: &mut [f64]) -> (f64, f64, f64) {
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2], v[v.len() / 4], v[v.len() * 3 / 4])
}

fn line(name: &str, v: &mut [f64]) -> f64 {
    let (med, lo, hi) = stats(v);
    println!("PARSE328 {name:<44} median {med:>8.1} ms  IQR {lo:.1}-{hi:.1}  n={}", v.len());
    med
}

fn timed<T>(v: &mut Vec<f64>, f: impl FnOnce() -> T) -> T {
    let s = Instant::now();
    let out = f();
    v.push(ms(s));
    out
}

/// The same reader set-up as the engine's xlsx parser (`xml::parse_inner`).
fn reader(data: &[u8]) -> Reader<&[u8]> {
    let mut r = Reader::from_reader(data);
    let cfg = r.config_mut();
    cfg.check_end_names = false;
    cfg.allow_unmatched_ends = true;
    cfg.allow_dangling_amp = true;
    cfg.trim_text_start = false;
    cfg.trim_text_end = false;
    r
}

/// Tokenising only: every event read and dropped. Returns the event count.
fn tokenise(data: &[u8]) -> usize {
    let mut r = reader(data);
    let mut buf = Vec::new();
    let mut n = 0;
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => n += 1,
        }
        buf.clear();
    }
    n
}

/// Tokenising plus what the reader does with a plain formatting-only `<c r= s=/>`: walks the
/// attributes and copies both values (the engine's `BareCell::parse`). Returns the cell count.
fn tokenise_cells(data: &[u8]) -> usize {
    let mut r = reader(data);
    let mut buf = Vec::new();
    let mut cells = 0;
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Empty(e)) if e.name().as_ref() == b"c" => {
                let mut rs = [0u8; 15];
                let mut ss = [0u8; 15];
                for a in e.attributes().with_checks(false).flatten() {
                    let v: &[u8] = &a.value;
                    let n = v.len().min(15);
                    match a.key.as_ref() {
                        b"r" => rs[..n].copy_from_slice(&v[..n]),
                        b"s" => ss[..n].copy_from_slice(&v[..n]),
                        _ => {}
                    }
                }
                std::hint::black_box((rs, ss));
                cells += 1;
            }
            Ok(_) => {}
        }
        buf.clear();
    }
    cells
}

/// Every `r="..."` value of the cells, for timing the A1 parse alone.
fn cell_refs(data: &[u8]) -> Vec<String> {
    let mut r = reader(data);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Empty(e)) if e.name().as_ref() == b"c" => {
                for a in e.attributes().with_checks(false).flatten() {
                    if a.key.as_ref() == b"r" {
                        out.push(String::from_utf8_lossy(&a.value).into_owned());
                    }
                }
            }
            Ok(_) => {}
        }
        buf.clear();
    }
    out
}

/// Every part of the package, inflated; (name, compressed, uncompressed, bytes).
fn parts(bytes: &[u8]) -> Vec<(String, u64, u64, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut d = Vec::new();
        f.read_to_end(&mut d).unwrap();
        out.push((f.name().to_string(), f.compressed_size(), f.size(), d));
    }
    out
}

fn open_ms(name: &str, bytes: &[u8]) -> f64 {
    let s = Instant::now();
    let (wb, _) = gridcraft_engine::io::open_bytes(name, bytes).unwrap();
    let t = ms(s);
    drop(wb);
    t
}

/// A workbook of `n` cells of one kind in column A..: `kind` 0 formatting only, 1 number, 2 text, 3 formula.
fn kind_workbook(kind: u8, n: u32) -> Workbook {
    let mut wb = Workbook::new();
    let st = wb.styles.derive(StyleId::default(), |s| s.font.size = 9.0);
    let mut sh = Sheet::new("Kind");
    for i in 0..n {
        let pos = CellRef::new(i / 20, i % 20);
        let cell = match kind {
            0 => Cell { style: st, ..Cell::default() },
            1 => Cell { value: Value::Number(f64::from(i) + 0.5), style: st, ..Cell::default() },
            2 => Cell { value: Value::text(format!("text {i}")), style: st, ..Cell::default() },
            _ => {
                let mut c = Cell::formula(Formula::new(&format!("=A{}+1", i / 20 + 1)));
                c.style = st;
                c
            }
        };
        sh.cells.set(pos, cell);
    }
    wb.sheets[0] = std::sync::Arc::new(sh);
    wb
}

#[test]
#[ignore = "timing profile: run by hand in release (see the file's top)"]
fn slowsheet_parse_profile() {
    let wb = slowsheet::shape(ROWS, 2000);
    let m = slowsheet::meter(&wb);
    let bytes = gridcraft_engine::io::save_bytes(&wb, "slow.xlsx").unwrap();
    let cells: Vec<Vec<(CellRef, Cell)>> = wb.sheets.iter().map(|sh| sh.cells.iter().map(|(p, c)| (p, c.clone())).collect()).collect();
    drop(wb);

    // The package: which parts exist and how big they are.
    let all = parts(&bytes);
    for (name, c, u, _) in &all {
        println!("PARSE328 part {name:<32} {c:>10} B packed {u:>11} B unpacked");
    }
    let big = all.iter().max_by_key(|p| p.2).unwrap();
    println!("PARSE328 file {} B; {} entries; biggest part {} ({} B)", bytes.len(), m.entries, big.0, big.2);
    let refs = cell_refs(&big.3);
    assert!(refs.len() >= ROWS as usize * 36, "the biggest part is the slow sheet: {} cells", refs.len());
    assert_eq!(tokenise_cells(&big.3), refs.len(), "both scans see every cell of the sheet part");

    let mut t_inflate = Vec::new();
    let mut t_tok = Vec::new();
    let mut t_tokc = Vec::new();
    let mut t_ref = Vec::new();
    let mut t_store = Vec::new();
    let mut t_small = Vec::new();
    let mut t_open = Vec::new();
    for _ in 0..RUNS {
        timed(&mut t_inflate, || std::hint::black_box(parts(&bytes)));
        timed(&mut t_tok, || std::hint::black_box(tokenise(&big.3)));
        let n = timed(&mut t_tokc, || tokenise_cells(&big.3));
        assert_eq!(n, refs.len());
        let parsed = timed(&mut t_ref, || refs.iter().filter(|r| CellRef::parse(r).is_some()).count());
        assert_eq!(parsed, refs.len(), "every made-up reference parses (the A1 parse is not skipped)");
        timed(&mut t_small, || {
            for p in all.iter().filter(|p| p.0 != big.0 && p.0.ends_with(".xml")) {
                std::hint::black_box(tokenise(&p.3));
            }
        });
        let stores = timed(&mut t_store, || {
            cells
                .iter()
                .map(|list| {
                    let mut st = CellStore::new();
                    for (p, c) in list {
                        st.set(*p, c.clone());
                    }
                    st
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(stores.iter().map(CellStore::len).sum::<usize>(), m.entries);
        drop(stores);
        t_open.push(open_ms("slow.xlsx", &bytes));
    }
    let inflate = line("A inflate all parts (zip)", &mut t_inflate);
    let tok = line("B tokenise slow sheet part (events only)", &mut t_tok);
    let tokc = line("C  = B + read both attributes of each cell", &mut t_tokc);
    let aref = line("D A1 reference parse of every cell", &mut t_ref);
    let small = line("E tokenise the other xml parts", &mut t_small);
    let store = line("F store inserts (reading order, cloned cells)", &mut t_store);
    let open = line("TOTAL open_bytes (whole read)", &mut t_open);
    let named = inflate + tokc + aref + small + store;
    println!(
        "PARSE328 share of open_bytes: inflate {:.0}%  tokenise+attrs {:.0}%  A1 parse {:.0}%  small parts {:.0}%  store {:.0}%  rest {:.0}% ({:.1} ms: style lookup, row/cell dispatch, value conversion, sheet assembly)",
        100.0 * inflate / open,
        100.0 * tokc / open,
        100.0 * aref / open,
        100.0 * small / open,
        100.0 * store / open,
        100.0 * (open - named) / open,
        open - named
    );

    // Cost per cell kind: 100k cells of one kind each, whole open_bytes, per cell.
    const N: u32 = 100_000;
    let mut per_kind = Vec::new();
    for (kind, label) in [(0u8, "formatting only"), (1, "number"), (2, "text"), (3, "formula")] {
        let wb = kind_workbook(kind, N);
        let b = gridcraft_engine::io::save_bytes(&wb, "kind.xlsx").unwrap();
        assert_eq!(wb.sheets[0].cells.len(), N as usize);
        drop(wb);
        let mut t: Vec<f64> = (0..RUNS).map(|_| open_ms("kind.xlsx", &b)).collect();
        let (med, lo, hi) = stats(&mut t);
        println!(
            "PARSE328 {label:<16} 100k cells: median {med:>7.1} ms  IQR {lo:.1}-{hi:.1}  = {:.0} ns per cell  ({} B file)",
            med * 1e6 / f64::from(N),
            b.len()
        );
        per_kind.push(med);
    }
    println!(
        "PARSE328 extra over a formatting-only cell (ns): number {:.0}  text {:.0}  formula {:.0}",
        (per_kind[1] - per_kind[0]) * 1e6 / f64::from(N),
        (per_kind[2] - per_kind[0]) * 1e6 / f64::from(N),
        (per_kind[3] - per_kind[0]) * 1e6 / f64::from(N)
    );

    // Allocations of one open of the slow sheet.
    ALLOCS.store(0, Ordering::Relaxed);
    ALLOC_BYTES.store(0, Ordering::Relaxed);
    COUNTING.store(true, Ordering::Relaxed);
    let (read, _) = gridcraft_engine::io::open_bytes("slow.xlsx", &bytes).unwrap();
    COUNTING.store(false, Ordering::Relaxed);
    let (n, b) = (ALLOCS.load(Ordering::Relaxed), ALLOC_BYTES.load(Ordering::Relaxed));
    println!(
        "PARSE328 allocations in one open: {n} calls, {:.0} MB requested ({:.2} per cell, {:.0} B per cell)",
        b as f64 / 1e6,
        n as f64 / m.entries as f64,
        b as f64 / m.entries as f64
    );
    assert_eq!(slowsheet::meter(&read), m, "the counted open read every cell");
    // Card 328 slice 2c-A brought one open to 289,760 allocations (from 746,254): never more.
    assert!(n <= 289_760, "one open made {n} allocations, more than 289,760");
}

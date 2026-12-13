//! Card 312 P3.4: bytes and server time at 100k pictures for search, Favourites and Select all, the old
//! way (the whole list, as All photos fetched it) and the new (months, the narrowed list, ids). Prints `P34-BYTES`.

use super::*;
use std::time::Instant;

fn library() -> Entry {
    let mut e = Entry::empty();
    for i in 0..100_000i64 {
        let (y, m) = (2016 + i / 10_000, 1 + (i / 834) % 12);
        let taken = format!("{y}-{m:02}-{:02}T{:02}:{:02}:00", 1 + i % 28, i % 24, i % 60);
        let v = json!({"id": format!("id{i:06}"), "pid": i, "name": format!("IMG_{i:06}.jpg"), "folder": format!("ada/Photos/{y}"), "media": "image/jpeg", "size": 2_400_000, "modified": 1_600_000_000 + i, "state": "ready", "v": format!("{:016x}", i * 7919), "edited": false, "taken": taken, "width": 4032, "height": 3024, "orientation": 1, "starred": i % 50 == 0, "labels": [], "camera": "Phone X", "th": "3PcNNYSGeIh4eHeEd4d4eIh4h4Bw"});
        e.pics.insert(i, Pic::new(format!("ada/Photos/{y}/IMG_{i:06}.jpg"), &v));
    }
    e.n = 1;
    e
}

/// (bytes, ms) of the new way for one filter: month counts, then every month's rows (the worst case, all scrolled).
fn new_way(e: &mut Entry, f: &Filter) -> (usize, usize, u128, u128, usize) {
    let t = Instant::now();
    let counts = if f.none() { month_counts_kept(e, 0) } else { month_counts_filtered(e, 0, f) };
    let counts_ms = t.elapsed().as_millis();
    let counts_bytes = counts.iter().map(|(m, n)| format!("{{\"m\":\"{m}\",\"n\":{n}}},").len()).sum::<usize>();
    let (mut first, mut all, mut rows, mut worst) = (0, 0, 0, 0u128);
    for (i, (m, _)) in counts.iter().enumerate() {
        let t = Instant::now();
        let (text, n) = month_json(e, "taken", true, m, 0, f);
        worst = worst.max(t.elapsed().as_millis());
        if i == 0 {
            first = text.len();
        }
        all += text.len();
        rows += n;
    }
    let _ = worst;
    (counts_bytes + first, counts_bytes + all, counts_ms, worst, rows)
}

#[test]
fn search_favourites_select_all_bytes_and_ms_at_100k() {
    let mut e = library();
    let t = Instant::now();
    let (full, n) = full_json(&e, "taken", true);
    let full_ms = t.elapsed().as_millis();
    assert_eq!(n, 100_000);
    println!("P34-BYTES old way (every case fetched the whole list): {} bytes, {full_ms} ms server", full.len());
    for (name, f) in [
        ("search 'img_01234' ", Filter { fav: false, q: "img_01234".into() }),
        ("search 'camera'    ", Filter { fav: false, q: "phone".into() }),
        ("search '2019'      ", Filter { fav: false, q: "2019".into() }),
        ("favourites (every 50th)", Filter { fav: true, q: String::new() }),
    ] {
        let (first, whole, counts_ms, worst_month_ms, rows) = new_way(&mut e, &f);
        let t = Instant::now();
        let ids: usize = e.pics.values().filter(|p| f.keeps(p)).count();
        let ids_ms = t.elapsed().as_millis();
        println!(
            "P34-BYTES new {name}: rows {rows}, counts+first month {first} bytes, counts+every month {whole} bytes, counts {counts_ms} ms, slowest month {worst_month_ms} ms, select-all ids {ids} ({} bytes, {ids_ms} ms)",
            ids * 15
        );
    }
    let t = Instant::now();
    let (_, ids) = ((), e.pics.values().map(|p| p.id.len()).sum::<usize>());
    println!("P34-BYTES new select all, no filter: 100000 ids ~{} bytes, {} ms", ids + 100_000 * 3, t.elapsed().as_millis());
}

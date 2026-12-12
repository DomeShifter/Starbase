//! Card 341 (R14): Albums no longer slow down as the library grows. Each test runs the OLD code
//! (kept here verbatim as the reference) and the new code on the same generated data, checks the
//! output is identical, and prints the time of each at 20k and 100k photos (`--nocapture`).

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use super::albums::{Seen, add_new, rows_from};
use super::index::{Index, Row};
use super::tmp;

/// A small fixed random stream (no new crate): the same data on every run.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

/// Album create before card 341 (albums.rs `create`, verbatim but for the cap and check).
fn old_create(ids: &[&str], cap: usize, ok: impl Fn(&str) -> bool) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for f in ids.iter().copied() {
        if files.len() < cap && !files.iter().any(|x| x == f) && ok(f) {
            files.push(f.to_string());
        }
    }
    files
}

/// Album add before card 341 (albums.rs `change`, "add", verbatim but for the cap and check).
fn old_add(mut files: Vec<String>, ids: &[String], cap: usize, ok: impl Fn(&str) -> bool) -> (Vec<String>, Vec<String>, usize) {
    let mut added = 0;
    let mut changed = Vec::new();
    let have: HashSet<String> = files.iter().cloned().collect();
    for f in ids.iter().filter(|f| !have.contains(*f)) {
        if ok(f) && files.len() < cap && !files[files.len().saturating_sub(added)..].contains(f) {
            files.push(f.clone());
            changed.push(f.clone());
            added += 1;
        }
    }
    (files, changed, added)
}

/// `n` ids with ~1 in 5 repeated, and a check that turns ~1 in 7 away.
fn ids(n: usize, seed: u64) -> Vec<String> {
    let mut r = Lcg(seed);
    (0..n).map(|_| format!("{:012x}", r.next() % (n as u64 * 4 / 5).max(1))).collect()
}
fn ok(f: &str) -> bool {
    !f.ends_with('7')
}

#[test]
fn add_new_matches_the_old_create_and_add() {
    // Small cases first: the cap, an empty list, everything a repeat, nothing allowed.
    for (n, cap, seed) in [(0, 5, 1), (40, 5, 2), (40, 1000, 3), (300, 100, 4), (2000, 2000, 5), (2000, 50_000, 6)] {
        let all = ids(n, seed);
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        let mut files = Vec::new();
        add_new(&mut files, refs.iter().copied(), cap, ok);
        assert_eq!(files, old_create(&refs, cap, ok), "create n={n} cap={cap}");
        // Add more to an album that already holds some of them.
        let more = ids(n, seed + 100);
        let mut grown = files.clone();
        let changed = add_new(&mut grown, more.iter().map(String::as_str), cap, ok);
        let (want, want_changed, want_added) = old_add(files.clone(), &more, cap, ok);
        assert_eq!((&grown, &changed, changed.len()), (&want, &want_changed, want_added), "add n={n} cap={cap}");
    }
    let mut none = vec!["a".to_string()];
    assert!(add_new(&mut none, ["b", "c"], 10, |_| false).is_empty());
    assert_eq!(none, ["a"]);

    // Timing at the design size (James: 100,000 photos), with the real 20k album cap.
    for n in [20_000, 100_000] {
        let all = ids(n, 7);
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        let t = Instant::now();
        let old = old_create(&refs, 20_000, ok);
        let old_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let mut new = Vec::new();
        add_new(&mut new, refs.iter().copied(), 20_000, ok);
        let new_ms = t.elapsed().as_secs_f64() * 1e3;
        assert_eq!(new, old);
        eprintln!("card341 create {n} ids: old {old_ms:.1} ms, new {new_ms:.1} ms");
        let start: Vec<String> = old.iter().take(10_000).cloned().collect();
        let more = ids(n, 8);
        let t = Instant::now();
        let want = old_add(start.clone(), &more, 20_000, ok);
        let old_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let mut got = start;
        let changed = add_new(&mut got, more.iter().map(String::as_str), 20_000, ok);
        let new_ms = t.elapsed().as_secs_f64() * 1e3;
        assert_eq!((got, changed.len()), (want.0, want.2));
        eprintln!("card341 add {n} ids to 10k: old {old_ms:.1} ms, new {new_ms:.1} ms");
    }
}

/// `n` rows in a real index file, written in one transaction (the scanner would take hours).
fn seeded(n: usize) -> (Index, std::path::PathBuf) {
    let dir = tmp(&format!("albums-speed-{n}"));
    let path = dir.join("photos.db");
    // Made by the real code, then closed: it holds the file in EXCLUSIVE mode while open.
    drop(Index::open(&path).unwrap());
    let mut c = rusqlite::Connection::open(&path).unwrap();
    let tx = c.transaction().unwrap();
    {
        let mut s = tx
            .prepare(
                "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, taken, hash) VALUES (?1, ?2, ?3, 1, 1, 'image', 1, ?4, ?5)",
            )
            .unwrap();
        let mut r = Lcg(n as u64);
        for i in 0..n {
            let folder = format!("ann/Camera/{}", i % 60);
            let taken =
                (!r.next().is_multiple_of(9)).then(|| format!("20{:02}:{:02}:{:02} 10:00:00", r.next() % 25, 1 + r.next() % 12, 1 + r.next() % 28));
            s.execute(rusqlite::params![format!("{folder}/img{i}.jpg"), folder, format!("img{i}.jpg"), taken, format!("{i:x}")]).unwrap();
        }
    }
    tx.commit().unwrap();
    drop(c);
    (Index::open(&path).unwrap(), dir)
}

fn map_of(idx: &Index) -> HashMap<String, Row> {
    idx.in_folder("", true).unwrap().into_iter().map(|r| (r.path.clone(), r)).collect()
}

fn key(rows: &[(String, Row, bool)]) -> Vec<(String, String, bool)> {
    rows.iter().map(|(id, r, g)| (id.clone(), r.path.clone(), *g)).collect()
}

#[test]
fn album_list_reads_the_index_once_with_the_same_cards() {
    const ALBUMS: usize = 20;
    for n in [20_000, 100_000] {
        let (idx, dir) = seeded(n);
        let mut r = Lcg(3);
        // Albums of 10 to 2,000 pictures, some ids repeated, some paths no longer in the index.
        let albums: Vec<Vec<Seen>> = (0..ALBUMS)
            .map(|_| {
                let k = 10 + (r.next() as usize % 2000);
                (0..k)
                    .map(|_| {
                        let i = r.next() as usize % (n + n / 50);
                        (format!("id{i}"), format!("ann/Camera/{}/img{i}.jpg", i % 60), i.is_multiple_of(3))
                    })
                    .collect()
            })
            .collect();
        // Before: the index read again for every album (`rows_of` per album in `list_albums`).
        let t = Instant::now();
        let old: Vec<_> = albums.iter().map(|vis| key(&rows_from(&map_of(&idx), vis.clone()))).collect();
        let old_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let by_path = map_of(&idx);
        let new: Vec<_> = albums.iter().map(|vis| key(&rows_from(&by_path, vis.clone()))).collect();
        let new_ms = t.elapsed().as_secs_f64() * 1e3;
        assert_eq!(old, new, "n={n}");
        assert!(new.iter().any(|a| !a.is_empty()) && new.iter().map(Vec::len).sum::<usize>() > ALBUMS * 10, "the albums found pictures");
        eprintln!("card341 album list, {ALBUMS} albums, {n} photos: old {old_ms:.0} ms, new {new_ms:.0} ms");
        drop(idx);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

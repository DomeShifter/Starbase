//! Card 312 P3 slice 2: one month of the timeline is answered from month buckets kept with the
//! list (made once per stamp, zone and order), not by sorting and scanning the whole list per
//! month. Property: on random libraries with random edits (adds, deletes, date edits, moves,
//! RAW pairs, bad dates), the kept answer is exactly the scan's answer, every month, every zone,
//! every order; plus the 100k cost, before and after.

use super::*;

/// A small fixed-seed random source (xorshift64*), so a failure names its seed and repeats.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len() as u64) as usize]
    }
}

/// File times around month edges (UTC) and the zones that move them across.
const TIMES: [i64; 8] = [
    1_711_929_570, // 2024-03-31 23:59:30
    1_711_929_630, // 2024-04-01 00:00:30
    1_702_641_600, // 2023-12-15 12:00
    1_704_067_190, // 2023-12-31 23:59:50
    1_704_067_210, // 2024-01-01 00:00:10
    1_710_072_000, // 2024-03-10 12:00
    0,             // no date
    1_709_251_200, // 2024-03-01 00:00:00
];
const ZONES: [i64; 6] = [0, 3600, -3600, 14 * 3600, -14 * 3600, 19_800];
const TAKEN: [Option<&str>; 9] = [
    None,
    Some("2024-03-31T23:59:59"),
    Some("2024-04-01T00:00:00"),
    Some("2023-12-15T10:00:00"),
    Some("2024-02-30T12:00:00"), // not a real date: still filed under 2024-02
    Some("2024-13-01T12:00:00"), // no such month: falls back to the file time
    Some("garbage"),
    Some("2024-03-10"),
    Some("2024-03-10T12:00:00"),
];

fn random_pic(r: &mut Rng, i: u64) -> Pic {
    let folder = *r.pick(&["ann/Trip", "ann/Other", "ann/Trip/Sub"]);
    // Few stems, so JPEGs and RAWs pair up (and two JPEGs of one stem race for the RAW).
    let stem = *r.pick(&["a", "b", "c", "d", "e", "IMG_1", "img_1"]);
    let (ext, media) = *r.pick(&[
        ("jpg", "image/jpeg"),
        ("JPG", "image/jpeg"),
        ("jpeg", "image/jpeg"),
        ("cr2", "image/x-raw"),
        ("png", "image/png"),
        ("mp4", "video/mp4"),
    ]);
    let name = format!("{stem}.{ext}");
    let modified = r.pick(&TIMES) + r.below(3) as i64 - 1;
    let taken = *r.pick(&TAKEN);
    let v = json!({"id": format!("id{i}"), "name": name, "folder": folder, "media": media, "size": 10 + i, "modified": modified, "state": "ready", "v": format!("v{i}"), "taken": taken, "starred": r.below(4) == 0});
    Pic::new(format!("{folder}/{name}#{i}"), &v)
}

/// Every month the scan sees, plus "" (No date) and a month with nothing in it.
fn months_to_ask(e: &Entry, tz: i64) -> Vec<String> {
    let mut m: Vec<String> = month_counts(e, tz).into_iter().map(|(m, _)| m).collect();
    m.push(String::new());
    m.push("1999-01".into());
    m
}

/// The kept answer equals the scan for every month in every zone and order; the kept counts equal the scanned ones.
fn check(e: &mut Entry, r: &mut Rng, why: &str) -> usize {
    let mut compared = 0;
    // A random subset of (zone, order) each time, asked in a random order, so a kept index is
    // reused across months and replaced when the zone or order changes.
    for _ in 0..4 {
        let tz = *r.pick(&ZONES);
        let (sort, desc) = *r.pick(&[("taken", true), ("taken", false), ("name", false), ("modified", true)]);
        assert_eq!(month_counts_kept(e, tz), month_counts(e, tz), "{why}: counts tz {tz}");
        let mut months = months_to_ask(e, tz);
        for i in (1..months.len()).rev() {
            months.swap(i, r.below(i as u64 + 1) as usize);
        }
        for m in months {
            let scan = rows_json(e, sort, desc, |p| month_of(p.taken.as_deref(), p.modified, tz) == m);
            let kept = month_json(e, sort, desc, &m, tz, &Filter::default());
            assert_eq!(kept, scan, "{why}: month {m:?} tz {tz} sort {sort} desc {desc}");
            compared += 1;
        }
    }
    compared
}

#[test]
fn kept_month_answers_equal_the_scan_on_random_libraries_with_random_edits() {
    let mut compared = 0;
    let mut rows_seen = 0;
    for seed in 1..=60u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut e = Entry::empty();
        let mut next = 0u64;
        for _ in 0..r.below(40) {
            e.pics.insert(next as i64, random_pic(&mut r, next));
            next += 1;
        }
        e.n = 1;
        compared += check(&mut e, &mut r, &format!("seed {seed} start"));
        for step in 0..12 {
            // One edit as the kept list sees it after `refresh`: rows changed and the stamp moved.
            let keys: Vec<i64> = e.pics.keys().copied().collect();
            match r.below(6) {
                0 => {
                    e.pics.insert(next as i64, random_pic(&mut r, next));
                    next += 1;
                }
                1 if !keys.is_empty() => {
                    e.pics.remove(r.pick(&keys)); // bin, lock, moved out of the library, unshared
                }
                2 if !keys.is_empty() => {
                    // A date edit: same row, new taken / file time.
                    let k = *r.pick(&keys);
                    let p = &e.pics[&k];
                    let mut v = p.value();
                    v["taken"] = json!(*r.pick(&TAKEN));
                    v["modified"] = json!(r.pick(&TIMES));
                    let path = p.path.clone();
                    e.pics.insert(k, Pic::new(path, &v));
                }
                3 if !keys.is_empty() => {
                    // A move (or restore into another folder): same row, new folder, so stacks can form or break.
                    let k = *r.pick(&keys);
                    let mut v = e.pics[&k].value();
                    let folder = *r.pick(&["ann/Trip", "ann/Other", "ann/Trip/Sub"]);
                    v["folder"] = json!(folder);
                    e.pics.insert(k, Pic::new(format!("{folder}/{}#{k}", v["name"].as_str().unwrap_or("")), &v));
                }
                4 if !keys.is_empty() => {
                    // The index reuses a freed rowid for a different picture.
                    let k = *r.pick(&keys);
                    e.pics.insert(k, random_pic(&mut r, next));
                    next += 1;
                }
                _ => {
                    // A rights change (lock/unlock, share): the stamp's perm part moves, rows may not.
                    e.perm += 1;
                }
            }
            e.n += 1;
            rows_seen += e.pics.len();
            compared += check(&mut e, &mut r, &format!("seed {seed} step {step}"));
        }
    }
    println!("MONTH-INDEX-PROPERTY compared {compared} month answers over {rows_seen} rows");
    assert!(compared > 5_000 && rows_seen > 5_000, "the property ran on real data: {compared} answers, {rows_seen} rows");
}

#[test]
fn a_kept_month_never_answers_from_an_older_stamp() {
    let mut e = Entry::empty();
    let mk = |taken: &str, i: i64| {
        Pic::new(
            format!("a/p{i}.jpg"),
            &json!({"id": format!("id{i}"), "name": format!("p{i}.jpg"), "folder": "a", "media": "image/jpeg", "size": 1, "modified": 5, "state": "ready", "v": "v", "taken": taken, "starred": false}),
        )
    };
    e.pics.insert(1, mk("2024-03-10T12:00:00", 1));
    e.n = 1;
    assert_eq!(month_json(&mut e, "taken", true, "2024-03", 0, &Filter::default()).1, 1);
    // Date edit moves p1 to April; the stamp moves with it.
    e.pics.insert(1, mk("2024-04-10T12:00:00", 1));
    e.n = 2;
    assert_eq!(month_json(&mut e, "taken", true, "2024-03", 0, &Filter::default()).1, 0, "March is empty after the date edit");
    assert_eq!(month_json(&mut e, "taken", true, "2024-04", 0, &Filter::default()).1, 1, "April has it");
    assert_eq!(month_counts_kept(&mut e, 0), vec![("2024-04".to_string(), 1)]);
}

/// The 100k design target: one month's answer, the old way (sort + scan the whole list) and from
/// the kept buckets (made once per stamp, then each month alone). Prints `MONTH-COST`.
#[test]
fn one_month_costs_its_own_rows_not_the_whole_list_100k() {
    let mut e = Entry::empty();
    for i in 0..100_000i64 {
        let (y, m) = (2016 + i / 10_000, 1 + (i / 834) % 12);
        let taken = format!("{y}-{m:02}-{:02}T{:02}:{:02}:00", 1 + i % 28, i % 24, i % 60);
        let v = json!({"id": format!("id{i:06}"), "name": format!("IMG_{i:06}.jpg"), "folder": format!("ada/Photos/{y}"), "media": "image/jpeg", "size": 2_400_000, "modified": 1_600_000_000 + i, "state": "ready", "v": format!("{i:x}"), "taken": taken, "width": 4032, "height": 3024, "starred": false});
        e.pics.insert(i, Pic::new(format!("ada/Photos/{y}/IMG_{i:06}.jpg"), &v));
    }
    e.n = 1;
    let months: Vec<String> = month_counts(&e, 0).into_iter().map(|(m, _)| m).collect();
    assert!(months.len() >= 100, "ten years of months: {}", months.len());
    let ask: Vec<&String> = months.iter().step_by(months.len() / 10).take(10).collect();
    let t = Instant::now();
    let mut scan_rows = 0;
    for m in &ask {
        scan_rows += rows_json(&e, "taken", true, |p| month_of(p.taken.as_deref(), p.modified, 0) == **m).1;
    }
    let before = t.elapsed() / ask.len() as u32;
    let t = Instant::now();
    let first = month_json(&mut e, "taken", true, ask[0], 0, &Filter::default());
    let build = t.elapsed();
    let t = Instant::now();
    let mut kept_rows = first.1;
    for m in &ask[1..] {
        kept_rows += month_json(&mut e, "taken", true, m, 0, &Filter::default()).1;
    }
    let after = t.elapsed() / (ask.len() - 1) as u32;
    assert_eq!(kept_rows, scan_rows, "same rows both ways");
    assert!(scan_rows > 5_000, "the months asked hold rows: {scan_rows}");
    let t = Instant::now();
    let c1 = month_counts(&e, 0);
    let counts_scan = t.elapsed();
    month_counts_kept(&mut e, 0);
    let t = Instant::now();
    assert_eq!(month_counts_kept(&mut e, 0), c1);
    let counts_kept = t.elapsed();
    println!(
        "MONTH-COST 100000 photos, {} months, {} rows in the 10 months asked: one month before (sort + scan whole list) {before:?}; after: buckets made once per stamp {build:?} (first month), then {after:?} per month; month counts scan {counts_scan:?} -> kept {counts_kept:?}",
        months.len(),
        scan_rows
    );
    assert!(after * 10 < before, "a kept month is over 10x cheaper than the scan: {after:?} vs {before:?}");
}

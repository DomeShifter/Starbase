//! Card 341 (P2-4): the Exact copies list costs a page, not the library, and reading it writes
//! nothing. The OLD route code (every row loaded, grouped in memory, swept on read) is kept here
//! as the reference: both run on the same seeded index and must give the same groups, order,
//! totals and hidden list. Timings print with `--nocapture`.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use super::dups_keep::{is_hidden, rank_group};
use super::dups_page::{Group, list};
use super::http::get;
use super::index::{Index, Row};
use super::routes::{PAGE, tag};
use super::tmp;

type Flat = Vec<(u64, String, Vec<String>, Vec<String>)>;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn hash_of(g: usize) -> String {
    format!("{:016x}{:048x}", (g as u64).wrapping_mul(0x9E3779B97F4A7C15), g)
}

/// The old route's grouping, verbatim but for taking its inputs: `rows` is every index row
/// (`library_rows` before the folder filter), `visible` the folder filter.
fn old_list(
    rows: Vec<Row>,
    mut visible: impl FnMut(&Row) -> bool,
    ids: &HashMap<String, String>,
    kept: &HashMap<String, HashSet<String>>,
    me: &str,
    (offset, h_off): (usize, usize),
) -> (u64, usize, Flat, usize, Flat) {
    let mut on: HashMap<String, bool> = HashMap::new();
    let rows: Vec<Row> = rows.into_iter().filter(|r| *on.entry(r.folder.clone()).or_insert_with(|| visible(r))).collect();
    let mut by: HashMap<String, Vec<&Row>> = HashMap::new();
    for r in &rows {
        if let (true, Some(h)) = (ids.contains_key(&r.path), r.hash.as_ref()) {
            by.entry(h.clone()).or_default().push(r);
        }
    }
    type G<'r> = (u64, String, Vec<&'r Row>, Vec<String>);
    let (mut groups, mut hidden): (Vec<G>, Vec<G>) = (Vec::new(), Vec::new());
    for (h, mut v) in by.into_iter().filter(|(_, v)| v.len() > 1) {
        let why = rank_group(&mut v, me);
        let gids: Vec<&str> = v.iter().map(|r| ids[&r.path].as_str()).collect();
        let g = (v[0].size * (v.len() as u64 - 1), h, v, why);
        if is_hidden(kept, tag(&g.1), &gids) { hidden.push(g) } else { groups.push(g) }
    }
    groups.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hidden.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let wasted = groups.iter().map(|g| g.0).sum();
    let total = groups.len();
    let flat = |g: G| (g.0, g.1, g.2.iter().map(|r| r.path.clone()).collect(), g.3);
    let page: Vec<_> = groups.into_iter().skip(offset).take(PAGE).map(flat).collect();
    let htotal = hidden.len();
    (wasted, total, page, htotal, hidden.into_iter().skip(h_off).take(PAGE).map(flat).collect())
}

fn flat(g: &[Group]) -> Flat {
    g.iter().map(|g| (g.wasted, g.hash.clone(), g.rows.iter().map(|r| r.path.clone()).collect(), g.why.clone())).collect()
}

const DIRS: [&str; 7] = ["ann/Camera", "ann/Trip", "ann/Phone Inbox", "ann/Locked", "ann/Gone", "bob/Pics", "ann/Shared"];

/// Seeds an index file: `groups` copy groups (2-4 copies across folders) and `singles` single
/// pictures; odd cases first. Returns the index and its folder.
fn seeded(name: &str, groups: usize, singles: usize) -> Index {
    let dir = tmp(name);
    let path = dir.join("photos.db");
    drop(Index::open(&path).unwrap());
    let mut c = rusqlite::Connection::open(&path).unwrap();
    let tx = c.transaction().unwrap();
    {
        let mut s = tx
            .prepare(
                "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, taken, make, hash, thumb) VALUES (?1, ?2, ?3, ?4, ?5, 'image/jpeg', ?6, ?7, ?8, ?9, ?10)",
            )
            .unwrap();
        let mut r = Lcg(groups as u64 + 7);
        let mut n = 0;
        let mut put = |g: usize, copy: usize, hash: Option<String>, size: u64, state: i64, r: &mut Lcg| {
            n += 1;
            let folder = DIRS[(g + copy * 3 + r.next() as usize % 2) % DIRS.len()];
            let (taken, make) =
                ((r.next().is_multiple_of(3)).then(|| "2020:01:01 10:00:00".to_string()), (r.next().is_multiple_of(4)).then(|| "Cam".to_string()));
            // Some copies with no thumb key (never made one yet).
            let thumb = (!r.next().is_multiple_of(5)).then(|| hash.clone()).flatten();
            // Every 50th group: no details, the LAST copy is the oldest, so the best copy is not the first row.
            let odd = g % 50 == 3 && hash.is_some() && size > 1000;
            let (taken, make, mtime) = if odd { (None, None, 5000 - copy as i64 * 100) } else { (taken, make, (r.next() % 1000) as i64) };
            s.execute(rusqlite::params![
                format!("{folder}/p{n}_{g}.jpg"),
                folder,
                format!("p{n}_{g}.jpg"),
                size as i64,
                mtime,
                state,
                taken,
                make,
                hash,
                thumb
            ])
            .unwrap();
        };
        for g in 0..groups {
            let copies = 2 + (r.next() % 3) as usize;
            let size = 1000 + (g as u64 % 400) * 10; // many groups tie on waste: order must break ties by hash
            for c in 0..copies {
                let state = if r.next().is_multiple_of(11) { 0 } else { 1 };
                // Every 50th group has copies of different size (a damaged index): ranked for real.
                let sz = if g % 50 == 3 { size + c as u64 * 500 } else { size };
                put(g, c, Some(hash_of(g)), sz, state, &mut r);
            }
        }
        for i in 0..singles {
            put(i, 0, Some(hash_of(1_000_000 + i)), 500 + i as u64 % 90, 1, &mut r);
        }
        // A picture with no hash yet, and one more with a hash shared only with a hidden folder.
        put(9, 0, None, 10, 0, &mut r);
    }
    tx.commit().unwrap();
    drop(c);
    Index::open(&path).unwrap()
}

/// Folders the caller has on, the paths she may see (not Gone, not Locked, not bob's), her keep-all marks.
fn inputs(ix: &Index) -> (HashMap<String, String>, HashSet<&'static str>) {
    let ids = ix
        .in_folder("", true)
        .unwrap()
        .into_iter()
        .filter(|r| !(r.folder.starts_with("ann/Gone") || r.folder.starts_with("ann/Locked") || r.folder.starts_with("bob/")))
        .map(|r| (r.path.clone(), format!("id-{}", r.id)))
        .collect();
    (ids, HashSet::from(["ann/Shared"]))
}

#[test]
fn same_groups_order_totals_and_hidden_as_the_old_route() {
    let ix = seeded("dups-page-eq", 700, 400);
    let (ids, off) = inputs(&ix);
    // Keep-all marks: group 5 fully marked (hidden), group 6 marked on one copy only (shown),
    // a mark for a group nobody has (never matters to the list).
    let all = ix.in_folder("", true).unwrap();
    let mut kept: HashMap<String, HashSet<String>> = HashMap::new();
    for g in (7usize..60).filter(|g| *g != 53) {
        let h = hash_of(g);
        let mine: HashSet<String> = all.iter().filter(|r| r.hash.as_deref() == Some(&h)).filter_map(|r| ids.get(&r.path).cloned()).collect();
        kept.insert(tag(&h).to_string(), mine);
    }
    let h6 = hash_of(6);
    let one = all.iter().find(|r| r.hash.as_deref() == Some(&h6)).and_then(|r| ids.get(&r.path)).cloned().into_iter().collect();
    kept.insert(tag(&h6).to_string(), one);
    kept.insert("ffffffffffffffff".into(), HashSet::from(["id-1".to_string()]));
    for me in ["ann", "bob", ""] {
        for pages in [(0, 0), (100, 0), (200, 0), (0, 100), (100, 100), (5000, 0)] {
            let want = old_list(ix.in_folder("", true).unwrap(), |r| !off.contains(r.folder.as_str()), &ids, &kept, me, pages);
            let got = list(&ix, |folder, _| !off.contains(folder), &ids, &kept, me, pages).unwrap();
            assert_eq!(got.wasted, want.0, "wasted {me} {pages:?}");
            assert_eq!(got.total, want.1, "total {me} {pages:?}");
            assert_eq!(flat(&got.groups), want.2, "page {me} {pages:?}");
            assert_eq!(got.hidden_total, want.3, "hidden total {me} {pages:?}");
            assert_eq!(flat(&got.hidden), want.4, "hidden page {me} {pages:?}");
        }
    }
    let l = list(&ix, |f, _| !off.contains(f), &ids, &kept, "ann", (0, 0)).unwrap();
    assert!(l.total > 150 && l.groups.len() == PAGE && l.hidden_total >= 3, "seed too small to prove paging: {} {}", l.total, l.hidden_total);
    // Odd cases really are in the data: a copy with no thumb, a group over several folders.
    assert!(l.groups.iter().any(|g| g.rows.iter().any(|r| r.thumb.is_none())));
    assert!(l.groups.iter().any(|g| g.rows.iter().any(|r| r.size != g.rows[0].size)), "no mixed-size group on the page");
    assert!(l.groups.iter().any(|g| g.rows.iter().map(|r| &r.folder).collect::<HashSet<_>>().len() > 1));
}

#[test]
fn a_page_costs_the_page_not_the_library() {
    for n in [20_000usize, 100_000] {
        let ix = seeded(&format!("dups-page-{n}"), n / 50, n);
        let (ids, off) = inputs(&ix);
        let kept = HashMap::new();
        let t = Instant::now();
        let want = old_list(ix.in_folder("", true).unwrap(), |r| !off.contains(r.folder.as_str()), &ids, &kept, "ann", (100, 0));
        let old = t.elapsed();
        let t = Instant::now();
        let got = list(&ix, |f, _| !off.contains(f), &ids, &kept, "ann", (100, 0)).unwrap();
        let new = t.elapsed();
        assert_eq!(flat(&got.groups), want.2);
        assert!(!got.groups.is_empty());
        println!("exact copies page, {n} photos: old {old:?}, new {new:?}");
    }
}

#[tokio::test]
async fn reading_the_list_changes_nothing_and_the_scan_sweeps() {
    use super::dups_keep::{keep_all, sweep_gone};
    let root = tmp("dups-page-get");
    let s = crate::store::Store { root: root.clone(), keep: 3, spaces: true };
    crate::auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let same = super::jpeg(&super::halves(60, 40));
    let files = ["ann/A/a.jpg", "ann/B/a.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &same).unwrap();
    }
    let _ = s.synced_index().unwrap();
    let app = super::dups_tests::app_of(root, s);
    assert_eq!(super::http::send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    super::dups_keep_tests::indexed(&app, &files).await;
    let svc = super::service(&app.store).unwrap();
    // A mark for a group no file has any more (what the old read swept).
    let stale = ["id-x".to_string(), "id-y".to_string()];
    svc.with_db(|ix| keep_all(ix, "ann", "ffffffffffffffff", &stale, true)).unwrap();
    let dump = || {
        svc.with_db(|ix| {
            let mut s = ix.conn().prepare("SELECT user, a, b FROM lookalike_dismissed ORDER BY 1, 2, 3").unwrap();
            let marks: Vec<(String, String, String)> = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().flatten().collect();
            let rows: Vec<String> = ix.in_folder("", true).unwrap().iter().map(|r| format!("{r:?}")).collect();
            (marks, rows)
        })
    };
    let before = dump();
    assert_eq!(before.0.len(), 2, "{before:?}");
    for _ in 0..3 {
        let g = get(&app, "/api/photos/duplicates", Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        assert_eq!(g.json["total"], 1, "{}", g.json);
        assert_eq!(g.json["groups"][0]["photos"].as_array().unwrap().len(), 2, "{}", g.json);
    }
    assert_eq!(dump(), before, "a GET changed the index");
    // The sweep (after a scan) is where the stale mark goes; a live group's marks stay.
    let live = svc.with_db(|ix| ix.in_folder("", true).unwrap()[0].hash.clone().unwrap());
    svc.with_db(|ix| keep_all(ix, "ann", tag(&live), &["id-1".to_string(), "id-2".to_string()], true)).unwrap();
    assert_eq!(svc.with_db(sweep_gone).unwrap(), 2);
    let after = dump();
    assert_eq!(after.0.len(), 2, "{after:?}");
    assert!(after.0.iter().all(|m| m.1 == format!("x:{}", tag(&live))), "{after:?}");
}

/// Two identical pictures, indexed, and a keep-all mark on their group.
async fn marked_pair(name: &str) -> (crate::Shared, std::sync::Arc<super::Photos>, String, [&'static str; 2]) {
    let root = tmp(name);
    let s = crate::store::Store { root: root.clone(), keep: 3, spaces: true };
    crate::auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let same = super::jpeg(&super::halves(60, 40));
    let files = ["ann/A/a.jpg", "ann/B/a.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &same).unwrap();
    }
    let _ = s.synced_index().unwrap();
    let app = super::dups_tests::app_of(root, s);
    assert_eq!(super::http::send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    super::dups_keep_tests::indexed(&app, &files).await;
    let svc = super::service(&app.store).unwrap();
    let hash = svc.with_db(|ix| ix.get(files[0]).unwrap().unwrap().hash.unwrap());
    svc.with_db(|ix| super::dups_keep::keep_all(ix, "ann", tag(&hash), &["id-1".to_string(), "id-2".to_string()], true)).unwrap();
    (app, svc, hash, files)
}

fn marks(svc: &super::Photos) -> i64 {
    svc.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM lookalike_dismissed", [], |r| r.get::<_, i64>(0))).unwrap()
}

/// Review round 1 blocker: a restore/rsync/remount gives every copy a new modified time with the
/// same content. The scan blanks their hashes until they are read again; the sweep right after the
/// scan must not take the group's mark for "no file has this content".
#[tokio::test]
async fn touching_every_copy_keeps_the_mark_through_a_full_scan() {
    let (app, svc, _hash, files) = marked_pair("dups-touch").await;
    let later = std::time::SystemTime::now() + Duration::from_secs(7200);
    for p in files {
        std::fs::File::options().write(true).open(app.store.full(p)).unwrap().set_modified(later).unwrap();
    }
    svc.full_scan();
    eprintln!("DBG {:?}", svc.with_db(|ix| ix.in_folder("", true).unwrap().iter().map(|r| (r.state as i64, r.hash.clone())).collect::<Vec<_>>()));
    assert_eq!(marks(&svc), 1, "the scan's sweep took the mark while the copies waited to be read");
    super::dups_keep_tests::indexed(&app, &files).await;
    svc.full_scan();
    assert_eq!(marks(&svc), 1, "the mark is lost once the copies are read again");
    let g = get(&app, "/api/photos/duplicates", Some("ann"), &[]).await;
    assert_eq!(g.json["total"], 0, "{}", g.json);
    assert_eq!(g.json["hidden_total"], 1, "{}", g.json);
}

/// While any picture waits to be read, no mark is swept, whatever the cause (the guard itself).
#[tokio::test]
async fn nothing_is_swept_while_a_picture_waits_to_be_read() {
    let (_app, svc, _hash, files) = marked_pair("dups-wait").await;
    svc.with_db(|ix| super::dups_keep::keep_all(ix, "ann", "ffffffffffffffff", &["x".to_string(), "y".to_string()], true)).unwrap();
    svc.with_db(|ix| ix.conn().execute("UPDATE photos SET state = 0, hash = NULL WHERE path = ?1", [files[0]])).unwrap();
    assert_eq!(svc.with_db(super::dups_keep::sweep_gone).unwrap(), 0);
    assert_eq!(marks(&svc), 4);
}

/// The scan's own clean-up (not the list) removes a stale mark; removing the call fails this.
#[tokio::test]
async fn a_full_scan_sweeps_a_mark_of_a_group_no_file_has() {
    let (_app, svc, _hash, _files) = marked_pair("dups-scan-sweep").await;
    svc.with_db(|ix| super::dups_keep::keep_all(ix, "ann", "ffffffffffffffff", &["x".to_string(), "y".to_string()], true)).unwrap();
    assert_eq!(marks(&svc), 4);
    svc.full_scan();
    assert_eq!(marks(&svc), 2, "the stale mark stayed after a full scan");
}

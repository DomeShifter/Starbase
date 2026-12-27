//! Card 257 timing: People actions on a big synthetic library (N faces on N/2 pictures), through
//! the real router. Not part of the normal run (ignored); before/after numbers for PRs:
//! PERF257=2000,20000,100000 cargo test --release -p starsheets-server perf257 -- --ignored --nocapture --test-threads=1

use super::http::send;
use super::*;
use crate::photos::faces::{self, Found};
use crate::{Shared, auth};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// 512-d unit vector: cluster centre `c` plus noise from `k`.
fn emb(c: usize, k: usize) -> Vec<f32> {
    let mut v: Vec<f32> = (0..512u64).map(|i| ((i.wrapping_mul(2654435761) ^ (c as u64).wrapping_mul(40503)) % 1000) as f32 / 1000.0 - 0.5).collect();
    for (i, x) in v.iter_mut().enumerate() {
        *x += 0.15 * (((k as u64 * 7919 + i as u64 * 104729) % 1000) as f32 / 1000.0 - 0.5);
    }
    let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter_mut().for_each(|x| *x /= l);
    v
}

async fn timed(app: &Shared, m: &str, uri: &str, body: Value, label: &str, n: usize) -> Value {
    let t = Instant::now();
    let b = if m == "GET" { String::new() } else { body.to_string() };
    let g = send(app, m, uri, Some("ada"), &[], &b).await;
    let took = ms(t);
    println!("PERF n={n} op={label} status={} ms={took:.1} bytes={}", g.status, g.json.to_string().len());
    g.json
}

async fn one_size(n: usize) -> bool {
    let root = tmp(&format!("perf257-{n}"));
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ada", "Ada", "adapassword").unwrap();
    std::fs::create_dir_all(s.full("ada/Pics/x.jpg").parent().unwrap()).unwrap();
    std::fs::write(s.full("ada/Pics/x.jpg"), jpeg(&halves(60, 40))).unwrap();
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ada/Pics", Some("ada"), &[], "").await.status, 200);
    let ph = service(&app.store).unwrap();
    let t = Instant::now();
    while ph.with_db(faces::thumb_paths).unwrap_or_default().is_empty() {
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Background work off: the regroup a change pokes is timed by hand below.
    ph.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let model = ph.face_model().to_string();
    let pics = n / 2;
    let t = Instant::now();
    let path = |k: usize| format!("ada/Pics/d{}/p{k}.jpg", k / 500);
    for k in 0..pics {
        if k % 500 == 0 {
            std::fs::create_dir_all(app.store.full(&path(k)).parent().unwrap()).unwrap();
        }
        std::fs::write(app.store.full(&path(k)), format!("x{k}")).unwrap();
    }
    app.store.synced_index().unwrap();
    // Layout: big person, small (50), large2, 200 named x10, then groups of 8 (90%) and loose.
    let big = 5000.min(n / 4);
    let large2 = n / 5;
    let mut seg: Vec<(char, usize, usize)> = vec![('p', 0, big), ('p', big, big + 50), ('p', big + 50, big + 50 + large2)];
    let mut at = big + 50 + large2;
    for _ in 0..200 {
        if at + 10 > n * 6 / 10 {
            break;
        }
        seg.push(('p', at, at + 10));
        at += 10;
    }
    let loose_from = n - n / 10;
    while at + 8 <= loose_from {
        seg.push(('g', at, at + 8));
        at += 8;
    }
    let mut cl = vec![0usize; n];
    for (si, &(_, a, b)) in seg.iter().enumerate() {
        cl[a..b].iter_mut().for_each(|c| *c = si);
    }
    for (i, c) in cl.iter_mut().enumerate().skip(at) {
        *c = 100_000 + i;
    }
    let (keys, gkeys) = ph
        .with_db(|ix| {
            let c = ix.conn();
            c.execute_batch("BEGIN")?;
            for k in 0..pics {
                let p = path(k);
                let (folder, name) = p.rsplit_once('/').unwrap();
                c.execute(
                    "INSERT INTO photos(path, folder, name, size, mtime_ns, media, hash, state) VALUES(?1, ?2, ?3, 8, 0, 'image', ?4, 1)",
                    rusqlite::params![p, folder, name, format!("h{k}")],
                )?;
                let found: Vec<Found> = (0..2)
                    .map(|j| {
                        let f = 2 * k + j;
                        Found { x: 0.1 + 0.4 * j as f32, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: emb(cl[f], f) }
                    })
                    .collect();
                faces::keep(ix, &format!("h{k}"), &model, &found)?;
            }
            let ids: Vec<i64> = c.prepare("SELECT id FROM faces ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let (mut keys, mut gkeys) = (Vec::new(), Vec::new());
            let mut first_person = 0;
            for (si, &(kind, a, b)) in seg.iter().enumerate() {
                if kind == 'p' {
                    c.execute("INSERT INTO people(name, created) VALUES('', 0)", [])?;
                    let p = c.last_insert_rowid();
                    if first_person == 0 {
                        first_person = p;
                    }
                    c.execute("INSERT INTO person_names(person, user, name) VALUES(?1, 'ada', ?2)", rusqlite::params![p, format!("Person {si}")])?;
                    for &id in &ids[a..b] {
                        c.execute("UPDATE faces SET person = ?1, auto = 0 WHERE id = ?2", rusqlite::params![p, id])?;
                    }
                    keys.push((format!("p{p}"), ids[a..b].to_vec()));
                } else {
                    let g = 1_000_000 + si as i64;
                    let sug: Option<i64> = (si % 3 == 0).then_some(first_person + 3);
                    for &id in &ids[a..b] {
                        c.execute("UPDATE faces SET grp = ?1, suggest = ?2 WHERE id = ?3", rusqlite::params![g, sug, id])?;
                    }
                    gkeys.push(format!("g{g}"));
                }
            }
            c.execute_batch("COMMIT")?;
            Ok::<_, rusqlite::Error>((keys, gkeys))
        })
        .unwrap();
    println!("PERF n={n} op=seed pics={pics} people={} groups={} ms={:.0}", keys.len(), gkeys.len(), ms(t));
    let (bigk, smallk, l2k) = (keys[0].0.clone(), keys[1].0.clone(), keys[2].0.clone());
    let named0 = keys[3].0.clone();
    let v = timed(&app, "GET", "/api/photos/people", json!({}), "list_cold", n).await;
    println!(
        "PERF n={n} check people={} groups_total={} questions_total={}",
        v["people"].as_array().map_or(0, |a| a.len()),
        v["groups_total"],
        v["questions_total"]
    );
    timed(&app, "GET", "/api/photos/people", json!({}), "list_warm", n).await;
    timed(&app, "GET", &format!("/api/photos/people/{bigk}"), json!({}), "open_big", n).await;
    timed(&app, "GET", &format!("/api/photos/people/{bigk}/faces?from=0&limit=60"), json!({}), "faces_page_big", n).await;
    timed(&app, "GET", &format!("/api/photos/people/{bigk}/alike"), json!({}), "alike_big", n).await;
    timed(&app, "POST", &format!("/api/photos/people/{}/name", gkeys[0]), json!({"name": "New one"}), "name_group8", n).await;
    timed(&app, "POST", &format!("/api/photos/people/{bigk}/name"), json!({"name": "Renamed"}), "rename_big", n).await;
    timed(&app, "POST", "/api/photos/people/merge", json!({"into": bigk, "ids": [smallk]}), "merge_50_into_big", n).await;
    timed(&app, "GET", "/api/photos/people", json!({}), "followup_list", n).await;
    timed(&app, "GET", &format!("/api/photos/people/{bigk}"), json!({}), "followup_open", n).await;
    timed(&app, "POST", "/api/photos/people/merge", json!({"into": l2k, "ids": [bigk]}), "merge_big_into_large2", n).await;
    let rm: Vec<i64> = keys[2].1.iter().take(100).copied().collect();
    timed(&app, "POST", &format!("/api/photos/people/{l2k}/remove"), json!({"faces": rm}), "remove_100", n).await;
    let gs: Vec<String> = gkeys.iter().skip(1).take(20).cloned().collect();
    timed(&app, "POST", "/api/photos/people/merge", json!({"into": named0, "ids": gs}), "merge_20_groups", n).await;
    timed(&app, "GET", "/api/photos/people", json!({}), "followup_list2", n).await;
    rounds(&app, &ph, n, &l2k, &keys[4].0).await;
    let _ = std::fs::remove_dir_all(root);
    true
}

/// PERF_ROUNDS=15: fixes and merges of person `p` (and `q`), each undone, that many times: the
/// fastest, middle and slowest of each. PERF_OTHER=1: Bob has the same pictures and named every
/// second person, but neither of these two.
async fn rounds(app: &Shared, ph: &Arc<crate::photos::Photos>, n: usize, p: &str, q: &str) {
    let Some(rounds) = std::env::var("PERF_ROUNDS").ok().and_then(|r| r.parse::<usize>().ok()) else { return };
    if std::env::var("PERF_OTHER").is_ok() {
        ph.with_db(|ix| {
            ix.conn().execute_batch(
                "INSERT INTO photos(path, folder, name, size, mtime_ns, media, hash, state)
                   SELECT 'bob' || substr(path, 4), 'bob' || substr(folder, 4), name, size, mtime_ns, media, hash, state FROM photos WHERE path LIKE 'ada/%';
                 INSERT INTO person_names(person, user, name) SELECT person, 'bob', 'B' || person FROM person_names WHERE user = 'ada' AND person % 2 = 0;",
            )?;
            for k in [p, q] {
                ix.conn().execute("DELETE FROM person_names WHERE user = 'bob' AND person = ?1", [k[1..].parse::<i64>().unwrap()])?;
            }
            Ok::<_, rusqlite::Error>(())
        })
        .unwrap();
    }
    let faces: Vec<i64> = ph.with_db(|ix| faces::ids_of(ix.conn(), faces::Who::parse(p).unwrap())).unwrap();
    let some: Vec<i64> = faces.iter().take(500).copied().collect();
    let mut took: std::collections::BTreeMap<&str, Vec<f64>> = Default::default();
    for _ in 0..rounds {
        for (what, url, body) in [
            ("hide_all", format!("{p}/ignore"), json!({})),
            ("hide_500", format!("{p}/ignore"), json!({"faces": some})),
            ("remove_500", format!("{p}/remove"), json!({"faces": some})),
            ("merge", "merge".to_string(), json!({"ids": [p], "into": q})),
        ] {
            let t = Instant::now();
            let r = send(app, "POST", &format!("/api/photos/people/{url}"), Some("ada"), &[], &body.to_string()).await;
            took.entry(what).or_default().push(ms(t));
            assert_eq!(r.status, 200, "{what}: {}", r.json);
            let m = r.json["record"].as_i64().or(r.json["merge"].as_i64()).unwrap_or_else(|| panic!("{what}: nothing changed: {}", r.json));
            let t = Instant::now();
            let r = send(app, "POST", &format!("/api/photos/people/merges/{m}/undo"), Some("ada"), &[], "{}").await;
            took.entry(if what == "merge" { "undo_merge" } else { "undo_fix" }).or_default().push(ms(t));
            assert_eq!(r.status, 200, "undo of {what}: {}", r.json);
        }
    }
    for (what, mut v) in took {
        v.sort_by(f64::total_cmp);
        println!(
            "PERF n={n} faces={} rounds={} op={what} min={:.1} median={:.1} max={:.1}",
            faces.len(),
            v.len(),
            v[0],
            v[v.len() / 2],
            v[v.len() - 1]
        );
    }
}

#[tokio::test]
#[ignore]
async fn perf257() {
    let sizes = std::env::var("PERF257").unwrap_or_else(|_| "2000,20000,100000".into());
    for n in sizes.split(',').filter_map(|s| s.parse::<usize>().ok()) {
        if !one_size(n).await {
            break;
        }
    }
}

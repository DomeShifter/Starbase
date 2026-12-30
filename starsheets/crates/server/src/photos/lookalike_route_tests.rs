//! Look-alikes (card #199 PR-b): the star rule, the best copy, ticks, and the route through
//! the real router as a NON-owner (dismiss, undismiss, another person unaffected).

use super::best_copy::{Fact, FolderKind, Version};
use super::given_folder::{copies_in, give};
use super::http::{get, send};
use super::lookalike_route::{dismissed, edited, label, stars, stars_with_sets, why_not};
use super::*;
use crate::{Shared, auth};
use serde_json::json;

/// A version that differs only in pixels (keys in input order, so ties go to the first).
fn rank(pixels: u64) -> Version {
    Version {
        key: format!("{pixels:06}"),
        mine: true,
        owner: None,
        pixels: (pixels as u32, 1),
        scan: None,
        quality: Fact::None,
        original: Fact::None,
        people: Fact::None,
        place: Fact::None,
        notes: Fact::None,
        folder: FolderKind::Sorted,
        folders: 1,
        size: 1000,
        edit: false,
        tie: String::new(),
        taken: super::best_copy::Fact::None,
    }
}

/// Card 319 S1b: reads every grouped picture's marks now (the worker does it in the background;
/// a picture whose marks are not read yet is never ticked).
fn read_marks(app: &Shared) {
    if let Some(svc) = service(&app.store) {
        for _ in 0..20 {
            if svc.backfill_marks(1000) == 0 {
                break;
            }
        }
    }
}

#[test]
fn groups_are_stars_not_chains() {
    // A (biggest) ~ B ~ C, but not A ~ C: C does not join A's group.
    let r = [rank(100), rank(50), rank(10)];
    let g = stars(&r, &[(0, 1), (1, 2)]);
    assert_eq!(g, vec![(0, vec![1])]);
    // Left crop ~ original ~ right crop: two members of one star, never paired with each other.
    let g = stars(&[rank(40), rank(100), rank(40)], &[(0, 1), (1, 2)]);
    assert_eq!(g, vec![(1, vec![0, 2])]);
    // No edges: no groups.
    assert!(stars(&r, &[]).is_empty());
}

/// Card 207: a set of identical copies joins whole, with the best copy (by rank) on top.
#[test]
fn identical_copies_are_one_group_best_on_top() {
    // 50 identical copies, linked only through their representative (0); copy 37 is the best.
    let r: Vec<Version> = (0..50).map(|i| rank(if i == 37 { 500 } else { 100 + i })).collect();
    let same: Vec<(usize, usize)> = (1..50).map(|i| (0, i)).collect();
    let g = stars_with_sets(&r, &[], &same);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].0, 37);
    assert_eq!(g[0].1.len(), 49);
    assert_eq!(g[0].1[0], 49, "members best first");
    // A smaller copy (3) of the set's representative only: one group of all four.
    let r = [rank(100), rank(100), rank(100), rank(900)];
    assert_eq!(stars_with_sets(&r, &[(0, 3)], &[(0, 1), (1, 2)]), vec![(3, vec![0, 1, 2])]);
    // Without identical sets nothing changes: stars, not chains.
    let r = [rank(100), rank(50), rank(10)];
    assert_eq!(stars_with_sets(&r, &[(0, 1), (1, 2)], &[]), stars(&r, &[(0, 1), (1, 2)]));
    let r = [rank(40), rank(100), rank(40)];
    assert_eq!(stars_with_sets(&r, &[(0, 1), (1, 2)], &[]), vec![(1, vec![0, 2])]);
    assert!(stars_with_sets(&r, &[], &[]).is_empty());
}

#[test]
fn ticks_and_labels() {
    assert_eq!(why_not(true, false, false, None, false, None), None);
    assert_eq!(why_not(false, false, false, None, false, None).as_deref(), Some("Shared with you, so it is kept"));
    assert!(why_not(true, true, false, None, false, None).unwrap().contains("album"));
    assert!(why_not(true, false, true, None, false, None).unwrap().contains("Starred"));
    assert_eq!(
        why_not(true, false, false, Some(super::dups_keep::RATED), false, None).as_deref(),
        Some("Has a rating, so it is kept"),
        "rated copies stay (data review 5)"
    );
    assert!(why_not(true, false, false, None, true, None).unwrap().contains("Edited"));
    assert_eq!(why_not(true, false, false, None, false, Some("belongs to ann")).as_deref(), Some("ann's file, so it is kept"));
    assert_eq!(
        why_not(true, false, false, Some(super::dups_keep::UNCHECKED), false, None).as_deref(),
        Some("Couldn't check its edits, so it's kept"),
        "review 7 N1"
    );
    assert_eq!(label("smaller", 0), "Smaller copy");
    assert_eq!(label("cropped", 30), "Cropped (about 30% cut)");
    assert_eq!(label("cropped bw", 30), "Cropped (about 30% cut), black and white");
    assert_eq!(label("cropped colours", 30), "Cropped (about 30% cut), colours changed");
    assert!(edited("cropped bw") && edited("cropped colours") && !edited("saved"));
}

#[tokio::test]
async fn lookalikes_route_groups_dismisses_and_undoes() {
    let root = tmp("lookalikes");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, b) in [("ann/Trip/a.jpg", jpeg(&halves(80, 60))), ("ann/Trip/b.jpg", jpeg(&halves(60, 40))), ("ann/Trip/c.jpg", jpeg(&halves(40, 60)))] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(get(&app, "/api/photos/lookalikes?folder=ann/Trip", None, &[]).await.status, 401);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Trip", Some("ann"), &[], "").await.status, 200);
    // Wait until the three pictures have thumbnail keys, then confirm a ~ b and a ~ c by hand
    // (the close check itself is tested in lookalike_tests.rs).
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes?folder=ann/Trip", Some("ann"), &[]).await;
        let svc = service(&app.store).unwrap();
        let rows = svc.rows("ann/Trip", true);
        let m: HashMap<String, String> = rows.iter().filter_map(|r| Some((r.name.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == 3 {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    svc.with_db(|ix| {
        // b is a 30% crop found by the AI tier (card 199 part 3), c a strong colour change.
        for (x, y, why, cut) in [("a.jpg", "b.jpg", "cropped", 30), ("a.jpg", "c.jpg", "colours", 0), ("a.jpg", "elsewhere", "saved", 0)] {
            let (ta, tb) = (thumbs[x].clone(), thumbs.get(y).cloned().unwrap_or_else(|| "f".repeat(64)));
            let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
            ix.conn()
                .execute(
                    &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, ?3, ?4)", super::lookalike::CHECK_VERSION),
                    rusqlite::params![ta, tb, why, cut],
                )
                .unwrap();
        }
    });
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=ann/Trip", Some("ann"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    let ph = groups[0]["photos"].as_array().unwrap();
    assert_eq!(ph.len(), 3, "a picture I cannot see is never in a group: {}", g.json);
    assert_eq!(ph[0]["name"], "a.jpg");
    assert_eq!(ph[0]["best"], true);
    assert_eq!(ph[0]["ticked"], false);
    // James, 10 Dec: a cropped or recoloured copy always stays unticked (only "saved" is ticked).
    assert!(ph[1..].iter().all(|p| p["ticked"] == false && p["can_bin"] == true), "{}", g.json);
    assert!(ph[1..].iter().all(|p| p["why_not"] == super::lookalike_route::CHANGED_STAYS), "{}", g.json);
    assert_eq!(groups[0]["kind"], "Edited or cropped copies");
    // The labels of the crop search reach the API (D1).
    let why = |n: &str| ph.iter().find(|p| p["name"] == n).map(|p| p["reason"].clone()).unwrap_or_else(|| panic!("{n} missing: {}", g.json));
    assert_eq!(why("b.jpg"), "Cropped (about 30% cut)", "{}", g.json);
    assert_eq!(why("c.jpg"), "Colours changed", "{}", g.json);
    let best_why = why("a.jpg");
    assert!(best_why.as_str().is_some_and(|w| !w.is_empty() && w != "Best copy"), "the best copy says why: {}", g.json);
    assert_eq!(groups[0]["bin_n"], 0);
    // Card 319 S1b: every file in exactly one bucket; reasons from the one ranking.
    let g0 = &groups[0];
    let n = |k: &str| g0[k].as_u64().unwrap_or(99);
    assert_eq!((n("keep_n"), n("bin_n"), n("stay_n"), n("files_n"), n("versions_n")), (1, 0, 2, 3, 3), "{g0}");
    assert_eq!(g0["kind_id"], "edited", "{g0}");
    assert_eq!(g0["lost_counts"]["lost.smaller_picture"], 2, "{g0}");
    assert_eq!(ph[0]["version"]["bucket"], "keep", "{g0}");
    assert_eq!(ph[1]["version"]["decided_by"]["check"], 2, "lost on Smaller picture: {g0}");
    assert_eq!(ph[1]["version"]["cells"].as_array().map(Vec::len), Some(10), "{g0}");
    assert_eq!(g.json["rule"]["same"], json!([1, 2, 5, 6, 7, 8, 10]), "{}", g.json);
    // A stale stamp bins nothing (409, reload).
    let body = v3(json!({"keep": ph[0]["id"], "others": [ph[1]["id"]], "lookalike": {"key": g0["key"], "stamp": "0000000000000000"}})).to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!((k.status, k.json["reload"].clone()), (409, json!(true)), "{}", k.json);
    assert!(app.store.full("ann/Trip/b.jpg").exists() && app.store.full("ann/Trip/c.jpg").exists(), "a stale stamp binned something");
    // Card 302: "free" is the total over EVERY group, also on a page past them (the page line uses it).
    assert_eq!(g.json["free"], groups[0]["free"], "{}", g.json);
    read_marks(&app);
    let past = get(&app, "/api/photos/lookalikes?folder=ann/Trip&offset=1", Some("ann"), &[]).await;
    assert!(past.json["groups"].as_array().unwrap().is_empty(), "{}", past.json);
    assert_eq!(past.json["free"], groups[0]["free"], "total free covers groups beyond this page: {}", past.json);
    // Someone with no access gets only their own library (card 218): nothing of Ann's, no counts.
    read_marks(&app);
    let b = get(&app, "/api/photos/lookalikes?folder=ann/Trip", Some("bob"), &[]).await;
    assert_eq!(b.status, 200, "{}", b.json);
    assert!(!b.json.to_string().contains("ann/") && b.json["checking"]["total"].as_u64().unwrap_or(0) == 0, "{}", b.json);
    // Not duplicates: gone from the list, in `hidden`; bob's marks are his own.
    let pairs = groups[0]["pairs"].to_string();
    let body = format!("{{\"pairs\":{pairs}}}");
    assert_eq!(send(&app, "POST", "/api/photos/lookalikes/dismiss", Some("ann"), &[], &body).await.status, 200);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=ann/Trip", Some("ann"), &[]).await;
    assert!(g.json["groups"].as_array().unwrap().is_empty(), "{}", g.json);
    assert_eq!(g.json["hidden"].as_array().unwrap().len(), 1, "{}", g.json);
    assert!(svc.with_db(|ix| dismissed(ix, "bob").unwrap()).is_empty());
    // Undo / Show again.
    assert_eq!(send(&app, "POST", "/api/photos/lookalikes/undismiss", Some("ann"), &[], &body).await.status, 200);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=ann/Trip", Some("ann"), &[]).await;
    assert_eq!(g.json["groups"].as_array().unwrap().len(), 1, "{}", g.json);
    assert_eq!(send(&app, "POST", "/api/photos/lookalikes/dismiss", Some("ann"), &[], "{}").await.status, 400);
    // Card 207: b and c are identical copies whose set's representative is a picture ann cannot
    // see; they still group (with a, the best), and Not duplicates hides the whole group.
    svc.with_db(|ix| {
        for y in ["b.jpg", "c.jpg"] {
            let (ta, tb) = ("0".repeat(64), thumbs[y].clone());
            ix.conn()
                .execute(
                    &format!(
                        "INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason) VALUES (?1, ?2, 0, 3, {}, 1, 'saved')",
                        super::lookalike::CHECK_VERSION
                    ),
                    rusqlite::params![ta, tb],
                )
                .unwrap();
        }
    });
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=ann/Trip", Some("ann"), &[]).await;
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    assert_eq!(groups[0]["photos"].as_array().unwrap().len(), 3, "{}", g.json);
    assert_eq!(groups[0]["photos"][0]["name"], "a.jpg");
    let body = format!("{{\"pairs\":{}}}", groups[0]["pairs"]);
    assert!(!body.contains(&"0".repeat(64)), "never a picture I cannot see: {body}");
    assert_eq!(send(&app, "POST", "/api/photos/lookalikes/dismiss", Some("ann"), &[], &body).await.status, 200);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=ann/Trip", Some("ann"), &[]).await;
    assert!(g.json["groups"].as_array().unwrap().is_empty(), "{}", g.json);
    assert_eq!(g.json["hidden"].as_array().unwrap().len(), 1, "{}", g.json);
}

#[tokio::test]
async fn lookalikes_never_tick_or_count_someone_elses_copy() {
    // Card 302 data review 7 Dec: the owner sees every account's files, but the Bin ticks, "belongs
    // to <name>" and the space freed cover only copies in his own space (or a folder given to him).
    let root = tmp("lookalikes-mine");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let (big, small) = (jpeg(&halves(80, 60)), jpeg(&halves(60, 40)));
    let files = [("boss/Mine/a.jpg", &big), ("ann/Trip/b.jpg", &small), ("ann/Trip/b2.jpg", &small), ("boss/Mine/c.jpg", &small)];
    for (p, b) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for u in ["boss", "ann"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={u}"), Some(u), &[], "").await.status, 200);
    }
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes", Some("boss"), &[]).await;
        let svc = service(&app.store).unwrap();
        let m: HashMap<String, String> = svc.rows("", true).iter().filter_map(|r| Some((r.path.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == 4 {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    // Boss has Ann's two through a server folder he can view (card 548: her own aren't his library's).
    let dir = "ann/starbase-mounts/Trip";
    let _ = copies_in(&app, dir, &["ann/Trip/b.jpg", "ann/Trip/b2.jpg"]).await;
    give(&app, dir, "boss", "view").await;
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    svc.with_db(|ix| {
        let (ta, tb) = (thumbs["boss/Mine/a.jpg"].clone(), thumbs["ann/Trip/b.jpg"].clone());
        let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
        ix.conn()
            .execute(
                &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, 'cropped', 30)", super::lookalike::CHECK_VERSION),
                rusqlite::params![ta, tb],
            )
            .unwrap();
    });
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes", Some("boss"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    let ph = groups[0]["photos"].as_array().unwrap();
    assert_eq!(ph.len(), 2, "{}", g.json);
    // Rows sort by path: the small picture is shown as Ann's ann/Trip/b.jpg; its identical copies
    // are Ann's b2.jpg and Boss's own c.jpg.
    let b = ph.iter().find(|p| p["best"] == false).unwrap();
    assert_eq!(b["name"], "b.jpg", "{}", g.json);
    assert_eq!(b["can_bin"], false, "the owner sees Ann's copy but may not bin it: {}", g.json);
    assert_eq!(b["ticked"], false, "{}", g.json);
    assert!(b["why_not"].as_str().unwrap().contains("ann's file"), "{}", g.json);
    assert_eq!(b["copies"].as_array().unwrap().len(), 1, "only Boss's own identical copy is offered, not Ann's b2: {}", g.json);
    assert_eq!(b["copies_size"], small.len(), "{}", g.json);
    assert_eq!(groups[0]["bin_n"], 0, "nothing of Ann's is counted as freed: {}", g.json);
    assert_eq!(groups[0]["free"], 0, "{}", g.json);
}

/// Card 319 S7b (#966 follow-up): the `owner` name on a file's row ("1 file is Ann's") is sent only
/// for a file the viewer may already see (the server owner sees every account) and never for
/// someone else's private file: a third person, who cannot see Ann's folder, gets no Ann at all.
#[tokio::test]
async fn lookalike_owner_is_only_sent_for_files_the_viewer_may_see() {
    let root = tmp("lookalikes-owner");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("cy", "Cy")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let (big, small) = (jpeg(&halves(80, 60)), jpeg(&halves(60, 40)));
    let files = [("boss/Mine/a.jpg", &big), ("ann/Trip/b.jpg", &small), ("cy/Own/a.jpg", &big), ("cy/Own/c.jpg", &small)];
    for (p, b) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for u in ["boss", "ann", "cy"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={u}"), Some(u), &[], "").await.status, 200);
    }
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes", Some("boss"), &[]).await;
        let svc = service(&app.store).unwrap();
        let m: HashMap<String, String> = svc.rows("", true).iter().filter_map(|r| Some((r.path.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == 4 {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    // Boss sees Ann's picture through a server folder he can view (card 548).
    let dir = "ann/starbase-mounts/Trip";
    let _ = copies_in(&app, dir, &["ann/Trip/b.jpg"]).await;
    give(&app, dir, "boss", "view").await;
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    svc.with_db(|ix| {
        for (x, y) in [("boss/Mine/a.jpg", "ann/Trip/b.jpg"), ("cy/Own/a.jpg", "cy/Own/c.jpg")] {
            let (ta, tb) = (thumbs[x].clone(), thumbs[y].clone());
            let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
            ix.conn()
                .execute(
                    &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, 'cropped', 30)", super::lookalike::CHECK_VERSION),
                    rusqlite::params![ta, tb],
                )
                .unwrap();
        }
    });
    read_marks(&app);
    // Every file row of every group of one reply: (name, folder, owner).
    let rows = |j: &serde_json::Value| -> Vec<(String, serde_json::Value)> {
        let mut out = Vec::new();
        for g in j["groups"].as_array().unwrap() {
            for p in g["photos"].as_array().unwrap() {
                for f in p["version"]["files"].as_array().unwrap() {
                    out.push((f["name"].as_str().unwrap().to_string(), f["owner"].clone()));
                }
            }
        }
        out
    };
    // The server owner sees Ann's file, with Ann's name on it; his own file carries none.
    let g = get(&app, "/api/photos/lookalikes", Some("boss"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let seen = rows(&g.json);
    assert!(seen.iter().any(|(n, o)| n == "b.jpg" && o == "ann"), "boss sees Ann's file named as hers: {seen:?}");
    assert!(seen.iter().any(|(n, o)| n == "a.jpg" && o.is_null()), "his own file has no owner: {seen:?}");
    assert!(seen.iter().all(|(_, o)| o != "boss"), "never his own name: {seen:?}");
    // Cy cannot see Ann's private folder: nothing of Ann's, not her file and not her name, in his reply.
    let c = get(&app, "/api/photos/lookalikes", Some("cy"), &[]).await;
    assert_eq!(c.status, 200, "{}", c.json);
    let mine = rows(&c.json);
    assert!(!mine.is_empty(), "cy has his own group: {}", c.json);
    assert!(mine.iter().all(|(_, o)| o.is_null()), "only his own files, none with an owner: {mine:?}");
    let all = c.json.to_string();
    assert!(!all.contains("ann/") && !all.contains("\"ann\"") && !all.contains("Trip"), "nothing of Ann's private folder reaches Cy: {all}");
}

/// Card 302 data review 5 (blocker + a): Look-alikes rank the caller's own copy first, for the
/// server owner (a Can-edit recipient of a folder shared by name never has it in Look-alikes at
/// all since card 345 S4), so another person's copy is never best over mine;
/// and a rated copy is never ticked.
#[tokio::test]
async fn lookalikes_rank_my_own_copy_first_and_leave_rated_copies() {
    use crate::sharing::{Item, Role, Share};
    let root = tmp("lookalikes-mine-first");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    // Pairs (small, big): the big one is Ann's each time, so by pixels hers would be best.
    let files = [
        ("boss/Mine/a.jpg", jpeg(&halves(60, 40))),
        ("ann/Trip/a.jpg", jpeg(&halves(80, 60))),
        ("bob/Pics/c.jpg", jpeg(&halves(50, 30))),
        ("ann/Trip/c.jpg", jpeg(&halves(90, 70))),
        ("ann/Trip/r.jpg", jpeg(&halves(70, 50))),
        ("ann/Trip/big.jpg", jpeg(&halves(100, 80))),
    ];
    for (p, b) in &files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    std::fs::write(
        s.full("ann/Trip/r.jpg.xmp"),
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="3"/></rdf:RDF></x:xmpmeta>"#,
    )
    .unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let trip = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Trip").unwrap().0;
    let edit = Share { people: vec![("bob".into(), Role::Edit)], link: Role::None, ..Default::default() };
    crate::sharing::set(&s, Item::Folder(&trip), &edit).unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for u in ["boss", "ann", "bob"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={u}"), Some(u), &[], "").await.status, 200);
    }
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes", Some("boss"), &[]).await;
        let svc = service(&app.store).unwrap();
        let m: HashMap<String, String> = svc.rows("", true).iter().filter_map(|r| Some((r.path.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == files.len() {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    // Boss has Ann's a and c through a server folder he can view (card 548).
    let dir = "ann/starbase-mounts/Trip";
    let given = copies_in(&app, dir, &["ann/Trip/a.jpg", "ann/Trip/c.jpg"]).await;
    give(&app, dir, "boss", "view").await;
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    svc.with_db(|ix| {
        for (x, y) in [("boss/Mine/a.jpg", "ann/Trip/a.jpg"), ("bob/Pics/c.jpg", "ann/Trip/c.jpg"), ("ann/Trip/r.jpg", "ann/Trip/big.jpg")] {
            let (ta, tb) = (thumbs[x].clone(), thumbs[y].clone());
            let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
            ix.conn()
                .execute(
                    &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, 'smaller', 0)", super::lookalike::CHECK_VERSION),
                    rusqlite::params![ta, tb],
                )
                .unwrap();
        }
    });
    let group_with = |v: &Value, id: &str| -> Value {
        v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["photos"].as_array().unwrap().iter().any(|p| p["id"] == id))
            .cloned()
            .unwrap_or_else(|| panic!("no group with {id}: {v}"))
    };
    for (who, own, other) in [("boss", "boss/Mine/a.jpg", "ann/starbase-mounts/Trip/a.jpg")] {
        read_marks(&app);
        let g = get(&app, "/api/photos/lookalikes", Some(who), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        let grp = group_with(&g.json, &ids[own]);
        let best = grp["photos"].as_array().unwrap().iter().find(|p| p["best"] == true).unwrap().clone();
        assert_eq!(best["id"], json!(ids[own]), "{who}'s own copy is best, not Ann's bigger one: {grp}");
        let theirs = grp["photos"].as_array().unwrap().iter().find(|p| p["id"] == json!(given[other])).unwrap().clone();
        assert_eq!(theirs["ticked"], false, "{grp}");
    }
    // Card 345 S4 (James 19 Dec): Ann's folder is shared with Bob by name (Can edit), so her copy
    // is only in his Shared with me, never in his Look-alikes, and never best over his own.
    let g = super::lookalike_v3_tests::checked_lookalikes(&app, "bob", "/api/photos/lookalikes").await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert!(!g.json["groups"].to_string().contains(&ids["ann/Trip/c.jpg"]), "Ann's copy in Bob's Look-alikes: {}", g.json);
    // Positive control: the same picture in a server folder given to him is there.
    give(&app, dir, "bob", "view").await;
    let g = super::lookalike_v3_tests::checked_lookalikes(&app, "bob", "/api/photos/lookalikes").await;
    assert!(g.json["groups"].to_string().contains(&given["ann/starbase-mounts/Trip/c.jpg"]), "control: {}", g.json);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes", Some("ann"), &[]).await;
    let grp = group_with(&g.json, &ids["ann/Trip/r.jpg"]);
    let r = grp["photos"].as_array().unwrap().iter().find(|p| p["id"] == json!(ids["ann/Trip/r.jpg"])).unwrap().clone();
    assert_eq!((r["best"].clone(), r["ticked"].clone()), (json!(false), json!(false)), "{grp}");
    assert_eq!(r["why_not"], "Has a rating, so it is kept", "{grp}");
}

/// Card 319 follow-up (data reviews 2b-a1/2b-a2): the page's stamp says b may go, then b is
/// rated before Keep. The stamp only proves the picture is unchanged; keep_checked's own rating
/// check (`keep_reason`, read at bin time) must still leave b.
#[tokio::test]
async fn rated_after_the_stamp_is_never_binned() {
    let root = tmp("lookalikes-rated-after-stamp");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "mo", "Ann", "annpassword").unwrap();
    for (p, b) in [("mo/Burst/a.jpg", jpeg(&halves(80, 60))), ("mo/Burst/b.jpg", jpeg(&halves(60, 40))), ("mo/Burst/c.jpg", jpeg(&halves(40, 60)))] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=mo/Burst", Some("mo"), &[], "").await.status, 200);
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes?folder=mo/Burst", Some("mo"), &[]).await;
        let rows = service(&app.store).unwrap().rows("mo/Burst", true);
        let m: HashMap<String, String> = rows.iter().filter_map(|r| Some((r.name.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == 3 {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    let set = |pairs: &[(&str, &str, &str)]| {
        svc.with_db(|ix| {
            for (x, y, why) in pairs {
                let (ta, tb) = (thumbs[*x].clone(), thumbs[*y].clone());
                let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
                ix.conn()
                    .execute(
                        &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, ?3, 0)", super::lookalike::CHECK_VERSION),
                        rusqlite::params![ta, tb, why],
                    )
                    .unwrap();
            }
        })
    };
    set(&[("a.jpg", "b.jpg", "saved"), ("a.jpg", "c.jpg", "saved")]);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=mo/Burst", Some("mo"), &[]).await;
    let g0 = g.json["groups"][0].clone();
    let ph = g0["photos"].as_array().unwrap().clone();
    let pic = |n: &str| ph.iter().find(|p| p["name"] == n).cloned().unwrap_or_else(|| panic!("{n} missing: {g0}"));
    assert_eq!((pic("a.jpg")["best"].clone(), pic("b.jpg")["ticked"].clone()), (json!(true), json!(true)), "{g0}");
    // Rated after the page was drawn: the picture's bytes and time are unchanged, only its sidecar.
    std::fs::write(
        app.store.full("mo/Burst/b.jpg.xmp"),
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="4"/></rdf:RDF></x:xmpmeta>"#,
    )
    .unwrap();
    let body = v3(json!({"keep": pic("a.jpg")["id"], "others": [pic("b.jpg")["id"], pic("c.jpg")["id"]], "lookalike": stamp_of(&g0)})).to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("mo"), &[], &body).await;
    // v3 (card 319 S8): a rating after the answer changes the file's sidecar, so the whole group is
    // asked again: 409 "reload", nothing binned (the rated copy and the unrated one both stay).
    assert_eq!((k.status, k.json["reload"].clone()), (409, json!(true)), "{}", k.json);
    assert!(app.store.full("mo/Burst/b.jpg").exists(), "the rated copy was binned: {}", k.json);
    assert!(app.store.full("mo/Burst/c.jpg").exists(), "nothing is binned from a changed group: {}", k.json);
}

/// Card 320 (James, 10 Dec): a separate photo taken a moment apart stays in Look-alikes with its
/// own label, is never ticked, never counted in bin_n or free, and Keep refuses to bin it unless
/// the person chose it.
#[tokio::test]
async fn moment_apart_is_never_ticked_or_binned() {
    let root = tmp("lookalikes-moment");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "mo", "Ann", "annpassword").unwrap();
    for (p, b) in [("mo/Burst/a.jpg", jpeg(&halves(80, 60))), ("mo/Burst/b.jpg", jpeg(&halves(60, 40))), ("mo/Burst/c.jpg", jpeg(&halves(40, 60)))] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=mo/Burst", Some("mo"), &[], "").await.status, 200);
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes?folder=mo/Burst", Some("mo"), &[]).await;
        let rows = service(&app.store).unwrap().rows("mo/Burst", true);
        let m: HashMap<String, String> = rows.iter().filter_map(|r| Some((r.name.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == 3 {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    let set = |pairs: &[(&str, &str, &str)]| {
        svc.with_db(|ix| {
            for (x, y, why) in pairs {
                let (ta, tb) = (thumbs[*x].clone(), thumbs[*y].clone());
                let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
                ix.conn()
                    .execute(
                        &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, ?3, 0)", super::lookalike::CHECK_VERSION),
                        rusqlite::params![ta, tb, why],
                    )
                    .unwrap();
            }
        })
    };
    // Both kinds in one group: b saved again (ticked), c taken a moment apart (left).
    set(&[("a.jpg", "b.jpg", "saved"), ("a.jpg", "c.jpg", "moment")]);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=mo/Burst", Some("mo"), &[]).await;
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    let ph = groups[0]["photos"].as_array().unwrap();
    let pic = |n: &str| ph.iter().find(|p| p["name"] == n).cloned().unwrap_or_else(|| panic!("{n} missing: {}", g.json));
    assert_eq!(pic("b.jpg")["ticked"], true, "{}", g.json);
    assert_eq!(pic("c.jpg")["ticked"], false, "a moment apart is never ticked: {}", g.json);
    assert_eq!(pic("c.jpg")["reason"], "Taken a moment apart", "{}", g.json);
    assert_eq!(pic("c.jpg")["why_not"], super::lookalike_route::MOMENT_STAYS, "{}", g.json);
    assert_eq!(groups[0]["bin_n"], 1, "only the real copy counts: {}", g.json);
    assert_eq!(groups[0]["moments"], 1, "{}", g.json);
    assert_eq!(groups[0]["free"], pic("b.jpg")["size"], "{}", g.json);
    // Keep best with c sent along: the server leaves c (nothing else to bin: refused, c kept).
    let stamp = stamp_of(&groups[0]);
    let body = v3(serde_json::json!({"keep": pic("a.jpg")["id"], "others": [pic("c.jpg")["id"]], "lookalike": stamp})).to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("mo"), &[], &body).await;
    assert_eq!(k.status, 409, "{}", k.json);
    assert!(k.json.to_string().contains(super::lookalike_route::MOMENT_STAYS), "{}", k.json);
    assert!(app.store.full("mo/Burst/c.jpg").exists(), "never binned");
    // Only moments: the group's own kind, nothing ticked, bin_n 0.
    set(&[("a.jpg", "b.jpg", "moment")]);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=mo/Burst", Some("mo"), &[]).await;
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    assert_eq!(groups[0]["kind"], "Taken a moment apart", "{}", g.json);
    assert_eq!(groups[0]["bin_n"], 0, "{}", g.json);
    assert_eq!(groups[0]["free"], 0, "{}", g.json);
    assert!(groups[0]["photos"].as_array().unwrap().iter().all(|p| p["ticked"] == false), "{}", g.json);
    assert_eq!((groups[0]["keep_n"].clone(), groups[0]["stay_n"].clone()), (groups[0]["files_n"].clone(), json!(0)), "moments are kept: {}", g.json);
    // Card 319 S1b: Keep with the page's stamp bins exactly the bin bucket; the moment photo sent
    // along is skipped (not in `chosen`).
    set(&[("a.jpg", "b.jpg", "saved"), ("a.jpg", "c.jpg", "moment")]);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=mo/Burst", Some("mo"), &[]).await;
    let g0 = g.json["groups"][0].clone();
    let ph = g0["photos"].as_array().unwrap().clone();
    let pic = |n: &str| ph.iter().find(|p| p["name"] == n).cloned().unwrap_or_else(|| panic!("{n} missing: {g0}"));
    assert_eq!(pic("c.jpg")["version"]["kind"], "moment", "{g0}");
    // Card 319 S11 (review r1031 L3): a moment photo never "lost" to anything in v3 either.
    assert_eq!(pic("c.jpg")["v3"]["decided_by"], json!(null), "{g0}");
    let body = v3(serde_json::json!({"keep": pic("a.jpg")["id"], "others": [pic("b.jpg")["id"], pic("c.jpg")["id"]],
        "lookalike": {"key": g0["key"], "stamp": g0["stamp"]}}))
    .to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("mo"), &[], &body).await;
    // v3's answer for this group has no default Bin (b is the best of its version, a and c are moment
    // photos), so nothing goes: 409 and every file stays, the moment one with its reason.
    assert_eq!(k.status, 409, "{}", k.json);
    assert!(k.json["skipped"].to_string().contains(&pic("c.jpg")["id"].as_str().unwrap().to_string()), "{}", k.json);
    assert!(k.json["skipped"].to_string().contains(super::lookalike_route::MOMENT_STAYS), "{}", k.json);
    assert!(app.store.full("mo/Burst/b.jpg").exists(), "the version's best copy stays");
    assert!(app.store.full("mo/Burst/c.jpg").exists(), "a moment photo is never binned");
}

/// Data review card 320 round 1: A-K "saved" and A-M "moment" with M the set's lead. The saved
/// pair must not hide M's moment label, and Keep "keep K, bin M" is refused while A stays.
#[tokio::test]
async fn moment_hidden_behind_saved_pair_stays() {
    let root = tmp("lookalikes-moment-akm");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    for (p, b) in [("ann/Burst/a.jpg", jpeg(&halves(40, 30))), ("ann/Burst/b.jpg", jpeg(&halves(80, 60))), ("ann/Burst/c.jpg", jpeg(&halves(60, 40)))]
    {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Burst", Some("ann"), &[], "").await.status, 200);
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes?folder=ann/Burst", Some("ann"), &[]).await;
        let rows = service(&app.store).unwrap().rows("ann/Burst", true);
        let m: HashMap<String, String> = rows.iter().filter_map(|r| Some((r.name.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == 3 {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    let set = |pairs: &[(&str, &str, &str)]| {
        svc.with_db(|ix| {
            for (x, y, why) in pairs {
                let (ta, tb) = (thumbs[*x].clone(), thumbs[*y].clone());
                let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
                ix.conn()
                    .execute(
                        &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 3, {}, 1, ?3, 0)", super::lookalike::CHECK_VERSION),
                        rusqlite::params![ta, tb, why],
                    )
                    .unwrap();
            }
        })
    };
    // a = M (lead), b = A, c = K.
    // Identical tier (one set, lead = a), moment row first so the saved row is read after it.
    set(&[("a.jpg", "b.jpg", "moment"), ("b.jpg", "c.jpg", "saved")]);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=ann/Burst", Some("ann"), &[]).await;
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    let ph = groups[0]["photos"].as_array().unwrap();
    let pic = |n: &str| ph.iter().find(|p| p["name"] == n).cloned().unwrap_or_else(|| panic!("{n} missing: {}", g.json));
    assert_eq!(pic("a.jpg")["ticked"], false, "M hidden behind a saved pair is never ticked: {}", g.json);
    assert_eq!(pic("a.jpg")["why_not"], super::lookalike_route::MOMENT_STAYS, "{}", g.json);
    // Keep K, bin M, A left alone (as if in an album): M's moment partner stays, so M stays.
    let stamp = stamp_of(&groups[0]);
    let body = v3(serde_json::json!({"keep": pic("c.jpg")["id"], "others": [pic("a.jpg")["id"]], "lookalike": stamp})).to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(k.status, 409, "M with a moment partner that stays is never binned: {}", k.json);
    assert!(k.json.to_string().contains(super::lookalike_route::MOMENT_STAYS), "{}", k.json);
    assert!(app.store.full("ann/Burst/a.jpg").exists(), "never binned");
    // A direct, final, current-version moment pair M-K: without `chosen` M still stays ...
    set(&[("a.jpg", "c.jpg", "moment")]);
    let body = v3(serde_json::json!({"keep": pic("c.jpg")["id"], "others": [pic("a.jpg")["id"]], "lookalike": stamp})).to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(k.status, 409, "a moment copy not chosen stays: {}", k.json);
    assert!(app.store.full("ann/Burst/a.jpg").exists(), "a moment copy not chosen is never binned");
    // ... and chosen ("Bin this photo", James 10 Dec) it is binned as asked.
    let body =
        v3(serde_json::json!({"keep": pic("c.jpg")["id"], "others": [pic("a.jpg")["id"]], "chosen": [pic("a.jpg")["id"]], "lookalike": stamp}))
            .to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(k.status, 200, "a chosen moment copy with a direct pair is binned: {}", k.json);
    assert!(!app.store.full("ann/Burst/a.jpg").exists(), "the chosen moment copy is binned");
}

/// Data review card 320 round 2: a pair judged "saved" under an OLDER check version (the card's
/// own bug, before the deploy) is not final: never ticked, counted as waiting, and Keep refuses to
/// bin it. After it is re-judged at the current version as a moment it is still never ticked.
/// Seeded as an AI-tier pair with AI tags off, so the background checker never re-judges it here.
#[tokio::test]
async fn stale_version_pair_is_not_final() {
    let root = tmp("lookalikes-moment-stale");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    for (p, b) in [("ann/Burst/a.jpg", jpeg(&halves(40, 30))), ("ann/Burst/b.jpg", jpeg(&halves(80, 60))), ("ann/Burst/c.jpg", jpeg(&halves(60, 40)))]
    {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Burst", Some("ann"), &[], "").await.status, 200);
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes?folder=ann/Burst", Some("ann"), &[]).await;
        let rows = service(&app.store).unwrap().rows("ann/Burst", true);
        let m: HashMap<String, String> = rows.iter().filter_map(|r| Some((r.name.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == 3 {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    let set = |pairs: &[(&str, &str, i64, i64, &str)]| {
        svc.with_db(|ix| {
            for (x, y, tier, version, why) in pairs {
                let (ta, tb) = (thumbs[*x].clone(), thumbs[*y].clone());
                let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
                ix.conn()
                    .execute(
                        "INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, ?3, ?4, 1, ?5, 0)",
                        rusqlite::params![ta, tb, tier, version, why],
                    )
                    .unwrap();
            }
        })
    };
    let ai = super::lookalike::TIER_AI;
    // b-c judged now (a real copy group, b best); a (smallest) - b judged "saved" at an older version
    // (before the deploy): read as final, a would be ticked "Saved again".
    set(&[("b.jpg", "c.jpg", 3, super::lookalike::CHECK_VERSION, "saved"), ("a.jpg", "b.jpg", ai, 2, "saved")]);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=ann/Burst", Some("ann"), &[]).await;
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    let ph = groups[0]["photos"].as_array().unwrap();
    let a_ticked = ph.iter().any(|p| p["name"] == "a.jpg" && p["ticked"] == true);
    assert!(!a_ticked, "a stale-version pair is never ticked: {}", g.json);
    assert_eq!(g.json["checking"]["waiting"], 1, "a stale-version pair counts as waiting: {}", g.json);
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let id = |n: &str| ids[&format!("ann/Burst/{n}")].clone();
    // Keep b, bin a: a's only pair is not final yet and b stays, so a stays.
    let body = v3(serde_json::json!({"keep": id("b.jpg"), "others": [id("a.jpg")], "lookalike": stamp_of(&groups[0])})).to_string();
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("ann"), &[], &body).await;
    assert_eq!(k.status, 409, "Keep refuses to bin a picture whose pair is not re-judged yet: {}", k.json);
    assert!(app.store.full("ann/Burst/a.jpg").exists(), "never binned");
    // Re-judged at the current version as a moment: still never ticked.
    set(&[("a.jpg", "b.jpg", ai, super::lookalike::CHECK_VERSION, "moment")]);
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=ann/Burst", Some("ann"), &[]).await;
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    let ph = groups[0]["photos"].as_array().unwrap();
    let a = ph.iter().find(|p| p["name"] == "a.jpg").cloned().unwrap_or_else(|| panic!("a missing: {}", g.json));
    assert_eq!(a["ticked"], false, "re-judged as a moment, still never ticked: {}", g.json);
    assert_eq!(g.json["checking"]["waiting"], 0, "{}", g.json);
}

/// Card 320 review LOW 2: the moment guard fails closed: no photo service or a DB error keeps
/// every picture.
#[test]
fn moment_guard_fails_closed() {
    assert_eq!(super::keep_merge::fail_closed(None, 2), vec![true, true], "no photo service keeps them all");
    assert_eq!(super::keep_merge::fail_closed(Some(Err(rusqlite::Error::InvalidQuery)), 1), vec![true]);
    assert_eq!(super::keep_merge::fail_closed(Some(Ok(vec![false, true])), 2), vec![false, true]);
}

/// James, 10 Dec (binding): cropped, recoloured, turned and much smaller copies always stay
/// unticked; only a pair "saved" again is ticked. Keep refuses or keeps them too, with the
/// page's stamp and without one (a page drawn before this rule).
#[tokio::test]
async fn changed_copies_are_never_ticked_or_binned() {
    let root = tmp("lookalikes-changed");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "cy", "Ann", "annpassword").unwrap();
    let files = [("a.jpg", (80, 60)), ("b.jpg", (60, 40)), ("c.jpg", (40, 60)), ("d.jpg", (50, 40)), ("e.jpg", (40, 50)), ("f.jpg", (60, 30))];
    for (n, (w, h)) in files {
        let p = format!("cy/Ch/{n}");
        std::fs::create_dir_all(s.full(&p).parent().unwrap()).unwrap();
        std::fs::write(s.full(&p), jpeg(&halves(w, h))).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=cy/Ch", Some("cy"), &[], "").await.status, 200);
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes?folder=cy/Ch", Some("cy"), &[]).await;
        let rows = service(&app.store).unwrap().rows("cy/Ch", true);
        let m: HashMap<String, String> = rows.iter().filter_map(|r| Some((r.name.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == files.len() {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    svc.with_db(|ix| {
        for (y, why, cut) in
            [("b.jpg", "cropped", 30), ("c.jpg", "colours", 0), ("d.jpg", "turned", 0), ("e.jpg", "smaller", 0), ("f.jpg", "saved", 0)]
        {
            let (ta, tb) = (thumbs["a.jpg"].clone(), thumbs[y].clone());
            let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
            ix.conn()
                .execute(
                    &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, ?3, ?4)", super::lookalike::CHECK_VERSION),
                    rusqlite::params![ta, tb, why, cut],
                )
                .unwrap();
        }
    });
    read_marks(&app);
    let g = get(&app, "/api/photos/lookalikes?folder=cy/Ch", Some("cy"), &[]).await;
    let groups = g.json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{}", g.json);
    let g0 = groups[0].clone();
    let ph = g0["photos"].as_array().unwrap().clone();
    let pic = |n: &str| ph.iter().find(|p| p["name"] == n).cloned().unwrap_or_else(|| panic!("{n} missing: {g0}"));
    assert_eq!(pic("a.jpg")["best"], true, "{g0}");
    for n in ["b.jpg", "c.jpg", "d.jpg", "e.jpg"] {
        assert_eq!(pic(n)["ticked"], false, "{n}: a changed copy is never ticked: {g0}");
        assert_eq!(pic(n)["why_not"], super::lookalike_route::CHANGED_STAYS, "{n}: {g0}");
    }
    assert_eq!(pic("f.jpg")["ticked"], true, "a copy saved again is still ticked: {g0}");
    assert_eq!(g0["bin_n"], 1, "{g0}");
    // With the page's stamp: a changed copy sent along is refused, nothing binned.
    let body = v3(json!({"keep": pic("a.jpg")["id"], "others": [pic("c.jpg")["id"]], "lookalike": {"key": g0["key"], "stamp": g0["stamp"]}}));
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("cy"), &[], &body.to_string()).await;
    assert_eq!(k.status, 409, "{}", k.json);
    assert!(app.store.full("cy/Ch/c.jpg").exists(), "a colours copy is never binned");
    // Without a stamp (a page from before the stamp, card 319 2b-a2): refused, nothing binned.
    let body = json!({"keep": pic("a.jpg")["id"], "others": [pic("b.jpg")["id"], pic("f.jpg")["id"]]});
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("cy"), &[], &body.to_string()).await;
    assert_eq!((k.status, k.json["reload"].clone()), (409, json!(true)), "{}", k.json);
    assert!(app.store.full("cy/Ch/b.jpg").exists() && app.store.full("cy/Ch/f.jpg").exists(), "an unstamped Keep binned: {}", k.json);
    // With the stamp, the cropped copy sent along stays and only the re-save is binned.
    let body = v3(json!({"keep": pic("a.jpg")["id"], "others": [pic("b.jpg")["id"], pic("f.jpg")["id"]], "lookalike": stamp_of(&g0)}));
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("cy"), &[], &body.to_string()).await;
    assert_eq!(k.status, 200, "{}", k.json);
    assert!(k.json["skipped"].to_string().contains(super::lookalike_keep::KEPT_BY_DEFAULT), "{}", k.json);
    assert!(app.store.full("cy/Ch/b.jpg").exists(), "a cropped copy is never binned");
    assert!(!app.store.full("cy/Ch/f.jpg").exists(), "the copy saved again is binned");
}

/// Card 319 review round 2 (blocker): Keep bins a copy ONLY with a final, current-version pair
/// "saved" again DIRECTLY with the kept picture. A is best, B saved again from A, C recoloured
/// from B (no A-C pair), B starred: "Keep A, bin C" never bins C, stamped or not. A pair still
/// waiting (D) keeps its copy too; B itself (saved from A) may go.
#[tokio::test]
async fn only_a_direct_saved_pair_lets_keep_bin() {
    let root = tmp("lookalikes-chain");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "di", "Ann", "annpassword").unwrap();
    let files = [("a.jpg", (80, 60)), ("b.jpg", (64, 48)), ("c.jpg", (72, 54)), ("d.jpg", (60, 45))];
    for (n, (w, h)) in files {
        let p = format!("di/Abc/{n}");
        std::fs::create_dir_all(s.full(&p).parent().unwrap()).unwrap();
        std::fs::write(s.full(&p), jpeg(&halves(w, h))).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=di/Abc", Some("di"), &[], "").await.status, 200);
    let t = Instant::now();
    let thumbs: HashMap<String, String> = loop {
        read_marks(&app);
        let _ = get(&app, "/api/photos/lookalikes?folder=di/Abc", Some("di"), &[]).await;
        let rows = service(&app.store).unwrap().rows("di/Abc", true);
        let m: HashMap<String, String> = rows.iter().filter_map(|r| Some((r.name.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() == files.len() {
            break m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    super::lookalike_cache_tests::worker_done(&app).await;
    let svc = service(&app.store).unwrap();
    svc.with_db(|ix| {
        // (x, y, tier, verdict, reason): D's pair with A still waits for the close check, seeded
        // at the AI tier (AI tags off here) so the background checker never judges it mid-test.
        let ai = super::lookalike::TIER_AI;
        for (x, y, tier, verdict, why) in
            [("a.jpg", "b.jpg", 1, 1, "saved"), ("b.jpg", "c.jpg", 1, 1, "colours"), ("a.jpg", "d.jpg", ai, 0, "saved")]
        {
            let (ta, tb) = (thumbs[x].clone(), thumbs[y].clone());
            let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
            ix.conn()
                .execute(
                    &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, ?3, {}, ?4, ?5, 0)", super::lookalike::CHECK_VERSION),
                    rusqlite::params![ta, tb, tier, verdict, why],
                )
                .unwrap();
        }
    });
    read_marks(&app);
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let id = |n: &str| ids[&format!("di/Abc/{n}")].clone();
    let star = send(&app, "POST", &format!("/api/files/{}/star", id("b.jpg")), Some("di"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    let g = get(&app, "/api/photos/lookalikes?folder=di/Abc", Some("di"), &[]).await;
    let groups = g.json["groups"].as_array().unwrap();
    // The background checker may group D with another copy meanwhile: take A's group.
    let has_a = |g: &&serde_json::Value| g["photos"].as_array().into_iter().flatten().any(|p| p["name"] == "a.jpg");
    let g0 = groups.iter().find(has_a).cloned().unwrap_or_else(|| panic!("no group with A: {}", g.json));
    let ph = g0["photos"].as_array().unwrap().clone();
    let pic = |n: &str| ph.iter().find(|p| p["name"] == n).cloned().unwrap_or_else(|| panic!("{n} missing: {g0}"));
    assert_eq!(pic("a.jpg")["best"], true, "{g0}");
    let c_ticked = ph.iter().any(|p| p["name"] == "c.jpg" && p["ticked"] == true);
    assert!(!c_ticked, "C has no direct pair with A: absent or never ticked: {g0}");
    // The old body (an old page, card 319 S8): refused with a reload, nothing binned.
    let body = json!({"keep": id("a.jpg"), "others": [id("c.jpg")]});
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("di"), &[], &body.to_string()).await;
    assert!(app.store.full("di/Abc/c.jpg").exists(), "old-body Keep binned C through B: {}", k.json);
    assert_eq!((k.status, k.json["reload"].clone()), (409, json!(true)), "{}", k.json);
    // Stamped: refused too.
    let body = v3(json!({"keep": id("a.jpg"), "others": [id("c.jpg")], "lookalike": {"key": g0["key"], "stamp": g0["stamp"]}}));
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("di"), &[], &body.to_string()).await;
    assert!(app.store.full("di/Abc/c.jpg").exists(), "stamped Keep binned C: {}", k.json);
    assert_eq!(k.status, 409, "{}", k.json);
    // A pair still waiting keeps its copy (the v3 Keep refuses it).
    let body = v3(json!({"keep": id("a.jpg"), "others": [id("d.jpg")], "lookalike": stamp_of(&g0)}));
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("di"), &[], &body.to_string()).await;
    assert!(app.store.full("di/Abc/d.jpg").exists(), "a waiting pair's copy was binned: {}", k.json);
    assert_eq!(k.status, 409, "{}", k.json);
    // B (starred, so unstar first) is saved again from A: it may go, and C still stays.
    let star = send(&app, "POST", &format!("/api/files/{}/star", id("b.jpg")), Some("di"), &[], r#"{"on":false}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    // The page reloads after the star change; C is sent along only if the page lists it.
    let g1 = group_with(&app, "di", "di/Abc", "a.jpg").await;
    // The v3 answer keeps A and B as two versions (no default Bin); the person ticks B against that
    // default, so B is named in `chosen` as the page sends it. C is not in A's group, so it is not sent.
    let b = id("b.jpg");
    let body = json!({"lookalike": stamp_of(&g1), "bin": [b], "chosen": [b]});
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("di"), &[], &body.to_string()).await;
    assert_eq!(k.status, 200, "{}", k.json);
    assert!(!app.store.full("di/Abc/b.jpg").exists(), "the ticked copy is binned: {}", k.json);
    assert!(app.store.full("di/Abc/c.jpg").exists(), "C (linked only through B) stays: {}", k.json);
}

/// Card 319 2b-a2 test helper: waits until `n` pictures of `folder` are indexed and returns each
/// name's thumb key.
pub(super) async fn indexed(app: &Shared, user: &str, folder: &str, n: usize) -> HashMap<String, String> {
    let t = Instant::now();
    loop {
        read_marks(app);
        let _ = get(app, &format!("/api/photos/lookalikes?folder={folder}"), Some(user), &[]).await;
        let rows = service(&app.store).unwrap().rows(folder, true);
        let m: HashMap<String, String> = rows.iter().filter_map(|r| Some((r.name.clone(), r.thumb_key()?.to_string()))).collect();
        if m.len() >= n {
            // A thumbnail key shows before the picture's sketch is made, and the scan's clean-up
            // takes a pair of a picture without a sketch: tests write their pairs after both.
            super::lookalike_cache_tests::worker_done(app).await;
            return m;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never indexed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Card 319 2b-a2 test helper: records a final "saved again" pair between two thumb keys, as the
/// look-alike worker does.
pub(super) fn saved_pair(app: &Shared, x: &str, y: &str) {
    let (a, b) = if x <= y { (x, y) } else { (y, x) };
    service(&app.store).unwrap().with_db(|ix| {
        ix.conn()
            .execute(
                &format!("INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES (?1, ?2, 0, 1, {}, 1, 'saved', 0)", super::lookalike::CHECK_VERSION),
                rusqlite::params![a, b],
            )
            .unwrap();
    });
    read_marks(app);
}

/// Card 319 2b-a2 test helper: the Look-alikes page's group holding `name` (real list call), so
/// a Keep can send its real `{key, stamp}`.
pub(super) async fn group_with(app: &Shared, user: &str, folder: &str, name: &str) -> serde_json::Value {
    read_marks(app);
    let g = super::lookalike_v3_tests::checked_lookalikes(app, user, &format!("/api/photos/lookalikes?folder={folder}")).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let has = |g: &&serde_json::Value| g["photos"].as_array().into_iter().flatten().any(|p| p["name"] == name);
    g.json["groups"].as_array().into_iter().flatten().find(has).cloned().unwrap_or_else(|| panic!("no group with {name}: {}", g.json))
}

/// The page's `lookalike` part of a Keep body.
pub(super) fn stamp_of(g: &serde_json::Value) -> serde_json::Value {
    json!({"key": g["key"], "stamp": g["stamp"]})
}

/// Card 319 2b-a2: a Keep with no stamp (a page from before the stamp) bins nothing and asks for
/// a reload, unless the server proves every copy byte-identical (Exact copies keep working).
#[tokio::test]
async fn an_unstamped_keep_bins_nothing_unless_exact() {
    let root = tmp("lookalikes-unstamped");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "un", "Ann", "annpassword").unwrap();
    let pic = jpeg(&halves(80, 60));
    for (p, b) in
        [("un/Ls/a.jpg", jpeg(&halves(70, 50))), ("un/Ls/b.jpg", jpeg(&halves(60, 40))), ("un/Ex/a.jpg", pic.clone()), ("un/Ex2/a.jpg", pic)]
    {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for f in ["un/Ls", "un/Ex", "un/Ex2"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some("un"), &[], "").await.status, 200);
    }
    let thumbs = indexed(&app, "un", "un/Ls", 2).await;
    saved_pair(&app, &thumbs["a.jpg"], &thumbs["b.jpg"]);
    let g0 = group_with(&app, "un", "un/Ls", "a.jpg").await;
    let id = |n: &str| g0["photos"].as_array().unwrap().iter().find(|p| p["name"] == n).unwrap()["id"].clone();
    let (keep, bin) = if g0["photos"][0]["name"] == "a.jpg" { ("a.jpg", "b.jpg") } else { ("b.jpg", "a.jpg") };
    let body = json!({"keep": id(keep), "others": [id(bin)]});
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("un"), &[], &body.to_string()).await;
    assert_eq!(k.status, 409, "an unstamped Keep of a look-alike was not refused: {}", k.json);
    assert_eq!(k.json["reload"], true, "{}", k.json);
    assert_eq!(k.json["error"], super::lookalike_keep::RELOAD, "{}", k.json);
    assert!(app.store.full(&format!("un/Ls/{bin}")).exists(), "an unstamped Keep binned a look-alike");
    // The old body WITH the page's stamp is refused the same way (card 319 S8) ...
    let old = json!({"keep": id(keep), "others": [id(bin)], "lookalike": stamp_of(&g0)});
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("un"), &[], &old.to_string()).await;
    assert_eq!((k.status, k.json["error"].clone()), (409, json!(super::lookalike_keep::RELOAD)), "{}", k.json);
    assert!(app.store.full(&format!("un/Ls/{bin}")).exists(), "a stamped old-body Keep binned a look-alike");
    // ... while the v3 body for the same group bins the copy saved again.
    let body = v3(old);
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("un"), &[], &body.to_string()).await;
    assert_eq!(k.status, 200, "{}", k.json);
    assert!(!app.store.full(&format!("un/Ls/{bin}")).exists(), "the stamped Keep binned nothing: {}", k.json);
    // Exact copies (byte-identical, proven by the server) need no stamp, even without `exact`.
    let t = Instant::now();
    let (ex, ex2) = loop {
        let v = get(&app, "/api/photos/duplicates", Some("un"), &[]).await.json;
        let all: Vec<serde_json::Value> =
            v["groups"].as_array().into_iter().flatten().flat_map(|g| g["photos"].as_array().cloned().unwrap_or_default()).collect();
        let at = |f: &str| all.iter().find(|p| p["where"] == f).map(|p| p["id"].clone());
        if let (Some(x), Some(y)) = (at("un/Ex"), at("un/Ex2")) {
            break (x, y);
        }
        assert!(t.elapsed() < Duration::from_secs(60), "exact copies never listed: {v}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let body = json!({"keep": ex, "others": [ex2]});
    let k = send(&app, "POST", "/api/photos/duplicates/keep", Some("un"), &[], &body.to_string()).await;
    assert_eq!(k.status, 200, "an unstamped Exact-copies Keep was refused: {}", k.json);
    assert!(!app.store.full("un/Ex2/a.jpg").exists(), "the exact copy was not binned: {}", k.json);
    assert!(app.store.full("un/Ex/a.jpg").exists());
}

/// Card 319 2b-a2 test helper: the real Look-alikes list of `user`'s space and the `{key, stamp}`
/// of the group that holds `keep_id`, as the page sends it with Keep.
/// Card 319 S8: an old-shaped Keep body (`keep`, `others`, `chosen`, `lookalike`) as the v3 body the page
/// sends now: `others` are the ticked files (`bin`), `chosen` the ones ticked against the default.
pub(super) fn v3(b: serde_json::Value) -> serde_json::Value {
    json!({"lookalike": b["lookalike"].clone(), "bin": b["others"].clone(), "chosen": if b["chosen"].is_null() { json!([]) } else { b["chosen"].clone() }})
}

pub(super) async fn stamp_for(app: &Shared, user: &str, keep_id: &str) -> serde_json::Value {
    read_marks(app);
    let g = get(app, &format!("/api/photos/lookalikes?folder={user}"), Some(user), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let quoted = format!("\"{keep_id}\"");
    let found = g.json["groups"].as_array().into_iter().flatten().find(|x| x.to_string().contains(&quoted));
    stamp_of(found.unwrap_or_else(|| panic!("no group with {keep_id}: {}", g.json)))
}

/// Card 319 S11 (G1): `v3.cells` and `v3.decided_by` measure each column against its OWN version
/// best. James's group: A and B are one version (A best), C (colours changed) and its re-save D
/// the other (C best). D lost to C, not to A; C and A are `best` on every cell with no deciding
/// check; a check the file does not record says `none`. The old group-best fields are unchanged.
#[tokio::test]
async fn s11_compare_cells_are_against_the_columns_own_version_best() {
    use super::lookalike_v3_tests::{app_with, group, pairs};
    let f = [("ada/T/a.jpg", (80, 60)), ("ada/T/b.jpg", (72, 54)), ("ada/T/c.jpg", (64, 48)), ("ada/T/d.jpg", (56, 42))];
    let (app, th) = app_with("s11-own-best", &["ada"], &f).await;
    let all = [
        ("ada/T/a.jpg", "ada/T/b.jpg", "saved"),
        ("ada/T/a.jpg", "ada/T/c.jpg", "colours"),
        ("ada/T/a.jpg", "ada/T/d.jpg", "colours"),
        ("ada/T/b.jpg", "ada/T/c.jpg", "colours"),
        ("ada/T/b.jpg", "ada/T/d.jpg", "colours"),
        ("ada/T/c.jpg", "ada/T/d.jpg", "saved"),
    ];
    pairs(&app, &th, &all);
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let (g, p) = group(&app, "ada", "a.jpg").await;
    assert_eq!(p.len(), 4, "{g}");
    assert_eq!(p["d.jpg"]["v3"]["version_best"], json!(ids["ada/T/c.jpg"]), "{g}");
    let cell = |n: &str, check: u8| -> serde_json::Value {
        p[n]["v3"]["cells"].as_array().unwrap().iter().find(|c| c["check"] == json!(check)).cloned().unwrap_or_default()
    };
    // Every column has all 10 checks.
    for n in ["a.jpg", "b.jpg", "c.jpg", "d.jpg"] {
        assert_eq!(p[n]["v3"]["cells"].as_array().map(Vec::len), Some(10), "{n}: {g}");
    }
    // Version bests: `best` everywhere, nothing decided (they are kept).
    for n in ["a.jpg", "c.jpg"] {
        let outs: Vec<_> = p[n]["v3"]["cells"].as_array().unwrap().iter().map(|c| c["outcome"].clone()).collect();
        assert!(outs.iter().all(|o| o == "best"), "{n} is its version's best: {outs:?}");
        assert_eq!(p[n]["v3"]["decided_by"], json!(null), "{n}: {g}");
    }
    // D lost at pixels to C (64x48), not to A (80x60).
    assert_eq!(p["d.jpg"]["v3"]["decided_by"], json!({"check": 2, "mine": [56, 42], "best": [64, 48]}), "D vs its own best C: {g}");
    assert_eq!(cell("d.jpg", 2)["outcome"], json!("lost"), "{g}");
    // B lost at pixels to A, its own version's best.
    assert_eq!(p["b.jpg"]["v3"]["decided_by"], json!({"check": 2, "mine": [72, 54], "best": [80, 60]}), "{g}");
    // Size gap measured against C, D's version best: |d - c| * 1000 / c.
    let size = |n: &str| p[n]["size"].as_u64().unwrap();
    let gap = size("d.jpg").abs_diff(size("c.jpg")) * 1000 / size("c.jpg");
    assert_eq!(cell("d.jpg", 9)["value"]["gap_pct_x10"], json!(gap), "{g}");
    // Review r1031 L4: per-cell outcomes after the deciding check: the bigger file wins the Size
    // cell. JPEG bytes need not follow pixels, so the expected side follows the real sizes; the
    // setup needs a gap past the 2% "same" band so a better/worse swap is caught.
    let (sd, sc) = (size("d.jpg") as u128, size("c.jpg") as u128);
    assert!(sd.max(sc) * 100 >= sd.min(sc) * 102, "setup: sizes {sd} vs {sc} within 2%: {g}");
    assert_eq!(cell("d.jpg", 9)["outcome"], json!(if sd < sc { "worse" } else { "better" }), "sizes {sd} vs {sc}: {g}");
    // A check this file does not record: "none" (the app's "Not recorded in this file").
    assert_eq!((cell("d.jpg", 6)["recorded"].clone(), cell("d.jpg", 6)["value"].clone()), (json!("none"), json!(null)), "{g}");
    // The old fields stay against the GROUP's best (A): D's old deciding value is A's.
    assert_eq!(p["d.jpg"]["version"]["decided_by"]["best"], json!([80, 60]), "{g}");
    assert_eq!(p["c.jpg"]["version"]["cells"].as_array().map(Vec::len), Some(10), "{g}");
}

/// Card 319 S11 access (U2, per role): Ben's copy shows its values, people names and place
/// included, to whoever has it in their Look-alikes (James 14 Dec). Ada owns the server; Cy has
/// View on Ben's folder by name, so it is only in her Shared with me and her Look-alikes holds
/// nothing of Ben's (card 345 S4, James 19 Dec; read twice: the second answer is the cached
/// page); Dan has nothing and sees nothing of Ben's. v3 folders
/// name only the folder the page already shows for that file. A copy Ada moved to Locked never
/// appears in her group, its cells or its folders.
#[tokio::test]
async fn s11_compare_cells_follow_photos_access_per_role_and_locked() {
    use super::lookalike_v3_tests::{app_with, group, meta, only_pairs, tag_people};
    let f = [
        // The same picture twice: the folder shared with Cy, and the server folder Ada has too.
        ("ben/T/a.jpg", (80, 60)),
        ("ben/starbase-mounts/T/a.jpg", (80, 60)),
        ("ada/M/b.jpg", (64, 48)),
        ("ada/M/c.jpg", (56, 42)),
        ("cy/C/x.jpg", (60, 45)),
        ("dan/D/z.jpg", (40, 30)),
    ];
    let (app, th) = app_with("s11-privacy", &["ada", "ben", "cy", "dan"], &f).await;
    // The sharing route finds folders by the store's synced ids (as lookalike_cache_tests do).
    let _ = app.store.synced_index();
    let _ = app.store.synced_folders();
    let ok = |r: super::http::Got| assert_eq!(r.status, 200, "{}", r.json);
    ok(send(&app, "POST", "/api/folders/sharing?path=ben%2FT", Some("ben"), &[], &json!({"people": {"cy": "view"}}).to_string()).await);
    let all = [
        ("ben/starbase-mounts/T/a.jpg", "ada/M/b.jpg", "saved"),
        ("ben/starbase-mounts/T/a.jpg", "ada/M/c.jpg", "saved"),
        ("ada/M/b.jpg", "ada/M/c.jpg", "saved"),
        ("ben/starbase-mounts/T/a.jpg", "cy/C/x.jpg", "saved"),
    ];
    meta(&app, "ben/starbase-mounts/T/a.jpg", None, Some((51.501, -0.142)), None);
    meta(&app, "ben/T/a.jpg", None, Some((51.501, -0.142)), None);
    // r906 M2: the worker's own pairs go, only `all` decides the groups (the worker pairs every
    // two of these pictures, and as the server owner Ada would otherwise get extra copies).
    only_pairs(&app, &th, &all).await;
    tag_people(&app, &th, "ben/starbase-mounts/T/a.jpg", &["Grandma Rose"]);
    tag_people(&app, &th, "ben/T/a.jpg", &["Grandma Rose"]);
    // The group as `user` sees it once it holds `want` copies (the answer may be refreshing).
    let wait = |user: &'static str, name: &'static str, want: &'static [&'static str]| {
        let app = app.clone();
        async move {
            let t = Instant::now();
            loop {
                let (g, p) = group(&app, user, name).await;
                if want.iter().all(|n| p.contains_key(*n)) && g["refreshing"] != json!(true) {
                    return (g, p);
                }
                assert!(t.elapsed() < Duration::from_secs(30), "{user} never saw {want:?}: {g}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    };
    let people = |p: &HashMap<String, serde_json::Value>| {
        p["a.jpg"]["v3"]["cells"].as_array().unwrap().iter().find(|c| c["check"] == json!(5)).cloned().unwrap_or_default()
    };
    // Ada (server owner): Ben's column says whose it is, his names only as a count.
    let (g, p) = wait("ada", "b.jpg", &["a.jpg", "b.jpg", "c.jpg"]).await;
    let yours = p["a.jpg"]["v3"]["cells"].as_array().unwrap().iter().find(|c| c["check"] == json!(1)).cloned().unwrap_or_default();
    assert_eq!(yours["value"], json!({"yours": false, "owner": "belongs to ben"}), "{g}");
    assert_eq!(people(&p)["value"], json!({"names": ["Grandma Rose"], "rating": null}), "ada sees the names: {g}");
    let shown_as = |p: &HashMap<String, serde_json::Value>| {
        let fs: Vec<serde_json::Value> = p["a.jpg"]["v3"]["folders"].as_array().unwrap().iter().map(|f| f["folder"].clone()).collect();
        assert_eq!(fs, vec![p["a.jpg"]["where"].clone()], "v3 folders name only the folder the page shows");
    };
    shown_as(&p);
    // Review r1031 L2: Ben's file always stays (hard) whatever the tick; Ada's own b.jpg does not.
    assert_eq!(p["a.jpg"]["v3"]["folders"][0]["hard"], json!(1), "{g}");
    assert_eq!(p["b.jpg"]["v3"]["folders"][0]["hard"], json!(0), "{g}");
    // Cy (View on Ben's folder, shared with her by name): Ben's copy is only in her Shared with
    // me, never in her Look-alikes (card 345 S4, James 19 Dec), first and cached answer alike.
    // Positive control: ada's read above holds Ben's names; Cy's own x.jpg is in the index.
    assert!(th.contains_key("cy/C/x.jpg"), "setup: Cy's picture is read");
    for read in ["first", "cached"] {
        let c = super::lookalike_v3_tests::checked_lookalikes(&app, "cy", "/api/photos/lookalikes").await;
        assert_eq!(c.status, 200, "{}", c.json);
        let ct = c.json.to_string();
        assert!(
            !ct.contains("Grandma")
                && !ct.contains("ben/T")
                && !ct.contains("ben/starbase-mounts/T")
                && !ct.contains(&th["ben/starbase-mounts/T/a.jpg"]),
            "cy {read}: {ct}"
        );
    }
    // Dan (a stranger, no access): nothing of Ben's at all, no values, folders or names.
    let d = get(&app, "/api/photos/lookalikes", Some("dan"), &[]).await;
    assert_eq!(d.status, 200, "{}", d.json);
    let dt = d.json.to_string();
    assert!(
        !dt.contains("Grandma")
            && !dt.contains("a.jpg")
            && !dt.contains("ben/T")
            && !dt.contains("ben/starbase-mounts/T")
            && !dt.contains(&th["ben/starbase-mounts/T/a.jpg"]),
        "dan: {dt}"
    );
    // LOCKED: Ada moves c.jpg to Locked; it leaves her group, its cells and its files.
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let c = ids["ada/M/c.jpg"].clone();
    let r = send(&app, "POST", "/api/photos/locked/add", Some("ada"), &[], &json!({"files": [c]}).to_string()).await;
    assert_eq!(r.json["changed"], json!(1), "{}", r.json);
    // The whole answer once it is fresh (Cy's x.jpg may join the group now; only c matters).
    let t0 = Instant::now();
    let fresh = loop {
        let r = get(&app, "/api/photos/lookalikes", Some("ada"), &[]).await;
        if r.json["refreshing"] != json!(true) {
            break r.json;
        }
        assert!(t0.elapsed() < Duration::from_secs(30), "never fresh: {}", r.json);
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(fresh["groups"].as_array().is_some_and(|g| !g.is_empty()), "ada still has her group: {fresh}");
    let gt = fresh.to_string();
    assert!(!gt.contains("c.jpg") && !gt.contains(&c), "a Locked file is never in the group: {gt}");
}

/// Card 319 S11 (G2): each file of an Exact copies group already carries its saved date as
/// `modified` (seconds; the app formats it): no second field.
#[tokio::test]
async fn s11_exact_copies_send_each_files_saved_date() {
    use super::lookalike_v3_tests::app_with_bytes;
    let bytes = jpeg(&halves(40, 30));
    let files = [("ada/A/p.jpg", bytes.clone()), ("ada/B/p.jpg", bytes.clone()), ("ada/C/q.jpg", bytes)];
    let t = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let (app, _) = app_with_bytes("s11-exact-saved", &["ada"], &files, Some(t)).await;
    let g = get(&app, "/api/photos/duplicates", Some("ada"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let photos = g.json["groups"][0]["photos"].as_array().cloned().unwrap_or_default();
    assert_eq!(photos.len(), 3, "{}", g.json);
    for p in &photos {
        assert_eq!(p["modified"], json!(1_700_000_000), "{p}");
    }
}

/// Card 319 S11 (critic B2): `v3.folders` counts EVERY file of a column, uncapped (design F has
/// 412-file versions; `version.files` stops at 200): 300 + 112 identical copies in two folders
/// are one column with folders [300, 112], rows capped at 50 per folder, `hard` 0 (all mine).
#[tokio::test]
async fn s11_v3_folders_count_every_file_of_a_412_file_column() {
    use super::lookalike_v3_tests::{app_with_bytes, group, pairs};
    let big = jpeg(&halves(80, 60));
    let mut files: Vec<(String, Vec<u8>)> = (0..412).map(|i| (format!("ada/{}/p{i:03}.jpg", if i < 300 { "A" } else { "B" }), big.clone())).collect();
    files.push(("ada/S/small.jpg".into(), jpeg(&halves(56, 42))));
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(p, b)| (p.as_str(), b.clone())).collect();
    let (app, th) = app_with_bytes("s11-folders-412", &["ada"], &refs, None).await;
    pairs(&app, &th, &[("ada/A/p000.jpg", "ada/S/small.jpg", "saved")]);
    let (g, p) = group(&app, "ada", "small.jpg").await;
    let col = p.values().find(|x| x["name"] != "small.jpg").cloned().unwrap_or_default();
    assert_eq!(col["version"]["files_total"], json!(412), "{}", col["version"]["files_total"]);
    assert_eq!(col["version"]["files"].as_array().map(Vec::len), Some(200), "the old list stays capped");
    let fs = col["v3"]["folders"].as_array().cloned().unwrap_or_default();
    let counts: Vec<(serde_json::Value, serde_json::Value, serde_json::Value)> =
        fs.iter().map(|f| (f["files"].clone(), f["hard"].clone(), json!(f["rows"].as_array().map_or(0, Vec::len)))).collect();
    assert_eq!(counts, vec![(json!(300), json!(0), json!(50)), (json!(112), json!(0), json!(50))], "{}", g["key"]);
    let bytes: u64 = fs.iter().map(|f| f["bytes"].as_u64().unwrap()).sum();
    assert_eq!(bytes, big.len() as u64 * 412);
    assert_eq!(p["small.jpg"]["v3"]["folders"].as_array().map(|f| f[0]["files"].clone()), Some(json!(1)));
}

/// Card 319 S11 (James 14 Dec, read-only "Details for the copy you keep"): the answer gives each
/// column's date and camera VALUES (`v3.details`) and which column's value the kept copy ends up
/// with (`arriving`); an actual Keep writes exactly that value onto the kept copy.
#[tokio::test]
async fn s11_kept_copy_details_the_answer_predicts_are_what_keep_writes() {
    use super::lookalike_keep_moves_tests::{EXIF, KEEP, TIFF, binned, body, four, prop, set_side};
    use super::lookalike_v3_tests::{group, meta};
    let (app, _th, ids) = four("s11-kept-details", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    set_side(&app, "ada/T/b.jpg", &[(EXIF, "exif", "DateTimeOriginal", "2024-05-01T10:00:00"), (TIFF, "tiff", "Make", "Canon")]);
    meta(&app, "ada/T/b.jpg", Some("2024-05-01T10:00:00"), None, Some("Canon"));
    let (g, p) = group(&app, "ada", "a.jpg").await;
    // a (kept) records neither; both arrive from b, whose values the answer names.
    assert_eq!((p["a.jpg"]["v3"]["details"]["date"].clone(), p["a.jpg"]["v3"]["details"]["camera"].clone()), (json!(null), json!(null)), "{g}");
    let arriving = p["a.jpg"]["v3"]["arriving"].as_array().cloned().unwrap_or_default();
    let from = |field: &str| arriving.iter().find(|a| a["field"] == field).map(|a| a["from"].clone()).unwrap_or_default();
    assert_eq!((from("date"), from("camera")), (json!(id("b.jpg")), json!(id("b.jpg"))), "{g}");
    let by_id = |i: &serde_json::Value| p.values().find(|x| &x["id"] == i).cloned().unwrap_or_default();
    let want_date = by_id(&from("date"))["v3"]["details"]["date"].clone();
    let want_camera = by_id(&from("camera"))["v3"]["details"]["camera"].clone();
    assert_eq!((want_date.clone(), want_camera.clone()), (json!("2024-05-01T10:00:00"), json!("Canon")), "{g}");
    // The real Keep writes those values onto a.
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("b.jpg")]), "{}", r.json);
    assert_eq!(prop(&app, "ada/T/a.jpg", EXIF, "DateTimeOriginal").map(serde_json::Value::from), Some(want_date));
    assert_eq!(prop(&app, "ada/T/a.jpg", TIFF, "Make").map(serde_json::Value::from), Some(want_camera));
}

// ---- Card 319 S11: the r1031 data review's tests (round 1 findings B1, M1, L1) ----

fn r1031_row(app: &Shared, path: &str) -> serde_json::Value {
    service(&app.store).unwrap().with_db(|ix| {
        ix.conn()
            .query_row("SELECT taken, make, model, lat, lon FROM photos WHERE path = ?1", [path], |r| {
                Ok(json!({"taken": r.get::<_, Option<String>>(0)?, "make": r.get::<_, Option<String>>(1)?, "model": r.get::<_, Option<String>>(2)?, "lat": r.get::<_, Option<f64>>(3)?, "lon": r.get::<_, Option<f64>>(4)?}))
            })
            .unwrap()
    })
}

fn r1031_index_side(app: &Shared, path: &str) {
    let side = std::fs::read(app.store.full(&format!("{path}.xmp"))).unwrap();
    let over = super::sidecar_meta::read(&side);
    service(&app.store).unwrap().with_db(|ix| ix.sidecar_meta(path, &over).unwrap());
}

/// Review: details read the index as the indexer fills it from a sidecar (not set by hand):
/// date + make + model + GPS place; an actual Keep; then a's index row read back.
#[tokio::test]
async fn r1031_details_equal_what_a_real_keep_writes_read_back() {
    use super::lookalike_keep_moves_tests::{EXIF, KEEP, TIFF, binned, body, four, set_side};
    use super::lookalike_v3_tests::group;
    let (app, _th, ids) = four("r1031-kept", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    set_side(
        &app,
        "ada/T/b.jpg",
        &[
            (EXIF, "exif", "DateTimeOriginal", "2024:05:01 10:00:00"),
            (TIFF, "tiff", "Make", "Canon"),
            (TIFF, "tiff", "Model", "EOS 5D"),
            (EXIF, "exif", "GPSLatitude", "51,30.06N"),
            (EXIF, "exif", "GPSLongitude", "0,8.52W"),
        ],
    );
    r1031_index_side(&app, "ada/T/b.jpg");
    let (g, p) = group(&app, "ada", "a.jpg").await;
    let det = p["b.jpg"]["v3"]["details"].clone();
    eprintln!("R1031 details b = {det}; arriving a = {}", p["a.jpg"]["v3"]["arriving"]);
    assert_eq!(det["camera"], json!("Canon EOS 5D"), "{det}");
    assert!(det["date"].is_string() && det["place"]["lat"].is_number(), "{det}");
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("b.jpg")]), "{}", r.json);
    let a = r1031_row(&app, "ada/T/a.jpg");
    eprintln!("R1031 a after keep = {a}");
    assert_eq!(a["taken"], det["date"], "date");
    let cam = format!("{} {}", a["make"].as_str().unwrap_or(""), a["model"].as_str().unwrap_or(""));
    assert_eq!(json!(cam.trim()), det["camera"], "camera");
    assert!((a["lat"].as_f64().unwrap_or(0.0) - det["place"]["lat"].as_f64().unwrap()).abs() < 1e-9, "lat");
    assert!((a["lon"].as_f64().unwrap_or(0.0) - det["place"]["lon"].as_f64().unwrap()).abs() < 1e-9, "lon");
}

/// Review: one column = two identical files of mine with DIFFERENT sidecar dates. The column's
/// `v3.details.date` must be the date Keep then writes onto the kept copy.
#[tokio::test]
async fn r1031_details_date_in_a_two_file_column_is_the_one_keep_writes() {
    use super::lookalike_keep_moves_tests::{EXIF, KEEP, binned, body, ids_of, set_side};
    use super::lookalike_v3_tests::{app_with, group, only_pairs};
    let f = [("ada/T/a.jpg", (80, 60)), ("ada/T/b.jpg", (72, 54)), ("ada/T/e.jpg", (72, 54))];
    let (app, th) = app_with("r1031-twofile", &["ada"], &f).await;
    only_pairs(&app, &th, &[("ada/T/a.jpg", "ada/T/b.jpg", "saved")]).await;
    let ids = ids_of(&app);
    set_side(&app, "ada/T/b.jpg", &[(EXIF, "exif", "DateTimeOriginal", "2021:01:01 01:01:01")]);
    set_side(&app, "ada/T/e.jpg", &[(EXIF, "exif", "DateTimeOriginal", "2022:02:02 02:02:02")]);
    r1031_index_side(&app, "ada/T/b.jpg");
    r1031_index_side(&app, "ada/T/e.jpg");
    let (g, p) = group(&app, "ada", "a.jpg").await;
    let col = p.values().find(|x| x["name"] != "a.jpg").cloned().unwrap();
    let det = col["v3"]["details"]["date"].clone();
    let (b, e) = (ids["ada/T/b.jpg"].clone(), ids["ada/T/e.jpg"].clone());
    eprintln!("R1031 two-file: id b={b} e={e} details.date={det}");
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&e, &b], &[])).await;
    let mut want = vec![b.clone(), e.clone()];
    want.sort();
    assert_eq!((r.status, binned(&r.json)), (200, want), "{}", r.json);
    let a = r1031_row(&app, "ada/T/a.jpg");
    eprintln!("R1031 two-file: a after keep = {a}");
    assert_eq!(a["taken"], det, "the pop-up promised {det}, Keep wrote {}", a["taken"]);
}

/// Round 3 helper: Cy (not the server owner) sees one column holding his own binnable `n.jpg`
/// (no date) and Ben's `v.jpg` (dated, shared to Cy with `role`). Keep reads only Cy's file, so
/// `v3.details.date` of that column must be null, whatever order the file ids come in.
async fn r1031_details_ignore_others_dated_copy(what: &str, role: &str) {
    use super::lookalike_v3_tests::{app_with, group, meta, only_pairs};
    let f = [("cy/C/m.jpg", (80, 60)), ("cy/C/n.jpg", (72, 54)), ("ben/T/v.jpg", (72, 54))];
    let (app, th) = app_with(what, &["ada", "ben", "cy"], &f).await;
    let _ = app.store.synced_index();
    let _ = app.store.synced_folders();
    let r = send(&app, "POST", "/api/folders/sharing?path=ben%2FT", Some("ben"), &[], &json!({"people": {"cy": role}}).to_string()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    meta(&app, "ben/T/v.jpg", Some("2023-03-03T03:03:03"), None, None);
    let all = [("cy/C/m.jpg", "cy/C/n.jpg", "saved"), ("cy/C/m.jpg", "ben/T/v.jpg", "saved"), ("cy/C/n.jpg", "ben/T/v.jpg", "saved")];
    only_pairs(&app, &th, &all).await;
    let t = Instant::now();
    let (g, p) = loop {
        let (g, p) = group(&app, "cy", "m.jpg").await;
        if p.len() >= 2 && g["refreshing"] != json!(true) && p.values().any(|x| x["name"] != "m.jpg") {
            break (g, p);
        }
        assert!(t.elapsed() < Duration::from_secs(30), "cy never saw the group: {g}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let cols: Vec<&serde_json::Value> = p.iter().filter(|(n, _)| n.as_str() != "m.jpg").map(|(_, x)| x).collect();
    assert!(!cols.is_empty(), "{g}");
    for c in cols {
        assert_eq!(c["v3"]["details"]["date"], json!(null), "Keep reads only Cy's own undated file, so no date is promised: {g}");
    }
}

/// Review round 3 (A1): a View-only copy I can see has a date, my binnable copy has none: null.
#[tokio::test]
async fn r1031_details_date_ignores_a_view_only_copys_date() {
    r1031_details_ignore_others_dated_copy("r1031-a1-view", "view").await;
}

/// Review round 3 (A2): Ben's Edit-shared copy has a date, my copy has none: null (Keep never
/// reads a copy that is Ben's).
#[tokio::test]
async fn r1031_details_date_ignores_an_edit_shared_copys_date() {
    r1031_details_ignore_others_dated_copy("r1031-a2-edit", "edit").await;
}

/// Review: names a Keep moved into BEN's sidecar must not reach Dan, who only has his own
/// byte-identical copy of the same picture (no share).
#[tokio::test]
async fn r1031_ben_keep_names_never_reach_a_stranger_with_an_identical_copy() {
    use super::lookalike_keep_moves_tests::{KEEP, binned, body, ids_of, side_of};
    use super::lookalike_v3_tests::{app_with, group, only_pairs, pairs, tag_people};
    let f = [("ben/T/a.jpg", (80, 60)), ("ben/T/b.jpg", (72, 54)), ("dan/D/a.jpg", (80, 60)), ("dan/D/c.jpg", (64, 48)), ("ada/M/c.jpg", (64, 48))];
    let (app, th) = app_with("r1031-leak", &["ada", "ben", "dan"], &f).await;
    assert_eq!(th["ben/T/a.jpg"], th["dan/D/a.jpg"], "setup: identical pictures share a thumbnail key");
    only_pairs(&app, &th, &[("ben/T/a.jpg", "ben/T/b.jpg", "saved"), ("dan/D/a.jpg", "dan/D/c.jpg", "colours")]).await;
    tag_people(&app, &th, "ben/T/b.jpg", &["Grandma Rose"]);
    let ids = ids_of(&app);
    let (g, _) = group(&app, "ben", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ben"), &[], &body(&g, &[&ids["ben/T/b.jpg"]], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![ids["ben/T/b.jpg"].clone()]), "{}", r.json);
    let moved = super::keep_merge::keep_people(side_of(&app, "ben/T/a.jpg").as_deref());
    assert_eq!(moved, vec!["Grandma Rose".to_string()], "setup: Ben's Keep moved the names into his sidecar");
    let t = std::time::Instant::now();
    let d = loop {
        let r = get(&app, "/api/photos/lookalikes", Some("dan"), &[]).await;
        if r.json["refreshing"] != json!(true) && r.json.to_string().contains("c.jpg") {
            break r.json;
        }
        assert!(t.elapsed() < std::time::Duration::from_secs(30), "dan never fresh: {}", r.json);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    let s = d.to_string();
    eprintln!(
        "R1031 leak: dan sees Grandma in version.cells={} v3.cells={}",
        s.contains("Grandma") && d.to_string().contains("\"version\""),
        s.contains("Grandma")
    );
    assert!(!s.contains("Grandma"), "Ben's Keep-moved names reached Dan: {s}");
    // Ada has a server folder with Ben's picture and its details, and her own copy of Dan's c.jpg.
    let dir = "ben/starbase-mounts/T";
    let _ = copies_in(&app, dir, &["ben/T/a.jpg"]).await;
    give(&app, dir, "ada", "view").await;
    super::lookalike_cache_tests::worker_done(&app).await;
    // `pairs`, not `only_pairs`: that one waits for as many sketches as pictures, and the sketch of
    // Ben's b.jpg, in the Bin now, stays.
    pairs(&app, &th, &[("dan/D/a.jpg", "dan/D/c.jpg", "colours")]);
    // Roles: ada has the server folder too (view), so its names show in her Look-alikes
    // (James 14 Dec; positive control of the same read).
    let t = std::time::Instant::now();
    loop {
        let r = get(&app, "/api/photos/lookalikes", Some("ada"), &[]).await;
        if r.json["refreshing"] != json!(true) && r.json.to_string().contains("Grandma") {
            break;
        }
        assert!(t.elapsed() < std::time::Duration::from_secs(30), "ada never saw Ben's names: {}", r.json);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    // Card 345 S4 (James 19 Dec): with Ben's folder shared with Dan by name (View), Dan may open
    // Ben's copy from Shared with me, but it is never in his Look-alikes, names included.
    let _ = app.store.synced_folders();
    let ok = send(&app, "POST", "/api/folders/sharing?path=ben%2FT", Some("ben"), &[], &json!({"people": {"dan": "view"}}).to_string()).await;
    assert_eq!(ok.status, 200, "{}", ok.json);
    let d = super::lookalike_v3_tests::checked_lookalikes(&app, "dan", "/api/photos/lookalikes").await;
    assert!(d.json.to_string().contains("c.jpg"), "control: Dan's own group is read: {}", d.json);
    let s = d.json.to_string();
    assert!(!s.contains("Grandma") && !s.contains(&ids["ben/T/a.jpg"]), "Ben's copy shared by name in Dan's Look-alikes: {s}");
}

/// Review r1031 round 2 (mutant R-M6): the Size cell of a lesser copy reads "worse" when the
/// version best is the bigger file, "better" when it is the smaller one. Both directions occur
/// in this group (B is smaller than its best A; D is not smaller than its best C), so a swap of
/// the two words fails here at one of the two asserts below.
#[tokio::test]
async fn r1031_size_cell_says_worse_for_a_smaller_file_and_better_for_a_bigger_one() {
    use super::lookalike_v3_tests::{app_with, group, only_pairs};
    let f = [("ada/T/a.jpg", (400, 300)), ("ada/T/b.jpg", (80, 60)), ("ada/T/c.jpg", (64, 48)), ("ada/T/d.jpg", (56, 42))];
    let (app, th) = app_with("r1031-size-dir", &["ada"], &f).await;
    // Card 399: wait for the look-alike worker first and drop the pairs it found itself (under
    // load it had grouped three of the four before these pairs were written: "3 != 4").
    only_pairs(
        &app,
        &th,
        &[
            ("ada/T/a.jpg", "ada/T/b.jpg", "saved"),
            ("ada/T/a.jpg", "ada/T/c.jpg", "colours"),
            ("ada/T/a.jpg", "ada/T/d.jpg", "colours"),
            ("ada/T/b.jpg", "ada/T/c.jpg", "colours"),
            ("ada/T/b.jpg", "ada/T/d.jpg", "colours"),
            ("ada/T/c.jpg", "ada/T/d.jpg", "saved"),
        ],
    )
    .await;
    let (g, p) = group(&app, "ada", "a.jpg").await;
    assert_eq!(p.len(), 4, "{g}");
    let size = |n: &str| p[n]["size"].as_u64().unwrap() as u128;
    let size_outcome = |n: &str| p[n]["v3"]["cells"].as_array().unwrap().iter().find(|c| c["check"] == json!(9)).unwrap()["outcome"].clone();
    // (lesser copy, its version best): B against A, D against C.
    let mut seen = Vec::new();
    for (n, best) in [("b.jpg", "a.jpg"), ("d.jpg", "c.jpg")] {
        let (mine, theirs) = (size(n), size(best));
        assert!(mine.max(theirs) * 100 >= mine.min(theirs) * 102, "setup: {n} {mine} vs {best} {theirs} within 2%: {g}");
        let want = if mine < theirs { "worse" } else { "better" };
        assert_eq!(size_outcome(n), json!(want), "{n} ({mine}) against {best} ({theirs}): {g}");
        seen.push(want);
    }
    assert!(seen.contains(&"worse"), "setup: no smaller-than-best file in this group, so the 'worse' word is not tested: {seen:?} {g}");
}

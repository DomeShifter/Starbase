//! Card 368 S13b (owner, 20 Dec): the truth table of plan-368-s13b-truth, through GET
//! /api/photos/lookalikes. Check 10 = "Earliest date taken": an earlier DAY wins, a dated copy
//! beats an undated one, same day, both undated or unreadable is a TIE; the final pick is
//! neutral (the content fingerprint, then the path). The save time decides nothing.
//!
//! In every scene a.jpg is written FIRST (saved first) and sorts first by path, and its bytes
//! have the HIGHER fingerprint (likewise c.jpg against d.jpg): a save-time or a path tie-break
//! would pick a.jpg, the target picks by date, then by the lower fingerprint.
//!
//! Every row is checked and every miss is listed together (one run shows the whole table).
//! Plan rows not here: 11 ("Make this the best copy" is the app's own choice: the server's answer
//! does not change, so there is no route scene; the app tests cover it) and 13 (a one-version
//! group IS rows 1-7). Row 12 (another person's copy whose date shows) is row 14's scene: since
//! card 345 S4 a by-name share leaves Look-alikes, so another person's copy is only ever in a
//! group of the server owner's library; its date cell is asserted there. Row 17 is an ordinary
//! dated copy (owner 20 Dec: no never-set-clock floor).

use super::lookalike_giver_tests::v3;
use super::lookalike_reviewed_tests::{best_of, listed, padded};
use super::lookalike_v3_tests::{app_with_bytes, meta, only_pairs};
use super::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// One picture's bytes: the same picture data for every `pad` (`Same` branch: an identical
/// pair, only the file differs), or another picture (`mark` > 0: a square moved, a re-save).
fn pic(mark: u32, pad: usize) -> Vec<u8> {
    let mut img = halves(80, 60);
    if mark > 0 {
        for x in 4 * mark..4 * mark + 12 {
            for y in 40..52 {
                img.put_pixel(x, y, image::Rgb([0, 200, 0]));
            }
        }
    }
    padded(jpeg(&img), 1600 + pad)
}

fn sha(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

/// `blobs` sorted so the HIGHEST fingerprint comes first (it goes to a.jpg).
fn by_hash_desc(mut blobs: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    blobs.sort_by_key(|b| std::cmp::Reverse(sha(b)));
    blobs
}

#[derive(Default)]
struct Scene {
    row: u8,
    what: &'static str,
    /// (file under ada/, or under ben/ when it starts with "ben/"; bytes; date taken in the index).
    files: Vec<(&'static str, Vec<u8>, Option<&'static str>)>,
    /// (file, file, tier).
    pairs: Vec<(&'static str, &'static str, &'static str)>,
    best: &'static str,
    /// (file, why key, v3 default, row 10 outcome; "" = best/lost/same from the why) for every
    /// file of the group, best included.
    cols: Vec<(&'static str, &'static str, &'static str, &'static str)>,
    /// Files that must NOT be in the group (a regroup).
    out: Vec<&'static str>,
    /// A file whose picture can't be read when the page is worked out (removed from the disk).
    blind: Option<&'static str>,
    /// The best copy may receive a date (another person's dated copy, row 14).
    may_fill: bool,
}

const D2013: &str = "2013-05-16T10:00:00";
const D2014: &str = "2014-06-01T10:00:00";
const D2016: &str = "2016-02-02T10:00:00";
const D2017: &str = "2017-03-03T10:00:00";

fn full(f: &str) -> String {
    if f.starts_with("ben/") { f.to_string() } else { format!("ada/{f}") }
}

fn scenes() -> Vec<Scene> {
    let same2 = || by_hash_desc(vec![pic(0, 0), pic(0, 7)]);
    let re2 = || by_hash_desc(vec![pic(1, 0), pic(3, 0)]);
    let [s0, s1] = <[Vec<u8>; 2]>::try_from(same2()).unwrap();
    let [r0, r1] = <[Vec<u8>; 2]>::try_from(re2()).unwrap();
    let [x0, x1] = <[Vec<u8>; 2]>::try_from(by_hash_desc(vec![pic(6, 0), pic(6, 7)])).unwrap();
    let three = by_hash_desc(vec![pic(1, 0), pic(3, 0), pic(5, 0)]);
    let nd = "lost.no_difference";
    let lt = "lost.later_taken";
    let knd = "kept.no_difference";
    vec![
        Scene {
            row: 1,
            what: "identical pair, both undated",
            files: vec![("T/a.jpg", s0.clone(), None), ("T/b.jpg", s1.clone(), None)],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved")],
            best: "b.jpg",
            cols: vec![("b.jpg", knd, "keep", ""), ("a.jpg", nd, "bin", "")],
            ..Default::default()
        },
        Scene {
            row: 2,
            what: "identical pair, only b dated",
            files: vec![("T/a.jpg", s1.clone(), None), ("T/b.jpg", s0.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep", ""), ("a.jpg", lt, "bin", "")],
            ..Default::default()
        },
        Scene {
            row: 3,
            what: "identical pair, a 2016, b 2013",
            files: vec![("T/a.jpg", s1.clone(), Some(D2016)), ("T/b.jpg", s0.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep", ""), ("a.jpg", lt, "bin", "")],
            ..Default::default()
        },
        Scene {
            row: 4,
            what: "identical pair, same day (a 08:00, b 18:00)",
            files: vec![("T/a.jpg", s0.clone(), Some("2013-05-16T08:00:00")), ("T/b.jpg", s1.clone(), Some("2013-05-16T18:00:00"))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved")],
            best: "b.jpg",
            cols: vec![("b.jpg", knd, "keep", ""), ("a.jpg", nd, "bin", "")],
            ..Default::default()
        },
        Scene {
            row: 5,
            what: "identical triple, taken c<a, b undated",
            files: vec![("T/a.jpg", pic(0, 0), Some(D2016)), ("T/b.jpg", pic(0, 5), None), ("T/c.jpg", pic(0, 9), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved"), ("T/a.jpg", "T/c.jpg", "saved"), ("T/b.jpg", "T/c.jpg", "saved")],
            best: "c.jpg",
            cols: vec![("c.jpg", "kept", "keep", ""), ("a.jpg", lt, "bin", ""), ("b.jpg", lt, "bin", "")],
            ..Default::default()
        },
        Scene {
            row: 6,
            what: "re-save b taken before a; c alike to a only (regroup)",
            files: vec![("T/a.jpg", r0.clone(), Some(D2016)), ("T/b.jpg", r1.clone(), Some(D2013)), ("T/c.jpg", pic(5, 0), Some(D2016))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved"), ("T/a.jpg", "T/c.jpg", "saved")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep", ""), ("a.jpg", lt, "bin", "")],
            out: vec!["c.jpg"],
            ..Default::default()
        },
        Scene {
            row: 7,
            what: "r906: re-save pair, only b dated",
            files: vec![("T/a.jpg", r0.clone(), None), ("T/b.jpg", r1.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep", ""), ("a.jpg", lt, "bin", "")],
            ..Default::default()
        },
        Scene {
            // Version 1 = a; version 2 = {c, d} (re-saves of each other, a's colours changed).
            // d was taken before a, c after: d is the earliest of all, so the group is built
            // around d and d is the best; a stays as its own version; c goes ("Taken later").
            row: 8,
            what: "centre a; version 2 = re-saves c, d; d taken before a",
            files: vec![("T/a.jpg", pic(0, 0), Some(D2014)), ("T/c.jpg", r0.clone(), Some(D2017)), ("T/d.jpg", r1.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/c.jpg", "colours"), ("T/a.jpg", "T/d.jpg", "colours"), ("T/c.jpg", "T/d.jpg", "saved")],
            best: "d.jpg",
            // A column's why is against the group's best copy; its row-10 outcome against its
            // own version's best (a is version 1's best: kept, "best" on its row).
            cols: vec![("d.jpg", "kept", "keep", "best"), ("a.jpg", lt, "keep", "best"), ("c.jpg", lt, "bin", "lost")],
            ..Default::default()
        },
        Scene {
            // Two versions, each an identical pair. Version 1 {a, b}: b taken first (2013), a
            // 2016. Version 2 {c, d}: c taken first (2014) though c has the HIGHER fingerprint and
            // was saved first: c is version 2's best by the date alone.
            row: 9,
            what: "two versions of identical pairs, dates against save times",
            files: vec![
                ("T/a.jpg", s0.clone(), Some(D2016)),
                ("T/b.jpg", s1.clone(), Some(D2013)),
                ("T/c.jpg", x0.clone(), Some(D2014)),
                ("T/d.jpg", x1.clone(), Some(D2017)),
            ],
            pairs: vec![
                ("T/a.jpg", "T/b.jpg", "saved"),
                ("T/c.jpg", "T/d.jpg", "saved"),
                ("T/a.jpg", "T/c.jpg", "colours"),
                ("T/a.jpg", "T/d.jpg", "colours"),
                ("T/b.jpg", "T/c.jpg", "colours"),
                ("T/b.jpg", "T/d.jpg", "colours"),
            ],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep", "best"), ("a.jpg", lt, "bin", "lost"), ("c.jpg", lt, "keep", "best"), ("d.jpg", lt, "bin", "lost")],
            ..Default::default()
        },
        Scene {
            // b can't be read to tell its date when the page is worked out: a tie at check 10
            // (never its old date, never "still reading"), so the fingerprint decides: b.
            row: 10,
            what: "identical pair, b blind, a dated",
            files: vec![("T/a.jpg", s0.clone(), Some(D2013)), ("T/b.jpg", s1.clone(), Some(D2016))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved")],
            best: "b.jpg",
            // a's row-10 outcome against an unreadable best is "na" (no claim either way).
            cols: vec![("b.jpg", knd, "keep", ""), ("a.jpg", nd, "bin", "na")],
            blind: Some("T/b.jpg"),
            ..Default::default()
        },
        Scene {
            // Ben's dated copy (ada owns the server: it is in her library). Check 1 decides:
            // a is hers. Row 12: Ben's copy's date shows in row 10 (she sees it in All photos).
            row: 14,
            what: "identical pair, b dated but Ben's",
            files: vec![("T/a.jpg", s1.clone(), None), ("ben/T/b.jpg", s0.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "ben/T/b.jpg", "saved")],
            best: "a.jpg",
            cols: vec![("a.jpg", "kept", "keep", "best"), ("b.jpg", "lost.not_yours", "hard", "better")],
            may_fill: true,
            ..Default::default()
        },
        Scene {
            row: 15,
            what: "identical copies in two sorted folders, same date",
            files: vec![("T/a.jpg", s0.clone(), Some(D2013)), ("U/b.jpg", s1.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "U/b.jpg", "saved")],
            best: "b.jpg",
            cols: vec![("b.jpg", knd, "keep", ""), ("a.jpg", nd, "bin", "")],
            ..Default::default()
        },
        Scene {
            row: 16,
            what: "same-day re-save pair",
            files: vec![("T/a.jpg", r0.clone(), Some("2013-05-16T07:00:00")), ("T/b.jpg", r1.clone(), Some("2013-05-16T21:00:00"))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved")],
            best: "b.jpg",
            cols: vec![("b.jpg", knd, "keep", ""), ("a.jpg", nd, "bin", "")],
            ..Default::default()
        },
        Scene {
            // Owner 20 Dec: no wider never-set-clock rule; a camera date minutes after the
            // reset moment is an ordinary date.
            row: 17,
            what: "near-unset camera date is an ordinary date",
            files: vec![("T/a.jpg", s0.clone(), Some("2000-01-01T00:05:00")), ("T/b.jpg", s1.clone(), Some(D2014))],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved")],
            best: "a.jpg",
            cols: vec![("a.jpg", "kept", "keep", ""), ("b.jpg", lt, "bin", "")],
            ..Default::default()
        },
        Scene {
            row: 18,
            what: "whole group undated, three re-saves",
            files: vec![("T/a.jpg", three[0].clone(), None), ("T/b.jpg", three[1].clone(), None), ("T/c.jpg", three[2].clone(), None)],
            pairs: vec![("T/a.jpg", "T/b.jpg", "saved"), ("T/a.jpg", "T/c.jpg", "saved"), ("T/b.jpg", "T/c.jpg", "saved")],
            best: "c.jpg",
            cols: vec![("c.jpg", knd, "keep", ""), ("a.jpg", nd, "bin", ""), ("b.jpg", nd, "bin", "")],
            ..Default::default()
        },
    ]
}

fn cell10(p: &HashMap<String, Value>, name: &str) -> Value {
    v3(p, name, "cells").as_array().unwrap().iter().find(|c| c["check"] == json!(10)).cloned().unwrap_or(Value::Null)
}

/// Every row of the table, every miss listed together.
#[tokio::test]
async fn s13b_truth_table() {
    // The scenes side by side (each has its own server and folder): most of a scene is waiting
    // for the server's own readers.
    let local = tokio::task::LocalSet::new();
    let miss: Vec<String> = local
        .run_until(async {
            let all: Vec<_> = scenes().into_iter().map(|s| tokio::task::spawn_local(async move { scene(&s).await })).collect();
            let mut miss = Vec::new();
            for h in all {
                miss.extend(h.await.unwrap());
            }
            miss
        })
        .await;
    // One line, so a log that keeps only the panic line still shows every miss.
    assert!(miss.is_empty(), "{} misses: {}", miss.len(), miss.join(" || "));
}

async fn scene(s: &Scene) -> Vec<String> {
    let mut miss = Vec::new();
    let tag = format!("row {} ({})", s.row, s.what);
    let mut bad = |ok: bool, m: String| {
        if !ok {
            miss.push(format!("{tag}: {m}"));
        }
    };
    let files: Vec<(String, Vec<u8>)> = s.files.iter().map(|(f, b, _)| (full(f), b.clone())).collect();
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(f, b)| (f.as_str(), b.clone())).collect();
    let users: &[&str] = if s.files.iter().any(|f| f.0.starts_with("ben/")) { &["ada", "ben"] } else { &["ada"] };
    let (app, th) = app_with_bytes(&format!("lk-s13b-row{}", s.row), users, &refs, None).await;
    let pairs: Vec<(String, String, &str)> = s.pairs.iter().map(|(a, b, t)| (full(a), full(b), *t)).collect();
    let list: Vec<(&str, &str, &str)> = pairs.iter().map(|(a, b, t)| (a.as_str(), b.as_str(), *t)).collect();
    only_pairs(&app, &th, &list).await;
    for (f, _, d) in &s.files {
        meta(&app, &full(f), *d, None, None);
    }
    if let Some(f) = s.blind {
        super::hold_index_lag(&app.store.root);
        let path = full(f);
        std::fs::remove_file(app.store.full(&path)).unwrap();
        // A new file at the path, so nothing kept from an earlier read answers for it.
        service(&app.store).unwrap().with_db(|ix| ix.conn().execute("UPDATE photos SET mtime_ns = mtime_ns + 1 WHERE path = ?1", [&path]).unwrap());
    }
    let (g, p) = listed(&app, s.best).await;
    if g.is_null() {
        bad(false, format!("no group around {}", s.best));
        return miss;
    }
    bad(best_of(&p) == s.best, format!("best copy {} (want {})", best_of(&p), s.best));
    bad(p.len() == s.cols.len(), format!("the group's members {:?}", p.keys().collect::<Vec<_>>()));
    for out in &s.out {
        bad(!p.contains_key(*out), format!("{out} should have left the group (regroup)"));
    }
    let dates: HashMap<&str, Option<&str>> = s.files.iter().map(|(f, _, d)| (f.rsplit('/').next().unwrap(), *d)).collect();
    let blind = s.blind.map(|f| f.rsplit('/').next().unwrap());
    for (name, why, default, out10) in &s.cols {
        if !p.contains_key(*name) {
            bad(false, format!("{name} missing from the group"));
            continue;
        }
        let got_why = p[*name]["version"]["why"]["key"].clone();
        bad(got_why == json!(why), format!("{name} why {got_why} (want {why})"));
        let got_default = v3(&p, name, "default");
        bad(got_default == json!(default), format!("{name} default (= tick = header) {got_default} (want {default})"));
        // Row 10: the date taken, no date, or not readable (never a save time).
        let c = cell10(&p, name);
        if blind == Some(*name) {
            bad(c["value"].is_null() && c["recorded"] == json!("unread"), format!("{name} row 10 not readable: {c}"));
        } else {
            match dates[name] {
                Some(d) => bad(c["value"].as_str().is_some_and(|v| v.starts_with(d)), format!("{name} row 10 shows {d}: {c}")),
                None => bad(c["value"].is_null() && c["recorded"] == json!("none"), format!("{name} row 10 No date taken: {c}")),
            }
        }
        let want = match *out10 {
            "" if name == &s.best => "best",
            "" if *why == "lost.later_taken" => "lost",
            "" => "same",
            o => o,
        };
        bad(c["outcome"] == json!(want), format!("{name} row 10 outcome {} (want {want})", c["outcome"]));
        // Never a reason from the save time.
        let text = p[*name].to_string();
        bad(!text.contains("newer_file"), format!("{name} gives the save time as a reason: {text}"));
    }
    // Keep writes no date onto the best copy: it already has the earliest date, or none moves.
    if !s.may_fill {
        let plan = v3(&p, s.best, "plan");
        bad(plan["added"].as_array().is_none_or(|a| a.iter().all(|m| m["field"] != json!("date"))), format!("a date would be written: {plan}"));
    }
    miss
}

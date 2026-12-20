//! Card 368 S13b (owner, 20 Dec): the truth table of plan-368-s13b-truth, through GET
//! /api/photos/lookalikes. Check 10 = "Earliest date taken": an earlier DAY wins, a dated copy
//! beats an undated one, same day or both undated is a TIE; the final pick is neutral (the
//! content fingerprint, then the path). The save time decides nothing.
//!
//! In every scene a.jpg is written FIRST (saved first) and sorts first by path, and its bytes
//! have the HIGHER fingerprint: a save-time or a path tie-break would pick a.jpg, the target
//! picks by date, then by the lower fingerprint.
//!
//! Rows 8, 9, 10, 11, 12, 14 of the plan: see the PR body (unit tests in
//! best_copy_taken_tests.rs, or unchanged by this slice).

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

struct Scene {
    row: u8,
    what: &'static str,
    /// (file under ada/, bytes, date taken in the index).
    files: Vec<(&'static str, Vec<u8>, Option<&'static str>)>,
    pairs: Vec<(&'static str, &'static str)>,
    best: &'static str,
    /// (file, why key, v3 default) for every file of the group, best included.
    cols: Vec<(&'static str, &'static str, &'static str)>,
    /// Files that must NOT be in the group (a regroup).
    out: Vec<&'static str>,
}

const D2013: &str = "2013-05-16T10:00:00";
const D2016: &str = "2016-02-02T10:00:00";

fn scenes() -> Vec<Scene> {
    let same2 = || by_hash_desc(vec![pic(0, 0), pic(0, 7)]);
    let re2 = || by_hash_desc(vec![pic(1, 0), pic(3, 0)]);
    let [s0, s1] = <[Vec<u8>; 2]>::try_from(same2()).unwrap();
    let [r0, r1] = <[Vec<u8>; 2]>::try_from(re2()).unwrap();
    let three = by_hash_desc(vec![pic(1, 0), pic(3, 0), pic(5, 0)]);
    let nd = "lost.no_difference";
    let lt = "lost.later_taken";
    vec![
        Scene {
            row: 1,
            what: "identical pair, both undated",
            files: vec![("T/a.jpg", s0.clone(), None), ("T/b.jpg", s1.clone(), None)],
            pairs: vec![("T/a.jpg", "T/b.jpg")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept.no_difference", "keep"), ("a.jpg", nd, "bin")],
            out: vec![],
        },
        Scene {
            row: 2,
            what: "identical pair, only b dated",
            files: vec![("T/a.jpg", s1.clone(), None), ("T/b.jpg", s0.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/b.jpg")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep"), ("a.jpg", lt, "bin")],
            out: vec![],
        },
        Scene {
            row: 3,
            what: "identical pair, a 2016, b 2013",
            files: vec![("T/a.jpg", s1.clone(), Some(D2016)), ("T/b.jpg", s0.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/b.jpg")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep"), ("a.jpg", lt, "bin")],
            out: vec![],
        },
        Scene {
            row: 4,
            what: "identical pair, same day (a 08:00, b 18:00)",
            files: vec![("T/a.jpg", s0.clone(), Some("2013-05-16T08:00:00")), ("T/b.jpg", s1.clone(), Some("2013-05-16T18:00:00"))],
            pairs: vec![("T/a.jpg", "T/b.jpg")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept.no_difference", "keep"), ("a.jpg", nd, "bin")],
            out: vec![],
        },
        Scene {
            row: 5,
            what: "identical triple, taken c<a, b undated",
            files: vec![("T/a.jpg", pic(0, 0), Some(D2016)), ("T/b.jpg", pic(0, 5), None), ("T/c.jpg", pic(0, 9), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/b.jpg"), ("T/a.jpg", "T/c.jpg"), ("T/b.jpg", "T/c.jpg")],
            best: "c.jpg",
            cols: vec![("c.jpg", "kept", "keep"), ("a.jpg", lt, "bin"), ("b.jpg", lt, "bin")],
            out: vec![],
        },
        Scene {
            row: 6,
            what: "re-save b taken before a; c alike to a only (regroup)",
            files: vec![("T/a.jpg", r0.clone(), Some(D2016)), ("T/b.jpg", r1.clone(), Some(D2013)), ("T/c.jpg", pic(5, 0), Some(D2016))],
            pairs: vec![("T/a.jpg", "T/b.jpg"), ("T/a.jpg", "T/c.jpg")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep"), ("a.jpg", lt, "bin")],
            out: vec!["c.jpg"],
        },
        Scene {
            row: 7,
            what: "r906: re-save pair, only b dated",
            files: vec![("T/a.jpg", r0.clone(), None), ("T/b.jpg", r1.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "T/b.jpg")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept", "keep"), ("a.jpg", lt, "bin")],
            out: vec![],
        },
        Scene {
            row: 15,
            what: "identical copies in two sorted folders, same date",
            files: vec![("T/a.jpg", s0.clone(), Some(D2013)), ("U/b.jpg", s1.clone(), Some(D2013))],
            pairs: vec![("T/a.jpg", "U/b.jpg")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept.no_difference", "keep"), ("a.jpg", nd, "bin")],
            out: vec![],
        },
        Scene {
            row: 16,
            what: "same-day re-save pair",
            files: vec![("T/a.jpg", r0.clone(), Some("2013-05-16T07:00:00")), ("T/b.jpg", r1.clone(), Some("2013-05-16T21:00:00"))],
            pairs: vec![("T/a.jpg", "T/b.jpg")],
            best: "b.jpg",
            cols: vec![("b.jpg", "kept.no_difference", "keep"), ("a.jpg", nd, "bin")],
            out: vec![],
        },
        Scene {
            // Owner 20 Dec: no wider never-set-clock rule; a camera date minutes after the
            // reset moment is an ordinary date.
            row: 17,
            what: "near-unset camera date is an ordinary date",
            files: vec![("T/a.jpg", s0.clone(), Some("2000-01-01T00:05:00")), ("T/b.jpg", s1.clone(), Some("2014-06-01T10:00:00"))],
            pairs: vec![("T/a.jpg", "T/b.jpg")],
            best: "a.jpg",
            cols: vec![("a.jpg", "kept", "keep"), ("b.jpg", lt, "bin")],
            out: vec![],
        },
        Scene {
            row: 18,
            what: "whole group undated, three re-saves",
            files: vec![("T/a.jpg", three[0].clone(), None), ("T/b.jpg", three[1].clone(), None), ("T/c.jpg", three[2].clone(), None)],
            pairs: vec![("T/a.jpg", "T/b.jpg"), ("T/a.jpg", "T/c.jpg"), ("T/b.jpg", "T/c.jpg")],
            best: "c.jpg",
            cols: vec![("c.jpg", "kept.no_difference", "keep"), ("a.jpg", nd, "bin"), ("b.jpg", nd, "bin")],
            out: vec![],
        },
    ]
}

fn cell10(p: &HashMap<String, Value>, name: &str) -> Value {
    v3(p, name, "cells").as_array().unwrap().iter().find(|c| c["check"] == json!(10)).cloned().unwrap_or(Value::Null)
}

#[tokio::test]
async fn s13b_truth_table() {
    for s in scenes() {
        let tag = format!("row {} ({})", s.row, s.what);
        let files: Vec<(String, Vec<u8>)> = s.files.iter().map(|(f, b, _)| (format!("ada/{f}"), b.clone())).collect();
        let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(f, b)| (f.as_str(), b.clone())).collect();
        let (app, th) = app_with_bytes(&format!("lk-s13b-row{}", s.row), &["ada"], &refs, None).await;
        let pairs: Vec<(String, String)> = s.pairs.iter().map(|(a, b)| (format!("ada/{a}"), format!("ada/{b}"))).collect();
        let list: Vec<(&str, &str, &str)> = pairs.iter().map(|(a, b)| (a.as_str(), b.as_str(), "saved")).collect();
        only_pairs(&app, &th, &list).await;
        for (f, _, d) in &s.files {
            meta(&app, &format!("ada/{f}"), *d, None, None);
        }
        let (g, p) = listed(&app, s.best).await;
        assert!(!g.is_null(), "{tag}: no group around {}", s.best);
        assert_eq!(best_of(&p), s.best, "{tag}: best copy: {g}");
        assert_eq!(p.len(), s.cols.len(), "{tag}: the group's members: {g}");
        for out in &s.out {
            assert!(!p.contains_key(*out), "{tag}: {out} left the group (regroup): {g}");
        }
        let dates: HashMap<&str, Option<&str>> = s.files.iter().map(|(f, _, d)| (f.rsplit('/').next().unwrap(), *d)).collect();
        let mut ticks = 0;
        for (name, why, default) in &s.cols {
            assert_eq!(p[*name]["version"]["why"]["key"], json!(why), "{tag}: {name} why: {g}");
            assert_eq!(v3(&p, name, "default"), json!(default), "{tag}: {name} default (= tick = header): {g}");
            ticks += usize::from(*default == "bin");
            // Row 10: the date taken, or no date (never a save time).
            let c = cell10(&p, name);
            match dates[name] {
                Some(d) => assert!(c["value"].as_str().is_some_and(|v| v.starts_with(d)), "{tag}: {name} row 10 shows {d}: {c}"),
                None => assert_eq!((c["value"].clone(), c["recorded"].clone()), (Value::Null, json!("none")), "{tag}: {name} No date taken: {c}"),
            }
            let want = if name == &s.best {
                "best"
            } else if *why == "lost.later_taken" {
                "lost"
            } else {
                "same"
            };
            assert_eq!(c["outcome"], json!(want), "{tag}: {name} row 10 outcome: {c}");
            // Never a word about the save time.
            let text = p[*name].to_string();
            assert!(!text.contains("newer_file"), "{tag}: {name}: {text}");
        }
        // The app's header counts the ticks and Keep sends them: at least one copy goes.
        assert_eq!(ticks, s.cols.len() - 1, "{tag}: every other copy of the one version is ticked");
        // Keep writes no date onto the best copy: it already has the earliest date, or none moves.
        let plan = v3(&p, s.best, "plan");
        assert!(plan["added"].as_array().is_none_or(|a| a.iter().all(|m| m["field"] != json!("date"))), "{tag}: a date would be written: {plan}");
    }
}

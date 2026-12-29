//! Card 552: while pictures are read in, the worker's small batches don't each go through the
//! whole library, and they still give the same pictures in the same order.

use std::collections::{HashSet, VecDeque};

use rusqlite::params;

use super::content_lookup_tests::{library, steps};
use crate::photos::index::Index;
use crate::photos::{faces, lookalike};

const M: &str = "auraface";

fn done(ix: &Index, thumb: &str) {
    ix.conn()
        .execute("INSERT OR REPLACE INTO faces_done(thumb, model, detect) VALUES(?1, ?2, ?3)", params![thumb, M, faces::DETECT_VERSION])
        .unwrap();
}

fn add(ix: &Index, path: &str, thumb: &str, taken: Option<&str>) {
    ix.conn()
        .execute(
            "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb, taken) VALUES (?1, 'f', ?1, 1, 1, 'image/jpeg', 1, ?2, ?2, ?3)",
            params![path, thumb, taken],
        )
        .unwrap();
}

/// Few dates (many pictures share one, some have none), some contents twice, a third looked at.
fn mixed(n: usize) -> Index {
    let ix = library(0);
    for i in 0..n {
        let taken = (i % 5 != 0).then(|| format!("20{:02}-01-01T10:00:00", 10 + i * 7 % 11));
        add(&ix, &format!("f/p{i}.jpg"), &format!("t{}", if i % 9 == 0 { i / 2 } else { i }), taken.as_deref());
        if i % 3 == 0 {
            done(&ix, &format!("t{i}"));
        }
    }
    ix
}

/// The batches of a whole run, each looked at before the next is asked for.
fn run(ix: &Index, mut next: impl FnMut(&Index) -> Vec<String>) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    loop {
        let b = next(ix);
        if b.is_empty() {
            return out;
        }
        b.iter().for_each(|t| done(ix, t));
        out.push(b);
        assert!(out.len() < 1000, "the run never ends");
    }
}

/// 320 new pictures among 3,000, in batches of 16.
#[test]
fn a_run_for_faces_does_not_read_the_library_for_each_batch() {
    let mut ix = library(3000);
    (320..3000).for_each(|i| done(&ix, &format!("h{i:x}")));
    done(&ix, "same");
    let (one, _) = steps(&mut ix, |ix| faces::todo(ix, M, 16).unwrap());
    assert!(one > 3000, "control: one look goes through the library: {one}");
    let mut ahead = VecDeque::new();
    let (all, batches) = steps(&mut ix, |ix| run(ix, |ix| faces::todo_next(ix, M, 16, &HashSet::new(), &mut ahead).unwrap()));
    println!("steps: one look {one}, {} batches {all}", batches.len());
    assert_eq!(batches.concat().len(), 320);
    assert!(all < one * 6, "every batch reads the whole library: {all} steps for {} batches, one look is {one}", batches.len());
}

#[test]
fn a_run_for_faces_gives_the_same_pictures_in_the_same_order() {
    for n in [40, 900] {
        for skip in [HashSet::new(), (0..n).step_by(4).map(|i| format!("t{i}")).collect::<HashSet<_>>()] {
            let old = run(&mixed(n), |ix| faces::todo(ix, M, 16 + skip.len()).unwrap().into_iter().filter(|t| !skip.contains(t)).take(16).collect());
            let mut ahead = VecDeque::new();
            let new = run(&mixed(n), |ix| faces::todo_next(ix, M, 16, &skip, &mut ahead).unwrap());
            assert!(old.concat().len() > n / 4, "control: there is work");
            assert!(new.iter().all(|b| b.len() <= 16), "a batch is too big");
            assert_eq!(new.concat(), old.concat(), "{n} pictures, {} left out", skip.len());
        }
    }
}

/// What changes while a batch runs counts for the next one.
#[test]
fn a_run_for_faces_sees_what_changed_meanwhile() {
    let ix = library(0);
    (0..60).for_each(|i| add(&ix, &format!("f/{i}.jpg"), &format!("t{i}"), Some(&format!("2020-01-01T10:00:{:02}", 59 - i))));
    let (mut ahead, mut skip) = (VecDeque::new(), HashSet::new());
    let first = faces::todo_next(&ix, M, 16, &skip, &mut ahead).unwrap();
    assert_eq!(first, (0..16).map(|i| format!("t{i}")).collect::<Vec<_>>());
    first.iter().for_each(|t| done(&ix, t));
    ix.conn().execute_batch("DELETE FROM photos WHERE thumb = 't16'; UPDATE photos SET state = 0 WHERE thumb = 't17'").unwrap();
    skip.insert("t18".to_string()); // moved into a shared drive
    done(&ix, "t19");
    add(&ix, "f/new.jpg", "new", Some("2099-01-01T00:00:00"));
    let rest = run(&ix, |ix| faces::todo_next(ix, M, 16, &skip, &mut ahead).unwrap()).concat();
    // Each once; not t16 to t19; and the one that arrived meanwhile. (`same` is `library`'s own.)
    let mut want: Vec<String> = (20..60).map(|i| format!("t{i}")).chain(["new".to_string(), "same".to_string()]).collect();
    let mut got = rest.clone();
    want.sort();
    got.sort();
    assert_eq!(got, want);
    // Nothing left, then one more arrives: not "nothing new".
    add(&ix, "f/later.jpg", "later", None);
    assert_eq!(faces::todo_next(&ix, M, 16, &skip, &mut ahead).unwrap(), ["later"]);
}

/// The look-alike step loads all sketches only when one of them was not compared yet.
#[test]
fn nothing_new_to_compare_loads_no_sketches() {
    let mut ix = library(0);
    let sketch = |i: u64| lookalike::Sketch { phash: i * 7919, dhash: i, w: 256, h: 192, flat: 900 };
    (0..3000).for_each(|i| lookalike::put(&ix, &format!("t{i}"), Some(&sketch(i))).unwrap());
    let (all, rows) = steps(&mut ix, |ix| lookalike::search_load(ix).unwrap());
    assert!(rows.len() == 3000 && all > 3000, "control: new ones are compared with all: {all}");
    ix.conn().execute("UPDATE lookalike_hash SET searched = 1", []).unwrap();
    // A thumbnail that could not be read is not something to compare.
    lookalike::put(&ix, "unreadable", None).unwrap();
    let (rest, rows) = steps(&mut ix, |ix| lookalike::search_load(ix).unwrap());
    println!("steps: with new ones {all}, with none {rest}");
    assert!(!rows.iter().any(|r| r.2), "control: nothing new");
    assert!(rest < 500, "all sketches are read though nothing is new: {rest} steps");
    lookalike::put(&ix, "t5", Some(&sketch(5))).unwrap();
    let rows = lookalike::search_load(&ix).unwrap();
    assert_eq!((rows.len(), rows.iter().filter(|r| r.2).count()), (3000, 1), "one made again: compared with all");
}

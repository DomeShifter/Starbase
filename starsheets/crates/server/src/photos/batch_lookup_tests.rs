//! Card 552: while pictures are read in, the worker's small batches don't each go through the
//! whole library, and they still give the same pictures in the same order.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::params;
use serde_json::json;

use super::content_lookup_tests::{library, steps};
use super::drive_faces_tests::world;
use crate::photos::index::Index;
use crate::photos::{Photos, faces, lookalike, service};
use crate::{auth, spaces};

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

/// A person's drive pictures (more than one asking's worth) all newer than the own ones.
#[test]
fn many_left_out_in_front_hide_nothing() {
    let ix = library(0);
    let skip: HashSet<String> = (0..700).map(|i| format!("d{i}")).collect();
    (0..700).for_each(|i| add(&ix, &format!("f/d{i}.jpg"), &format!("d{i}"), Some("2030-01-01T00:00:00")));
    (0..40).for_each(|i| add(&ix, &format!("f/o{i}.jpg"), &format!("o{i}"), Some("2020-01-01T00:00:00")));
    let mut ahead = VecDeque::new();
    let got = run(&ix, |ix| faces::todo_next(ix, M, 16, &skip, &mut ahead).unwrap()).concat();
    assert_eq!(got.len(), 41, "{got:?}");
}

/// Looked at by another model is not looked at.
#[test]
fn another_models_marks_do_not_count() {
    let ix = library(0);
    for i in 0..40 {
        add(&ix, &format!("f/o{i}.jpg"), &format!("o{i}"), None);
        ix.conn().execute("INSERT INTO faces_done(thumb, model, detect) VALUES(?1, 'older', 1)", [format!("o{i}")]).unwrap();
    }
    let mut ahead = VecDeque::new();
    assert_eq!(run(&ix, |ix| faces::todo_next(ix, M, 16, &HashSet::new(), &mut ahead).unwrap()).concat().len(), 41);
}

/// Rows as the reader of new pictures writes them: `path` holds the picture `thumb`.
fn put(ph: &Photos, path: &str, thumb: &str) {
    ph.with_db(|ix| add(ix, path, thumb, None));
}

/// Bob chose the folder Pics: 320 new pictures among 3,000, in batches of 16.
#[tokio::test]
async fn with_chosen_folders_a_run_does_not_work_out_who_covers_what_for_each_batch() {
    let (app, _) = world("kept-run", true, &[]).await;
    let ph = service(&app.store).unwrap();
    let model = ph.face_model().to_string();
    ph.with_db(|ix| {
        ix.conn().execute_batch("BEGIN").unwrap();
        for i in 0..3000 {
            add(ix, &format!("bob/Pics/{i}.jpg"), &format!("t{i}"), None);
            if i >= 320 {
                faces::keep(ix, &format!("t{i}"), &model, &[]).unwrap();
            }
        }
        ix.conn().execute_batch("COMMIT").unwrap();
    });
    let n = Arc::new(AtomicU64::new(0));
    let seen = n.clone();
    let count = move || {
        seen.fetch_add(10, Ordering::Relaxed);
        false
    };
    ph.db().conn_mut().progress_handler(10, Some(count)).unwrap();
    let work = || n.swap(0, Ordering::Relaxed);
    let (mut kept, mut ahead) = (None, VecDeque::new());
    ph.keep_active(&model, &mut kept).unwrap();
    ph.with_db(|ix| faces::scoped_jobs(ix, &kept.as_ref().unwrap().thumbs, &HashSet::new(), 100_000)).unwrap();
    let one = work();
    assert!(one > 3000, "control: one look goes through the library: {one}");
    let (mut all, mut got) = (0, Vec::new());
    loop {
        work();
        ph.keep_active(&model, &mut kept).unwrap();
        let (recheck, jobs) = ph.with_db(|ix| faces::scoped_next(ix, &kept.as_ref().unwrap().thumbs, &HashSet::new(), 16, &mut ahead)).unwrap();
        all += work();
        if recheck {
            break;
        }
        assert!((1..=16).contains(&jobs.len()));
        jobs.iter().for_each(|(t, m)| ph.with_db(|ix| faces::keep(ix, t, m, &[])).unwrap());
        got.extend(jobs.into_iter().map(|(t, _)| t));
    }
    ph.db().conn_mut().progress_handler(0, None::<fn() -> bool>).unwrap();
    println!("steps: one look {one}, {} pictures {all}", got.len());
    assert_eq!((got.len(), got.iter().collect::<HashSet<_>>().len()), (320, 320));
    assert!(all < one * 6, "every batch works it out again: {all} steps, one look is {one}");
}

/// Whatever decides who covers what changes: the kept answer is the one worked out afresh, and no
/// picture that was waiting is looked at for somebody whose folders it left.
#[tokio::test]
async fn what_is_kept_for_chosen_folders_follows_every_change() {
    let (app, _) = world("kept-changes", true, &[]).await;
    let (ph, s) = (service(&app.store).unwrap(), &app.store);
    let model = ph.face_model().to_string();
    for folder in ["bob/More", "ada/Pics", "cy/Pics"] {
        if folder != "cy/Pics" {
            std::fs::create_dir_all(s.full(folder)).unwrap(); // Cy has no account yet
        }
        (0..3).for_each(|i| put(&ph, &format!("{folder}/{i}.jpg"), &format!("{folder}{i}")));
    }
    (0..60).for_each(|i| put(&ph, &format!("bob/Pics/{i}.jpg"), &format!("t{i}")));
    let prefs = |who: &str, folders: &[&str], scope: &str| {
        let mut p = spaces::prefs_for_display(s, who);
        let list: Vec<_> = folders.iter().map(|f| json!({"id": f.replace('/', "-"), "path": f, "label": ""})).collect();
        let bob = spaces::prefs_for_display(s, "bob");
        p.insert("library_paths".into(), bob["library_paths"].clone());
        p["library_paths"]["photos_only"] = json!(list);
        p["library_paths"]["face_scope"] = json!(scope);
        spaces::replace_prefs(s, who, &p).unwrap();
    };
    let sql = |q: &str| assert_eq!(ph.with_db(|ix| ix.conn().execute(q, [])).unwrap(), 1, "{q}");
    type Change<'a> = (&'a str, Box<dyn Fn() + 'a>);
    let changes: Vec<Change> = vec![
        ("the face model of an account", Box::new(|| prefs("bob", &["bob/Pics"], "b"))),
        ("a second account chooses", Box::new(|| prefs("ada", &["ada/Pics"], "a"))),
        ("a folder more", Box::new(|| prefs("bob", &["bob/Pics", "bob/More"], "b"))),
        ("a folder that can't be reached", Box::new(|| std::fs::rename(s.full("bob/More"), s.full("bob/Away")).unwrap())),
        ("reached again", Box::new(|| std::fs::rename(s.full("bob/Away"), s.full("bob/More")).unwrap())),
        ("a folder less", Box::new(|| prefs("bob", &["bob/Pics"], "b"))),
        ("moved out of the folder", Box::new(|| sql("UPDATE photos SET path = 'bob/Other/1.jpg' WHERE thumb = 't1'"))),
        ("moved into a drive", Box::new(|| sql("UPDATE photos SET path = '+x/2.jpg' WHERE thumb = 't2'"))),
        ("moved to another account", Box::new(|| sql("UPDATE photos SET path = 'ada/Pics/t3.jpg' WHERE thumb = 't3'"))),
        ("removed", Box::new(|| sql("DELETE FROM photos WHERE thumb = 't4'"))),
        ("to be read again", Box::new(|| sql("UPDATE photos SET state = 0 WHERE thumb = 't5'"))),
        ("a new picture", Box::new(|| put(&ph, "bob/Pics/new.jpg", "new"))),
        (
            "an account more",
            Box::new(|| {
                auth::add(s, "cy", "Cy", "cypassword1").unwrap();
                std::fs::create_dir_all(s.full("cy/Pics")).unwrap();
                prefs("cy", &["cy/Pics"], "c");
            }),
        ),
        ("an account less", Box::new(|| auth::remove(s, "cy").unwrap())),
        ("other folders", Box::new(|| prefs("bob", &["bob/More"], "b"))),
    ];
    let fresh = || ph.active_face_libraries(&model).unwrap();
    let mut kept = None;
    ph.keep_active(&model, &mut kept).unwrap();
    for (what, change) in changes {
        let before = fresh();
        assert_eq!(kept.as_ref().unwrap().thumbs, before, "before {what}");
        // Everything there is waits in the list when the change comes.
        let mut ahead = VecDeque::new();
        ph.with_db(|ix| faces::scoped_next(ix, &before, &HashSet::new(), 1, &mut ahead)).unwrap();
        assert!(ahead.len() > 50 || what == "other folders", "control: {}", ahead.len());
        change();
        let now = fresh();
        assert_ne!(now, before, "control: {what} changes nothing");
        ph.keep_active(&model, &mut kept).unwrap();
        let thumbs = &kept.as_ref().unwrap().thumbs;
        assert_eq!(*thumbs, now, "{what}");
        let (_, jobs) = ph.with_db(|ix| faces::scoped_next(ix, thumbs, &HashSet::new(), 1000, &mut ahead)).unwrap();
        assert!(jobs.iter().all(|(t, m)| now.get(m).is_some_and(|of| of.contains(t))), "{what}: a picture nobody covers any more");
    }
    // Nobody chooses any more: nothing is kept.
    for who in ["ada", "bob"] {
        let mut p = spaces::prefs_for_display(s, who);
        p.remove("library_paths");
        spaces::replace_prefs(s, who, &p).unwrap();
    }
    ph.keep_active(&model, &mut kept).unwrap();
    assert!(kept.is_none());
}

/// What was looked at, or put in a shared drive, since the list was made is not given; each other
/// one is given once; "nothing new" is only said when nothing is.
#[test]
fn with_chosen_folders_each_picture_is_looked_up_again() {
    let ix = library(0);
    let set = |r: std::ops::Range<usize>| r.map(|i| format!("t{i}")).collect::<HashSet<_>>();
    let mut active = HashMap::from([("a".to_string(), set(0..60)), ("b".to_string(), set(30..90))]);
    let look = |jobs: &[(String, String)]| jobs.iter().for_each(|(t, m)| faces::keep(&ix, t, m, &[]).unwrap());
    let (mut ahead, mut skip) = (VecDeque::new(), HashSet::new());
    let (recheck, mut got) = faces::scoped_next(&ix, &active, &skip, 16, &mut ahead).unwrap();
    assert_eq!((recheck, got.len()), (false, 16));
    look(&got);
    let (left, seen, drive) = (ahead[0].clone(), ahead[1].clone(), ahead[2].0.clone());
    active.get_mut(&left.1).unwrap().remove(&left.0);
    look(std::slice::from_ref(&seen));
    skip.insert(drive.clone());
    active.get_mut("a").unwrap().insert("late".into());
    loop {
        let (recheck, jobs) = faces::scoped_next(&ix, &active, &skip, 16, &mut ahead).unwrap();
        if recheck {
            assert!(jobs.is_empty(), "all were looked at by this finder");
            break;
        }
        look(&jobs);
        assert!((1..=16).contains(&jobs.len()));
        assert!(!jobs.iter().any(|j| *j == left || *j == seen || j.0 == drive), "{jobs:?}");
        got.extend(jobs);
    }
    let mut want: Vec<_> =
        active.iter().flat_map(|(m, of)| of.iter().map(|t| (t.clone(), m.clone()))).filter(|j| *j != seen && j.0 != drive).collect();
    // Given in the first batch, before the drive: it may have been one of those.
    want.extend(got.iter().filter(|j| j.0 == drive).cloned());
    want.sort();
    got.sort();
    assert_eq!(got, want);
    ix.conn().execute("UPDATE faces_done SET detect = 0", []).unwrap();
    let (recheck, jobs) = faces::scoped_next(&ix, &active, &skip, 16, &mut ahead).unwrap();
    assert_eq!((recheck, jobs.len()), (true, 16), "looked at by an older finder");
    active.get_mut("b").unwrap().insert("later".into());
    let next = faces::scoped_next(&ix, &active, &skip, 16, &mut ahead).unwrap();
    assert_eq!(next, (false, vec![("later".to_string(), "b".to_string())]), "new ones first");
}

/// The database can't be read: that is not "nothing new" (which ends the first scan for good).
#[tokio::test]
async fn an_error_is_not_nothing_new() {
    for picks in [false, true] {
        let (app, _) = world(&format!("kept-error-{picks}"), picks, &[]).await;
        let ph = service(&app.store).unwrap();
        let model = ph.face_model().to_string();
        put(&ph, "bob/Pics/1.jpg", "t1");
        let rename = |from: &str, to: &str| ph.with_db(|ix| ix.conn().execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))).unwrap();
        let ask = |kept: &Option<crate::photos::ml::Active>| ph.face_jobs(kept.as_ref().map(|k| &k.thumbs), &model, &mut Default::default());
        let mut kept = None;
        ph.keep_active(&model, &mut kept).unwrap();
        assert_eq!(kept.is_some(), picks, "control: which of the two ways");
        rename("faces_done", "faces_gone");
        assert_eq!(ask(&kept), (false, vec![]), "picks {picks}");
        rename("faces_gone", "faces_done");
        assert_eq!(ask(&kept), (false, vec![("t1".to_string(), model.clone())]), "picks {picks}: control");
        if !picks {
            // Only the question for new ones fails; the one for older ones finds none.
            ph.with_db(|ix| ix.conn().execute_batch("ALTER TABLE photos RENAME COLUMN taken TO taken_gone")).unwrap();
            assert_eq!(ask(&kept), (false, vec![]), "only the first question fails");
            ph.with_db(|ix| ix.conn().execute_batch("ALTER TABLE photos RENAME COLUMN taken_gone TO taken")).unwrap();
        }
        if picks {
            put(&ph, "bob/Pics/2.jpg", "t2");
            rename("photos", "photos_gone");
            assert!(ph.keep_active(&model, &mut kept).is_err() && kept.is_none(), "an unread library is not an empty one");
            rename("photos_gone", "photos");
            ph.keep_active(&model, &mut kept).unwrap();
            assert_eq!(kept.unwrap().thumbs[&model].len(), 2);
        }
    }
}

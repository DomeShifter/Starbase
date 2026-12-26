//! Card 666: Undo on a person's page puts back exactly what was there, never touches a face that
//! moved on since, and a "Yes, this is Sam" stays (people_record.rs). On the index alone where the
//! grouping matters, through the router for what a page can do.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::params;
use serde_json::{Value, json};

use super::http::{Got, get, send};
use super::people_tests::one_picture;
use crate::Shared;
use crate::photos::faces::{self, Found, Kept, Undo, Who};
use crate::photos::index::Index;
use crate::photos::people_page::{MoveTo, remove_and_move};
use crate::photos::people_record::{Action, Recorded, State, recorded, undo_sent};
use crate::photos::service;

const M: &str = "auraface";

/// One index on disk, so that a test can close it and open it again.
struct Ix {
    path: PathBuf,
    lock: Mutex<Index>,
}

fn open() -> Ix {
    let dir = crate::testapp::temp_folder("starbase-people-undo");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("index.sqlite");
    Ix { lock: Mutex::new(Index::open(&path).unwrap()), path }
}

impl Ix {
    fn with<T>(&self, f: impl FnOnce(&Index) -> rusqlite::Result<T>) -> T {
        f(&self.lock.lock().unwrap()).unwrap()
    }
    /// A face of its own picture; `x` tells faces of one picture apart.
    fn face(&self, thumb: &str, x: f32, e: [f32; 4]) -> i64 {
        self.with(|ix| {
            ix.conn().execute(
                "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb) VALUES(?1, ?2, ?3, 0.1, 0.2, 0.2, 0.95, 80.0, ?4)",
                params![thumb, M, x, faces::emb_to_blob(&e)],
            )?;
            Ok(ix.conn().last_insert_rowid())
        })
    }
    fn person(&self, name: &str, given: &[i64], guessed: &[i64]) -> i64 {
        self.with(|ix| {
            let c = ix.conn();
            let p = faces::new_person(c)?;
            c.execute("INSERT INTO person_names(person, user, name) VALUES(?1, 'ada', ?2)", params![p, name])?;
            for (ids, auto) in [(given, 0), (guessed, 1)] {
                for id in ids {
                    c.execute("UPDATE faces SET person = ?1, auto = ?2, grp = NULL, suggest = NULL WHERE id = ?3", params![p, auto, id])?;
                }
            }
            Ok(p)
        })
    }
    fn state(&self, id: i64) -> State {
        self.with(|ix| {
            faces::confirmed_table(ix.conn())?;
            let mut s = ix.conn().query_row(
                &format!("SELECT person, auto, grp, suggest, hidden, {} FROM faces WHERE id = ?1", faces::CONFIRMED_NOW),
                [id],
                |r| {
                    Ok(State {
                        person: r.get(0)?,
                        auto: r.get(1)?,
                        grp: r.get(2)?,
                        suggest: r.get(3)?,
                        hidden: r.get(4)?,
                        ok: r.get(5)?,
                        not: vec![],
                    })
                },
            )?;
            let mut st = ix.conn().prepare("SELECT person FROM face_not WHERE face = ?1 ORDER BY person")?;
            s.not = st.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(s)
        })
    }
    fn act(&self, user: &str, p: i64, act: &str, send: &str, ids: &[i64]) -> Recorded {
        self.with(|ix| match act {
            "remove" => remove_and_move(ix, Who::Person(p), ids, None, user, send).map(|r| r.0),
            _ => recorded(ix, &Action { user, person: p, act, send }, ids, |_| match act {
                "confirm" => faces::confirm(ix, p, ids),
                "ignore" => faces::mark(ix, ids, faces::IGNORED),
                _ => faces::mark(ix, ids, faces::NOT_FACE),
            }),
        })
    }
    fn undo(&self, user: &str, send: &str) -> (usize, usize, usize) {
        let u = self.with(|ix| undo_sent(ix, user, &[send.to_string()]));
        (u.back, u.left, u.early)
    }
    fn regroup(&self) {
        faces::regroup(&self.lock, M).unwrap();
    }
}

const SAM: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
const SAMISH: [f32; 4] = [0.8, 0.6, 0.0, 0.0];
const ADA: [f32; 4] = [0.0, 1.0, 0.0, 0.0];

/// Point 1: a guess is a guess again after Undo, and is not compared with new faces.
#[test]
fn undo_leaves_a_guess_a_guess() {
    for act in ["remove", "ignore", "notface"] {
        let t = open();
        let (a, b) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAMISH));
        let sam = t.person("Sam", &[a], &[b]);
        let was = (t.state(a), t.state(b));
        let r = t.act("ada", sam, act, "x", &[a, b]);
        assert_eq!(r.faces, vec![a, b], "{act}");
        assert_ne!((t.state(a), t.state(b)), was);
        assert_eq!(t.undo("ada", "x"), (2, 0, 0), "{act}");
        assert_eq!((t.state(a), t.state(b)), was, "{act}");
        let snap = t.with(|ix| faces::snapshot_in(ix, M, None));
        assert_eq!(snap.people[&sam].len(), 1, "{act}: only the face somebody gave is an example");
    }
}

/// Point 1: the group and the question an unnamed face was in come back too, and nothing else of
/// "not this person" goes.
#[test]
fn undo_brings_back_group_question_and_refusals() {
    let t = open();
    let ids: Vec<i64> = (0..3).map(|k| t.face(&format!("q{k}"), 0.1, SAMISH)).collect();
    let s = t.face("s", 0.1, SAM);
    let (sam, bo) = (t.person("Sam", &[s], &[]), t.person("Bo", &[], &[]));
    t.with(|ix| {
        ix.conn().execute("UPDATE faces SET grp = ?1, suggest = ?2 WHERE thumb LIKE 'q%'", params![ids[0], sam])?;
        ix.conn().execute("INSERT INTO face_not(face, person) VALUES(?1, ?2)", params![ids[1], bo])
    });
    let was: Vec<State> = ids.iter().map(|i| t.state(*i)).collect();
    t.act("ada", 0, "ignore", "x", &ids);
    assert_eq!(t.undo("ada", "x"), (3, 0, 0));
    assert_eq!(ids.iter().map(|i| t.state(*i)).collect::<Vec<_>>(), was);
}

/// Point 2: a face that went to somebody else is left with them, and said to be.
#[test]
fn undo_leaves_a_face_that_moved_on() {
    let t = open();
    let (a, b, c) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM), t.face("c", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[a, b], &[]), t.person("Bo", &[c], &[]));
    t.act("ada", sam, "remove", "x", &[a, b]);
    // Somebody else says who it is.
    t.with(|ix| faces::merge_many(ix, "bob", &[Who::Group(a)], Who::Person(bo)));
    let moved = t.state(a);
    assert_eq!(t.undo("ada", "x"), (1, 1, 0));
    assert_eq!((t.state(a), t.state(a).person), (moved, Some(bo)));
    assert_eq!(t.state(b).person, Some(sam));
    assert_eq!(t.undo("ada", "x"), (1, 1, 0), "its answer got lost: asked again, it says the same");
    // Nothing left to undo: nothing is changed and the count is honest.
    let t = open();
    let (a, c) = (t.face("a", 0.1, SAM), t.face("c", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[a], &[]), t.person("Bo", &[c], &[]));
    t.act("ada", sam, "ignore", "x", &[a]);
    t.with(|ix| faces::assign(ix, &[a], bo));
    assert_eq!(t.undo("ada", "x"), (0, 1, 0));
    assert_eq!(t.state(a).person, Some(bo));
}

/// Point 2: a face the grouping itself gave to somebody else has moved on as well.
#[test]
fn undo_leaves_a_face_the_grouping_gave_to_somebody() {
    let t = open();
    let (a, s, c) = (t.face("a", 0.1, ADA), t.face("s", 0.1, SAM), t.face("c", 0.1, ADA));
    let (sam, ada) = (t.person("Sam", &[a, s], &[]), t.person("Ada", &[c], &[]));
    t.act("ada", sam, "remove", "x", &[a]);
    t.regroup();
    assert_eq!((t.state(a).person, t.state(a).auto), (Some(ada), 1), "the grouping put it with Ada");
    assert_eq!(t.undo("ada", "x"), (0, 1, 0));
    assert_eq!(t.state(a).person, Some(ada));
}

/// Point 2: it looks the same, but somebody decided about it since.
#[test]
fn undo_leaves_a_face_somebody_hid_again() {
    let t = open();
    let (a, b) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM));
    let sam = t.person("Sam", &[a, b], &[]);
    t.act("ada", sam, "ignore", "x", &[a]);
    t.with(|ix| faces::unmark(ix, &[a], faces::IGNORED, false));
    t.act("bob", 0, "ignore", "y", &[a]);
    let hidden = t.state(a);
    assert_eq!(t.undo("ada", "x"), (0, 1, 0));
    assert_eq!(t.state(a), hidden, "Bob's choice stays");
    // His own Undo, and then hers, go back step by step.
    assert_eq!(t.undo("bob", "y"), (1, 0, 0));
    assert_eq!(t.state(a).hidden, 0);
}

/// Point 2: the person is gone (merged): the face isn't put with a person who doesn't exist.
#[test]
fn undo_after_the_person_was_merged_away() {
    let t = open();
    let (a, b, c) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM), t.face("c", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[a, b], &[]), t.person("Bo", &[c], &[]));
    t.act("ada", sam, "notface", "x", &[a]);
    t.with(|ix| faces::merge_many(ix, "ada", &[Who::Person(sam)], Who::Person(bo)));
    assert_eq!(t.undo("ada", "x"), (0, 1, 0));
    assert_eq!((t.state(a).person, t.state(a).hidden), (None, faces::NOT_FACE));
}

/// A deleted face's number can be given to another face: that one is never touched.
#[test]
fn undo_never_touches_another_face_with_the_same_number() {
    let t = open();
    let (b, a) = (t.face("b", 0.1, SAM), t.face("a", 0.1, SAM));
    let sam = t.person("Sam", &[a, b], &[]);
    t.act("ada", sam, "ignore", "x", &[a]);
    t.with(|ix| ix.conn().execute("DELETE FROM faces WHERE id = ?1", [a]));
    assert_eq!(t.face("other", 0.4, ADA), a, "the number is used again");
    t.with(|ix| ix.conn().execute("UPDATE faces SET hidden = 3 WHERE id = ?1", [a]));
    assert_eq!(t.undo("ada", "x"), (0, 1, 0));
    assert_eq!(t.state(a).person, None);
}

/// Point 3: a "Yes" stays: the grouping doesn't move the face, whatever it looks like now.
#[test]
fn the_grouping_leaves_a_confirmed_face_alone() {
    for yes in [false, true] {
        let t = open();
        let (s, c, x) = (t.face("s", 0.1, SAM), t.face("c", 0.1, ADA), t.face("x", 0.1, ADA));
        let (sam, ada) = (t.person("Sam", &[s], &[x]), t.person("Ada", &[c], &[]));
        if yes {
            assert_eq!(t.act("ada", sam, "confirm", "", &[x]).faces, vec![x]);
        }
        t.regroup();
        assert_eq!(t.state(x).person, Some(if yes { sam } else { ada }), "yes: {yes}");
        assert_eq!((t.state(x).auto, t.state(x).ok), (1, yes), "a Yes makes it no example (not now)");
    }
}

/// Point 3: a "Yes" given while the grouping was thinking holds too.
#[test]
fn a_yes_given_during_a_regroup_stays() {
    let t = open();
    let (s, c, x) = (t.face("s", 0.1, SAM), t.face("c", 0.1, ADA), t.face("x", 0.1, ADA));
    let sam = t.person("Sam", &[s], &[x]);
    t.person("Ada", &[c], &[]);
    let snap = t.with(|ix| faces::snapshot_in(ix, M, None));
    let plan = faces::plan(&snap, faces::thresholds(M));
    t.act("ada", sam, "confirm", "", &[x]);
    faces::apply(&t.lock, &plan).unwrap();
    assert_eq!(t.state(x).person, Some(sam));
}

/// Point 3: nobody is twice in one picture, also when the confirmed face was only a guess.
#[test]
fn no_second_face_joins_in_a_confirmed_faces_picture() {
    for yes in [false, true] {
        let t = open();
        let (s, x, y) = (t.face("s", 0.1, SAM), t.face("pic", 0.1, SAMISH), t.face("pic", 0.6, SAM));
        let sam = t.person("Sam", &[s], &[x]);
        if yes {
            t.act("ada", sam, "confirm", "", &[x]);
        }
        t.regroup();
        assert_eq!(t.state(y).person, (!yes).then_some(sam), "yes: {yes}");
        assert_ne!(t.state(y).suggest, Some(sam));
    }
}

/// Point 3: taking it away or marking it ends the "Yes"; Undo brings it back.
#[test]
fn leaving_ends_a_yes_and_undo_restores_it() {
    for act in ["remove", "ignore", "notface"] {
        let t = open();
        let (s, x) = (t.face("s", 0.1, SAM), t.face("x", 0.1, SAMISH));
        let sam = t.person("Sam", &[s], &[x]);
        t.act("ada", sam, "confirm", "", &[x]);
        let was = t.state(x);
        assert!(was.ok);
        t.act("ada", sam, act, "x", &[x]);
        let rows: i64 = t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM face_confirmed", [], |r| r.get(0)));
        assert_eq!(rows, 0, "{act}: no Yes is left behind for the next person");
        assert_eq!(t.undo("ada", "x"), (1, 0, 0));
        assert_eq!(t.state(x), was, "{act}");
    }
}

/// Point 3: a merged person's "Yes" is about the merged one, and Undo of the merge gives it back;
/// a face confirmed after the merge stays.
#[test]
fn a_yes_goes_with_a_merge_and_back() {
    let t = open();
    let (s, x, y, b) = (t.face("s", 0.1, SAM), t.face("x", 0.1, SAMISH), t.face("y", 0.1, SAMISH), t.face("b", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[s], &[x, y]), t.person("Bo", &[b], &[]));
    t.act("ada", sam, "confirm", "", &[x]);
    let was = t.state(x);
    let (p, m) = t.with(|ix| faces::merge_many(ix, "ada", &[Who::Person(sam)], Who::Person(bo)));
    assert_eq!((p, t.state(x).person, t.state(x).ok), (bo, Some(bo), true));
    t.act("bob", bo, "confirm", "", &[y]);
    let u = t.with(|ix| faces::undo_told(ix, "ada", m));
    assert_eq!((u.0, u.1.back, u.1.left), (Undo::Done(bo), 2, 1));
    assert_eq!(t.state(x), was);
    assert_eq!((t.state(y).person, t.state(y).ok), (Some(bo), true), "confirmed as Bo since: it stays");
}

/// Undo of a Yes takes back only what that Yes confirmed.
#[test]
fn undo_of_a_yes_keeps_an_earlier_one() {
    let t = open();
    let (s, x, y) = (t.face("s", 0.1, SAM), t.face("x", 0.1, SAMISH), t.face("y", 0.1, SAMISH));
    let sam = t.person("Sam", &[s], &[x, y]);
    t.act("ada", sam, "confirm", "one", &[x]);
    assert_eq!(t.act("ada", sam, "confirm", "two", &[x, y]).faces, vec![y]);
    assert_eq!(t.undo("ada", "two"), (1, 0, 0));
    assert_eq!((t.state(x).ok, t.state(y).ok), (true, false));
}

/// Undo of "Not Sam: it is Theo" takes the new Theo away again, also when it went in parts.
#[test]
fn undo_of_a_move_removes_the_person_it_made() {
    for order in [["one", "two"], ["two", "one"]] {
        let t = open();
        let (a, b, c) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM), t.face("c", 0.1, SAM));
        let sam = t.person("Sam", &[a, b, c], &[]);
        let to = MoveTo::Name("Theo".into());
        for (id, send) in [(a, "one"), (b, "two")] {
            t.with(|ix| remove_and_move(ix, Who::Person(sam), &[id], Some(&to), "ada", send));
        }
        let theo = t.state(a).person;
        assert!(theo.is_some() && t.state(b).person == theo);
        order.iter().for_each(|s| assert_eq!(t.undo("ada", s), (1, 0, 0)));
        assert_eq!((t.state(a).person, t.state(b).person), (Some(sam), Some(sam)));
        let names = t.with(|ix| faces::people(ix, "ada"));
        assert_eq!(names, HashMap::from([(sam, "Sam".to_string())]), "{order:?}");
        // Somebody else Theo has got meanwhile keeps him.
        let t = open();
        let (a, b, c) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM), t.face("c", 0.1, SAM));
        let sam = t.person("Sam", &[a, b, c], &[]);
        t.with(|ix| remove_and_move(ix, Who::Person(sam), &[a], Some(&to), "ada", "one"));
        t.with(|ix| remove_and_move(ix, Who::Person(sam), &[b], Some(&to), "bob", "two"));
        let theo = t.state(a).person.unwrap();
        t.with(|ix| faces::merge_many(ix, "bob", &[Who::Person(t_person(ix, b))], Who::Person(theo)));
        assert_eq!(t.undo("ada", "one"), (1, 0, 0));
        assert_eq!(t.with(|ix| faces::people(ix, "ada")).get(&theo).map(String::as_str), Some("Theo"));
    }
}

fn t_person(ix: &Index, id: i64) -> i64 {
    ix.conn().query_row("SELECT person FROM faces WHERE id = ?1", [id], |r| r.get(0)).unwrap()
}

/// A lost answer: the same press sent again is told what it did the first time.
#[test]
fn the_same_press_again_gets_the_same_record() {
    let t = open();
    let (a, b) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM));
    let sam = t.person("Sam", &[a, b], &[]);
    let one = t.act("ada", sam, "remove", "x", &[a]);
    let two = t.act("ada", sam, "remove", "x", &[a]);
    assert_eq!((one.record.is_some(), two.record, two.faces), (true, one.record, vec![a]));
    assert_eq!(t.undo("ada", "x"), (1, 0, 0));
    assert_eq!(t.undo("ada", "x"), (1, 0, 0), "a second Undo press: undone already");
    // And one that comes a third time, after its Undo, does nothing.
    assert!(t.act("ada", sam, "remove", "x", &[a]).undone);
    assert_eq!(t.state(a).person, Some(sam));
}

/// An Undo that arrives before the action it is about: the action isn't done when it comes.
#[test]
fn an_action_that_arrives_after_its_undo_does_nothing() {
    let t = open();
    let (a, b) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM));
    let sam = t.person("Sam", &[a, b], &[]);
    let was = t.state(a);
    assert_eq!(t.undo("ada", "x"), (0, 0, 1));
    let r = t.act("ada", sam, "ignore", "x", &[a]);
    assert!(r.undone && r.record.is_none() && r.faces.is_empty());
    assert_eq!(t.state(a), was);
    assert_eq!(t.act("bob", sam, "ignore", "x", &[a]).faces, vec![a], "the name is each account's own");
}

/// The server starts again between the action and its Undo.
#[test]
fn undo_works_after_a_restart() {
    let t = open();
    let (a, b) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAMISH));
    let sam = t.person("Sam", &[a], &[b]);
    t.act("ada", sam, "confirm", "", &[b]);
    let was = t.state(b);
    t.act("ada", sam, "remove", "x", &[b]);
    let Ix { path, lock } = t;
    drop(lock);
    let t = Ix { lock: Mutex::new(Index::open(&path).unwrap()), path };
    assert_eq!(t.undo("ada", "x"), (1, 0, 0));
    assert_eq!(t.state(b), was);
}

/// A "Yes" from before card 666 names no person. With somebody: it counts and is held. With nobody
/// (it left the person since): it never counts for the next one.
#[test]
fn an_old_database_opens_and_keeps_every_yes() {
    let t = open();
    let (s, x, y) = (t.face("s", 0.1, SAM), t.face("x", 0.1, SAMISH), t.face("y", 0.1, SAM));
    let sam = t.person("Sam", &[s], &[x]);
    t.with(|ix| {
        ix.conn().execute_batch("DROP TABLE IF EXISTS face_confirmed; CREATE TABLE face_confirmed(face INTEGER PRIMARY KEY);")?;
        ix.conn().execute("INSERT INTO face_confirmed(face) VALUES(?1), (?2)", [x, y])
    });
    let Ix { path, lock } = t;
    drop(lock);
    let t = Ix { lock: Mutex::new(Index::open(&path).unwrap()), path };
    assert!(t.state(x).ok);
    t.regroup();
    assert_eq!((t.state(y).person, t.state(y).ok), (Some(sam), false), "matched by itself: to be checked");
    let rows: i64 = t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM face_confirmed", [], |r| r.get(0)));
    assert_eq!(rows, 2, "nothing is thrown away");
}

/// Going back to the version before: its own statements work on this index, and it reads a record
/// of this one as a merge that moved nothing.
#[test]
fn the_version_before_can_read_and_write_this_index() {
    let t = open();
    let (a, b) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAMISH));
    let sam = t.person("Sam", &[a], &[b]);
    t.act("ada", sam, "confirm", "", &[b]);
    t.act("ada", sam, "remove", "x", &[a]);
    let v: i32 = t.with(|ix| ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)));
    assert_eq!(v, 18, "no schema step");
    t.with(|ix| ix.conn().execute("INSERT OR IGNORE INTO face_confirmed(face) VALUES (?1)", [b]));
    t.with(|ix| ix.conn().execute("DELETE FROM face_confirmed WHERE face = ?1", [b]));
    t.with(|ix| ix.conn().execute("INSERT OR IGNORE INTO face_confirmed(face) VALUES (?1)", [b]));
    assert!(t.state(b).ok, "a Yes given there counts here");
    let kept: String = t.with(|ix| ix.conn().query_row("SELECT kept FROM merges ORDER BY id DESC LIMIT 1", [], |r| r.get(0)));
    let k: Kept = serde_json::from_str(&kept).unwrap();
    assert!(k.faces.is_empty() && k.no.is_empty() && k.people.is_empty(), "what it knows of the record is empty");
}

/// Merges and "Is this Sam?" answers: a fix in between is no newer merge.
#[test]
fn a_merge_can_be_undone_after_a_fix() {
    let t = open();
    let (a, b, c) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM), t.face("c", 0.1, SAM));
    let (sam, bo) = (t.person("Sam", &[a], &[]), t.person("Bo", &[b, c], &[]));
    let (_, m) = t.with(|ix| faces::merge_many(ix, "ada", &[Who::Person(bo)], Who::Person(sam)));
    t.act("ada", sam, "ignore", "x", &[c]);
    let u = t.with(|ix| faces::undo_told(ix, "ada", m));
    assert_eq!((u.0, u.1.back, u.1.left), (Undo::Done(sam), 1, 1));
    assert_eq!((t.state(b).person, t.state(c).hidden), (Some(bo), faces::IGNORED));
}

/// A photo whose edits changed gets its faces again under new numbers: the "Yes" goes with them,
/// and none stays behind for whoever gets the old number.
#[test]
fn a_yes_follows_the_face_to_an_edited_photo() {
    let t = open();
    let found = |e: [f32; 4]| Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e.to_vec() };
    t.with(|ix| faces::keep(ix, "k1", M, &[found(SAM)]));
    let a = t.with(|ix| ix.conn().query_row("SELECT id FROM faces", [], |r| r.get::<_, i64>(0)));
    let sam = t.person("Sam", &[a], &[]);
    t.act("ada", sam, "confirm", "", &[a]);
    t.with(|ix| faces::keep(ix, "k1", M, &[found(ADA)]));
    let rows: i64 = t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM face_confirmed", [], |r| r.get(0)));
    assert_eq!(rows, 0, "looked at again: other faces, no Yes under their numbers");
}

fn rng(s: &mut u64) -> usize {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*s >> 33) as usize
}

/// The machine searches: two people press anything in any order, the grouping runs in between,
/// presses are sent twice and Undo comes early or late. Each Undo must give back every face nobody
/// decided about since exactly as it was, and leave all others as they are.
#[test]
fn any_order_of_presses_undoes_exactly_its_own() {
    for seed in 0..60u64 {
        let mut r = seed.wrapping_mul(7919) + 1;
        let t = open();
        let dirs = [SAM, SAMISH, ADA, [0.0, 0.8, 0.6, 0.0]];
        let ids: Vec<i64> = (0..10).map(|k| t.face(&format!("t{k}"), 0.1, dirs[k % 4])).collect();
        let ps = [t.person("Sam", &ids[..2], &ids[2..5]), t.person("Bo", &ids[5..7], &ids[7..8])];
        // Each press not undone yet: its faces before, and as it left them.
        type Press = (String, &'static str, HashMap<i64, (State, State)>);
        let mut open_presses: Vec<Press> = Vec::new();
        let same = |a: &State, b: &State| (a.person, a.auto, a.hidden, a.ok) == (b.person, b.auto, b.hidden, b.ok);
        for n in 0..14 {
            let user = ["ada", "bob"][rng(&mut r) % 2];
            match rng(&mut r) % 6 {
                0 => t.regroup(),
                1 | 2 if !open_presses.is_empty() => {
                    let k = rng(&mut r) % open_presses.len();
                    let later: Vec<i64> = open_presses[k + 1..].iter().flat_map(|p| p.2.keys().copied()).collect();
                    let (send, by, press) = open_presses.remove(k);
                    let before: HashMap<i64, State> = ids.iter().map(|i| (*i, t.state(*i))).collect();
                    let (back, left, early) = t.undo(by, &send);
                    assert_eq!((back + left, early), (press.len(), 0), "seed {seed} step {n}");
                    for id in &ids {
                        let now = t.state(*id);
                        match press.get(id).filter(|(_, after)| !later.contains(id) && same(&before[id], after)) {
                            Some((was, _)) => {
                                assert_eq!(
                                    (now.person, now.auto, now.hidden, now.ok, &now.not),
                                    (was.person, was.auto, was.hidden, was.ok, &was.not),
                                    "seed {seed} step {n} face {id}"
                                )
                            }
                            None => {
                                assert_eq!((same(&now, &before[id]), &now.not), (true, &before[id].not), "seed {seed} step {n} face {id} was touched")
                            }
                        }
                    }
                }
                _ => {
                    let p = ps[rng(&mut r) % 2];
                    let act = ["remove", "ignore", "notface", "confirm"][rng(&mut r) % 4];
                    let here: Vec<i64> = ids.iter().copied().filter(|i| t.state(*i).person == Some(p) && rng(&mut r).is_multiple_of(2)).collect();
                    let before: HashMap<i64, State> = here.iter().map(|i| (*i, t.state(*i))).collect();
                    let send = format!("s{n}");
                    if rng(&mut r).is_multiple_of(8) {
                        assert_eq!(t.undo(user, &send), (0, 0, 1));
                        assert!(t.act(user, p, act, &send, &here).undone);
                        here.iter().for_each(|i| assert_eq!(t.state(*i), before[i], "seed {seed}: undone before it came"));
                        continue;
                    }
                    let one = t.act(user, p, act, &send, &here);
                    assert_eq!(t.act(user, p, act, &send, &here).record, one.record);
                    let press: HashMap<i64, (State, State)> = one.faces.iter().map(|i| (*i, (before[i].clone(), t.state(*i)))).collect();
                    if !press.is_empty() {
                        open_presses.push((send, user, press));
                    }
                }
            }
        }
    }
}

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

/// Through the router: "Sam isn't in these" by picture, one face gone meanwhile doesn't stop a
/// Yes, an Undo in a second tab, and names that are too long.
#[tokio::test]
async fn two_tabs_and_pictures_through_the_router() {
    let embs: Vec<[f32; 4]> = (0..4).map(|i| [1.0, i as f32 * 0.01, 0.0, 0.0]).collect();
    let (app, root, _) = one_picture("people-undo-route", &embs, false).await;
    let ph = service(&app.store).unwrap();
    ph.with_db(|ix| {
        ix.conn().execute_batch("INSERT INTO people(id, name, created) VALUES(1, '', 0); UPDATE faces SET person = 1, auto = 1, grp = NULL;")
    })
    .unwrap();
    let f: Vec<i64> = get(&app, "/api/photos/people/p1/faces?sort=old", Some("ada"), &[]).await.json["faces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["face"].as_i64().unwrap())
        .collect();
    let autos = |ph: &crate::photos::Photos| -> i64 {
        ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM faces WHERE person = 1 AND auto = 1", [], |r| r.get(0))).unwrap()
    };
    assert_eq!(autos(&ph), 4);
    // Tab 2 takes one out; tab 1 still shows it and says Yes to all four.
    assert_eq!(post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": [f[0]], "send": "tab2"})).await.status, 200);
    let r = post(&app, "/api/photos/people/p1/confirm", "ada", json!({"faces": f, "send": "tab1"})).await;
    assert_eq!((r.status, r.json["changed"].clone(), r.json["left"].clone()), (200, json!(3), json!(1)), "{}", r.json);
    let r = post(&app, "/api/photos/people/undo", "ada", json!({"sends": ["tab2"]})).await;
    assert_eq!(r.json, json!({"back": 1, "left": 0, "early": 0}));
    assert_eq!(autos(&ph), 4, "a guess again");
    // By picture: the answer says how many faces, and the Undo by name puts them all back.
    let pic = get(&app, "/api/photos/people/p1/photos", Some("ada"), &[]).await.json["photos"][0]["id"].as_str().unwrap().to_string();
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"photos": [pic], "send": "pics"})).await;
    assert_eq!((r.json["changed"].clone(), r.json["left"].clone()), (json!(4), json!(0)), "{}", r.json);
    assert_eq!(autos(&ph), 0);
    let r = post(&app, "/api/photos/people/undo", "ada", json!({"sends": ["pics"]})).await;
    assert_eq!((r.json["back"].clone(), autos(&ph)), (json!(4), 4));
    // Undone already: the action that arrives now is refused, and nothing changes.
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"photos": [pic], "send": "pics"})).await;
    assert_eq!((r.status, r.json["error"].as_str(), autos(&ph)), (409, Some("That was undone already."), 4));
    for bad in [json!({"sends": []}), json!({"sends": ["x".repeat(65)]}), json!({"sends": ["a\"b"]}), json!({})] {
        assert_eq!(post(&app, "/api/photos/people/undo", "ada", bad).await.status, 400);
    }
    let _ = std::fs::remove_dir_all(root);
}

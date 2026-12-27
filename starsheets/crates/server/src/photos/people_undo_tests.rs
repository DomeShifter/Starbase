//! Card 666: Undo on a person's page puts back exactly what was there, never touches a face that
//! moved on since, and a "Yes, this is Sam" stays (people_record.rs). On the index alone where the
//! grouping matters, through the router for what a page can do.

use std::collections::{HashMap, HashSet};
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
use crate::photos::same_faces::answer_shown;
use crate::photos::service;

pub(super) const M: &str = "auraface";

/// One index on disk, so that a test can close it and open it again.
pub(super) struct Ix {
    path: PathBuf,
    lock: Mutex<Index>,
}

pub(super) fn open() -> Ix {
    let dir = crate::testapp::temp_folder("starbase-people-undo");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("index.sqlite");
    Ix { lock: Mutex::new(Index::open(&path).unwrap()), path }
}

impl Ix {
    /// The server stops and starts again. `older`: it was a version before card 653, which kept no
    /// notes about answers and scans.
    pub(super) fn restart(&self, older: bool) {
        let mut ix = self.lock.lock().unwrap();
        if older {
            let gone = "DROP TABLE IF EXISTS face_answered; DROP TABLE IF EXISTS face_late; DROP TABLE IF EXISTS face_seen; DROP TABLE IF EXISTS face_first; DROP TABLE IF EXISTS face_again;";
            ix.conn().execute_batch(gone).unwrap();
        }
        // The file is held by one index at a time.
        *ix = Index::open(&self.path.with_extension("other")).unwrap();
        *ix = Index::open(&self.path).unwrap();
    }
    pub(super) fn with<T>(&self, f: impl FnOnce(&Index) -> rusqlite::Result<T>) -> T {
        f(&self.lock.lock().unwrap()).unwrap()
    }
    /// A face of its own picture; `x` tells faces of one picture apart.
    pub(super) fn face(&self, thumb: &str, x: f32, e: [f32; 4]) -> i64 {
        self.with(|ix| {
            ix.conn().execute(
                "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb) VALUES(?1, ?2, ?3, 0.1, 0.2, 0.2, 0.95, 80.0, ?4)",
                params![thumb, M, x, faces::emb_to_blob(&e)],
            )?;
            Ok(ix.conn().last_insert_rowid())
        })
    }
    pub(super) fn person(&self, name: &str, given: &[i64], guessed: &[i64]) -> i64 {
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
    pub(super) fn state(&self, id: i64) -> State {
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
    pub(super) fn act(&self, user: &str, p: i64, act: &str, send: &str, ids: &[i64]) -> Recorded {
        self.with(|ix| match act {
            "remove" => remove_and_move(ix, Who::Person(p), ids, None, user, send).map(|r| r.0),
            _ => recorded(ix, &Action { user, person: p, act, send, whole: false }, ids, |_, ids| match act {
                "confirm" => faces::confirm(ix, p, ids),
                "ignore" => faces::mark(ix, ids, faces::IGNORED),
                _ => faces::mark(ix, ids, faces::NOT_FACE),
            }),
        })
    }
    pub(super) fn undo(&self, user: &str, send: &str) -> (usize, usize, usize) {
        let u = self.with(|ix| undo_sent(ix, user, &[send.to_string()]));
        (u.back, u.left, u.early)
    }
    pub(super) fn merge(&self, user: &str, from: i64, into: i64) -> i64 {
        // Somebody who gave the two different names would keep them apart (people_others_tests.rs);
        // these tests are about Undo, so whoever named both gave them one name.
        let sql = "UPDATE person_names SET name = 'Same' WHERE user != ?1 AND person IN (?2, ?3)
                   AND user IN (SELECT user FROM person_names WHERE person IN (?2, ?3) GROUP BY user HAVING COUNT(*) = 2)";
        self.with(|ix| ix.conn().execute(sql, params![user, from, into]));
        self.with(|ix| faces::merge_many(ix, user, &[Who::Person(from)], Who::Person(into))).1
    }
    pub(super) fn move_to(&self, user: &str, p: i64, to: &MoveTo, send: &str, ids: &[i64]) -> Recorded {
        self.with(|ix| remove_and_move(ix, Who::Person(p), ids, Some(to), user, send)).0
    }
    /// "Is this …?" about faces `shown`, one card each: `yes` of them are, the others are not.
    pub(super) fn batch(&self, user: &str, p: i64, shown: &[i64], yes: &[i64]) -> Option<i64> {
        for id in shown {
            self.with(|ix| ix.conn().execute("UPDATE faces SET suggest = ?1, grp = NULL WHERE id = ?2 AND person IS NULL", [p, *id]));
        }
        self.with(|ix| answer_shown(ix, M, user, p, shown, &yes.iter().copied().collect(), &|_| true)).and_then(|b| b.merge)
    }
    pub(super) fn undo_record(&self, user: &str, m: i64) -> (Undo, usize, usize) {
        let u = self.with(|ix| faces::undo_told(ix, user, m));
        (u.0, u.1.back, u.1.left)
    }
    pub(super) fn exists(&self, p: i64) -> bool {
        self.with(|ix| ix.conn().query_row("SELECT EXISTS(SELECT 1 FROM people WHERE id = ?1)", [p], |r| r.get(0)))
    }
    pub(super) fn regroup(&self) {
        faces::regroup(&self.lock, M).unwrap();
    }
    /// Writes a plan the grouping made earlier.
    pub(super) fn apply(&self, plan: &faces::Plan) {
        faces::apply(&self.lock, plan).unwrap();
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

/// Point 2: a face the grouping itself gave to somebody else has moved on as well (the version before
/// card 653 did that with faces that were there at the answer; now they are only offered).
#[test]
fn undo_leaves_a_face_the_grouping_gave_to_somebody() {
    let t = open();
    let (a, s, c) = (t.face("a", 0.1, ADA), t.face("s", 0.1, SAM), t.face("c", 0.1, ADA));
    let (sam, ada) = (t.person("Sam", &[a, s], &[]), t.person("Ada", &[c], &[]));
    t.act("ada", sam, "remove", "x", &[a]);
    t.regroup();
    assert_eq!((t.state(a).person, t.state(a).suggest), (None, Some(ada)), "only offered");
    t.with(|ix| ix.conn().execute("UPDATE faces SET person = ?1, auto = 1, suggest = NULL WHERE id = ?2", [ada, a]));
    t.regroup();
    assert_eq!((t.state(a).person, t.state(a).auto), (Some(ada), 1), "an earlier version's grouping put it with Ada");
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

/// Opens the index again as the version before left it: "Yes" about `ids`, without a person.
fn from_before(t: Ix, ids: &[i64]) -> Ix {
    t.with(|ix| {
        ix.conn().execute_batch("DROP TABLE IF EXISTS face_confirmed; CREATE TABLE face_confirmed(face INTEGER PRIMARY KEY);")?;
        ids.iter().try_for_each(|id| ix.conn().execute("INSERT INTO face_confirmed(face) VALUES(?1)", [id]).map(|_| ()))
    });
    let Ix { path, lock } = t;
    drop(lock);
    Ix { lock: Mutex::new(Index::open(&path).unwrap()), path }
}

/// A "Yes" from before card 666 names no person, so nobody knows whether it was about the one a
/// guessed face is with now: it is asked again, and the grouping may still move the face. On a face
/// given by hand it counts.
#[test]
fn an_old_yes_counts_only_on_a_face_given_by_hand() {
    let t = open();
    let (s, x, y) = (t.face("s", 0.1, SAM), t.face("x", 0.1, ADA), t.face("y", 0.1, SAM));
    let (c, m) = (t.face("c", 0.1, ADA), t.face("m", 0.1, [0.0, 0.0, 0.0, 1.0]));
    let (sam, ada) = (t.person("Sam", &[s], &[x, m]), t.person("Ada", &[c], &[]));
    let t = from_before(t, &[s, x, y, m]);
    assert_eq!((t.state(s).ok, t.state(x).ok, t.state(m).ok), (true, false, false));
    t.regroup();
    assert_eq!((t.state(x).person, t.state(x).ok), (Some(ada), false), "not held at Sam, and no Yes about Ada");
    assert_eq!((t.state(y).person, t.state(y).ok), (Some(sam), false), "matched by itself: to be checked");
    let rows: i64 = t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM face_confirmed", [], |r| r.get(0)));
    assert_eq!(rows, 4, "nothing is thrown away");
    // The answer now is about Ada, and stays.
    assert_eq!(t.act("ada", ada, "confirm", "", &[x]).faces, vec![x]);
    assert_eq!((t.state(x).ok, t.state(s).person, t.state(s).ok), (true, Some(sam), true));
}

/// A merge takes an old "Yes" along on a face given by hand, never on a guess, and Undo of the
/// merge gives back what was there.
#[test]
fn a_merge_makes_no_yes_out_of_an_old_one_on_a_guess() {
    let t = open();
    let (s, x, b) = (t.face("s", 0.1, SAM), t.face("x", 0.1, SAMISH), t.face("b", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[s], &[x]), t.person("Bo", &[b], &[]));
    let t = from_before(t, &[s, x]);
    let was = (t.state(s), t.state(x));
    let m = t.merge("ada", sam, bo);
    assert_eq!((t.state(s).ok, t.state(x).ok), (true, false));
    assert_eq!(t.undo_record("ada", m), (Undo::Done(bo), 2, 0));
    assert_eq!((t.state(s), t.state(x)), was);
}

/// The index is made again from the decisions file. A "Yes" on a guess says there that somebody
/// confirmed it, not whom: the grouping's next guess is not confirmed by it.
#[test]
fn after_a_rebuild_a_yes_confirms_no_new_guess() {
    let lines = {
        let t = open();
        let (s, x) = (t.face("s", 0.1, SAM), t.face("x", 0.1, ADA));
        let sam = t.person("Sam", &[], &[s, x]);
        t.act("ada", sam, "confirm", "", &[x]);
        // Given by hand, then confirmed: this one's line does say whom.
        t.with(|ix| ix.conn().execute("UPDATE faces SET auto = 0 WHERE id = ?1", [s]));
        t.act("ada", sam, "confirm", "", &[s]);
        t.with(|ix| {
            let mut st = ix.conn().prepare("SELECT line FROM decision_line ORDER BY id")?;
            let v = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(v.iter().map(|l| serde_json::from_str(l).unwrap()).collect::<Vec<crate::photos::decisions::Line>>())
        })
    };
    let t = open();
    t.with(|ix| crate::photos::decisions_apply::take_in(ix.conn(), &lines));
    t.with(|ix| crate::photos::decisions_apply::apply_batch(ix.conn(), "", 1_000, true));
    // Then the photos are looked at, as in a first scan.
    let look = |thumb: &str, e: [f32; 4]| {
        let f = Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e.to_vec() };
        t.with(|ix| faces::keep(ix, thumb, M, &[f]));
        t.with(|ix| ix.conn().query_row("SELECT id FROM faces WHERE thumb = ?1", [thumb], |r| r.get::<_, i64>(0)))
    };
    let (s, x, b) = (look("s", SAM), look("x", ADA), look("b", ADA));
    let bo = t.person("Bo", &[b], &[]);
    let rows: i64 = t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM face_confirmed", [], |r| r.get(0)));
    assert_eq!(rows, 2, "both came back from the file");
    assert!(t.state(s).ok && t.state(s).person.is_some(), "given by hand: whom is known");
    t.regroup();
    assert_eq!((t.state(x).person, t.state(x).auto, t.state(x).ok), (Some(bo), 1, false), "a guess at Bo, to be checked");
    let line = t.with(|ix| crate::photos::decisions_ix::face_now(ix.conn(), x));
    assert_eq!(line, Some(Value::Null), "nobody decided about it, says its next line");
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
    assert!(!t.state(b).ok, "a Yes given there on a guess doesn't say whom: asked once more");
    t.with(|ix| ix.conn().execute("UPDATE faces SET auto = 0 WHERE id = ?1", [b]));
    assert!(t.state(b).ok, "on a face given by hand it counts");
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

/// Ada's move, merge or batch puts `c` with Bo; Bob hides `c` there; Ada takes hers back, which
/// must leave `c` out. Bob's Undo then can't put `c` with Bo: only Ada's undone change ever did.
#[test]
fn undo_gives_no_face_to_a_person_an_undone_change_put_it_with() {
    for (how, alone) in [("merge", false), ("batch", false), ("move", false), ("merge", true), ("batch", true), ("move", true)] {
        let t = open();
        let (s, a, c, b) = (t.face("s", 0.1, SAM), t.face("a", 0.1, SAM), t.face("c", 0.1, SAM), t.face("b", 0.1, ADA));
        let bo = t.person("Bo", &[b], &[]);
        // With one face the first Undo puts nothing back at all.
        let given = if alone { vec![s, c] } else { vec![s, a, c] };
        let sam = t.person("Sam", if how == "batch" { &given[..1] } else { &given }, &[]);
        let m = match how {
            // Sam's own face goes along with a merge: hidden too, to leave nothing to put back.
            "merge" => t.merge("ada", sam, bo),
            "batch" => t.batch("ada", bo, &given[1..], &given[1..]).unwrap(),
            _ => t.move_to("ada", sam, &MoveTo::Person(bo), "", &given[1..]).record.unwrap(),
        };
        assert_eq!(t.state(c).person, Some(bo), "{how}");
        t.act("bob", bo, "ignore", "x", &[c]);
        if alone && how == "merge" {
            t.act("bob", bo, "ignore", "", &[s]);
        }
        let (done, _, left) = t.undo_record("ada", m);
        assert_eq!((matches!(done, Undo::Done(_)), left), if alone { (false, left) } else { (true, 1) }, "{how}: c is Bob's to undo");
        let hid = t.state(c);
        assert_eq!(t.undo("bob", "x"), (0, 1, 0), "{how}");
        assert_eq!(t.state(c), hid, "{how}: it stays hidden, with nobody");
    }
}

/// Ada says "Yes, this is Sam" about a guess; it is hidden, or merged into Bo; Ada takes her Yes back,
/// which is refused as the face changed since. Once that change is undone the face is a guess at Sam
/// again, without the Yes nobody says any more. A Yes nobody took back does come back.
#[test]
fn a_guess_comes_back_without_a_yes_that_was_taken_back() {
    for (how, asked) in [("ignore", true), ("merge", true), ("ignore", false), ("merge", false)] {
        let t = open();
        let (s, x, b) = (t.face("s", 0.1, SAM), t.face("x", 0.1, SAMISH), t.face("b", 0.1, ADA));
        let (sam, bo) = (t.person("Sam", &[s], &[x]), t.person("Bo", &[b], &[]));
        t.act("ada", sam, "confirm", "yes", &[x]);
        let m = (how == "merge").then(|| t.merge("bob", sam, bo));
        if m.is_none() {
            t.act("bob", sam, "ignore", "hide", &[x]);
        }
        if asked {
            assert_eq!(t.undo("ada", "yes"), (0, 1, 0), "{how}: refused");
        }
        match m {
            Some(m) => assert_eq!(t.undo_record("bob", m), (Undo::Done(bo), 2, 0)),
            None => assert_eq!(t.undo("bob", "hide"), (1, 0, 0)),
        }
        let now = t.state(x);
        assert_eq!((now.person, now.auto, now.ok), (Some(sam), 1, !asked), "{how}");
    }
}

/// A Yes from a version that kept no records comes back with its guess: nobody took it back.
#[test]
fn a_yes_without_a_record_comes_back() {
    for merge in [false, true] {
        let t = open();
        let (s, x, b) = (t.face("s", 0.1, SAM), t.face("x", 0.1, SAMISH), t.face("b", 0.1, ADA));
        let (sam, bo) = (t.person("Sam", &[s], &[x]), t.person("Bo", &[b], &[]));
        assert_eq!(t.with(|ix| faces::confirm(ix, sam, &[x])), 1);
        if merge {
            let m = t.merge("bob", sam, bo);
            assert_eq!(t.undo_record("bob", m).1, 2);
        } else {
            t.act("bob", sam, "ignore", "hide", &[x]);
            assert_eq!(t.undo("bob", "hide"), (1, 0, 0));
        }
        let now = t.state(x);
        assert_eq!((now.person, now.auto, now.ok), (Some(sam), 1, true), "merge {merge}");
    }
}

/// Three people, one face: each Undo gives back what still holds. Sam's face went to Bo (Ada), then
/// to Theo (Bob), then back to Sam with all of Theo (Cy).
#[test]
fn a_chain_of_changes_undone_in_any_order_gives_nobody_a_wrong_face() {
    let t = open();
    let ids: Vec<i64> = (0..5).map(|k| t.face(&format!("t{k}"), 0.1, SAM)).collect();
    let (sam, bo, theo) = (t.person("Sam", &ids[..3], &[]), t.person("Bo", &ids[3..4], &[]), t.person("Theo", &ids[4..], &[]));
    t.move_to("ada", sam, &MoveTo::Person(bo), "x", &ids[1..3]);
    let m = t.merge("bob", bo, theo);
    assert_eq!(t.undo("ada", "x"), (0, 2, 0));
    assert_eq!(t.undo_record("bob", m), (Undo::Done(theo), 1, 2), "Bo's own face; Ada asked hers back from him");
    assert_eq!((t.state(ids[1]).person, t.state(ids[2]).person), (Some(theo), Some(theo)), "they stay where Bob put them");
    assert_eq!(t.undo("ada", "x"), (0, 2, 0));
    let t = open();
    let ids: Vec<i64> = (0..5).map(|k| t.face(&format!("t{k}"), 0.1, SAM)).collect();
    let (sam, bo, theo) = (t.person("Sam", &ids[..3], &[]), t.person("Bo", &ids[3..4], &[]), t.person("Theo", &ids[4..], &[]));
    t.move_to("ada", sam, &MoveTo::Person(bo), "y", &ids[1..3]);
    t.move_to("bob", bo, &MoveTo::Person(theo), "z", &ids[1..2]);
    let m = t.merge("cy", theo, sam);
    assert_eq!(t.undo("ada", "y"), (1, 1, 0));
    assert_eq!(t.undo("bob", "z"), (0, 1, 0), "merged since");
    assert_eq!(t.undo_record("cy", m), (Undo::Done(sam), 1, 1), "Bob asked his back from Theo");
    assert_eq!(t.undo("bob", "z"), (0, 1, 0), "nobody says Bo any more");
    assert_eq!(t.state(ids[1]).person, Some(sam), "whose it was before all of this");
}

/// A change undone before the next one began is over: that next one is undone exactly.
#[test]
fn an_earlier_undone_change_does_not_stop_a_later_undo() {
    let t = open();
    let (s, a, b) = (t.face("s", 0.1, SAM), t.face("a", 0.1, SAM), t.face("b", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[s, a], &[]), t.person("Bo", &[b], &[]));
    let to = MoveTo::Person(bo);
    t.move_to("ada", sam, &to, "one", &[a]);
    assert_eq!(t.undo("ada", "one"), (1, 0, 0));
    t.move_to("ada", sam, &to, "two", &[a]);
    let was = t.state(a);
    t.act("bob", bo, "ignore", "x", &[a]);
    assert_eq!(t.undo("bob", "x"), (1, 0, 0));
    assert_eq!(t.state(a), was);
    // Once Ada asked hers back, only the Yes says that the face is Bo: it stays, and that is told.
    t.act("bob", bo, "confirm", "yes", &[a]);
    assert_eq!(t.undo("ada", "two"), (0, 1, 0));
    let u = t.with(|ix| undo_sent(ix, "bob", &["yes".to_string()]));
    assert_eq!((u.back, u.left, u.yes), (0, 1, 1));
    assert_eq!((t.state(a).person, t.state(a).ok), (Some(bo), true));
    // Of a guess the Yes is all that was said: taken back, it is a guess again.
    t.with(|ix| ix.conn().execute("UPDATE faces SET person = ?1, auto = 1 WHERE id = ?2", [bo, s]));
    t.act("bob", bo, "confirm", "guess", &[s]);
    assert_eq!(t.undo("bob", "guess"), (1, 0, 0));
    assert_eq!((t.state(s).person, t.state(s).auto, t.state(s).ok), (Some(bo), 1, false));
}

/// A photo whose edits changed gets its faces again under new numbers: the "Yes" goes with them,
/// a guess is still a guess (never an example for new faces), and no Yes stays behind for whoever
/// gets the old number.
#[test]
fn a_yes_and_a_guess_follow_the_face_to_an_edited_photo() {
    let t = open();
    let found = |x: f32, e: [f32; 4]| Found { x, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e.to_vec() };
    let three = [found(0.1, SAM), found(0.4, ADA), found(0.7, [0.0, 0.0, 1.0, 0.0])];
    let edit = |key: &str| {
        t.with(|ix| ix.conn().execute("UPDATE photos SET thumb = ?1", [key]));
        t.with(|ix| faces::keep(ix, key, M, &three));
        t.with(|ix| {
            let mut st = ix.conn().prepare("SELECT id FROM faces ORDER BY x")?;
            st.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()
        })
    };
    t.with(|ix| {
        ix.conn().execute(
            "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb) VALUES ('f/a.jpg', 'f', 'a.jpg', 1, 1, 'image', 1, 'h', 'k1')",
            [],
        )
    });
    let first = edit("k1");
    let [yes, guess, given] = first[..] else { panic!("three faces: {first:?}") };
    let sam = t.person("Sam", &[given], &[yes, guess]);
    t.act("ada", sam, "confirm", "", &[yes]);
    let now = edit("k2");
    assert_eq!(now.len(), 3, "the old ones are gone");
    let is = |id: i64| (t.state(id).person, t.state(id).auto, t.state(id).ok);
    assert_eq!(is(now[0]), (Some(sam), 1, true), "confirmed, and no example");
    assert_eq!(is(now[1]), (Some(sam), 1, false), "a guess");
    assert_eq!(is(now[2]), (Some(sam), 0, false), "given by hand");
    // Looked at again under the same key, and only another face is found: the Yes stays with its own
    // face, and there is none under the new number.
    t.with(|ix| faces::keep(ix, "k2", M, &[found(0.1, [0.0, 0.0, 0.0, 1.0])]));
    let rows: Vec<i64> = t.with(|ix| ix.conn().prepare("SELECT face FROM face_confirmed WHERE person != 0")?.query_map([], |r| r.get(0))?.collect());
    assert_eq!(rows, [now[0]]);
    assert_eq!(is(now[0]), (Some(sam), 1, true));
}

/// The photo is edited after somebody said "not Ann" and somebody else hid another face of it: Ann
/// doesn't get the first one back from the grouping, and Undo still finds the second.
#[test]
fn a_not_and_an_undo_follow_the_face_to_an_edited_photo() {
    let t = open();
    let edit = |key: &str| {
        let found = |x: f32, e: [f32; 4]| Found { x, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e.to_vec() };
        t.with(|ix| ix.conn().execute("UPDATE photos SET thumb = ?1", [key]));
        t.with(|ix| faces::keep(ix, key, M, &[found(0.1, SAM), found(0.5, ADA)]));
        t.with(|ix| {
            let mut st = ix.conn().prepare("SELECT id FROM faces WHERE thumb = ?1 ORDER BY x")?;
            st.query_map([key], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()
        })
    };
    t.with(|ix| {
        ix.conn().execute(
            "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb) VALUES ('f/a.jpg', 'f', 'a.jpg', 1, 1, 'image', 1, 'h', 'k1')",
            [],
        )
    });
    let old = edit("k1");
    let (s, b) = (t.face("s", 0.1, SAM), t.face("b", 0.1, ADA));
    let (ann, bo) = (t.person("Ann", &[s, old[0]], &[]), t.person("Bo", &[b, old[1]], &[]));
    t.act("ada", ann, "remove", "not", &[old[0]]);
    t.act("bob", bo, "ignore", "hide", &[old[1]]);
    let new = edit("k2");
    assert!(new[0] != old[0] && new[1] != old[1]);
    t.regroup();
    assert_eq!((t.state(new[0]).person, t.state(new[0]).not), (None, vec![ann]), "still not Ann");
    assert_eq!(t.undo("bob", "hide"), (1, 0, 0));
    assert_eq!((t.state(new[1]).person, t.state(new[1]).auto, t.state(new[1]).hidden), (Some(bo), 0, 0));
    assert_eq!(t.undo("ada", "not"), (1, 0, 0));
    assert_eq!((t.state(new[0]).person, t.state(new[0]).not), (Some(ann), vec![]));
}

/// "Not Bo" said about a face after a merge into Bo stays when the merge is undone.
#[test]
fn undo_of_a_merge_keeps_a_not_said_since() {
    let t = open();
    let (a, b, c) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM), t.face("c", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[a, b], &[]), t.person("Bo", &[c], &[]));
    let m = t.merge("ada", sam, bo);
    t.act("bob", bo, "remove", "x", &[a]);
    assert_eq!(t.undo_record("ada", m), (Undo::Done(bo), 1, 1));
    assert_eq!((t.state(a).person, t.state(a).not), (None, vec![bo]));
    assert_eq!(t.state(b).person, Some(sam));
}

/// The merge turned "not Sam" into "not Bo"; when somebody says "not Bo" themselves after it, Undo
/// brings "not Sam" back and leaves theirs.
#[test]
fn undo_of_a_merge_keeps_a_not_said_since_beside_the_one_it_moved() {
    let t = open();
    let (a, z, c) = (t.face("a", 0.1, SAM), t.face("z", 0.1, SAM), t.face("c", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[a, z], &[]), t.person("Bo", &[c], &[]));
    t.act("ada", sam, "remove", "r", &[z]);
    let cy = t.person("Cy", &[z], &[]);
    let m = t.merge("ada", sam, bo);
    assert_eq!(t.state(z).not, vec![bo]);
    t.move_to("bob", cy, &MoveTo::Person(bo), "w", &[z]);
    assert_eq!((t.state(z).person, t.state(z).not), (Some(bo), vec![cy]), "z is with Bo");
    t.act("bob", bo, "remove", "x", &[z]);
    assert_eq!((t.state(z).person, t.state(z).not), (None, vec![bo, cy]), "Bob said not Bo");
    assert_eq!(t.undo_record("ada", m), (Undo::Done(bo), 1, 0));
    assert_eq!((t.state(z).person, t.state(z).not), (None, vec![sam, bo, cy]));
}

/// A Yes to two faces, undone for one of them only: for the other it still stands, so Undo of the
/// merge before it leaves that face, and doesn't turn "Yes, Bo" into "Yes, Sam".
#[test]
fn undo_of_a_merge_leaves_a_face_whose_yes_stayed() {
    let t = open();
    let (a, c, g) = (t.face("a", 0.1, SAM), t.face("c", 0.1, ADA), t.face("g", 0.1, ADA));
    let (sam, bo) = (t.person("Sam", &[a], &[]), t.person("Bo", &[c], &[g]));
    let m = t.merge("ada", sam, bo);
    let (d, theo) = (t.face("d", 0.1, ADA), t.person("Theo", &[], &[]));
    t.with(|ix| faces::merge_many(ix, "ada", &[Who::Loose(d)], Who::Person(theo)));
    let last = t.with(|ix| ix.conn().query_row("SELECT MAX(id) FROM merges", [], |r| r.get(0)));
    t.act("bob", bo, "confirm", "yes", &[a, g]);
    assert_eq!(t.undo_record("ada", m).0, Undo::Newer);
    assert_eq!(t.undo("bob", "yes"), (1, 1, 0), "nothing but this Yes says that a is Bo");
    assert_eq!(t.undo_record("ada", last).0, Undo::Done(theo));
    assert_eq!(t.undo_record("ada", m), (Undo::Changed, 0, 0));
    assert_eq!((t.state(a).person, t.state(a).ok), (Some(bo), true));
}

/// The same for a "None of these is Bo": Undo leaves a later "not Bo" about one of them alone.
#[test]
fn undo_of_a_batch_keeps_a_not_said_since() {
    let t = open();
    let (x, y, b) = (t.face("x", 0.1, SAM), t.face("y", 0.1, SAM), t.face("b", 0.1, ADA));
    let d = t.face("d", 0.1, ADA);
    let (bo, cy) = (t.person("Bo", &[b], &[]), t.person("Cy", &[d], &[]));
    let m = t.batch("ada", bo, &[x, y], &[]).unwrap();
    t.with(|ix| faces::merge_many(ix, "bob", &[Who::Loose(x)], Who::Person(cy)));
    t.move_to("bob", cy, &MoveTo::Person(bo), "w", &[x]);
    assert_eq!((t.state(x).person, t.state(x).not), (Some(bo), vec![cy]), "x is with Bo");
    t.act("bob", bo, "remove", "x", &[x]);
    assert_eq!(t.undo_record("ada", m), (Undo::Done(bo), 1, 1));
    assert_eq!((t.state(x).not, t.state(y).not), (vec![bo, cy], vec![]));
}

pub(super) fn rng(s: &mut u64) -> usize {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*s >> 33) as usize
}

/// One press of the random test, and what the test itself saw it do.
struct Press {
    user: &'static str,
    /// A record's name; without one a merge or an "Is this …?" answer.
    send: Option<String>,
    record: i64,
    /// The person it put faces with (merge, batch).
    into: i64,
    faces: HashMap<i64, (State, State)>,
    /// Every face it decided about, also "not Sam".
    about: HashSet<i64>,
    undone: bool,
    /// Somebody pressed its Undo, whether that did anything.
    asked: bool,
    /// The faces an Undo that did something left as the press had made them.
    stayed: HashSet<i64>,
}

fn same(a: &State, b: &State) -> bool {
    (a.person, a.auto, a.hidden, a.ok) == (b.person, b.auto, b.hidden, b.ok)
}

/// Whether Undo of press `k` may put face `id` (now `now`) back.
fn may_go_back(t: &Ix, first: &State, all: &[Press], k: usize, id: i64, now: &State) -> bool {
    let Some((was, after)) = all[k].faces.get(&id) else { return false };
    let decided_since = all[k + 1..].iter().any(|q| if q.undone { &q.stayed } else { &q.about }.contains(&id));
    // Given by hand: by the newest earlier press about it that nobody asked to undo (or before all).
    let word = all[..k].iter().rev().find(|q| !q.asked && q.about.contains(&id)).map(|q| q.faces.get(&id).and_then(|f| f.1.person));
    let word = word.unwrap_or(first.person.filter(|_| first.auto == 0));
    let taken_back = was.person.is_some() && was.auto == 0 && word != was.person;
    let there = all[k].send.is_none() || was.person.is_none_or(|p| t.exists(p));
    // "Not Theo" became "not Sam" since, with a merge of Theo into Sam: Undo gives Sam no such face.
    let not_since = all[k].send.is_some() && was.person.is_some_and(|p| now.not.contains(&p) && !after.not.contains(&p));
    !decided_since && !taken_back && !not_since && there && same(now, after)
}

/// Whether the "Yes, this is …" that press `k` found on a guess still stands: the newest earlier press
/// about that face that nobody asked to undo left it there.
fn yes_stands(all: &[Press], k: usize, id: i64) -> bool {
    let was = &all[k].faces[&id].0;
    let word = all[..k].iter().rev().find(|q| !q.asked && q.about.contains(&id)).and_then(|q| q.faces.get(&id));
    word.is_some_and(|f| f.1.ok && f.1.person == was.person)
}

/// The machine searches: two people press anything in any order (also merges, moves and "Is this
/// …?" answers), the grouping runs in between, presses are sent twice and Undo comes early or late.
/// Each Undo must give back every face nobody decided about since exactly as it was (a guess without a
/// Yes that somebody took back), and leave all others as they are.
#[test]
fn any_order_of_presses_undoes_exactly_its_own() {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for seed in 0..300u64 {
        let mut r = seed.wrapping_mul(7919) + 1;
        let t = open();
        let dirs = [SAM, SAMISH, ADA, [0.0, 0.8, 0.6, 0.0]];
        let ids: Vec<i64> = (0..14).map(|k| t.face(&format!("t{k}"), 0.1, dirs[k % 4])).collect();
        let ps = [t.person("Sam", &ids[..2], &ids[2..5]), t.person("Bo", &ids[5..7], &ids[7..8]), t.person("Theo", &ids[8..10], &[])];
        let mut all: Vec<Press> = Vec::new();
        // A merge moves "not Sam" rows to the merged person: they are compared only without one.
        let mut merged = false;
        let states = || -> HashMap<i64, State> { ids.iter().map(|i| (*i, t.state(*i))).collect() };
        let first = states();
        for n in 0..18 {
            let user = ["ada", "bob"][rng(&mut r) % 2];
            let at = format!("seed {seed} step {n}");
            let open: Vec<usize> = (0..all.len()).filter(|k| !all[*k].undone).collect();
            let alive: Vec<i64> = ps.iter().copied().filter(|p| t.exists(*p)).collect();
            let p = alive[rng(&mut r) % alive.len()];
            let other = alive.iter().copied().find(|q| *q != p);
            let before = states();
            let what = rng(&mut r) % 10;
            if what == 0 {
                t.regroup();
                continue;
            }
            if what < 4 && !open.is_empty() {
                let k = open[rng(&mut r) % open.len()];
                let back: HashSet<i64> = ids.iter().copied().filter(|i| may_go_back(&t, &first[i], &all, k, *i, &before[i])).collect();
                all[k].asked = true;
                let no_yes: HashSet<i64> =
                    back.iter().copied().filter(|i| all[k].faces[i].0.auto != 0 && all[k].faces[i].0.ok && !yes_stands(&all, k, *i)).collect();
                let press = &all[k];
                let done = match &press.send {
                    Some(send) => {
                        let u = t.undo(press.user, send);
                        assert_eq!(u, (back.len(), press.faces.len() - back.len(), 0), "{at}");
                        !back.is_empty()
                    }
                    None => {
                        let newest = open.iter().rev().find(|j| all[**j].send.is_none() && all[**j].user == press.user) == Some(&k);
                        let (u, n_back, _) = t.undo_record(press.user, press.record);
                        if !newest {
                            assert_eq!(u, Undo::Newer, "{at}");
                            assert!(ids.iter().all(|i| t.state(*i) == before[i]), "{at}");
                            continue;
                        }
                        if !press.faces.is_empty() {
                            assert_eq!((u == Undo::Done(press.into), n_back), (!back.is_empty(), back.len()), "{at}");
                        }
                        matches!(u, Undo::Done(_))
                    }
                };
                *seen.entry(if done { "undone" } else { "nothing to undo" }).or_default() += 1;
                for id in &ids {
                    let now = t.state(*id);
                    let mut want = if back.contains(id) { press.faces[id].0.clone() } else { before[id].clone() };
                    if no_yes.contains(id) {
                        want.ok = false;
                        *seen.entry("back without its yes").or_default() += 1;
                    }
                    assert!(same(&now, &want), "{at} face {id}: {now:?} instead of {want:?}");
                    if !merged && press.send.is_some() {
                        assert_eq!(now.not, want.not, "{at} face {id}");
                    }
                }
                if done {
                    all[k].undone = true;
                    all[k].stayed = all[k].faces.keys().copied().filter(|i| !back.contains(i)).collect();
                }
                continue;
            }
            let some = |r: &mut u64, f: &dyn Fn(&State) -> bool| -> Vec<i64> {
                ids.iter().copied().filter(|i| f(&before[i]) && rng(r).is_multiple_of(2)).collect()
            };
            let here = some(&mut r, &|s| s.person == Some(p));
            let (send, record, into, about) = match (what, other) {
                (4, Some(q)) => {
                    merged = true;
                    let m = t.merge(user, p, q);
                    *seen.entry("merge").or_default() += 1;
                    (None, m, q, ids.iter().copied().filter(|i| before[i].person == Some(p)).collect())
                }
                (5, _) => {
                    let shown = some(&mut r, &|s| s.person.is_none() && matches!(s.hidden, 0 | 2) && !s.not.contains(&p));
                    let yes: Vec<i64> = shown.iter().copied().filter(|_| !rng(&mut r).is_multiple_of(3)).collect();
                    let Some(m) = t.batch(user, p, &shown, &yes) else { continue };
                    *seen.entry("batch").or_default() += 1;
                    (None, m, p, shown.into_iter().collect::<HashSet<i64>>())
                }
                _ => {
                    let send = format!("s{n}");
                    let act = ["remove", "ignore", "notface", "confirm", "move"][rng(&mut r) % 5];
                    let to = other.filter(|_| act == "move").map(MoveTo::Person);
                    let go = || match &to {
                        Some(to) => t.move_to(user, p, to, &send, &here),
                        None => t.act(user, p, if act == "move" { "remove" } else { act }, &send, &here),
                    };
                    if rng(&mut r).is_multiple_of(8) {
                        assert_eq!(t.undo(user, &send), (0, 0, 1));
                        assert!(go().undone);
                        here.iter().for_each(|i| assert_eq!(t.state(*i), before[i], "{at}: undone before it came"));
                        continue;
                    }
                    let one = go();
                    assert_eq!(go().record, one.record);
                    let Some(m) = one.record else { continue };
                    *seen.entry(act).or_default() += 1;
                    (Some(send), m, 0, one.faces.into_iter().collect())
                }
            };
            let after = states();
            let faces = about
                .iter()
                .filter(|i| send.is_some() || after[i].person == Some(into))
                .map(|i| (*i, (before[i].clone(), after[i].clone())))
                .collect();
            all.push(Press { user, send, record, into, faces, about, undone: false, asked: false, stayed: HashSet::new() });
        }
    }
    for act in ["merge", "batch", "move", "remove", "ignore", "notface", "confirm", "undone", "nothing to undo"] {
        assert!(seen.get(act).is_some_and(|n| *n > 50), "{act} happened too seldom to prove anything: {seen:?}");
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
    assert_eq!(r.json, json!({"back": 1, "left": 0, "yes": 0, "early": 0}));
    assert_eq!(autos(&ph), 4, "a guess again");
    // By picture: the answer says how many faces, and the Undo by name puts them all back.
    let pic = get(&app, "/api/photos/people/p1/photos", Some("ada"), &[]).await.json["photos"][0]["id"].as_str().unwrap().to_string();
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"photos": [pic], "send": "pics"})).await;
    assert_eq!((r.json["changed"].clone(), r.json["left"].clone()), (json!(4), json!(0)), "{}", r.json);
    assert_eq!(autos(&ph), 0);
    let r = post(&app, "/api/photos/people/undo", "ada", json!({"sends": ["pics"]})).await;
    assert_eq!((r.json["back"].clone(), autos(&ph)), (json!(4), 4));
    // Its answer got lost and the page tries again: the faces have left, and it is told what it did.
    let again = json!({"photos": [pic], "send": "lost", "move_to_name": "Theo"});
    let one = post(&app, "/api/photos/people/p1/remove", "ada", again.clone()).await;
    let two = post(&app, "/api/photos/people/p1/remove", "ada", again).await;
    assert_eq!((one.status, two.status, one.json["changed"].clone()), (200, 200, json!(4)), "{} {}", one.json, two.json);
    assert_eq!(two.json, one.json);
    let r = post(&app, "/api/photos/people/undo", "ada", json!({"sends": ["lost"]})).await;
    assert_eq!((r.json["back"].clone(), autos(&ph)), (json!(4), 4));
    // Another account's name is its own: nothing is told or done.
    let r = post(&app, "/api/photos/people/p1/remove", "bob", json!({"photos": [pic], "send": "lost"})).await;
    assert_ne!(r.json["record"], one.json["record"]);
    assert_eq!(autos(&ph), 4, "{}", r.json);
    // Undone already: the action that arrives now is refused, and nothing changes.
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"photos": [pic], "send": "pics"})).await;
    assert_eq!((r.status, r.json["error"].as_str(), autos(&ph)), (409, Some("That was undone already."), 4));
    for bad in [json!({"sends": []}), json!({"sends": ["x".repeat(65)]}), json!({"sends": ["a\"b"]}), json!({})] {
        assert_eq!(post(&app, "/api/photos/people/undo", "ada", bad).await.status, 400);
    }
    let _ = std::fs::remove_dir_all(root);
}

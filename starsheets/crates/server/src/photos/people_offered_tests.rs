//! Card 653, first part: after somebody answered anything about faces, the faces that were in the
//! index then are only offered to a person, never put there unseen; a new photo's clear match still
//! joins by itself. One test for each way in: every one of them failed before, except the "Yes" to
//! a question, which card 650 had done already.

use rusqlite::params;
use serde_json::json;

use super::http::send;
use super::people_tests::one_picture;
use super::people_undo_tests::{Ix, M, open};
use crate::photos::decisions::Line;
use crate::photos::faces::{self, Found, Who};
use crate::photos::people_page::MoveTo;
use crate::photos::{decisions_apply, decisions_ix, same_faces, service};

const SAM: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
const BO: [f32; 4] = [0.0, 1.0, 0.0, 0.0];
const TOM: [f32; 4] = [0.0, 0.0, 1.0, 0.0];
/// Somebody else who looks like Sam (0.6): a relative.
const LIKE_SAM: [f32; 4] = [0.6, 0.0, 0.0, 0.8];
/// Clearly like Sam (0.75) and, without him, clearly like Bo (0.66).
const BOTH: [f32; 4] = [0.75, 0.66, 0.0, 0.0];

/// A small face: it is compared with people, and never in a group.
fn small(t: &Ix, thumb: &str, x: f32, e: [f32; 4]) -> i64 {
    let id = t.face(thumb, x, e);
    t.with(|ix| ix.conn().execute("UPDATE faces SET score = 0.5 WHERE id = ?1", [id]));
    id
}

/// `x` was there at the answer: it stays with nobody, however often the faces are grouped, and `p`
/// is asked about it. A new photo's face like `e` joins `p`.
fn only_offered(t: &Ix, way: &str, x: i64, p: i64, e: [f32; 4]) {
    for _ in 0..2 {
        t.regroup();
        let s = t.state(x);
        assert_eq!((s.person, s.suggest), (None, Some(p)), "{way}: a question, never joined unseen");
    }
    let new = small(t, &format!("new photo {way}"), 0.1, e);
    t.regroup();
    assert_eq!((t.state(new).person, t.state(new).auto), (Some(p), 1), "{way}: a new photo's clear match joins by itself");
    assert_eq!(t.state(x).person, None, "{way}: and the old one still doesn't");
}

/// Before the answer nothing puts `x` with anybody.
fn nobodys(t: &Ix, way: &str, x: i64) {
    t.regroup();
    assert_eq!(t.state(x).person, None, "{way}: control: with nobody before the answer");
}

#[test]
fn naming_only_offers_the_faces_that_were_there() {
    let t = open();
    let (a, b, x) = (t.face("a", 0.1, SAM), t.face("b", 0.1, SAM), small(&t, "x", 0.1, SAM));
    nobodys(&t, "name", x);
    let g = t.state(a).grp.unwrap();
    assert_eq!(t.state(b).grp, Some(g), "control: one group");
    let sam = t.with(|ix| faces::name(ix, Who::Group(g), "ada", "Sam"));
    only_offered(&t, "name", x, sam, SAM);
}

fn merging_only_offers_the_faces_that_were_there(into_group: bool) {
    // An unnamed group into Sam, and a group named by the merge itself.
    let t = open();
    let (s, g, x) = (t.face("s", 0.1, SAM), t.face("g", 0.1, BO), small(&t, "x", 0.1, BO));
    nobodys(&t, "merge", x);
    let into = if into_group { Who::Loose(s) } else { Who::Person(t.person("Sam", &[s], &[])) };
    let p = t.with(|ix| faces::merge_many(ix, "ada", &[Who::Loose(g)], into)).0;
    only_offered(&t, "merge", x, p, BO);
}

#[test]
fn merging_only_offers_the_faces_that_were_there_person() {
    merging_only_offers_the_faces_that_were_there(false);
}

#[test]
fn merging_only_offers_the_faces_that_were_there_group() {
    merging_only_offers_the_faces_that_were_there(true);
}

/// "Is this Sam?" yes: Sam has a new face to compare with.
#[test]
fn a_yes_to_a_question_only_offers_the_faces_that_were_there() {
    let t = open();
    let (s, q, x) = (t.face("s", 0.1, SAM), t.face("q", 0.1, BO), small(&t, "x", 0.1, BO));
    let sam = t.person("Sam", &[s], &[]);
    nobodys(&t, "yes", x);
    t.batch("ada", sam, &[q], &[q]).unwrap();
    only_offered(&t, "yes", x, sam, BO);
}

/// "Yes, this is Sam" about a guess: another face of that picture can't be Sam now, and is most
/// like Bo then.
#[test]
fn confirming_only_offers_the_faces_that_were_there() {
    let t = open();
    let (s, b) = (t.face("s", 0.1, SAM), t.face("b", 0.1, BO));
    let (guess, x) = (t.face("two", 0.1, SAM), small(&t, "two", 0.6, BOTH));
    let (sam, bo) = (t.person("Sam", &[s], &[guess]), t.person("Bo", &[b], &[]));
    nobodys(&t, "confirm", x);
    t.act("ada", sam, "confirm", "", &[guess]);
    only_offered(&t, "confirm", x, bo, BO);
}

/// "Not Sam": to a question, on Sam's page, or by hiding: the next best is Bo, who is offered.
fn a_no_only_offers_the_faces_that_were_there(way: &str) {
    let t = open();
    let (s, b) = (t.face("s", 0.1, SAM), t.face("b", 0.1, BO));
    let (sam, bo) = (t.person("Sam", &[s], &[]), t.person("Bo", &[b], &[]));
    let x = match way {
        "question" => {
            let x = small(&t, "x", 0.1, BOTH);
            t.batch("ada", sam, &[x], &[]).unwrap();
            x
        }
        "remove" => {
            let x = small(&t, "x", 0.1, BOTH);
            t.regroup();
            assert_eq!(t.state(x).person, Some(sam), "control: a guess at Sam");
            t.act("ada", sam, way, "", &[x]);
            x
        }
        _ => {
            // Hiding Sam's face in a picture: the other face there is the one most like him now.
            let (h, x) = (t.face("two", 0.1, SAM), small(&t, "two", 0.6, BOTH));
            nobodys(&t, way, x);
            assert_eq!(t.state(h).person, Some(sam), "control: a guess at Sam");
            t.act("ada", sam, way, "", &[h]);
            only_offered(&t, way, x, sam, SAM);
            return;
        }
    };
    only_offered(&t, way, x, bo, BO);
}

#[test]
fn a_no_only_offers_the_faces_that_were_there_question() {
    a_no_only_offers_the_faces_that_were_there("question");
}

#[test]
fn a_no_only_offers_the_faces_that_were_there_remove() {
    a_no_only_offers_the_faces_that_were_there("remove");
}

#[test]
fn a_no_only_offers_the_faces_that_were_there_ignore() {
    a_no_only_offers_the_faces_that_were_there("ignore");
}

#[test]
fn a_no_only_offers_the_faces_that_were_there_notface() {
    a_no_only_offers_the_faces_that_were_there("notface");
}

/// Moving a face to somebody else ("Not Sam, it is Bo").
#[test]
fn moving_only_offers_the_faces_that_were_there() {
    let t = open();
    let (s, m, b, x) = (t.face("s", 0.1, SAM), t.face("m", 0.1, [0.6, 0.0, 0.8, 0.0]), t.face("b", 0.1, BO), small(&t, "x", 0.1, TOM));
    let (sam, bo) = (t.person("Sam", &[s], &[m]), t.person("Bo", &[b], &[]));
    nobodys(&t, "move", x);
    t.move_to("ada", sam, &MoveTo::Person(bo), "", &[m]);
    only_offered(&t, "move", x, bo, TOM);
}

/// A hidden face given to Sam, and one that is only shown again. Both were hidden by a version
/// before this one, which put nothing down about it.
fn giving_and_showing_a_hidden_face_only_offers(fresh: Option<bool>) {
    let t = open();
    let (s, h, x) = (t.face("s", 0.1, SAM), t.face("h", 0.1, BO), small(&t, "x", 0.1, BO));
    let sam = t.person("Sam", &[s], &[]);
    t.with(|ix| ix.conn().execute("UPDATE faces SET hidden = 3 WHERE id = ?1", [h]));
    nobodys(&t, "assign", x);
    match fresh {
        None => {
            t.with(|ix| faces::assign(ix, &[h], sam));
            only_offered(&t, "assign", x, sam, BO);
        }
        Some(fresh) => {
            t.with(|ix| ix.conn().execute("UPDATE faces SET emb = ?1 WHERE id = ?2", params![faces::emb_to_blob(&SAM), h]));
            assert_eq!(t.with(|ix| faces::unmark(ix, &[h], faces::IGNORED, fresh)), 1);
            only_offered(&t, "shown again", h, sam, SAM);
        }
    }
}

#[test]
fn giving_and_showing_a_hidden_face_only_offers_assign() {
    giving_and_showing_a_hidden_face_only_offers(None);
}

#[test]
fn giving_and_showing_a_hidden_face_only_offers_show() {
    giving_and_showing_a_hidden_face_only_offers(Some(false));
}

#[test]
fn giving_and_showing_a_hidden_face_only_offers_afresh() {
    giving_and_showing_a_hidden_face_only_offers(Some(true));
}

/// The photo came after the answer, and that answer is undone: its person has that face to compare
/// with again.
fn undo_only_offers_the_faces_that_were_there(way: &str) {
    let t = open();
    let (a, b) = (t.face("a", 0.1, SAM), t.face("b", 0.1, BO));
    let bo = t.person("Bo", &[b], &[]);
    if way == "question" {
        // Undo of a No: Theo may be asked about it again, and the group is as it was.
        let theo = t.person("Theo", &[a], &[]);
        let q = small(&t, "q", 0.1, SAM);
        let m = t.batch("ada", theo, &[q], &[]).unwrap();
        let x = small(&t, "x", 0.1, SAM);
        t.undo_record("ada", m);
        only_offered(&t, way, x, theo, SAM);
        assert_eq!(t.state(q).person, None);
        return;
    }
    let sam = t.person("Sam", &[a], &[]);
    let m = match way {
        "merge" => Some(t.merge("ada", sam, bo)),
        _ => {
            t.act("ada", sam, way, "x", &[a]);
            None
        }
    };
    let x = small(&t, "x", 0.1, SAM);
    match m {
        Some(m) => assert_eq!(t.undo_record("ada", m).1, 1),
        None => {
            nobodys(&t, way, x);
            assert_eq!(t.undo("ada", "x"), (1, 0, 0));
        }
    }
    assert_eq!(t.state(a).person, Some(sam), "{way}: control: undone");
    only_offered(&t, way, x, sam, SAM);
}

#[test]
fn undo_only_offers_the_faces_that_were_there_remove() {
    undo_only_offers_the_faces_that_were_there("remove");
}

#[test]
fn undo_only_offers_the_faces_that_were_there_ignore() {
    undo_only_offers_the_faces_that_were_there("ignore");
}

#[test]
fn undo_only_offers_the_faces_that_were_there_merge() {
    undo_only_offers_the_faces_that_were_there("merge");
}

#[test]
fn undo_only_offers_the_faces_that_were_there_question() {
    undo_only_offers_the_faces_that_were_there("question");
}

fn found(x: f32, e: [f32; 4]) -> Found {
    Found { x, y: 0.1, w: 0.2, h: 0.2, score: 0.5, px: 80.0, emb: e.to_vec() }
}

fn face_at(t: &Ix, thumb: &str, x: f32) -> i64 {
    t.with(|ix| ix.conn().query_row("SELECT id FROM faces WHERE thumb = ?1 AND abs(x - ?2) < 0.01", params![thumb, x], |r| r.get(0)))
}

/// A better face finder looks at old photos again and finds a face it had missed: it gets a new
/// number, and is an old face all the same.
#[test]
fn a_face_found_late_in_an_old_photo_is_only_offered() {
    let t = open();
    t.with(|ix| faces::keep(ix, "old", M, &[found(0.1, BO)]));
    let s = t.face("s", 0.1, SAM);
    let sam = t.with(|ix| faces::name(ix, Who::Loose(s), "ada", "Sam"));
    assert_eq!(t.with(|ix| faces::add_new(ix, "old", M, &[found(0.1, BO), found(0.6, SAM)])), 1);
    only_offered(&t, "late", face_at(&t, "old", 0.6), sam, SAM);
}

/// The photo is edited after the answer: its faces get new numbers, and are the same old faces.
/// One that was a guess at Sam stays with him.
#[test]
fn a_face_of_a_photo_edited_since_is_only_offered() {
    let t = open();
    let edit = |key: &str| {
        t.with(|ix| ix.conn().execute("UPDATE photos SET thumb = ?1 WHERE hash = 'h'", [key]));
        t.with(|ix| faces::keep(ix, key, M, &[found(0.1, SAM), found(0.6, TOM)]));
    };
    t.with(|ix| {
        ix.conn().execute(
            "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb) VALUES ('f/a.jpg', 'f', 'a.jpg', 1, 1, 'image', 1, 'h', 'k1')",
            [],
        )
    });
    edit("k1");
    let s = t.face("s", 0.1, SAM);
    let sam = t.with(|ix| faces::name(ix, Who::Loose(s), "ada", "Sam"));
    let guess = face_at(&t, "k1", 0.6);
    t.with(|ix| ix.conn().execute("UPDATE faces SET person = ?1, auto = 1, emb = ?2 WHERE id = ?3", params![sam, faces::emb_to_blob(&TOM), guess]));
    for key in ["k2", "k3"] {
        edit(key);
        let x = face_at(&t, key, 0.1);
        t.regroup();
        assert_eq!((t.state(x).person, t.state(x).suggest), (None, Some(sam)), "{key}");
    }
    only_offered(&t, "edited", face_at(&t, "k3", 0.1), sam, SAM);
}

/// Photo `hash` has the thumbnail `key` now (its edits); one picture of the library.
fn photo(t: &Ix, hash: &str, key: &str) {
    t.with(|ix| {
        if ix.conn().execute("UPDATE photos SET thumb = ?2 WHERE hash = ?1", [hash, key])? == 0 {
            ix.conn().execute(
                "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb) VALUES ('f/' || ?1, 'f', ?1, 1, 1, 'image', 1, ?1, ?2)",
                [hash, key],
            )?;
        }
        Ok(())
    });
}

/// The face worker's round: every photo not looked at yet; `see` says what is found in one.
fn scan(t: &Ix, see: &dyn Fn(&str) -> Vec<Found>) -> Vec<String> {
    let todo = t.with(|ix| faces::todo(ix, M, 100));
    for key in &todo {
        t.with(|ix| faces::keep(ix, key, M, &see(key)));
    }
    todo
}

/// An old photo in which nobody was found (sideways, too small) is turned after the answer, and now
/// a face is found: in the picture as it came, in one edited before its first scan, and when a
/// version before this one looked at it first.
#[test]
fn a_face_first_found_after_an_edit_is_only_offered() {
    for (first, older) in [("h", false), ("k1", false), ("h", true), ("k1", true)] {
        let t = open();
        photo(&t, "h", first);
        assert_eq!(scan(&t, &|_| vec![]), [first]);
        let s = t.face("s", 0.1, SAM);
        let sam = t.with(|ix| faces::name(ix, Who::Loose(s), "ada", "Sam"));
        if older {
            t.restart(true);
        }
        photo(&t, "h", "k2");
        assert_eq!(scan(&t, &|_| vec![found(0.1, SAM)]), ["k2"]);
        only_offered(&t, &format!("{first} {older}"), face_at(&t, "k2", 0.1), sam, SAM);
    }
}

/// A named photo is turned, looked at, and turned back: the face is still with Sam, also in an index
/// made again from the decisions file.
#[test]
fn a_named_face_stays_when_its_photo_is_turned_and_turned_back() {
    let t = open();
    let see = |_: &str| vec![found(0.1, SAM), found(0.6, TOM)];
    photo(&t, "h", "h");
    scan(&t, &see);
    let f = face_at(&t, "h", 0.1);
    let sam = t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam"));
    for round in 0..2 {
        photo(&t, "h", "k2");
        scan(&t, &see);
        assert_eq!(t.state(face_at(&t, "k2", 0.1)).person, Some(sam), "control: turned, {round}");
        photo(&t, "h", "h");
        scan(&t, &see);
        let now = t.state(face_at(&t, "h", 0.1));
        assert_eq!((now.person, now.auto), (Some(sam), 0), "turned back, {round}");
        assert_eq!(t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM faces WHERE person = ?1", [sam], |r| r.get::<_, i64>(0))), 1);
    }
    let lines = lines_of(&t);
    let anew = open();
    anew.with(|ix| decisions_apply::take_in(ix.conn(), &lines));
    anew.with(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true));
    photo(&anew, "h", "h");
    scan(&anew, &see);
    assert_eq!(anew.state(face_at(&anew, "h", 0.1)).person, Some(sam_of(&anew)), "made anew");
}

/// Nobody is found while the photo is turned: turned back, the name and the "Yes" are still there.
#[test]
fn a_named_face_not_found_while_turned_is_there_when_turned_back() {
    let t = open();
    let see = |key: &str| if key == "k2" { vec![] } else { vec![found(0.1, SAM), found(0.6, TOM)] };
    photo(&t, "h", "h");
    scan(&t, &see);
    let (f, guess) = (face_at(&t, "h", 0.1), face_at(&t, "h", 0.6));
    let (sam, bo) = (t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam")), t.person("Bo", &[], &[guess]));
    t.act("ada", bo, "confirm", "", &[guess]);
    photo(&t, "h", "k2");
    scan(&t, &see);
    photo(&t, "h", "h");
    scan(&t, &see);
    let now = [0.1, 0.6].map(|x| t.state(face_at(&t, "h", x))).map(|s| (s.person, s.auto, s.ok));
    assert_eq!(now, [(Some(sam), 0, false), (Some(bo), 1, true)]);
}

/// Two faces of one photo that are alike (0.6): only Sam has a name, and whichever is found first in
/// which picture, the other one stays an open question.
#[test]
fn a_lookalike_in_the_same_photo_never_takes_the_name() {
    for first in 0..4 {
        let t = open();
        let see = |key: &str| {
            // The turned picture has them the other way round.
            let (s, l) = if key == "h" { (0.1, 0.6) } else { (0.6, 0.1) };
            let mut v = vec![found(s, SAM), found(l, LIKE_SAM)];
            if first & (if key == "h" { 1 } else { 2 }) != 0 {
                v.reverse();
            }
            v
        };
        photo(&t, "h", "h");
        scan(&t, &see);
        let f = face_at(&t, "h", 0.1);
        let sam = t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam"));
        for (key, s, l) in [("k2", 0.6, 0.1), ("h", 0.1, 0.6), ("k2", 0.6, 0.1)] {
            photo(&t, "h", key);
            assert_eq!(scan(&t, &see), [key]);
            let now = [s, l].map(|x| t.state(face_at(&t, key, x)).person);
            assert_eq!(now, [Some(sam), None], "{key}, order {first}: Sam, and the one like him");
        }
    }
}

/// Sam is cut off and the one like him stays: nobody becomes Sam, also when a picture in between
/// had only Sam. With all of the photo back Sam is there again.
#[test]
fn nobody_takes_the_name_of_a_face_that_is_cut_off() {
    for between in [false, true] {
        let t = open();
        let see = |key: &str| match key {
            "only sam" => vec![found(0.3, SAM)],
            "without sam" => vec![found(0.3, LIKE_SAM)],
            _ => vec![found(0.6, LIKE_SAM), found(0.1, SAM)],
        };
        photo(&t, "h", "h");
        scan(&t, &see);
        let f = face_at(&t, "h", 0.1);
        let sam = t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam"));
        if between {
            photo(&t, "h", "only sam");
            scan(&t, &see);
            assert_eq!(t.state(face_at(&t, "only sam", 0.3)).person, Some(sam), "control");
        }
        photo(&t, "h", "without sam");
        scan(&t, &see);
        assert_eq!(t.state(face_at(&t, "without sam", 0.3)).person, None, "between {between}");
        photo(&t, "h", "h");
        scan(&t, &see);
        assert_eq!([0.1, 0.6].map(|x| t.state(face_at(&t, "h", x)).person), [Some(sam), None], "between {between}");
    }
}

/// A name goes on to one face only: the most alike, whichever is found first. A face that is less
/// like it than the grouping asks for doesn't get it.
#[test]
fn a_name_goes_on_to_one_face_that_is_like_enough() {
    const NOT_ENOUGH: [f32; 4] = [0.5, 0.0, 0.0, 0.866];
    let turned = |after: Vec<Found>| {
        let t = open();
        photo(&t, "h", "h");
        t.with(|ix| faces::keep(ix, "h", M, &[found(0.1, SAM)]));
        let sam = t.person("Sam", &[face_at(&t, "h", 0.1)], &[]);
        photo(&t, "h", "k2");
        t.with(|ix| faces::keep(ix, "k2", M, &after));
        [0.1, 0.6].map(|x| after.iter().any(|f| f.x == x) && t.state(face_at(&t, "k2", x)).person == Some(sam))
    };
    assert_eq!(turned(vec![found(0.1, LIKE_SAM), found(0.6, SAM)]), [false, true], "the one like him first");
    assert_eq!(turned(vec![found(0.6, SAM), found(0.1, LIKE_SAM)]), [false, true], "Sam first");
    assert_eq!(turned(vec![found(0.1, LIKE_SAM)]), [true, false], "Sam himself, seen from another side");
    assert_eq!(turned(vec![found(0.1, NOT_ENOUGH)]), [false, false]);
}

/// The same picture again: the face in the same place is the same face, also with two that look
/// exactly alike and are found in another order.
#[test]
fn in_the_same_picture_the_place_says_who_it_is() {
    let t = open();
    photo(&t, "h", "h");
    t.with(|ix| faces::keep(ix, "h", M, &[found(0.1, SAM), found(0.6, SAM)]));
    let sam = t.person("Sam", &[face_at(&t, "h", 0.1)], &[]);
    let bo = t.person("Bo", &[face_at(&t, "h", 0.6)], &[]);
    for order in [[0.6, 0.1], [0.1, 0.6], [0.1, 0.6], [0.6, 0.1]] {
        t.with(|ix| faces::keep(ix, "h", M, &order.map(|x| found(x, SAM))));
        assert_eq!([0.1, 0.6].map(|x| t.state(face_at(&t, "h", x)).person), [Some(sam), Some(bo)], "{order:?}");
    }
}

/// The version before kept the note that it had looked at a picture when the photo got another key.
fn looked_at_by_the_version_before(t: &Ix, keys: &[&str]) {
    for key in keys {
        t.with(|ix| ix.conn().execute("INSERT OR IGNORE INTO faces_done(thumb, model, detect) VALUES (?1, ?2, 2)", [key, M]));
    }
    t.restart(true);
}

/// A photo with open faces was turned under the version before, and nobody was found in it then.
/// The first start takes nothing away: turned back, all its faces are there, and are old ones.
#[test]
fn open_faces_are_there_when_a_photo_turned_before_the_update_is_turned_back() {
    let t = open();
    let see = |key: &str| if key == "k2" { vec![] } else { vec![found(0.1, SAM), found(0.6, TOM)] };
    let s = t.face("s", 0.1, SAM);
    let sam = t.person("Sam", &[s], &[]);
    photo(&t, "h", "h");
    scan(&t, &see);
    let was = [0.1, 0.6].map(|x| face_at(&t, "h", x));
    photo(&t, "h", "k2");
    scan(&t, &see);
    looked_at_by_the_version_before(&t, &["h"]);
    photo(&t, "h", "h");
    assert!(scan(&t, &see).is_empty());
    assert_eq!([0.1, 0.6].map(|x| face_at(&t, "h", x)), was);
    only_offered(&t, "turned back", was[0], sam, SAM);
}

/// Sam's photo was turned twice under the version before. Back at an earlier turn it isn't looked at
/// again, as before the update, and Sam's name isn't lost: it is there at the last turn.
#[test]
fn a_name_from_before_the_update_stays_where_it_was() {
    for back in ["h", "k90"] {
        let t = open();
        let see = |_: &str| vec![found(0.1, SAM), found(0.6, TOM)];
        photo(&t, "h", "h");
        scan(&t, &see);
        let f = face_at(&t, "h", 0.1);
        let sam = t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam"));
        for key in ["k90", "k180"] {
            photo(&t, "h", key);
            scan(&t, &see);
        }
        looked_at_by_the_version_before(&t, &["h", "k90"]);
        for key in [back, "k180"] {
            photo(&t, "h", key);
            assert!(scan(&t, &see).is_empty(), "{key}");
        }
        assert_eq!([0.1, 0.6].map(|x| t.state(face_at(&t, "k180", x)).person), [Some(sam), None], "{back}");
    }
}

/// The version before left the faces nobody had decided about at the photo's earlier key too, a
/// second time. Such an old row never gives a name or gets one by itself: Sam's name may stay with
/// it, unseen, and he is asked about; the one like him is never Sam.
#[test]
fn an_old_row_at_an_earlier_key_takes_and_gives_no_name() {
    let t = open();
    photo(&t, "h", "k2");
    scan(&t, &|_| vec![found(0.1, SAM), found(0.6, LIKE_SAM)]);
    let f = face_at(&t, "k2", 0.1);
    let sam = t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam"));
    for (x, e) in [(0.1, SAM), (0.6, LIKE_SAM)] {
        t.face("h", x, e);
    }
    t.with(|ix| ix.conn().execute("UPDATE faces SET hash = 'h' WHERE thumb = 'h'", []));
    looked_at_by_the_version_before(&t, &["h"]);
    for key in ["k3", "h", "k4", "k2"] {
        photo(&t, "h", key);
        scan(&t, &|_| vec![found(0.6, LIKE_SAM), found(0.1, SAM)]);
        t.regroup();
        let s = t.state(face_at(&t, key, 0.1));
        assert!(s.person == Some(sam) || s.person.is_none(), "{key}: Sam, or nobody");
        assert_eq!(t.state(face_at(&t, key, 0.6)).person, None, "{key}: never the one like him");
        let named: i64 = t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM faces WHERE person = ?1", [sam], |r| r.get(0)));
        assert_eq!(named, 1, "{key}: the name is there once");
    }
}

/// Everything about faces the first start may not touch: open, taken out of a group, "not Ann",
/// hidden, a guess, a name, at the photo's key, at an earlier one and of a photo that is away.
#[test]
fn the_first_start_takes_nothing_away() {
    let t = open();
    photo(&t, "h", "k2");
    scan(&t, &|_| vec![found(0.1, SAM)]);
    let mut all = Vec::new();
    for thumb in ["h", "k2", "away"] {
        all.extend((0..6).map(|k| t.face(thumb, 0.3 + k as f32, TOM)));
    }
    let ann = t.person("Ann", &[all[0]], &[all[1], all[7], all[13]]);
    t.with(|ix| {
        let c = ix.conn();
        c.execute("UPDATE faces SET hash = IIF(thumb = 'away', 'gone', 'h')", [])?;
        c.execute("UPDATE faces SET hidden = CAST(x AS INTEGER) WHERE x > 2 AND x < 5", [])?;
        c.execute("INSERT INTO face_not(face, person) SELECT id, ?1 FROM faces WHERE x > 5", [ann])
    });
    let dump = || {
        t.with(|ix| {
            let sql = "SELECT 'f' || id || ',' || hidden || ',' || COALESCE(person, 0) FROM faces UNION ALL SELECT 'n' || face FROM face_not
                       UNION ALL SELECT 'd' || thumb FROM faces_done ORDER BY 1";
            ix.conn().prepare(sql)?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()
        })
    };
    t.with(|ix| ix.conn().execute("INSERT INTO faces_done(thumb, model, detect) VALUES ('h', ?1, 2), ('away', ?1, 2)", [M]));
    let was = dump();
    assert!(was.len() > 20, "control: {was:?}");
    t.restart(true);
    assert_eq!(dump(), was);
}

/// Ada deletes her face data.
fn forget_mine(t: &Ix, key: &str) {
    let mine = crate::photos::forget::Scope::Mine([key.to_string()].into());
    t.with(|ix| crate::photos::forget::delete_faces(ix, &mine, "ada", M));
}

/// She deleted her face data, and her photo is away during the update: back again, no new scan runs.
#[test]
fn no_new_scan_after_the_update_when_face_data_was_deleted() {
    let t = open();
    let see = |_: &str| vec![found(0.1, SAM)];
    photo(&t, "h", "k2");
    scan(&t, &see);
    forget_mine(&t, "k2");
    t.with(|ix| ix.conn().execute("DELETE FROM photos", []));
    t.restart(true);
    photo(&t, "h", "k2");
    assert!(scan(&t, &see).is_empty());
}

/// She deleted her face data while the photo was turned, or before the turn: turned back, no new
/// scan runs.
#[test]
fn no_new_scan_when_a_photo_is_turned_back_after_face_data_was_deleted() {
    for (found_there, forget_at) in [(true, "k2"), (false, "k2"), (true, "h")] {
        let t = open();
        let see = |key: &str| if key == "k2" && !found_there { vec![] } else { vec![found(0.1, SAM)] };
        photo(&t, "h", "h");
        scan(&t, &see);
        let f = face_at(&t, "h", 0.1);
        t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam"));
        if forget_at == "h" {
            forget_mine(&t, "h");
        }
        photo(&t, "h", "k2");
        scan(&t, &see);
        if forget_at == "k2" {
            forget_mine(&t, "k2");
        }
        photo(&t, "h", "h");
        assert!(scan(&t, &see).is_empty(), "found when turned: {found_there}, deleted at {forget_at}");
    }
}

/// A picture is looked at again and nobody is found (no thumbnail, a read error), or only others:
/// what somebody decided about its faces stays, also when the photo is away at that moment.
#[test]
fn a_decided_face_not_found_again_in_the_same_picture_stays() {
    for away in [false, true] {
        for again in [vec![], vec![found(0.6, TOM)]] {
            let t = open();
            photo(&t, "h", "h");
            t.with(|ix| faces::keep(ix, "h", M, &[found(0.1, SAM), found(0.35, BO), found(0.6, TOM)]));
            let (f, no, tom) = (face_at(&t, "h", 0.1), face_at(&t, "h", 0.35), face_at(&t, "h", 0.6));
            let sam = t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam"));
            t.act("ada", sam, "confirm", "", &[f]);
            t.with(|ix| ix.conn().execute("INSERT INTO face_not(face, person) VALUES (?1, ?2)", [no, sam]));
            if away {
                t.with(|ix| ix.conn().execute("DELETE FROM photos", []));
            }
            t.with(|ix| faces::keep(ix, "h", M, &again));
            assert_eq!((t.state(f).person, t.state(f).auto), (Some(sam), 0), "Sam, away {away}");
            assert_eq!(face_at(&t, "h", 0.35), no, "and \"not Sam\"");
            let toms: i64 = t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM faces WHERE abs(x - 0.6) < 0.01", [], |r| r.get(0)));
            assert_eq!(toms, again.len() as i64, "an open one is what was found now ({tom})");
        }
    }
}

/// "Not in this group" is an answer: the face stays out of the group when its photo is turned, and
/// when it is turned back.
#[test]
fn a_face_taken_out_of_its_group_stays_out_when_its_photo_is_turned() {
    let t = open();
    let see = |_: &str| vec![Found { score: 0.95, ..found(0.1, SAM) }];
    for hash in ["h", "other", "third"] {
        photo(&t, hash, hash);
    }
    scan(&t, &see);
    t.regroup();
    let f = face_at(&t, "h", 0.1);
    let g = t.state(f).grp.expect("control: in a group");
    t.with(|ix| faces::remove(ix, Who::Group(g), f));
    let out = |key: &str| {
        t.regroup();
        assert!(t.state(face_at(&t, "other", 0.1)).grp.is_some(), "control: {key}: the others are a group");
        let hidden: i64 = t.with(|ix| ix.conn().query_row("SELECT hidden FROM faces WHERE thumb = ?1", [key], |r| r.get(0)));
        assert_eq!((t.state(face_at(&t, key, 0.1)).grp, hidden), (None, 2), "{key}: still out of the group");
    };
    out("h");
    for key in ["k2", "h"] {
        photo(&t, "h", key);
        assert_eq!(scan(&t, &see), [key]);
        out(key);
    }
}

/// Made-up photos of two to four people who look alike (0.6 to the first), turned and cropped at
/// random, their faces found in any order and named at any moment: a name is only ever on the face
/// that got it, and every named face that can be seen has its name.
#[test]
fn whatever_is_done_to_a_photo_a_name_stays_with_its_face() {
    for seed in 0..300_u64 {
        let mut r = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut dice = |n: usize| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r >> 20) as usize % n
        };
        let t = open();
        let n = 2 + dice(3);
        // Each picture: who is in it, where, and what the face looks like there (a little different).
        let keys = ["h", "k1", "k2", "k3"];
        let pictures: Vec<Vec<(usize, Found)>> = (0..4)
            .map(|k| {
                let turn = dice(4);
                let mut all = Vec::new();
                for who in 0..n {
                    let mut e = [0.0_f32; 4];
                    if who == 0 {
                        e[0] = 1.0;
                    } else {
                        (e[0], e[who]) = (0.6, 0.8);
                    }
                    e.iter_mut().for_each(|v| *v += (dice(101) as f32 - 50.0) / 50.0 * 0.07);
                    let len = e.iter().map(|v| v * v).sum::<f32>().sqrt();
                    let cut = k > 0 && dice(3) == 0;
                    if !cut {
                        all.push((who, found(((who + turn) % 4) as f32 * 0.25, e.map(|v| v / len))));
                    }
                }
                all
            })
            .collect();
        let mut names: Vec<Option<i64>> = vec![None; n];
        let mut now = 0;
        let mut story = String::new();
        for step in 0..10 {
            photo(&t, "h", keys[now]);
            let mut order: Vec<Found> = pictures[now].iter().map(|(_, f)| found(f.x, [f.emb[0], f.emb[1], f.emb[2], f.emb[3]])).collect();
            for i in (1..order.len()).rev() {
                order.swap(i, dice(i + 1));
            }
            story += &format!(" {}:{:?}", keys[now], order.iter().map(|f| f.x).collect::<Vec<_>>());
            // The key of an empty picture is not looked at twice.
            if !scan(&t, &|_| order.iter().map(|f| found(f.x, [f.emb[0], f.emb[1], f.emb[2], f.emb[3]])).collect()).is_empty() {
                t.regroup();
            }
            for (who, f) in &pictures[now] {
                let id = face_at(&t, keys[now], f.x);
                assert_eq!(t.state(id).person, names[*who], "seed {seed}, step {step}, face {who} of {names:?}, {story}");
                if names[*who].is_none() && dice(4) == 0 {
                    let p = t.with(|ix| faces::name(ix, Who::Loose(id), "ada", &format!("Name {who}")));
                    names[*who] = Some(p);
                    story += &format!(" name {who}");
                }
            }
            now = (now + 1 + dice(3)) % 4;
        }
    }
}

/// Named only after the turn: turned back, the name is there too.
#[test]
fn a_face_named_after_a_turn_stays_when_turned_back() {
    let t = open();
    let see = |_: &str| vec![found(0.1, SAM)];
    photo(&t, "h", "h");
    scan(&t, &see);
    photo(&t, "h", "k2");
    scan(&t, &see);
    let f = face_at(&t, "k2", 0.1);
    let sam = t.with(|ix| faces::name(ix, Who::Loose(f), "ada", "Sam"));
    photo(&t, "h", "h");
    scan(&t, &see);
    assert_eq!(t.state(face_at(&t, "h", 0.1)).person, Some(sam));
}

/// The first start of this version: nothing is known about earlier answers, so the faces that are
/// there are only offered (a grouping the update cut off, a name that still waits). Only that once.
#[test]
fn the_first_start_of_this_version_only_offers_the_faces_that_are_there() {
    let t = open();
    let (s, x) = (t.face("s", 0.1, SAM), small(&t, "x", 0.1, SAM));
    let sam = t.person("Sam", &[s], &[]);
    t.restart(true);
    only_offered(&t, "first start", x, sam, SAM);
    let new = small(&t, "not grouped yet", 0.1, SAM);
    t.restart(false);
    t.regroup();
    assert_eq!(t.state(new).person, Some(sam), "a later start is no answer");
}

/// The grouping had worked out who joins before the answer, and writes it after.
#[test]
fn a_plan_made_before_the_answer_joins_nobody_after_it() {
    let t = open();
    let (s, b, x) = (t.face("s", 0.1, SAM), t.face("b", 0.1, BO), small(&t, "x", 0.1, SAM));
    let sam = t.person("Sam", &[s], &[]);
    let plan = t.with(|ix| faces::snapshot_in(ix, M, None).map(|s| faces::plan(&s, faces::thresholds(M))));
    assert!(plan.iter().any(|r| (r.0, r.1) == (x, Some(sam))), "control: {plan:?}");
    t.with(|ix| faces::name(ix, Who::Loose(b), "ada", "Bo"));
    t.apply(&plan);
    assert_eq!(t.state(x).person, None);
    only_offered(&t, "plan", x, sam, SAM);
}

/// A guess from before the answer stays a guess; it is not taken away and asked about.
#[test]
fn a_guess_from_before_the_answer_stays() {
    let t = open();
    let (s, b, x) = (t.face("s", 0.1, SAM), t.face("b", 0.1, BO), small(&t, "x", 0.1, SAM));
    let sam = t.person("Sam", &[s], &[]);
    t.regroup();
    t.with(|ix| faces::name(ix, Who::Loose(b), "ada", "Bo"));
    t.regroup();
    assert_eq!((t.state(x).person, t.state(x).auto), (Some(sam), 1));
}

/// The numbers of deleted faces are given out again: a new photo's face with such a number is new.
#[test]
fn a_new_face_with_a_number_used_before_joins() {
    let t = open();
    t.with(|ix| faces::keep(ix, "old", M, &[found(0.1, BO)]));
    let gone: Vec<i64> = (0..5).map(|k| t.face(&format!("t{k}"), 0.1, TOM)).collect();
    t.with(|ix| faces::name(ix, Who::Loose(gone[4]), "ada", "Theo"));
    t.with(|ix| faces::add_new(ix, "old", M, &[found(0.6, TOM)]));
    let late = face_at(&t, "old", 0.6);
    t.with(|ix| ix.conn().execute("DELETE FROM faces", []));
    let s = t.face("s", 0.1, SAM);
    let sam = t.with(|ix| faces::name(ix, Who::Loose(s), "ada", "Sam"));
    let mut last = 0;
    for k in 0..=late {
        let key = format!("n{k}");
        t.with(|ix| faces::keep(ix, &key, M, &[found(0.1, SAM)]));
        last = face_at(&t, &key, 0.1);
        t.regroup();
        assert_eq!(t.state(last).person, Some(sam), "number {last}");
    }
    assert!(last > late, "control: every number was given again");
}

fn lines_of(t: &Ix) -> Vec<Line> {
    t.with(|ix| {
        let mut st = ix.conn().prepare("SELECT line FROM decision_line ORDER BY id")?;
        let v = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v.iter().map(|l| serde_json::from_str(l).unwrap()).collect())
    })
}

/// The lines of an index in which Ada named `s` Sam.
fn named_elsewhere() -> Vec<Line> {
    let t = open();
    t.with(|ix| faces::keep(ix, "s", M, &[found(0.1, SAM)]));
    let s = face_at(&t, "s", 0.1);
    t.with(|ix| faces::name(ix, Who::Loose(s), "ada", "Sam"));
    lines_of(&t)
}

fn sam_of(t: &Ix) -> i64 {
    t.with(|ix| ix.conn().query_row("SELECT person FROM person_names WHERE name = 'Sam'", [], |r| r.get(0)))
}

/// An index put back from an older copy gets a name back from the decisions file: at once for a
/// face that is there, or when its photo is looked at.
fn an_index_put_back_only_offers_the_faces_that_were_there(there: bool) {
    let lines = named_elsewhere();
    let t = open();
    photo(&t, "b", "b");
    scan(&t, &|_| vec![found(0.1, BO)]);
    let b = face_at(&t, "b", 0.1);
    t.with(|ix| faces::name(ix, Who::Loose(b), "ada", "Bo"));
    // The copy was made after its first scan, by a version that kept no notes.
    t.restart(true);
    let look = || t.with(|ix| faces::keep(ix, "s", M, &[found(0.1, SAM)]));
    if there {
        look();
    }
    let x = small(&t, "x", 0.1, SAM);
    nobodys(&t, "put back", x);
    t.with(|ix| decisions_apply::take_in(ix.conn(), &lines));
    t.with(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true));
    if !there {
        look();
    }
    let sam = sam_of(&t);
    assert_eq!(t.state(face_at(&t, "s", 0.1)).person, Some(sam), "control: the name is back");
    only_offered(&t, "put back", x, sam, SAM);
}

#[test]
fn an_index_put_back_only_offers_the_faces_that_were_there_at_once() {
    an_index_put_back_only_offers_the_faces_that_were_there(true);
}

#[test]
fn an_index_put_back_only_offers_the_faces_that_were_there_later() {
    an_index_put_back_only_offers_the_faces_that_were_there(false);
}

/// An index put back from a copy of a version that kept no note of answers at all.
#[test]
fn an_older_versions_index_put_back_only_offers_too() {
    let lines = named_elsewhere();
    let t = open();
    t.with(|ix| faces::keep(ix, "s", M, &[found(0.1, SAM)]));
    let x = small(&t, "x", 0.1, SAM);
    t.restart(true);
    nobodys(&t, "older copy", x);
    t.with(|ix| decisions_apply::take_in(ix.conn(), &lines));
    t.with(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true));
    only_offered(&t, "older copy", x, sam_of(&t), SAM);
}

/// An index made again from nothing: each photo comes with its names as it is looked at, and the
/// clear matches join as they do in a first scan; the whole library doesn't become questions.
#[test]
fn an_index_made_anew_fills_itself_as_a_first_scan_does() {
    let lines = named_elsewhere();
    let t = open();
    t.with(|ix| decisions_apply::take_in(ix.conn(), &lines));
    t.with(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true));
    t.with(|ix| faces::keep(ix, "x", M, &[found(0.1, SAM)]));
    t.with(|ix| faces::keep(ix, "s", M, &[found(0.1, SAM)]));
    t.regroup();
    let x = face_at(&t, "x", 0.1);
    assert_eq!((t.state(x).person, t.state(x).auto), (Some(sam_of(&t)), 1));
    // From the first answer on the rule holds here too.
    let y = small(&t, "y", 0.1, TOM);
    let g = t.face("g", 0.1, TOM);
    let tom = t.with(|ix| faces::name(ix, Who::Loose(g), "ada", "Tom"));
    only_offered(&t, "after", y, tom, TOM);
}

/// An Undo that comes before its action, in an index without a face: nothing is put down, and that
/// is no error.
#[test]
fn without_faces_there_is_no_answer() {
    let t = open();
    assert_eq!(t.undo("ada", "x"), (0, 0, 1));
    assert!(!t.with(|ix| crate::photos::same_faces::any_answer(ix.conn())));
}

/// The decisions file is read only after somebody answered in an index that isn't filled yet: a name
/// for a face that is there already pulls in no other that is there.
#[test]
fn a_name_from_the_file_after_an_answer_only_offers() {
    let lines = named_elsewhere();
    let t = open();
    ["s", "g", "x", "waits"].iter().for_each(|k| photo(&t, k, k));
    let look = |key: &str, e: [f32; 4]| {
        t.with(|ix| faces::keep(ix, key, M, &[found(0.1, e)]));
        face_at(&t, key, 0.1)
    };
    look("s", SAM);
    let g = look("g", BO);
    t.with(|ix| faces::name(ix, Who::Loose(g), "ada", "Bo"));
    let x = look("x", SAM);
    t.with(|ix| decisions_apply::take_in(ix.conn(), &lines));
    t.with(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true));
    only_offered(&t, "file after an answer", x, sam_of(&t), SAM);
}

/// The face worker says when the first scan is over: not before all folders were gone through, not
/// while a photo waits. "Delete all face data" starts anew.
#[tokio::test]
async fn the_first_scan_is_over_when_every_photo_was_looked_at() {
    let (app, _root, model) = one_picture("first-scan", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let ph = service(&app.store).unwrap();
    let done = || ph.with_db(|ix| same_faces::first_scan_done(ix.conn())).unwrap();
    ph.full_scan();
    ph.with_db(|ix| ix.conn().execute("UPDATE face_first SET scanned = 0", [])).unwrap();
    ph.note_first_scan(false);
    assert!(!done(), "a photo waits");
    ph.note_first_scan(true);
    assert!(done());
    ph.with_db(|ix| crate::photos::forget::delete_faces(ix, &crate::photos::forget::Scope::Everyone, "ada", &model)).unwrap();
    assert!(!done(), "all face data deleted");
    let left = "SELECT (SELECT COUNT(*) FROM face_seen) + (SELECT COUNT(*) FROM face_late) + (SELECT COUNT(*) FROM face_answered)";
    assert_eq!(ph.with_db(|ix| ix.conn().query_row(left, [], |r| r.get::<_, i64>(0))).unwrap(), 0, "nothing about them stays");
    ph.note_first_scan(true);
    assert!(!done(), "nothing was looked at yet");
}

/// Somebody answers while an index made again from nothing is still being filled. Whom that answer
/// could have pulled in stays a question, also when photos bring more names after it; and it
/// doesn't turn the photos looked at later into questions, neither do the lines a "Delete all face
/// data" has cleared, which are gone through again and again.
#[test]
fn an_answer_during_the_filling_guards_what_was_there_and_no_more() {
    let lines = {
        let t = open();
        for (key, e) in [("s", SAM), ("s2", BOTH), ("gone", TOM)] {
            t.with(|ix| faces::keep(ix, key, M, &[found(0.1, e)]));
        }
        let of = |key: &str| Who::Loose(face_at(&t, key, 0.1));
        let (s, s2, gone) = (of("s"), of("s2"), of("gone"));
        t.with(|ix| faces::name(ix, s, "ada", "Old"));
        t.with(|ix| faces::name(ix, gone, "ada", "Theo"));
        t.with(|ix| decisions_ix::note_reset(ix.conn(), "ada"));
        let sam = t.with(|ix| faces::name(ix, s, "ada", "Sam"));
        t.with(|ix| faces::merge_many(ix, "ada", &[s2], Who::Person(sam)));
        lines_of(&t)
    };
    let t = open();
    let apply = || t.with(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true));
    t.with(|ix| decisions_apply::take_in(ix.conn(), &lines));
    apply();
    for key in ["x", "s", "g", "x2", "s2", "y", "waits"] {
        photo(&t, key, key);
    }
    let look = |key: &str, e: [f32; 4]| {
        t.with(|ix| faces::keep(ix, key, M, &[found(0.1, e)]));
        face_at(&t, key, 0.1)
    };
    let (x, g) = (look("x", SAM), look("g", BO));
    // Ada names Bo; then the photo comes that brings Sam's name back.
    t.with(|ix| faces::name(ix, Who::Loose(g), "ada", "Bo"));
    let x2 = look("x2", SAM);
    look("s", SAM);
    look("s2", BOTH);
    apply();
    t.regroup();
    let sam = sam_of(&t);
    assert_eq!((t.state(x).person, t.state(x).suggest), (None, Some(sam)), "there at the answer: a question");
    assert_eq!(t.state(x2).person, Some(sam), "looked at after it: joins as in a first scan");
    let y = look("y", SAM);
    apply();
    t.regroup();
    assert_eq!((t.state(y).person, t.state(x).person), (Some(sam), None), "and so does the next");
}

/// Going back one version and forth: no schema step, and what card 650 reads and writes still works.
#[test]
fn the_version_before_opens_this_index() {
    let t = open();
    t.with(|ix| faces::keep(ix, "old", M, &[found(0.1, BO)]));
    let (s, x) = (t.face("s", 0.1, SAM), small(&t, "x", 0.1, SAM));
    let sam = t.with(|ix| faces::name(ix, Who::Loose(s), "ada", "Sam"));
    t.with(|ix| faces::add_new(ix, "old", M, &[found(0.6, SAM)]));
    let v: i32 = t.with(|ix| ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)));
    assert_eq!(v, 18, "no schema step: a higher number is refused by the version before");
    // Its own statements (same_faces.rs at 3776130b).
    let there: Vec<i64> = t.with(|ix| {
        let mut st = ix
            .conn()
            .prepare("SELECT id, person FROM faces WHERE model = ?1 AND id <= (SELECT upto FROM face_answered) AND (person IS NULL OR auto = 1)")?;
        st.query_map([M], |r| r.get(0))?.collect()
    });
    assert!(there.contains(&x));
    t.with(|ix| {
        ix.conn().execute_batch("CREATE TABLE IF NOT EXISTS face_answered(one INTEGER PRIMARY KEY CHECK (one = 1), upto INTEGER NOT NULL)")?;
        ix.conn().execute(
            "INSERT INTO face_answered(one, upto) SELECT 1, MAX(id) FROM faces WHERE true ON CONFLICT(one) DO UPDATE SET upto = MAX(upto, excluded.upto)",
            [],
        )
    });
    only_offered(&t, "back again", x, sam, SAM);
}

/// Through the page's own routes: a name for one face, then a merge, then Undo. The other faces of
/// the library stay with nobody until somebody says so.
#[tokio::test]
async fn the_routes_only_offer() {
    let embs = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]];
    let (app, _root, model) = one_picture("offered", &embs, false).await;
    let ph = service(&app.store).unwrap();
    let mut ids: Vec<i64> = ph.with_db(|ix| faces::faces(ix, &model)).unwrap().iter().map(|f| f.id).collect();
    ids.sort_unstable();
    let old = |thumb: &str, e: [f32; 4]| {
        ph.with_db(|ix| {
            faces::keep(ix, thumb, &model, &[found(0.1, e)])?;
            ix.conn().query_row("SELECT id FROM faces WHERE thumb = ?1", [thumb], |r| r.get::<_, i64>(0))
        })
        .unwrap()
    };
    let person = |id: i64| {
        faces::regroup(ph.db_lock(), &model).unwrap();
        ph.with_db(|ix| faces::face(ix, id)).unwrap().unwrap().person
    };
    let post = async |uri: String, b: serde_json::Value| {
        let g = send(&app, "POST", &uri, Some("ada"), &[], &b.to_string()).await;
        assert_eq!(g.status, 200, "{uri}: {}", g.json);
        g.json
    };
    let x = old("x", SAM);
    let sam = post(format!("/api/photos/people/f{}/name", ids[0]), json!({"name": "Sam"})).await["id"].as_str().unwrap().to_string();
    assert_eq!(person(x), None, "name");
    let y = old("y", BO);
    assert_eq!(person(y), None, "control");
    let m = post(format!("/api/photos/people/f{}/merge", ids[1]), json!({"into": sam})).await["merge"].as_i64().unwrap();
    assert_eq!(person(y), None, "merge");
    post(format!("/api/photos/people/merges/{m}/undo"), json!({})).await;
    assert_eq!((person(x), person(y)), (None, None), "undo");
    let n = old("n", SAM);
    assert_eq!(person(n), sam[1..].parse().ok(), "a new photo joins");
}

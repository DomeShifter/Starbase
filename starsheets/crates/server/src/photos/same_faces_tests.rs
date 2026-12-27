//! Card 650: a face joins a person only after somebody was shown it (same_faces.rs). First on the
//! index alone (what a regroup does to a half-answered question), then through the router.

use std::collections::HashSet;
use std::sync::Mutex;

use serde_json::{Value, json};

use super::http::{Got, get, send};
use super::people_tests::one_picture;
use crate::Shared;
use crate::photos::faces::{self, Face, Found, Undo, Who};
use crate::photos::index::Index;
use crate::photos::same_faces::{Batch, answer_shown, hold};
use crate::photos::service;

const M: &str = "auraface";

/// A unit vector: `a` along Sam, `b` along the asked-about group, `c` in a direction of its own.
fn emb(a: f32, b: f32, k: usize, c: f32) -> Vec<f32> {
    let mut v = [0f32; 24];
    (v[0], v[1], v[2 + k]) = (a, b, c);
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / n).collect()
}

fn keep(ix: &Index, thumb: &str, e: Vec<f32>) {
    faces::keep(ix, thumb, M, &[Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e }]).unwrap();
}

fn all(lock: &Mutex<Index>) -> Vec<Face> {
    let mut v = faces::faces(&lock.lock().unwrap(), M).unwrap();
    v.sort_by_key(|f| f.id);
    v
}

/// Sam (two faces, named) and a group of `n` faces, each in its own picture, that look somewhat
/// like Sam: People asks about them.
fn asked(n: usize) -> (Mutex<Index>, i64, Vec<i64>) {
    let dir = crate::testapp::temp_folder("starbase-same-faces");
    std::fs::create_dir_all(&dir).unwrap();
    let lock = Mutex::new(Index::open(&dir.join("index.sqlite")).unwrap());
    lock.lock().map(|ix| (0..2).for_each(|k| keep(&ix, &format!("sam{k}"), emb(1.0, 0.0, k, 0.1)))).unwrap();
    faces::regroup(&lock, M).unwrap();
    let who = Who::of(&all(&lock)[0]).unwrap();
    let sam = faces::name(&lock.lock().unwrap(), who, "ada", "Sam").unwrap();
    lock.lock().map(|ix| (0..n).for_each(|k| keep(&ix, &format!("q{k}"), emb(0.5, 0.866, 2 + k, 0.2)))).unwrap();
    faces::regroup(&lock, M).unwrap();
    let q: Vec<Face> = all(&lock).into_iter().filter(|f| f.thumb.starts_with('q')).collect();
    assert!(q.iter().all(|f| f.person.is_none() && f.suggest == Some(sam) && f.grp == q[0].grp && f.grp.is_some()), "one question: {q:?}");
    let ids = q.iter().map(|f| f.id).collect();
    (lock, sam, ids)
}

fn answer(lock: &Mutex<Index>, sam: i64, shown: &[i64], yes: &[i64]) -> Option<Batch> {
    let yes: HashSet<i64> = yes.iter().copied().collect();
    answer_shown(&lock.lock().unwrap(), M, "ada", sam, shown, &yes, &|_| true).unwrap()
}

/// (person, suggest, group) of each of `ids`.
fn at(lock: &Mutex<Index>, ids: &[i64]) -> Vec<(Option<i64>, Option<i64>, Option<i64>)> {
    all(lock).into_iter().filter(|f| ids.contains(&f.id)).map(|f| (f.person, f.suggest, f.grp)).collect()
}

/// What a question nobody opened does when Sam is given some of its faces: the rest joins on its
/// own. This is why an opened question is held (and shows the next test can see a silent join).
#[test]
fn without_a_hold_the_rest_would_join_by_itself() {
    let (lock, sam, ids) = asked(8);
    {
        let ix = lock.lock().unwrap();
        for id in &ids[..4] {
            ix.conn().execute("UPDATE faces SET person = ?1, auto = 0, grp = NULL, suggest = NULL WHERE id = ?2", [sam, *id]).unwrap();
        }
    }
    faces::regroup(&lock, M).unwrap();
    assert!(at(&lock, &ids[4..]).iter().all(|f| f.0 == Some(sam)), "{:?}", at(&lock, &ids));
}

#[test]
fn the_rest_of_a_half_answered_group_stays_one_question() {
    let (lock, sam, ids) = asked(8);
    assert_eq!(hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap().len(), 8);
    // Four shown, the first (whose id names the group) unticked.
    let b = answer(&lock, sam, &ids[..4], &ids[1..4]).unwrap();
    assert_eq!((b.added, b.not, b.left, b.remaining, b.merge.is_some()), (3, 1, 0, 4, true));
    // A new picture of the same person arrives too: it may join (as today), the rest may not.
    lock.lock().map(|ix| keep(&ix, "new", emb(0.5, 0.866, 15, 0.2))).unwrap();
    for _ in 0..3 {
        faces::regroup(&lock, M).unwrap();
        assert_eq!(at(&lock, &ids[4..]), vec![(None, Some(sam), Some(ids[4])); 4], "still one question, nobody added");
        let no = at(&lock, &ids[..1])[0];
        assert!(no.0.is_none() && no.1.is_none() && no.2 != Some(ids[4]), "the refused face is not asked again: {no:?}");
    }
    let b = answer(&lock, sam, &ids[4..], &ids[4..]).unwrap();
    assert_eq!((b.added, b.not, b.remaining), (4, 0, 0));
    faces::regroup(&lock, M).unwrap();
    assert!(at(&lock, &ids).iter().all(|f| f.1.is_none()), "nothing of the question left to ask");
}

/// One yes makes the added faces examples of Sam. A lone face that was in the index already and is
/// now just above the "sure" line is asked about, not added; a newly scanned one joins as before.
#[test]
fn a_yes_only_suggests_the_faces_that_were_there_already() {
    let (lock, sam, ids) = asked(4);
    hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
    let like = emb(0.1, 0.65, 10, 0.85);
    let sure = faces::thresholds(M).auto;
    let sim = faces::similarity(&like, &emb(0.5, 0.866, 2, 0.2));
    assert!(sim >= sure && sim < sure + 0.03, "just above the line: {sim}");
    lock.lock().map(|ix| keep(&ix, "lone", like.clone())).unwrap();
    faces::regroup(&lock, M).unwrap();
    let lone = all(&lock).iter().find(|f| f.thumb == "lone").unwrap().id;
    assert_eq!(at(&lock, &[lone])[0].1, None, "not like Sam before the answer");
    answer(&lock, sam, &ids, &ids).unwrap();
    for _ in 0..2 {
        faces::regroup(&lock, M).unwrap();
        let f = at(&lock, &[lone])[0];
        assert_eq!((f.0, f.1), (None, Some(sam)), "a question, not an answer");
    }
    lock.lock().map(|ix| keep(&ix, "scanned", emb(0.5, 0.866, 12, 0.2))).unwrap();
    faces::regroup(&lock, M).unwrap();
    let f = all(&lock).into_iter().find(|f| f.thumb == "scanned").unwrap();
    assert_eq!(f.person, Some(sam), "today's rule for new photos");
    assert_eq!(at(&lock, &[lone])[0].0, None);
}

/// The window is open and nothing is answered yet: a scan that worked out its plan before must
/// not move the faces, and neither may a later one.
#[test]
fn an_open_question_is_left_alone_by_a_plan_made_before() {
    let (lock, sam, ids) = asked(5);
    let before = at(&lock, &ids);
    hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
    let plan: faces::Plan = ids.iter().map(|id| (*id, Some(sam), None, None)).collect();
    faces::apply(&lock, &plan).unwrap();
    assert_eq!(at(&lock, &ids), before);
}

/// A scan worked out its plan, then somebody says "not Sam" to a face the plan gives to Sam (or
/// offers to him): the plan, written afterwards, changes nothing about that face and Sam.
#[test]
fn a_plan_made_before_a_no_does_not_undo_the_no() {
    for joins in [true, false] {
        let (lock, sam, ids) = asked(5);
        hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
        let person = joins.then_some(sam);
        let plan: faces::Plan = ids.iter().map(|id| (*id, person, (!joins).then_some(sam), None)).collect();
        assert_eq!(answer(&lock, sam, &ids, &[]).unwrap().not, 5);
        faces::apply(&lock, &plan).unwrap();
        assert!(at(&lock, &ids).iter().all(|f| f.0.is_none()), "nobody is Sam's: {:?}", at(&lock, &ids));
        assert!(at(&lock, &ids).iter().all(|f| f.1.is_none()), "nobody is offered to Sam: {:?}", at(&lock, &ids));
    }
}

/// The same plan still moves new photos' faces, and may give a refused one to another; the faces that
/// were there at the last answer (a name for Tom) stay with nobody (card 653).
#[test]
fn a_plan_made_before_a_no_still_works_for_the_others() {
    let (lock, sam, ids) = asked(5);
    lock.lock().map(|ix| keep(&ix, "tom", emb(-1.0, 0.0, 20, 0.1))).unwrap();
    let tom_face = all(&lock).iter().find(|f| f.thumb == "tom").unwrap().id;
    let tom = faces::name(&lock.lock().unwrap(), Who::Loose(tom_face), "ada", "Tom").unwrap();
    lock.lock().map(|ix| (0..2).for_each(|k| keep(&ix, &format!("new{k}"), emb(0.5, 0.866, 10 + k, 0.2)))).unwrap();
    let new: Vec<i64> = all(&lock).iter().filter(|f| f.thumb.starts_with("new")).map(|f| f.id).collect();
    lock.lock().unwrap().conn().execute("INSERT INTO face_not(face, person) VALUES(?1, ?2)", [new[0], sam]).unwrap();
    let plan: faces::Plan =
        vec![(new[0], Some(tom), None, None), (new[1], Some(sam), None, None), (ids[1], Some(sam), None, None), (ids[2], None, None, None)];
    faces::apply(&lock, &plan).unwrap();
    let (now, new) = (at(&lock, &ids), at(&lock, &new));
    assert_eq!((new[0].0, new[1].0, now[1].0, now[2]), (Some(tom), Some(sam), None, (None, None, None)));
}

#[test]
fn undo_of_a_batch_brings_back_its_yes_and_its_no() {
    let (lock, sam, ids) = asked(8);
    let before = at(&lock, &ids);
    hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
    let one = answer(&lock, sam, &ids[..3], &ids[1..3]).unwrap().merge.unwrap();
    let after_one = at(&lock, &ids);
    let two = answer(&lock, sam, &ids[3..6], &ids[3..5]).unwrap().merge.unwrap();
    let undo = |m| faces::undo(&lock.lock().unwrap(), "ada", m).unwrap();
    assert_eq!(undo(one), Undo::Newer, "only the latest batch");
    assert_eq!(undo(two), Undo::Done(sam));
    assert_eq!(at(&lock, &ids), after_one, "only the second batch");
    assert_eq!(undo(one), Undo::Done(sam));
    assert_eq!(at(&lock, &ids), before);
    faces::regroup(&lock, M).unwrap();
    assert_eq!(at(&lock, &ids), before, "one question again");
}

type Rows = (Vec<faces::FaceWas>, Vec<(i64, i64)>);

/// Every column an answer can change, of every face, and every "not this person".
fn rows(lock: &Mutex<Index>) -> Rows {
    let ix = lock.lock().unwrap();
    let mut st = ix.conn().prepare("SELECT id, person, auto, grp, suggest, hidden FROM faces ORDER BY id").unwrap();
    let f = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).unwrap();
    let f = f.collect::<rusqlite::Result<_>>().unwrap();
    let mut st = ix.conn().prepare("SELECT face, person FROM face_not ORDER BY face, person").unwrap();
    let n = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    (f, n)
}

/// Undo gives each face its own earlier state back, not one state for all: also a face taken out
/// of its group by hand (hidden 2) and one that was marked as matched automatically.
#[test]
fn undo_gives_every_face_the_state_it_had() {
    let (lock, sam, ids) = asked(6);
    hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
    for (sql, id) in [("auto = 1", ids[1]), ("hidden = 2, grp = NULL", ids[2]), ("hidden = 2, grp = NULL", ids[4])] {
        lock.lock().unwrap().conn().execute(&format!("UPDATE faces SET {sql} WHERE id = ?1"), [id]).unwrap();
    }
    let before = rows(&lock);
    let b = answer(&lock, sam, &ids, &ids[..3]).unwrap();
    assert_eq!((b.added, b.not, b.left), (3, 3, 0));
    assert_ne!(rows(&lock), before);
    assert_eq!(faces::undo(&lock.lock().unwrap(), "ada", b.merge.unwrap()).unwrap(), Undo::Done(sam));
    assert_eq!(rows(&lock), before);
}

/// "None of these is Sam": nobody was added, and Undo still gives every face its state back, the
/// latest batch first, each once.
#[test]
fn undo_of_a_batch_without_a_yes_gives_the_faces_back() {
    let (lock, sam, ids) = asked(6);
    hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
    lock.lock().unwrap().conn().execute("UPDATE faces SET hidden = 2, grp = NULL WHERE id = ?1", [ids[2]]).unwrap();
    let before = rows(&lock);
    let one = answer(&lock, sam, &ids[..4], &[]).unwrap();
    assert_eq!((one.added, one.not, one.remaining), (0, 4, 2));
    let after_one = rows(&lock);
    let two = answer(&lock, sam, &ids[4..], &[]).unwrap().merge.expect("a record to undo");
    let undo = |m| faces::undo(&lock.lock().unwrap(), "ada", m).unwrap();
    let one = one.merge.expect("a record to undo");
    assert_eq!(undo(one), Undo::Newer);
    assert_eq!(undo(two), Undo::Done(sam));
    assert_eq!(rows(&lock), after_one, "only the second batch");
    assert_eq!(undo(one), Undo::Done(sam));
    assert_eq!(rows(&lock), before);
    assert_eq!(undo(one), Undo::Undone);
}

/// The refusals were taken back another way meanwhile: Undo says so and changes nothing.
#[test]
fn undo_of_refusals_that_are_gone_changes_nothing() {
    let (lock, sam, ids) = asked(5);
    hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
    let m = answer(&lock, sam, &ids, &[]).unwrap().merge.unwrap();
    lock.lock().unwrap().conn().execute("DELETE FROM face_not", []).unwrap();
    let before = rows(&lock);
    assert_eq!(faces::undo(&lock.lock().unwrap(), "ada", m).unwrap(), Undo::Changed);
    assert_eq!(rows(&lock), before);
}

/// The same photo saved twice: the copy's face is another face. A yes or a no to the one shown
/// changes nothing of the one that was not.
#[test]
fn a_copy_of_a_shown_face_is_not_touched() {
    let (lock, sam, ids) = asked(4);
    lock.lock().map(|ix| (0..2).for_each(|k| keep(&ix, &format!("copy{k}"), emb(0.5, 0.866, 2 + k, 0.2)))).unwrap();
    faces::regroup(&lock, M).unwrap();
    hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
    let copies: Vec<i64> = all(&lock).iter().filter(|f| f.thumb.starts_with("copy")).map(|f| f.id).collect();
    let q = at(&lock, &[&ids[..], &copies[..]].concat());
    assert!(q[0].2.is_some() && q.iter().all(|x| *x == q[0]), "the copies are in the same question: {q:?}");
    // Without the group's number: that is the smallest face still in the question.
    let of = |r: Rows| {
        (
            r.0.into_iter().filter(|f| copies.contains(&f.0)).map(|f| (f.0, f.1, f.2, f.4, f.5)).collect::<Vec<_>>(),
            r.1.into_iter().filter(|n| copies.contains(&n.0)).collect::<Vec<_>>(),
        )
    };
    let before = of(rows(&lock));
    assert_eq!(before.0.len(), 2);
    // Face 0 is added, face 1 is "not Sam"; each has a copy outside the window.
    let b = answer(&lock, sam, &ids, &[ids[0], ids[2], ids[3]]).unwrap();
    assert_eq!((b.added, b.not), (3, 1));
    assert_eq!(of(rows(&lock)), before);
}

/// Sam is merged into another person halfway: the rest is asked about that person, not added.
#[test]
fn a_person_merged_away_halfway_keeps_the_question() {
    let (lock, sam, ids) = asked(6);
    lock.lock().map(|ix| keep(&ix, "tom", emb(-1.0, 0.0, 20, 0.1))).unwrap();
    let tom_face = all(&lock).iter().find(|f| f.thumb == "tom").unwrap().id;
    let tom = faces::name(&lock.lock().unwrap(), Who::Loose(tom_face), "ada", "Tom").unwrap();
    hold(&lock.lock().unwrap(), M, ids[0], sam).unwrap();
    answer(&lock, sam, &ids[..3], &ids[..3]).unwrap();
    let rest = at(&lock, &ids[3..]);
    let (_, m) = faces::merge_many(&lock.lock().unwrap(), "ada", &[Who::Person(sam)], Who::Person(tom)).unwrap();
    faces::regroup(&lock, M).unwrap();
    assert_eq!(at(&lock, &ids[3..]), vec![(None, Some(tom), Some(ids[3])); 3]);
    assert_eq!(faces::undo(&lock.lock().unwrap(), "ada", m).unwrap(), Undo::Done(tom));
    faces::regroup(&lock, M).unwrap();
    assert_eq!(at(&lock, &ids[3..]), rest);
}

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

/// Ada's picture with Sam's face and `n` faces somewhat like him, made one group by hand; plus one
/// face of that group in a picture Ada may not see.
async fn world(name: &str, n: usize) -> (Shared, String, i64, Vec<i64>, i64) {
    let mut embs = vec![[1.0, 0.0, 0.0, 0.0]];
    embs.extend((0..n).map(|i| [0.9 - 0.02 * i as f32, 0.6, 0.0, 0.0]));
    let (app, _root, model) = one_picture(name, &embs, false).await;
    let ph = service(&app.store).unwrap();
    let mut ids: Vec<i64> = ph.with_db(|ix| faces::faces(ix, &model)).unwrap().iter().map(|f| f.id).collect();
    ids.sort_unstable();
    let sam =
        post(&app, &format!("/api/photos/people/f{}/name", ids[0]), "ada", json!({"name": "Sam"})).await.json["id"].as_str().unwrap().to_string();
    let p: i64 = sam[1..].parse().unwrap();
    let ids = ids[1..].to_vec();
    let hidden = ph
        .with_db(|ix| {
            faces::keep(ix, "not-adas", &model, &[Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: vec![0.9, 0.6, 0.0, 0.0] }])?;
            ix.conn().execute("UPDATE faces SET grp = ?1, suggest = ?2 WHERE person IS NULL", [ids[0], p])?;
            ix.conn().query_row("SELECT id FROM faces WHERE thumb = 'not-adas'", [], |r| r.get(0))
        })
        .unwrap();
    (app, sam, p, ids, hidden)
}

fn persons(app: &Shared, ids: &[i64]) -> Vec<Option<i64>> {
    let ph = service(&app.store).unwrap();
    ids.iter().map(|id| ph.with_db(|ix| faces::face(ix, *id)).unwrap().unwrap().person).collect()
}

fn faces_in(v: &Value) -> Vec<i64> {
    v.as_array().unwrap().iter().map(|f| f["face"].as_i64().unwrap()).collect()
}

#[tokio::test]
async fn a_yes_without_the_faces_is_refused_for_a_big_group() {
    let (app, sam, _, ids, _) = world("same-old-yes", 5).await;
    let q = &get(&app, "/api/photos/people", Some("ada"), &[]).await.json["questions"][0];
    assert_eq!((q["faces"].clone(), q["more"].as_array().unwrap().len()), (json!(5), 2), "{q}");
    let r = post(&app, &format!("/api/photos/people/{sam}/same"), "ada", json!({"face": ids[0], "yes": true})).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(r.json["error"].as_str().unwrap().contains("look at all of them"), "{}", r.json);
    assert_eq!(persons(&app, &ids), vec![None; 5]);
    // The new answer without opening the question is no way round it.
    let r = post(&app, &format!("/api/photos/people/{sam}/same"), "ada", json!({"shown": ids, "yes": ids})).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert_eq!(persons(&app, &ids), vec![None; 5]);
    // No to the whole card still works.
    let no = post(&app, &format!("/api/photos/people/{sam}/same"), "ada", json!({"face": ids[0], "yes": false})).await;
    assert_eq!((no.status, &no.json["not"]), (200, &json!(5)), "{}", no.json);
    assert_eq!(get(&app, "/api/photos/people", Some("ada"), &[]).await.json["questions"], json!([]));
    // And it can be undone: the question is back.
    let m = no.json["merge"].as_i64().expect("a record to undo");
    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 200);
    assert_eq!(get(&app, "/api/photos/people", Some("ada"), &[]).await.json["questions"][0]["faces"], 5);
}

/// A page opened before card 650 sends no list: its Yes is only taken for a face alone, also when
/// the group is small. Its card may have shown one face of these three.
#[tokio::test]
async fn a_yes_without_the_faces_is_refused_for_every_group() {
    let (app, sam, p, ids, _) = world("same-old-yes-small", 3).await;
    let same = format!("/api/photos/people/{sam}/same");
    for left in [3, 2] {
        let r = post(&app, &same, "ada", json!({"face": ids[3 - left], "yes": true})).await;
        assert_eq!((r.status, persons(&app, &ids[3 - left..])), (409, vec![None; left]), "{}", r.json);
        // One face less in the group: named by its list, as today's page does.
        let r = post(&app, &same, "ada", json!({"shown": [ids[3 - left]], "yes": [ids[3 - left]]})).await;
        assert_eq!((r.status, r.json["added"].clone()), (200, json!(1)), "{}", r.json);
    }
    let r = post(&app, &same, "ada", json!({"face": ids[2], "yes": true})).await;
    assert_eq!((r.status, persons(&app, &ids)), (200, vec![Some(p); 3]), "a face alone: {}", r.json);
}

/// What the window sends when faces are unticked in the second batch, the first is undone and
/// added again: the unticked ones are "not Sam", through every regroup.
#[tokio::test]
async fn two_batches_with_an_undo_between_add_only_the_ticked() {
    let (app, sam, p, ids, _) = world("same-undo-between", 6).await;
    let same = format!("/api/photos/people/{sam}/same");
    assert_eq!(post(&app, &format!("{same}/open"), "ada", json!({"face": ids[0]})).await.status, 200);
    let first = json!({"shown": ids[..3], "yes": ids[..3]});
    let m = post(&app, &same, "ada", first.clone()).await.json["merge"].as_i64().unwrap();
    let undo = format!("/api/photos/people/merges/{m}/undo");
    assert_eq!(post(&app, &undo, "ada", json!({})).await.status, 200);
    // Sent again because the answer got lost: the window reads these words (people_same.rs).
    let again = post(&app, &undo, "ada", json!({})).await;
    assert_eq!((again.status, &again.json["error"]), (409, &json!("Can't undo: it was undone already.")));
    assert_eq!(persons(&app, &ids), vec![None; 6]);
    assert_eq!(post(&app, &same, "ada", first).await.json["added"], 3);
    let r = post(&app, &same, "ada", json!({"shown": ids[3..], "yes": [ids[4]]})).await;
    assert_eq!((r.json["added"].clone(), r.json["not"].clone()), (json!(1), json!(2)), "{}", r.json);
    let ph = service(&app.store).unwrap();
    let model = ph.with_db(|ix| ix.conn().query_row("SELECT model FROM faces LIMIT 1", [], |r| r.get::<_, String>(0))).unwrap();
    for _ in 0..2 {
        faces::regroup(ph.db_lock(), &model).unwrap();
        assert_eq!(persons(&app, &ids), [Some(p), Some(p), Some(p), None, Some(p), None]);
    }
    let not: Vec<(i64, i64)> = ph
        .with_db(|ix| {
            ix.conn()
                .prepare("SELECT face, person FROM face_not ORDER BY face")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()
        })
        .unwrap();
    assert_eq!(not, [(ids[3], p), (ids[5], p)]);
}

/// Every "not this person", as (face, person).
fn refused(app: &Shared) -> Vec<(i64, i64)> {
    let ph = service(&app.store).unwrap();
    ph.with_db(|ix| {
        ix.conn()
            .prepare("SELECT face, person FROM face_not ORDER BY face")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()
    })
    .unwrap()
}

/// Two tabs: the first adds all five. The second, opened before, has one unticked: the first one's
/// "Added 5" is not the answer to that.
#[tokio::test]
async fn the_same_faces_with_one_tick_fewer_are_not_called_added() {
    let (app, sam, p, ids, _) = world("same-fewer", 5).await;
    let same = format!("/api/photos/people/{sam}/same");
    assert_eq!(post(&app, &format!("{same}/open"), "ada", json!({"face": ids[0]})).await.status, 200);
    assert_eq!(post(&app, &same, "ada", json!({"shown": ids, "yes": ids})).await.json["added"], 5);
    let r = post(&app, &same, "ada", json!({"shown": ids, "yes": [ids[0], ids[2], ids[3], ids[4]]})).await;
    assert_eq!((r.status, &r.json["error"]), (404, &json!("That question was already answered.")), "{}", r.json);
    assert_eq!((persons(&app, &ids), refused(&app)), (vec![Some(p); 5], vec![]), "nothing was changed");
}

/// The other way round: the first tab said "not Sam" to a face that the second one adds.
#[tokio::test]
async fn the_same_faces_with_one_tick_more_are_not_called_added() {
    let (app, sam, p, ids, _) = world("same-more", 5).await;
    let same = format!("/api/photos/people/{sam}/same");
    assert_eq!(post(&app, &format!("{same}/open"), "ada", json!({"face": ids[0]})).await.status, 200);
    let r = post(&app, &same, "ada", json!({"shown": ids, "yes": [ids[0], ids[2], ids[3], ids[4]]})).await;
    assert_eq!((r.json["added"].clone(), r.json["not"].clone()), (json!(4), json!(1)), "{}", r.json);
    let r = post(&app, &same, "ada", json!({"shown": ids, "yes": ids})).await;
    assert_eq!((r.status, &r.json["error"]), (404, &json!("That question was already answered.")), "{}", r.json);
    assert_eq!((persons(&app, &ids), refused(&app)), (vec![Some(p), None, Some(p), Some(p), Some(p)], vec![(ids[1], p)]), "nothing was changed");
}

/// The answer got lost and the very same is sent again: the first answer, with its Undo.
#[tokio::test]
async fn the_very_same_answer_again_gives_the_first_reply() {
    for ticked in [5, 3, 0] {
        let (app, sam, _, ids, _) = world(&format!("same-again-{ticked}"), 5).await;
        let same = format!("/api/photos/people/{sam}/same");
        assert_eq!(post(&app, &format!("{same}/open"), "ada", json!({"face": ids[0]})).await.status, 200);
        let body = json!({"shown": ids, "yes": ids[..ticked]});
        let first = post(&app, &same, "ada", body.clone()).await;
        assert_eq!((first.status, first.json["added"].clone(), first.json["not"].clone()), (200, json!(ticked), json!(5 - ticked)));
        let was = (persons(&app, &ids), refused(&app));
        let again = post(&app, &same, "ada", body).await;
        assert_eq!((again.status, &again.json), (200, &first.json));
        assert_eq!((persons(&app, &ids), refused(&app)), was);
        let m = again.json["merge"].as_i64().unwrap();
        assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 200);
        assert_eq!((persons(&app, &ids), refused(&app)), (vec![None; 5], vec![]));
    }
}

/// A save hangs, is sent again, saved and undone; then the hanging one arrives and adds the batch
/// again. One face is unticked meanwhile: Add must not answer "Added 5".
#[tokio::test]
async fn a_first_save_that_lands_after_the_undo_is_not_the_answer_to_other_ticks() {
    let (app, sam, p, ids, _) = world("same-late", 5).await;
    let same = format!("/api/photos/people/{sam}/same");
    assert_eq!(post(&app, &format!("{same}/open"), "ada", json!({"face": ids[0]})).await.status, 200);
    let hanging = json!({"shown": ids, "yes": ids});
    let resent = post(&app, &same, "ada", hanging.clone()).await;
    let m = resent.json["merge"].as_i64().unwrap();
    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 200);
    assert_eq!(persons(&app, &ids), vec![None; 5]);
    let late = post(&app, &same, "ada", hanging).await;
    assert_eq!((late.status, late.json["added"].clone()), (200, json!(5)), "{}", late.json);
    let r = post(&app, &same, "ada", json!({"shown": ids, "yes": ids[1..]})).await;
    assert_eq!((r.status, &r.json["error"]), (404, &json!("That question was already answered.")), "{}", r.json);
    assert_eq!((persons(&app, &ids), refused(&app)), (vec![Some(p); 5], vec![]), "nothing was changed");
}

/// The card showed three faces and the group has more by now: that is no "already answered".
#[tokio::test]
async fn a_card_whose_group_grew_is_told_to_look_at_all() {
    let (app, sam, _, ids, _) = world("same-grew", 5).await;
    let r = post(&app, &format!("/api/photos/people/{sam}/same"), "ada", json!({"shown": ids[..3], "yes": ids[..3]})).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert_eq!(persons(&app, &ids), vec![None; 5]);
}

#[tokio::test]
async fn a_card_of_three_adds_the_three_and_not_the_one_out_of_sight() {
    let (app, sam, p, ids, hidden) = world("same-card", 3).await;
    let q = &get(&app, "/api/photos/people", Some("ada"), &[]).await.json["questions"][0];
    assert_eq!(q["faces"], 3, "{q}");
    let r = post(&app, &format!("/api/photos/people/{sam}/same"), "ada", json!({"shown": ids, "yes": ids})).await;
    assert_eq!((r.status, r.json["added"].clone(), r.json["left"].clone()), (200, json!(3), json!(0)), "{}", r.json);
    assert_eq!(persons(&app, &ids), vec![Some(p); 3]);
    assert_eq!(persons(&app, &[hidden]), [None], "in a picture Ada may not see");
}

#[tokio::test]
async fn only_the_faces_shown_are_touched_and_the_answer_says_how_many_were_left() {
    let (app, sam, p, ids, hidden) = world("same-batch", 6).await;
    let (open, same) = (format!("/api/photos/people/{sam}/same/open"), format!("/api/photos/people/{sam}/same"));
    // Bob may see neither the person nor the pictures: refused, and nothing is held for him.
    assert_eq!(post(&app, &open, "bob", json!({"face": ids[0]})).await.status, 404);
    let ph = service(&app.store).unwrap();
    let held = || ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM face_open", [], |r| r.get::<_, i64>(0)).unwrap_or(0));
    assert_eq!(held(), 0);
    let o = post(&app, &open, "ada", json!({"face": ids[0]})).await;
    assert_eq!(o.status, 200, "{}", o.json);
    let least_first: Vec<i64> = ids.iter().rev().copied().collect();
    assert_eq!((faces_in(&o.json["faces"]), o.json["name"].clone()), (least_first, json!("Sam")), "all six, the least alike first");
    assert_eq!(faces_in(&o.json["known"]).len(), 1);
    assert_eq!(held(), 7, "the face out of sight is held too");
    // Meanwhile: one is answered elsewhere, and one joins the group.
    let late = ph
        .with_db(|ix| {
            ix.conn().execute("UPDATE faces SET person = 999, grp = NULL WHERE id = ?1", [ids[5]])?;
            ix.conn().execute(
                "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, grp, suggest) SELECT thumb, model, 0.5, y, w, h, score, px, emb, grp, suggest FROM faces WHERE id = ?1",
                [ids[0]],
            )?;
            Ok::<_, rusqlite::Error>(ix.conn().last_insert_rowid())
        })
        .unwrap();
    // Refused whole: a tick that was not shown, too many, no list.
    for bad in
        [json!({"shown": [ids[0]], "yes": [ids[1]]}), json!({"shown": (0..61).collect::<Vec<i64>>(), "yes": []}), json!({"shown": [], "yes": []})]
    {
        assert_eq!(post(&app, &same, "ada", bad).await.status, 400);
    }
    let shown = [ids[0], ids[1], ids[2], ids[5], late, hidden];
    let r = post(&app, &same, "ada", json!({"shown": shown, "yes": [ids[0], ids[1], ids[5], late, hidden]})).await;
    let n = |k: &str| r.json[k].as_i64().unwrap_or(-1);
    assert_eq!((r.status, n("added"), n("not"), n("left"), n("remaining")), (200, 2, 1, 3, 2), "{}", r.json);
    assert_eq!(persons(&app, &ids), [Some(p), Some(p), None, None, None, Some(999)]);
    assert_eq!(persons(&app, &[late, hidden]), [None, None]);
    // Sent again (its reply was lost): nothing changes, and the answer is the same one, for Undo.
    let again = post(&app, &same, "ada", json!({"shown": shown, "yes": [ids[0], ids[1], ids[5], late, hidden]})).await;
    assert_eq!((again.status, &again.json["merge"], &again.json["added"], &again.json["not"]), (200, &r.json["merge"], &json!(2), &json!(1)));
    assert_eq!(persons(&app, &ids), [Some(p), Some(p), None, None, None, Some(999)]);
    // Other faces than that batch's: it isn't the answer to those.
    assert_eq!(post(&app, &same, "ada", json!({"shown": [ids[0], ids[1]], "yes": [ids[0]]})).await.status, 404);
    // Undo: the three are asked about again.
    let m = r.json["merge"].as_i64().unwrap();
    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 200);
    let o = post(&app, &open, "ada", json!({"face": ids[3]})).await;
    assert_eq!(faces_in(&o.json["faces"]).into_iter().filter(|f| *f != late).collect::<Vec<_>>(), [ids[4], ids[3], ids[2], ids[1], ids[0]]);
}

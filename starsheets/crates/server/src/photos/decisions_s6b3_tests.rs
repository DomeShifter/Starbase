//! Card 332 slice S6b-3: a face's choice waiting for its face (`decision_wait`) is applied the
//! moment the face comes back through `faces::add_new` or `faces::keep`, in the same savepoint,
//! not a round later; the leftover settle writes nothing for a face still waiting. A new face
//! line is newer than every line of every `fk` that means the face (a line from a clock ahead
//! under another `fk` never beats it). A failed leftover settle keeps none of its lines and the
//! next round reads the whole file again. An index put back from a copy older than a "Delete all
//! face data" (a `reset:faces` line only the file has) takes the reset in; nothing is settled
//! over it.
use super::decisions_move_tests::Lib;
use super::decisions_s6b1_tests::{
    ada_name, append_to_file, file_head, file_lines, hidden, index_lines, moved, now_s, put_back, round_of, sid_of, snapshot, sql, start,
};
use super::*;
use crate::photos::decisions::{Line, new_id};
use crate::photos::decisions_ix;
use crate::photos::decisions_move::FILE;
use crate::photos::decisions_sync::{CRASH, Step, SyncState, Synced};
use crate::photos::faces::Found;

type Ph = std::sync::Arc<super::Photos>;

pub(super) fn line(k: &str, at: u64, v: Value) -> Line {
    Line { id: new_id(), k: k.into(), prev: Vec::new(), at, by: String::new(), v }
}

pub(super) fn waiting(ph: &Ph) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE applied = 0", [], |r| r.get(0))).unwrap()
}

pub(super) fn parked(ph: &Ph, k: &str) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_wait WHERE k = ?1", [k], |r| r.get(0))).unwrap()
}

/// Face `f` taken out of the index (its picture away for now): (thumb, model, what the finder
/// gives back when it finds it again, its `face:` key).
fn take_away(ph: &Ph, f: i64) -> (String, String, Found, String) {
    let fk = ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), f)).unwrap();
    let (thumb, model, found) = ph
        .with_db(|ix| {
            ix.conn().query_row("SELECT thumb, model, x, y, w, h, score, px, emb FROM faces WHERE id = ?1", [f], |r| {
                let emb = faces::blob_to_emb(&r.get::<_, Vec<u8>>(8)?);
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    Found { x: r.get(2)?, y: r.get(3)?, w: r.get(4)?, h: r.get(5)?, score: r.get(6)?, px: r.get(7)?, emb },
                ))
            })
        })
        .unwrap();
    sql(ph, &format!("DELETE FROM face_not WHERE face = {f}; DELETE FROM faces WHERE id = {f};"));
    (thumb, model, found, format!("face:{fk}"))
}

/// The face of `thumb` at the box of `found`.
fn face_at(ph: &Ph, thumb: &str, found: &Found) -> i64 {
    ph.with_db(|ix| {
        ix.conn().query_row(
            "SELECT id FROM faces WHERE thumb = ?1 AND abs(x - ?2) < 1e-4 AND abs(y - ?3) < 1e-4 ORDER BY id DESC LIMIT 1",
            rusqlite::params![thumb, found.x, found.y],
            |r| r.get(0),
        )
    })
    .unwrap()
}

/// The face is away; the file brings a newer choice for it ("not a face"). The round takes it in,
/// it waits under the face's thumbnail, and the leftover settle writes nothing for it. (thumb,
/// model, found, key, the file's line.)
pub(super) fn waits_for_its_face(l: &Lib, f: i64) -> (String, String, Found, String, Line) {
    let ph = &l.ph;
    let xan = sid_of(ph, l.xan);
    let (thumb, model, found, k) = take_away(ph, f);
    // Made after the face's lines the index has (it replaces them).
    let mut theirs = line(&k, now_s(), json!({"sid": xan, "not": [], "mark": 3, "ok": false}));
    theirs.prev = ph.with_db(|ix| decisions_ix::lines(ix.conn(), &k)).unwrap().into_iter().map(|l| l.id).collect();
    append_to_file(ph, &theirs);
    let before = index_lines(ph);
    let (sent, taken, settled) = start(ph);
    assert_eq!((sent, taken, settled), (0, 1, 0), "taken in; the settle writes nothing for the face that is away");
    assert_eq!(index_lines(ph), before + 1, "no line but the file's");
    assert_eq!((waiting(ph), parked(ph, &k)), (1, 1), "control: it waits under the face's thumbnail");
    (thumb, model, found, k, theirs)
}

/// The face comes back through `add_new` (the finder's re-check): its waiting choice is in the
/// tables at once, before any round; the next start finds nothing to do and the file's choice
/// stays the face's newest line.
#[tokio::test]
async fn decisions_s6b3_face_back_through_add_new_gets_its_waiting_choice() {
    let l = moved("s6b3-add").await;
    let ph = l.ph.clone();
    let (thumb, model, found, k, theirs) = waits_for_its_face(&l, l.face);
    let n = ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap();
    assert_eq!(n, 1, "control: the face is back");
    let f = face_at(&ph, &thumb, &found);
    assert_eq!(hidden(&ph, f), 3, "its choice is applied as it comes back");
    assert_eq!((waiting(&ph), parked(&ph, &k)), (0, 0), "nothing waits any more");
    assert_eq!(start(&ph), (0, 0, 0), "the next start: nothing to take in or settle");
    assert_eq!(file_head(&ph, &k).unwrap().id, theirs.id, "the file's choice is still the newest");
    assert_eq!(hidden(&ph, f), 3);
}

/// The same through `keep` (a picture's faces found the first time), on a picture with one face.
#[tokio::test]
async fn decisions_s6b3_face_back_through_keep_gets_its_waiting_choice() {
    let l = moved("s6b3-keep").await;
    let ph = l.ph.clone();
    let alone: i64 = ph
        .with_db(|ix| {
            ix.conn()
                .query_row("SELECT MIN(id) FROM faces WHERE thumb IN (SELECT thumb FROM faces GROUP BY thumb HAVING COUNT(*) = 1)", [], |r| r.get(0))
        })
        .unwrap();
    let (thumb, model, found, k, theirs) = waits_for_its_face(&l, alone);
    ph.with_db(|ix| faces::keep(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap();
    let f = face_at(&ph, &thumb, &found);
    assert_eq!(hidden(&ph, f), 3, "its choice is applied as it comes back");
    assert_eq!((waiting(&ph), parked(&ph, &k)), (0, 0), "nothing waits any more");
    assert_eq!(start(&ph), (0, 0, 0));
    assert_eq!(file_head(&ph, &k).unwrap().id, theirs.id);
}

/// A face whose picture comes back without its waiting choice's box (another face of the same
/// picture): the choice keeps waiting; nothing is guessed onto the other face.
#[tokio::test]
async fn decisions_s6b3_another_face_of_the_picture_never_takes_the_choice() {
    let l = moved("s6b3-other").await;
    let ph = l.ph.clone();
    let (thumb, model, found, k, _) = waits_for_its_face(&l, l.face);
    let far = Found { x: (found.x + 0.5) % 1.0, y: (found.y + 0.5) % 1.0, ..found.clone() };
    ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&far))).unwrap();
    assert_eq!(hidden(&ph, face_at(&ph, &thumb, &far)), 0, "the other face is left alone");
    assert_eq!((waiting(&ph), parked(&ph, &k)), (1, 1), "the choice still waits for its face");
}

/// A key left under the picture's thumbnail with nothing waiting to be applied (every line of it
/// applied) is not applied again when a face of that picture comes: an older build's mark on its
/// face (no line yet) stays, and the next start gives it its line.
#[tokio::test]
async fn decisions_s6b3_nothing_waiting_is_not_applied_again() {
    let l = moved("s6b3-stale").await;
    let (ph, f) = (l.ph.clone(), l.face);
    let fk = ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), f)).unwrap();
    let k = format!("face:{fk}");
    let (_, thumb, b) = decisions_ix::parse_fk(&fk).unwrap();
    let (model, thumb) = (ph.face_model().to_string(), thumb.to_string());
    assert_eq!(waiting(&ph), 0, "control: every line of the face applied");
    sql(&ph, &format!("INSERT INTO decision_wait(thumb, k) VALUES('{thumb}', '{k}'); UPDATE faces SET hidden = 4 WHERE id = {f};"));
    let far = Found { x: (b[0] + 0.5) % 1.0, y: (b[1] + 0.5) % 1.0, w: b[2], h: b[3], score: 0.9, px: 80.0, emb: vec![0.0, 0.0, 1.0, 0.0] };
    assert_eq!(ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&far))).unwrap(), 1, "control: a face came");
    assert_eq!(hidden(&ph, f), 4, "the older build's mark stays");
    assert_eq!(start(&ph).2, 1, "the next start gives it its line");
    assert_eq!(file_head(&ph, &k).unwrap().v["mark"], json!(4));
}

/// A line under another `fk` of the face from a clock far ahead holds the face now ("not a
/// face"); James marks it "ignored": his line is newer than every line of every `fk` of the face,
/// so the face reads as his choice.
#[tokio::test]
async fn decisions_s6b3_stamp_after_the_newest_line_of_every_fk() {
    let l = moved("s6b3-stamp").await;
    let (ph, f) = (l.ph.clone(), l.face);
    let (mine, ahead) = ahead_under_another_fk(&l);
    sql(&ph, &format!("UPDATE faces SET hidden = 4 WHERE id = {f};"));
    ph.with_db(|ix| decisions_ix::note_faces(ix.conn(), &[f], "ada")).unwrap();
    let held = ph.with_db(|ix| decisions_ix::face_value(ix.conn(), f)).unwrap().unwrap();
    assert_eq!(held.v["mark"], json!(4), "James's choice holds the face");
    assert_eq!(held.k, format!("face:{mine}"));
    assert!(held.at > ahead.at, "his line ({}) is after the line ahead ({})", held.at, ahead.at);
}

/// The same line ahead; James takes the mark off again, back to what the face's own `fk` says:
/// a line is still written (the face reads as the line ahead until then).
#[tokio::test]
async fn decisions_s6b3_back_to_the_own_fk_value_is_still_noted() {
    let l = moved("s6b3-back").await;
    let (ph, f) = (l.ph.clone(), l.face);
    ahead_under_another_fk(&l);
    sql(&ph, &format!("UPDATE faces SET hidden = 0 WHERE id = {f};"));
    ph.with_db(|ix| decisions_ix::note_faces(ix.conn(), &[f], "ada")).unwrap();
    let held = ph.with_db(|ix| decisions_ix::face_value(ix.conn(), f)).unwrap().unwrap();
    assert_eq!(held.v["mark"], json!(0), "James's choice holds the face");
    sent_and_held(&ph, f, 0);
}

/// Face `l.face` with a line (applied) under another `fk` of it from a clock 1,000 s ahead, marking
/// it "not a face"; the tables hold that. (the face's own `fk`, the line ahead.)
fn ahead_under_another_fk(l: &Lib) -> (String, Line) {
    let (ph, f) = (&l.ph, l.face);
    let mine = ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), f)).unwrap();
    let own = ph.with_db(|ix| decisions_ix::lines(ix.conn(), &format!("face:{mine}"))).unwrap();
    assert!(!own.is_empty(), "control: the face has a line under its own fk");
    let (model, thumb, b) = decisions_ix::parse_fk(&mine).map(|(m, t, b)| (m.to_string(), t.to_string(), b)).unwrap();
    let other = format!("face:{}", decisions_ix::fk(&model, &thumb, [b[0] + 0.0005, b[1], b[2], b[3]]));
    let ahead = line(&other, now_s() + 1_000, json!({"sid": sid_of(ph, l.xan), "not": [], "mark": 3, "ok": false}));
    ph.with_db(|ix| assert!(decisions_ix::insert(ix.conn(), &ahead, false).unwrap()));
    sql(ph, &format!("UPDATE faces SET hidden = 3 WHERE id = {f};"));
    let held = ph.with_db(|ix| decisions_ix::face_value(ix.conn(), f)).unwrap().unwrap();
    assert_eq!(held.id, ahead.id, "control: the line ahead holds the face");
    (mine, ahead)
}

/// After a start, the face's mark in the tables is `mark` (a round applies nothing over it).
fn sent_and_held(ph: &Ph, f: i64, mark: i64) {
    start(ph);
    assert_eq!(hidden(ph, f), mark, "the face keeps James's choice after a round");
}

/// A leftover settle that fails part-way (an older build un-named Xan and marked a face) keeps
/// none of its lines and leaves the file as it was; the next round of the same run reads the
/// whole file again and settles both.
#[tokio::test]
async fn decisions_s6b3_a_failed_settle_keeps_nothing_and_reads_the_file_again() {
    let l = moved("s6b3-settle-fail").await;
    let ph = l.ph.clone();
    sql(&ph, &format!("DELETE FROM person_names WHERE person = {} AND user = 'ada'; UPDATE faces SET hidden = 3 WHERE id = {};", l.xan, l.face));
    let (lines, bytes) = (index_lines(&ph), std::fs::read(ph.meta.join(FILE)).unwrap());
    let mut st = SyncState::default();
    CRASH.with(|c| c.set(Some(Step::Settled)));
    let r = ph.decisions_sync(&mut st);
    CRASH.with(|c| c.set(None));
    assert!(matches!(r, Synced::Outage(_)), "{r:?}");
    assert_eq!(index_lines(&ph), lines, "no half lines");
    assert_eq!(std::fs::read(ph.meta.join(FILE)).unwrap(), bytes, "the file untouched");
    let (sent, taken, settled) = round_of(&ph, &mut st);
    assert_eq!((sent, taken, settled), (2, 0, 2), "the next round reads the whole file and settles both");
    assert_eq!(ada_name(&ph, l.xan), None);
    assert_eq!(hidden(&ph, l.face), 3);
}

/// "Delete all face data… Everyone" after the index copy was made: the file has the
/// `reset:faces` line, the index is put back from the older copy (Xan named, faces chosen). The
/// next start takes the reset in and applies it; the settle writes nothing over it, and a later
/// start keeps it.
#[tokio::test]
async fn decisions_s6b3_rollback_and_a_newer_reset() {
    let l = moved("s6b3-reset").await;
    let ph = l.ph.clone();
    snapshot(&ph);
    assert!(ph.with_db(|ix| decisions_ix::note_reset(ix.conn(), "ada")).unwrap() > 0);
    sql(
        &ph,
        "UPDATE faces SET person = NULL WHERE auto = 0; UPDATE faces SET hidden = 0; DELETE FROM person_names; DELETE FROM face_not;
         DELETE FROM settings WHERE k LIKE 'cover:%';",
    );
    assert_eq!(start(&ph), (1, 0, 0), "control: the reset reached the file, nothing else");
    assert!(file_lines(&ph).iter().any(|l| l.k == "reset:faces"));
    put_back(&ph);
    assert_eq!(ada_name(&ph, l.xan).as_deref(), Some("Xan"), "control: the older index names Xan");
    assert_eq!(start(&ph), (0, 1, 0), "the reset taken in; nothing settled over it");
    assert_eq!(ada_name(&ph, l.xan), None, "the reset holds");
    let person: Option<i64> = ph.with_db(|ix| ix.conn().query_row("SELECT person FROM faces WHERE id = ?1", [l.face], |r| r.get(0))).unwrap();
    assert_eq!(person, None, "the face's person put there by hand is cleared");
    assert_eq!(start(&ph), (0, 0, 0), "a later start: nothing");
    assert_eq!(ada_name(&ph, l.xan), None);
}

/// The face of `f`'s person on `thumb` now (None = unnamed, or no face there).
fn person_at(ph: &Ph, thumb: &str, found: &Found) -> Option<i64> {
    let id = face_at(ph, thumb, found);
    ph.with_db(|ix| ix.conn().query_row("SELECT person FROM faces WHERE id = ?1", [id], |r| r.get(0))).unwrap()
}

/// "Delete my face data" (Mine) while a choice from the file waits for a face of Ada's picture:
/// the waiting choice is cancelled (a removal line, nothing left waiting), so when the finder
/// adds the face again it stays unnamed and unmarked (data review #1151).
#[tokio::test]
async fn decisions_s6b3_forget_mine_cancels_a_waiting_choice() {
    let l = moved("s6b3-forget").await;
    let ph = l.ph.clone();
    // A face with no line in the index (nothing applied under its key): only the file's choice.
    let alone: i64 = ph
        .with_db(|ix| {
            ix.conn()
                .query_row("SELECT MIN(id) FROM faces WHERE thumb IN (SELECT thumb FROM faces GROUP BY thumb HAVING COUNT(*) = 1)", [], |r| r.get(0))
        })
        .unwrap();
    let (thumb, model, found, k, _) = waits_for_its_face(&l, alone);
    assert!(ph.with_db(|ix| decisions_ix::lines(ix.conn(), &k)).unwrap().len() == 1, "control: the file's line is the key's only one");
    // The pictures are Ada's alone (Bob's copies out of the index), so "mine" covers them.
    super::hold_index_lag(&l.app.store.root);
    sql(&ph, "DELETE FROM photos WHERE path LIKE 'bob/%';");
    let r = super::people_merge_tests::post(&l.app, "/api/photos/faces/delete", "ada", json!({})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["deleted"].as_u64().unwrap() > 0, "control: Ada's face data went: {}", r.json);
    assert_eq!(waiting(&ph), 0, "nothing waits any more");
    assert_eq!(ph.with_db(|ix| decisions_ix::value(ix.conn(), &k)).unwrap(), Value::Null, "the removal is the face's newest line");
    assert_eq!(ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap(), 1, "control: the face is back");
    assert_eq!(hidden(&ph, face_at(&ph, &thumb, &found)), 0, "unmarked");
    assert_eq!(person_at(&ph, &thumb, &found), None, "unnamed");
}

/// "Delete all face data… Everyone" while a choice from the file waits: nothing is left waiting
/// and a face that comes back stays undecided.
#[tokio::test]
async fn decisions_s6b3_reset_everyone_cancels_a_waiting_choice() {
    let l = moved("s6b3-reset-wait").await;
    let ph = l.ph.clone();
    let (thumb, model, found, _, _) = waits_for_its_face(&l, l.face);
    assert!(ph.with_db(|ix| decisions_ix::note_reset(ix.conn(), "boss")).unwrap() > 0);
    assert_eq!(waiting(&ph), 0, "nothing waits any more");
    ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap();
    assert_eq!(hidden(&ph, face_at(&ph, &thumb, &found)), 0);
    assert_eq!(person_at(&ph, &thumb, &found), None);
}

/// A face whose stored `fk` now leads to another face (an `alias`): noting it writes no line
/// under that key (it would be the other face's choice), however many times it runs.
#[tokio::test]
async fn decisions_s6b3_an_aliased_fk_is_not_noted_for_the_other_face() {
    let l = moved("s6b3-alias").await;
    let (ph, f) = (l.ph.clone(), l.face);
    let g: i64 =
        ph.with_db(|ix| ix.conn().query_row("SELECT id FROM faces WHERE person = ?1 AND id != ?2 LIMIT 1", [l.xan, f], |r| r.get(0))).unwrap();
    let (a, b) = ph.with_db(|ix| (decisions_ix::face_fk(ix.conn(), f).unwrap(), decisions_ix::face_fk(ix.conn(), g).unwrap()));
    ph.with_db(|ix| decisions_ix::note_alias(ix.conn(), &a, &b, "")).unwrap();
    assert_eq!(ph.with_db(|ix| decisions_ix::match_fk(ix.conn(), &a)).unwrap(), Some(g), "control: the fk leads to the other face");
    let n = |ph: &Ph| ph.with_db(|ix| decisions_ix::lines(ix.conn(), &format!("face:{a}"))).unwrap().len();
    let before = n(&ph);
    for _ in 0..2 {
        ph.with_db(|ix| decisions_ix::note_faces(ix.conn(), &[f], "")).unwrap();
    }
    assert_eq!(n(&ph), before, "no line onto the other face's key");
}

/// `add_new` (and `keep`) whose `arrived` fails roll back whole: no face added, the choice still
/// waits under its thumbnail; the next try applies it.
#[tokio::test]
async fn decisions_s6b3_a_failed_arrival_rolls_back() {
    use crate::photos::decisions_apply::ARRIVE_FAILS;
    let l = moved("s6b3-arrive-fail").await;
    let ph = l.ph.clone();
    let (thumb, model, found, k, _) = waits_for_its_face(&l, l.face);
    let count =
        |ph: &Ph| ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM faces WHERE thumb = ?1", [&thumb], |r| r.get::<_, i64>(0))).unwrap();
    let before = count(&ph);
    ARRIVE_FAILS.with(|c| c.set(true));
    let added = ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&found)));
    let kept = ph.with_db(|ix| faces::keep(ix, &thumb, &model, std::slice::from_ref(&found)));
    ARRIVE_FAILS.with(|c| c.set(false));
    assert!(added.is_err() && kept.is_err(), "control: both failed");
    assert_eq!(count(&ph), before, "no face added or replaced");
    assert_eq!((waiting(&ph), parked(&ph, &k)), (1, 1), "the choice still waits");
    ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap();
    assert_eq!(hidden(&ph, face_at(&ph, &thumb, &found)), 3, "the next try applies it");
}

/// A newer line under another `fk` of the same face (a box a little off) wins over the file's
/// waiting choice when the face comes back.
#[tokio::test]
async fn decisions_s6b3_a_newer_line_under_another_fk_wins_on_return() {
    let l = moved("s6b3-newer-fk").await;
    let ph = l.ph.clone();
    let (thumb, model, found, k, _) = waits_for_its_face(&l, l.face);
    let (m, t, b) = decisions_ix::parse_fk(&k["face:".len()..]).map(|(m, t, b)| (m.to_string(), t.to_string(), b)).unwrap();
    let other = format!("face:{}", decisions_ix::fk(&m, &t, [b[0] + 0.0005, b[1], b[2], b[3]]));
    let newer = line(&other, now_s() + 1_000, json!({"sid": sid_of(&ph, l.xan), "not": [], "mark": 4, "ok": false}));
    ph.with_db(|ix| assert!(decisions_ix::insert(ix.conn(), &newer, false).unwrap()));
    ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap();
    assert_eq!(hidden(&ph, face_at(&ph, &thumb, &found)), 4, "the newer line holds the face");
    assert_eq!(waiting(&ph), 0);
}

//! Card 332 slice S7 (scale): the leftover settle at start runs in batches of [`BATCH`] units, the
//! index lock let go between them (a writer gets in; its line is never written over); a choice
//! parked for a face that isn't there is not rescanned every minute (only at a whole-file read,
//! as its face comes, and once every [`PARKED_EVERY`] rounds); a face whose stored `fk` now leads
//! to another face gets a fresh `fk` of its own and its line.
use super::decisions_s6b1_tests::{file_head, hidden, moved, round_of, sql, start};
use super::decisions_s6b3_tests::{parked, waiting, waits_for_its_face};
use super::*;
use crate::photos::decisions_apply::{BATCH, TRIED};
use crate::photos::decisions_ix;
use crate::photos::decisions_sync::{PARKED_EVERY, SETTLE_HOLD, SETTLE_HOLDS, SyncState};

type Ph = std::sync::Arc<super::Photos>;

/// `n` faces an older build marked "ignored" (no lines), each on its own picture. Their ids.
fn older_marks(ph: &Ph, n: usize) -> Vec<i64> {
    let model = ph.face_model().to_string();
    let top: i64 = ph.with_db(|ix| ix.conn().query_row("SELECT COALESCE(MAX(id), 0) FROM faces", [], |r| r.get(0))).unwrap();
    sql(
        ph,
        &format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {n})
             INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, hidden)
             SELECT printf('s7%07d', i), '{model}', 0.1, 0.1, 0.2, 0.2, 0.9, 80.0, zeroblob(16), 3 FROM n;"
        ),
    );
    ph.with_db(|ix| {
        ix.conn().prepare("SELECT id FROM faces WHERE id > ?1 ORDER BY id")?.query_map([top], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()
    })
    .unwrap()
}

fn fk_of(ph: &Ph, f: i64) -> String {
    ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), f)).unwrap()
}

/// 2,500 older marks: the start's settle holds the lock 3 times (no hold over [`BATCH`] units);
/// while the round waits between two batches, James marks the last face "not a face" (his
/// writer gets the lock at once); the settle then writes every other face's line and never
/// writes "ignored" over his choice.
#[tokio::test]
async fn decisions_s7_settle_in_batches_lets_a_writer_in_between() {
    let l = moved("s7-batches").await;
    let ph = l.ph.clone();
    let ids = older_marks(&ph, 2_500);
    let last = *ids.last().unwrap();
    *SETTLE_HOLD.lock().unwrap() = Some((ph.meta.clone(), false));
    let round = {
        let ph = ph.clone();
        std::thread::spawn(move || {
            SETTLE_HOLDS.with(|h| h.borrow_mut().clear());
            let r = start(&ph);
            (r, SETTLE_HOLDS.with(|h| h.borrow().clone()))
        })
    };
    let held = || SETTLE_HOLD.lock().unwrap().as_ref().is_some_and(|h| h.1);
    let t0 = std::time::Instant::now();
    while !held() {
        assert!(t0.elapsed() < std::time::Duration::from_secs(60), "control: the round reached the gap between two batches");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (tx, rx) = std::sync::mpsc::channel();
    {
        let ph = ph.clone();
        std::thread::spawn(move || {
            let n = ph.with_db(|ix| {
                ix.conn().execute("UPDATE faces SET hidden = 4 WHERE id = ?1", [last])?;
                decisions_ix::note_faces(ix.conn(), &[last], "ada")
            });
            let _ = tx.send(n);
        });
    }
    let wrote = rx.recv_timeout(std::time::Duration::from_secs(10));
    let still_held = !round.is_finished();
    *SETTLE_HOLD.lock().unwrap() = None;
    assert_eq!(wrote.expect("the writer got the index lock between two batches").unwrap(), 1, "James's line");
    assert!(still_held, "control: the round was still waiting between its batches");
    let ((_, _, settled), holds) = round.join().unwrap();
    assert_eq!(settled, ids.len() - 1, "every other older mark got its line");
    assert!(holds.len() >= 3, "control: the settle ran in batches: {holds:?}");
    assert!(holds.iter().all(|h| h.0 <= BATCH), "no hold over {BATCH} units: {holds:?}");
    assert_eq!(hidden(&ph, last), 4, "James's choice stays in the table");
    let k = format!("face:{}", fk_of(&ph, last));
    assert_eq!(file_head(&ph, &k).unwrap().v["mark"], json!(4), "and is the face's line in the file");
    assert_eq!(file_head(&ph, &format!("face:{}", fk_of(&ph, ids[0]))).unwrap().v["mark"], json!(3), "control: an older mark got its line");
    assert_eq!(start(&ph), (0, 0, 0), "a later start writes nothing twice");
}

/// Spec T17 size (about 18k photos' faces): no single hold of the index lock by the settle over
/// ~200 ms. A timing check: run by hand on an idle box (`--ignored`).
#[tokio::test]
#[ignore = "timing at 18k faces: run by hand on an idle box"]
async fn decisions_s7_settle_holds_short_at_18k() {
    let l = moved("s7-18k").await;
    let ph = l.ph.clone();
    let ids = older_marks(&ph, 18_000);
    SETTLE_HOLDS.with(|h| h.borrow_mut().clear());
    assert_eq!(start(&ph).2, ids.len());
    let holds = SETTLE_HOLDS.with(|h| h.borrow().clone());
    let worst = holds.iter().map(|h| h.1).max().unwrap();
    eprintln!("settle holds: {} batches, worst {worst:?}", holds.len());
    assert!(holds.len() >= 18, "control: in batches");
    assert!(worst < std::time::Duration::from_millis(200), "worst hold {worst:?}");
}

/// A choice parked for a face that isn't there: the round that reads the whole file tries it
/// (control), the next plain rounds don't, until the [`PARKED_EVERY`]th; it keeps waiting.
#[tokio::test]
async fn decisions_s7_parked_choice_not_rescanned_each_minute() {
    let l = moved("s7-parked").await;
    let ph = l.ph.clone();
    let (_, _, _, k, _) = waits_for_its_face(&l, l.face);
    let tried = |ph: &Ph, st: &mut SyncState| {
        TRIED.with(|t| t.borrow_mut().clear());
        round_of(ph, st);
        TRIED.with(|t| t.borrow().contains(&k))
    };
    let mut st = SyncState::default();
    assert!(tried(&ph, &mut st), "control: a whole-file read tries the parked choice");
    for i in 1..PARKED_EVERY {
        assert!(!tried(&ph, &mut st), "plain round {i} doesn't rescan it");
    }
    assert!(tried(&ph, &mut st), "round {PARKED_EVERY} tries it again");
    assert_eq!((waiting(&ph), parked(&ph, &k)), (1, 1), "it still waits for its face");
}

/// The face's stored `fk` now leads to another face (after a restore with both faces). James
/// marks it "not a face": it gets a fresh `fk` of its own, his line goes there (and to the file),
/// the other face's key and value are untouched; noting it again writes nothing more.
#[tokio::test]
async fn decisions_s7_aliased_face_gets_a_fresh_fk_and_its_line() {
    let l = moved("s7-alias").await;
    let (ph, f) = (l.ph.clone(), l.face);
    let g: i64 =
        ph.with_db(|ix| ix.conn().query_row("SELECT id FROM faces WHERE person = ?1 AND id != ?2 LIMIT 1", [l.xan, f], |r| r.get(0))).unwrap();
    let (a, b) = (fk_of(&ph, f), fk_of(&ph, g));
    ph.with_db(|ix| decisions_ix::note_alias(ix.conn(), &a, &b, "")).unwrap();
    assert_eq!(ph.with_db(|ix| decisions_ix::match_fk(ix.conn(), &a)).unwrap(), Some(g), "control: the fk leads to the other face");
    let lines = |ph: &Ph, k: &str| ph.with_db(|ix| decisions_ix::lines(ix.conn(), k)).unwrap().len();
    let (on_a, g_value) = (lines(&ph, &format!("face:{a}")), ph.with_db(|ix| decisions_ix::face_value(ix.conn(), g)).unwrap().map(|l| l.v));
    let mark = |ph: &Ph| {
        ph.with_db(|ix| {
            ix.conn().execute("UPDATE faces SET hidden = 4 WHERE id = ?1", [f])?;
            decisions_ix::note_faces(ix.conn(), &[f], "ada")
        })
        .unwrap()
    };
    assert_eq!(mark(&ph), 1, "James's change gets a line");
    let mine = fk_of(&ph, f);
    assert_ne!(mine, a, "a fresh fk");
    assert_eq!(ph.with_db(|ix| decisions_ix::match_fk(ix.conn(), &mine)).unwrap(), Some(f), "it means this face");
    assert_eq!(ph.with_db(|ix| decisions_ix::face_value(ix.conn(), f)).unwrap().unwrap().v["mark"], json!(4));
    assert_eq!(lines(&ph, &format!("face:{a}")), on_a, "nothing onto the other face's key");
    assert_eq!(ph.with_db(|ix| decisions_ix::face_value(ix.conn(), g)).unwrap().map(|l| l.v), g_value, "the other face's value is untouched");
    assert_eq!(mark(&ph), 0, "noting again writes nothing more");
    start(&ph);
    assert_eq!(file_head(&ph, &format!("face:{mine}")).unwrap().v["mark"], json!(4), "his line reached the file");
}

/// The settle's plan is made, then (before its batch runs) Ada takes back her "Not duplicates"
/// pair and her Keep-all group, and clears her chosen picture of Xan, each with its writer's
/// line. The batch reads them again: it writes nothing over her choices.
#[tokio::test]
async fn decisions_s7_settle_rereads_what_changed_since_its_plan() {
    use crate::photos::decisions_move::{settle_plan, settle_units};
    let l = moved("s7-reread").await;
    let ph = l.ph.clone();
    let sid = super::decisions_s6b1_tests::sid_of(&ph, l.xan);
    let keys = ["apart:ada:p1:p2".to_string(), "keepall:ada:x:00aa".to_string(), format!("cover:ada:{sid}")];
    let value = |ph: &Ph, k: &str| ph.with_db(|ix| decisions_ix::value(ix.conn(), k)).unwrap();
    for k in &keys {
        assert!(!value(&ph, k).is_null(), "control: {k} has its line");
    }
    let (units, mut skipped) = ph.with_db(|ix| settle_plan(ix.conn())).unwrap();
    ph.with_db(|ix| -> rusqlite::Result<()> {
        let c = ix.conn();
        c.execute_batch(&format!(
            "DELETE FROM lookalike_dismissed WHERE user = 'ada' AND a IN ('p1', 'x:00aa'); DELETE FROM settings WHERE k = 'cover:{}:ada';",
            l.xan
        ))?;
        decisions_ix::note_value(c, &keys[0], Value::Null, "ada")?;
        decisions_ix::note_value(c, &keys[1], Value::Null, "ada")?;
        decisions_ix::note_cover(c, l.xan, "ada", None, "ada")?;
        Ok(())
    })
    .unwrap();
    for k in &keys {
        assert!(value(&ph, k).is_null(), "control: Ada's removal of {k} is its line");
    }
    ph.with_db(|ix| settle_units(ix.conn(), &units, &mut skipped)).unwrap();
    for k in &keys {
        assert!(value(&ph, k).is_null(), "the settle wrote nothing over Ada's removal of {k}");
    }
}

/// A plain round leaves out an `alias:X` whose `face:X` is parked and a `reset:faces` that clears
/// a parked key (it would apply every key it clears again each minute); a round that tries
/// parked keys takes both (control).
#[tokio::test]
async fn decisions_s7_plain_round_skips_alias_and_reset_of_a_parked_face() {
    use crate::photos::decisions::{Line, new_id};
    use crate::photos::decisions_apply::apply_batch;
    let l = moved("s7-alias-reset").await;
    let ph = l.ph.clone();
    let x = "m|s7away|0.1000,0.1000,0.2000,0.2000";
    let mk = |k: &str, v: Value| Line { id: new_id(), k: k.into(), prev: Vec::new(), at: 1, by: String::new(), v };
    let face = mk(&format!("face:{x}"), json!({"sid": null, "not": [], "mark": 3, "ok": false}));
    let alias = mk(&format!("alias:{x}"), json!("m|s7away|0.1001,0.1000,0.2000,0.2000"));
    let reset = mk("reset:faces", json!({"clears": [face.id.clone()]}));
    ph.with_db(|ix| -> rusqlite::Result<()> {
        let c = ix.conn();
        for line in [&face, &alias, &reset] {
            decisions_ix::insert(c, line, true)?;
        }
        c.execute("UPDATE decision_line SET applied = 0 WHERE id IN (?1, ?2, ?3)", [&face.id, &alias.id, &reset.id])?;
        c.execute("INSERT INTO decision_wait(thumb, k) VALUES('s7away', ?1)", [&face.k])?;
        Ok(())
    })
    .unwrap();
    let tried = |parked: bool| {
        TRIED.with(|t| t.borrow_mut().clear());
        ph.with_db(|ix| apply_batch(ix.conn(), "", BATCH, parked)).unwrap();
        TRIED.with(|t| t.borrow().clone())
    };
    let plain = tried(false);
    for k in [&face.k, &alias.k, &reset.k] {
        assert!(!plain.contains(k), "a plain round leaves out {k}: {plain:?}");
    }
    let all = tried(true);
    for k in [&face.k, &alias.k, &reset.k] {
        assert!(all.contains(k), "control: a round that tries parked keys takes {k}: {all:?}");
    }
}

//! Card 332 slice S7 part 2: spec T17 (scale) and the waiting log line. T17: a library with
//! 100k photos, 30k faces, 3 accounts each naming 100 people, 2k "not this person" corrections,
//! 1k Not-duplicates pairs, 200 Keep-all groups and 300 merge records is exported to the
//! decisions file; the index is deleted and rebuilt with every face box moved by up to 1 % (new
//! face ids); the sync brings every account back identical. The full size is `--ignored` (it
//! runs well over a minute in a debug build); a 1/100 size runs always.
use std::time::{Duration, Instant};

use super::decisions_s6b1_tests::{moved, sql, start};
use super::decisions_s6b3_tests::waits_for_its_face;
use super::*;
use crate::photos::decisions::{Line, new_id};
use crate::photos::decisions_ix;
use crate::photos::decisions_sync::SyncState;

type Ph = std::sync::Arc<super::Photos>;

const ACCOUNTS: [&str; 3] = ["ada", "bob", "cyd"];
const P0: i64 = 1_000_000;

fn rows(ph: &Ph, q: &str) -> Vec<String> {
    let mut v: Vec<String> =
        ph.with_db(|ix| ix.conn().prepare(q)?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<String>>>()).unwrap();
    v.sort();
    v
}

/// What account `u` sees, keyed by what survives a rebuild (thumbnail keys, person sids):
/// (faces put right by someone: thumb person mark; "not this person"; names; covers; marks).
fn account(ph: &Ph, u: &str) -> [Vec<String>; 5] {
    [
        rows(
            ph,
            "SELECT f.thumb || ' ' || COALESCE((SELECT sid FROM person_sid s WHERE s.person = f.person AND f.auto = 0), '-') || ' ' || f.hidden
             FROM faces f",
        ),
        rows(ph, "SELECT f.thumb || ' ' || s.sid FROM face_not n JOIN faces f ON f.id = n.face JOIN person_sid s ON s.person = n.person"),
        rows(ph, &format!("SELECT s.sid || ' ' || n.name FROM person_names n JOIN person_sid s ON s.person = n.person WHERE n.user = '{u}'")),
        rows(
            ph,
            &format!(
                "SELECT s.sid || ' ' || f.thumb FROM settings t JOIN person_sid s ON t.k = 'cover:' || s.person || ':{u}'
                 JOIN faces f ON f.id = CAST(t.v AS INTEGER)"
            ),
        ),
        rows(ph, &format!("SELECT a || ' ' || b FROM lookalike_dismissed WHERE user = '{u}'")),
    ]
}

/// The library at `1/div` of T17's size, every choice made by an older build (no lines yet).
fn seed(ph: &Ph, div: i64) {
    let (faces, people, fixes, pairs, groups, merges) = (30_000 / div, (100 / div).max(3), 2_000 / div, 1_000 / div, 200 / div, 300 / div);
    let photos = 100_000 / div;
    let model = ph.face_model().to_string();
    let named = faces * 2 / 3;
    let auto = faces * 5 / 6;
    sql(
        ph,
        &format!(
            "CREATE TABLE IF NOT EXISTS face_confirmed(face INTEGER PRIMARY KEY);
             DELETE FROM faces; DELETE FROM people; DELETE FROM person_names; DELETE FROM person_sid; DELETE FROM face_not;
             DELETE FROM face_confirmed; DELETE FROM lookalike_dismissed; DELETE FROM merges; DELETE FROM decision_wait;
             DELETE FROM settings WHERE k LIKE 'cover:%';
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {people})
             INSERT INTO people(id, name, created) SELECT {P0} + i, '', 0 FROM n;
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {faces})
             INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person, auto, hidden)
             SELECT printf('s7t%07d', i * {photos} / {faces}), '{model}', 0.2, 0.2, 0.3, 0.3, 0.9, 80.0, zeroblob(16),
                    CASE WHEN i <= {auto} THEN {P0} + 1 + i % {people} END, CASE WHEN i > {named} THEN 1 ELSE 0 END,
                    CASE WHEN i > {auto} AND i % 7 = 0 THEN 3 + i % 2 ELSE 0 END FROM n;
             INSERT INTO person_names(person, user, name) SELECT p.id, u.u, u.u || '-' || p.id FROM people p,
                    (SELECT 'ada' AS u UNION SELECT 'bob' UNION SELECT 'cyd') u WHERE p.id > {P0};
             INSERT INTO face_not(face, person) SELECT id, {P0} + 1 + (i + 1) % {people}
                    FROM (SELECT id, ROW_NUMBER() OVER (ORDER BY id) AS i FROM faces) WHERE i <= {fixes};
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {pairs})
             INSERT INTO lookalike_dismissed(user, a, b) SELECT CASE i % 3 WHEN 0 THEN 'ada' WHEN 1 THEN 'bob' ELSE 'cyd' END, 'p' || i, 'q' || i FROM n;
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {groups})
             INSERT INTO lookalike_dismissed(user, a, b) SELECT CASE i % 3 WHEN 0 THEN 'ada' WHEN 1 THEN 'bob' ELSE 'cyd' END, printf('x:%016x', i), f.b
                    FROM n, (SELECT 'fa' AS b UNION SELECT 'fb') f;
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {merges})
             INSERT INTO merges(at, user, person, kept) SELECT i, 'ada', {P0} + 1 + i % {people}, '{{}}' FROM n;
             INSERT INTO settings(k, v) SELECT 'cover:' || p.id || ':' || u.u, (SELECT MIN(id) FROM faces f WHERE f.person = p.id AND f.auto = 0)
                    FROM people p, (SELECT 'ada' AS u UNION SELECT 'bob' UNION SELECT 'cyd') u WHERE p.id > {P0};"
        ),
    );
}

/// The index deleted and rebuilt: the pictures read again find the same faces, each box moved by
/// up to 1 % of its size, in another order (new face ids); nothing anyone chose is in it.
fn rebuild(ph: &Ph) {
    let model = ph.face_model().to_string();
    sql(
        ph,
        &format!(
            "CREATE TABLE s7_faces AS SELECT thumb FROM faces ORDER BY id DESC;
             DELETE FROM faces; DELETE FROM people; DELETE FROM person_names; DELETE FROM person_sid; DELETE FROM face_not;
             DELETE FROM face_confirmed; DELETE FROM lookalike_dismissed; DELETE FROM merges; DELETE FROM decision_line;
             DELETE FROM decision_wait; DELETE FROM settings WHERE k LIKE 'cover:%' OR k = 'decisions_moved';
             INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb)
             SELECT thumb, '{model}', 0.2 + 0.003 * (rowid % 3 - 1), 0.2 - 0.003 * (rowid % 3 - 1), 0.3, 0.3, 0.9, 80.0, zeroblob(16)
             FROM s7_faces ORDER BY rowid;
             DROP TABLE s7_faces;"
        ),
    );
}

/// T17 at `1/div` size: (time the sync after the rebuild took).
async fn t17(what: &str, div: i64) -> Duration {
    let l = moved(what).await;
    let ph = l.ph.clone();
    // Only the seeded library: the fixture's own choices out of the index and the file (header kept).
    let path = ph.meta.join(crate::photos::decisions_move::FILE);
    let text = std::fs::read(&path).unwrap();
    let header = text.split(|b| *b == b'\n').next().unwrap().to_vec();
    std::fs::write(&path, [header, b"\n".to_vec()].concat()).unwrap();
    sql(&ph, "DELETE FROM decision_line;");
    seed(&ph, div);
    let (_, _, settled) = start(&ph);
    assert!(settled > 0, "control: the older build's choices got their lines (the export)");
    let before: Vec<[Vec<String>; 5]> = ACCOUNTS.iter().map(|u| account(&ph, u)).collect();
    for (u, b) in ACCOUNTS.iter().zip(&before) {
        assert!(b.iter().all(|part| !part.is_empty()), "control: {u} has some of every kind: {:?}", b.iter().map(Vec::len).collect::<Vec<_>>());
    }
    rebuild(&ph);
    assert!(account(&ph, "ada")[2].is_empty(), "control: the rebuilt index knows no names");
    let t = Instant::now();
    let r = ph.decisions_sync(&mut SyncState::default());
    let took = t.elapsed();
    eprintln!("T17 1/{div}: sync after the rebuild {took:?} ({r:?})");
    ph.decisions_sync(&mut SyncState::default());
    for (u, b) in ACCOUNTS.iter().zip(&before) {
        let after = account(&ph, u);
        for (i, (x, y)) in b.iter().zip(&after).enumerate() {
            assert!(x == y, "{u}: part {i} differs after the rebuild ({} rows before, {} after)", x.len(), y.len());
        }
    }
    took
}

#[tokio::test]
async fn decisions_s7b_t17_small_every_account_comes_back() {
    t17("s7b-t17-small", 100).await;
}

#[tokio::test]
#[ignore = "T17 full size: well over a minute in a debug build; run by hand (spec: sync < 10 s on the build box, debug)"]
async fn decisions_s7b_t17_full_every_account_comes_back_in_time() {
    let took = t17("s7b-t17-full", 1).await;
    assert!(took < Duration::from_secs(10), "sync took {took:?}");
}

/// A choice waiting for its face is counted under its face model in the start-up line; once the
/// face is back nothing is counted and the line is empty (positive control first).
#[tokio::test]
async fn decisions_s7b_waiting_line_counts_per_model() {
    let l = moved("s7b-waiting").await;
    let ph = l.ph.clone();
    let (thumb, model, found, _, _) = waits_for_its_face(&l, l.face);
    let by = ph.with_db(|ix| decisions_ix::waiting_by_model(ix.conn())).unwrap();
    assert_eq!(by.get(&format!("model {model}")), Some(&1), "{by:?}");
    let say = decisions_ix::waiting_line(&by);
    assert!(say.starts_with("1 choices") && say.contains(&format!("model {model}: 1")), "{say}");
    ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap();
    let by = ph.with_db(|ix| decisions_ix::waiting_by_model(ix.conn())).unwrap();
    assert!(by.is_empty(), "{by:?}");
    assert_eq!(decisions_ix::waiting_line(&by), "");
}

/// Reviewer note (#1253): an `alias:X` taken in while `face:X` waits for its face is done the
/// moment the face comes (it applies exactly what `face:X` does), so the restoring notice is not
/// held up until a later round.
#[tokio::test]
async fn decisions_s7b_alias_done_when_its_face_comes() {
    let l = moved("s7b-alias-done").await;
    let ph = l.ph.clone();
    let (thumb, model, found, k, _) = waits_for_its_face(&l, l.face);
    let x = k.strip_prefix("face:").unwrap().to_string();
    let alias = Line { id: new_id(), k: format!("alias:{x}"), prev: Vec::new(), at: 1, by: String::new(), v: json!(x) };
    let applied = |ph: &Ph| -> i64 {
        ph.with_db(|ix| ix.conn().query_row("SELECT applied FROM decision_line WHERE id = ?1", [&alias.id], |r| r.get(0))).unwrap()
    };
    ph.with_db(|ix| -> rusqlite::Result<()> {
        decisions_ix::insert(ix.conn(), &alias, true)?;
        ix.conn().execute("UPDATE decision_line SET applied = 0 WHERE id = ?1", [&alias.id])?;
        Ok(())
    })
    .unwrap();
    assert_eq!(applied(&ph), 0, "control: the alias waits");
    ph.with_db(|ix| faces::add_new(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap();
    assert_eq!(applied(&ph), 1, "done with its face");
    assert!(!ph.with_db(decisions_ix::restoring), "no restoring notice left");
}

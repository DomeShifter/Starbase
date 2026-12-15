//! Card 332 S2: schema 18, `note`, which face a line means (T2, T7, T8), and the S1 file fixes.
use super::decisions::{Decisions, Line, Opened, Read, read};
use super::decisions_ix::*;
use super::index::{Index, SCHEMA};
use serde_json::json;
use std::path::PathBuf;

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("starbase-decisions-ix-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn ix() -> Index {
    Index::open(&dir().join("index.sqlite")).unwrap()
}
fn face(ix: &Index, id: i64, thumb: &str, b: [f32; 4]) {
    ix.conn()
        .execute(
            "INSERT INTO faces(id, thumb, model, x, y, w, h, score, px, emb) VALUES(?1, ?2, 'm', ?3, ?4, ?5, ?6, 0.9, 80, x'00')",
            rusqlite::params![id, thumb, b[0], b[1], b[2], b[3]],
        )
        .unwrap();
}
fn line(id: &str, k: &str, prev: &[&str], at: u64, v: serde_json::Value) -> Line {
    Line { id: id.into(), k: k.into(), prev: prev.iter().map(|s| s.to_string()).collect(), at, by: "u".into(), v }
}
fn all_lines(ix: &Index) -> Vec<Line> {
    let mut st = ix.conn().prepare("SELECT line FROM decision_line ORDER BY id").unwrap();
    st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|s| serde_json::from_str(&s.unwrap()).unwrap()).collect()
}
fn copy_lines(from: &Index, to: &Index) {
    for l in all_lines(from) {
        assert!(insert(to.conn(), &l, false).unwrap());
    }
}
fn stored(ix: &Index, id: i64) -> Option<String> {
    ix.conn().query_row("SELECT fk FROM faces WHERE id = ?1", [id], |r| r.get(0)).unwrap()
}
const B: [f32; 4] = [0.2, 0.3, 0.1, 0.12];
fn jitter(b: [f32; 4], d: f32) -> [f32; 4] {
    [b[0] + d * b[2], b[1] - d * b[3], b[2] * (1.0 + d), b[3] * (1.0 - d)]
}

/// T2: after a restore face id 7 is a different face: the "not this person" line stays on the face
/// it was made for (found by thumbnail key and box, never by id) and that face keeps the `fk`.
#[test]
fn decisions_t2_face_id_reused_after_restore() {
    let a = ix();
    face(&a, 7, "tA", B);
    let f7 = face_fk(a.conn(), 7).unwrap();
    assert_eq!(f7, fk("m", "tA", B));
    note(a.conn(), &format!("face:{f7}"), json!({"not": ["s1"]}), "ann").unwrap();
    let b = ix();
    face(&b, 7, "tB", B);
    face(&b, 9, "tA", jitter(B, 0.01));
    copy_lines(&a, &b);
    assert_eq!(face_value(b.conn(), 7).unwrap(), None, "id 7 is another picture's face now");
    assert_eq!(face_value(b.conn(), 9).unwrap().unwrap().v, json!({"not": ["s1"]}));
    assert_eq!(place(b.conn(), &format!("face:{f7}")).unwrap(), Some(9));
    assert_eq!(stored(&b, 9).as_deref(), Some(f7.as_str()), "the matched face keeps the line's fk");
    assert_eq!(stored(&b, 7), None);
    // Later writers use the stored fk, which still means face 9 (exact, no box needed).
    assert_eq!(face_fk(b.conn(), 9).unwrap(), f7);
    assert_eq!(match_fk(b.conn(), &f7).unwrap(), Some(9));
}

/// T7: named, then un-named; a rebuild re-detects the face with a jittered box: it stays unnamed.
/// A face meaning two fks (each copy gave it one) holds one value, the newest, and `settle`
/// writes the alias once.
#[test]
fn decisions_t7_jittered_redetect_stays_unnamed_one_value() {
    let a = ix();
    face(&a, 1, "t", B);
    let fa = face_fk(a.conn(), 1).unwrap();
    insert(a.conn(), &line("n1", &format!("face:{fa}"), &[], 100, json!({"sid": "s1"})), false).unwrap();
    insert(a.conn(), &line("n2", &format!("face:{fa}"), &["n1"], 200, json!(null)), false).unwrap();
    for d in [0.01, -0.01] {
        let b = ix();
        face(&b, 5, "t", jitter(B, d));
        copy_lines(&a, &b);
        assert_eq!(face_value(b.conn(), 5).unwrap().unwrap().v, json!(null), "stays unnamed ({d})");
        assert_eq!(place(b.conn(), &format!("face:{fa}")).unwrap(), Some(5));
        assert_eq!(stored(&b, 5).as_deref(), Some(fa.as_str()));
    }
    // Two fks for one face: fkB (stored, named at 150) and fkA (un-named at 200): the newer wins.
    let b = ix();
    face(&b, 3, "t", jitter(B, 0.01));
    let fb = fk("m", "t", jitter(B, 0.01));
    assert_ne!(fa, fb);
    b.conn().execute("UPDATE faces SET fk = ?1 WHERE id = 3", [&fb]).unwrap();
    insert(b.conn(), &line("m1", &format!("face:{fb}"), &[], 150, json!({"sid": "s2"})), false).unwrap();
    copy_lines(&a, &b);
    assert_eq!(face_value(b.conn(), 3).unwrap().unwrap().id, "n2");
    assert_eq!(settle(b.conn(), 3, "ann").unwrap(), 1, "alias fkA -> fkB");
    assert_eq!(settle(b.conn(), 3, "ann").unwrap(), 0, "written once");
    assert_eq!(match_fk(b.conn(), &fa).unwrap(), Some(3));
    assert_eq!(face_value(b.conn(), 3).unwrap().unwrap().id, "n2", "still one value");
    // A later change on the stored fk wins over both.
    let l = note(b.conn(), &format!("face:{fb}"), json!({"sid": "s3"}), "ann").unwrap();
    assert_eq!(l.prev, vec!["m1".to_string()]);
    assert_eq!(face_value(b.conn(), 3).unwrap().unwrap().v, json!({"sid": "s3"}));
}

/// T8: the edits were removed (new thumbnail key) after a full rebuild: the name lands on no
/// face, even one with the same box, and waits; an alias (the embedding-checked inherit) moves it.
#[test]
fn decisions_t8_new_thumb_key_waits_never_lands_elsewhere() {
    let a = ix();
    face(&a, 1, "t1", B);
    let f1 = face_fk(a.conn(), 1).unwrap();
    note(a.conn(), &format!("face:{f1}"), json!({"sid": "s1"}), "ann").unwrap();
    let b = ix();
    face(&b, 1, "t2", B);
    face(&b, 2, "t2", [0.6, 0.3, 0.1, 0.12]);
    copy_lines(&a, &b);
    let k = format!("face:{f1}");
    assert_eq!(place(b.conn(), &k).unwrap(), None);
    assert_eq!(face_value(b.conn(), 1).unwrap(), None);
    assert_eq!(face_value(b.conn(), 2).unwrap(), None);
    assert_eq!((stored(&b, 1), stored(&b, 2)), (None, None));
    let waits: Vec<(String, String)> = b
        .conn()
        .prepare("SELECT thumb, k FROM decision_wait")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(waits, vec![("t1".to_string(), k.clone())]);
    let f2 = face_fk(b.conn(), 1).unwrap();
    note(b.conn(), &format!("alias:{f1}"), json!(f2), "ann").unwrap();
    assert_eq!(place(b.conn(), &k).unwrap(), Some(1));
    assert_eq!(face_value(b.conn(), 1).unwrap().unwrap().v, json!({"sid": "s1"}));
    assert_eq!(b.conn().query_row("SELECT COUNT(*) FROM decision_wait", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn decisions_note_replaces_all_heads_and_ties_go_nowhere() {
    let a = ix();
    insert(a.conn(), &line("x", "name:ann:s", &[], 1, json!("A")), false).unwrap();
    insert(a.conn(), &line("y", "name:ann:s", &[], 2, json!("B")), false).unwrap();
    let l = note(a.conn(), "name:ann:s", json!(null), "ann").unwrap();
    assert_eq!(l.prev, vec!["x".to_string(), "y".to_string()]);
    assert_eq!(all_lines(&a).len(), 3);
    assert_eq!(sid(a.conn(), 4).unwrap(), sid(a.conn(), 4).unwrap());
    assert_eq!(sid(a.conn(), 4).unwrap().len(), 16);
    // Two faces overlapping a line's box equally: no match.
    face(&a, 1, "t", [0.1, 0.1, 0.2, 0.2]);
    face(&a, 2, "t", [0.1, 0.1, 0.2, 0.2]);
    assert_eq!(match_fk(a.conn(), &fk("m", "t", [0.1, 0.1, 0.2, 0.2])).unwrap(), None);
    assert_eq!(match_fk(a.conn(), &fk("other", "t", [0.1, 0.1, 0.2, 0.2])).unwrap(), None, "other model");
    assert_eq!(parse_fk(&fk("a|b", "t", B)).map(|p| (p.0.to_string(), p.1.to_string())), Some(("a|b".into(), "t".into())));
}

fn dump(ix: &Index, tables: &[(String, Vec<String>)]) -> Vec<String> {
    let mut out = Vec::new();
    for (t, cols) in tables {
        let order: Vec<String> = (1..=cols.len()).map(|i| i.to_string()).collect();
        let sql = format!("SELECT {} FROM {t} ORDER BY {}", cols.join(", "), order.join(", "));
        let mut st = ix.conn().prepare(&sql).unwrap();
        let n = cols.len();
        let rows = st
            .query_map([], |r| (0..n).map(|i| r.get::<_, rusqlite::types::Value>(i)).collect::<rusqlite::Result<Vec<_>>>())
            .unwrap()
            .map(Result::unwrap);
        for r in rows {
            out.push(format!("{t}: {r:?}"));
        }
    }
    out
}

/// Schema 17 → 18 on an index with data: every existing table, row and value identical, the new
/// tables empty, `fk` empty; and the step runs again (stepped down by hand) with nothing lost.
#[test]
fn decisions_schema_18_additive_idempotent_rows_unchanged() {
    let d = dir();
    let p = d.join("index.sqlite");
    let ix = Index::open(&p).unwrap();
    ix.found("ann/a.jpg", 10, 1, "image/jpeg", false).unwrap();
    face(&ix, 1, "t", B);
    face(&ix, 2, "t2", [0.5, 0.5, 0.1, 0.1]);
    ix.conn()
        .execute_batch(
            "UPDATE faces SET person = 1, hidden = 2 WHERE id = 1;
             INSERT INTO people(id, name, created) VALUES(1, '', 5);
             INSERT INTO person_names(person, user, name) VALUES(1, 'ann', 'Sam');
             INSERT INTO face_not(face, person) VALUES(2, 1);
             INSERT INTO merges(at, user, person, kept) VALUES(7, 'ann', 1, '{}');
             INSERT INTO settings(k, v) VALUES('cover:ann:1', '1');
             INSERT INTO lookalike_dismissed(user, a, b) VALUES('ann', 'x', 'y');",
        )
        .unwrap();
    super::faces::confirm(&ix, &[1], true).unwrap();
    ix.conn()
        .execute_batch(
            "DROP TABLE decision_line; DROP TABLE decision_wait; DROP TABLE person_sid; DROP INDEX faces_fk;
             ALTER TABLE faces DROP COLUMN fk; PRAGMA user_version = 17;",
        )
        .unwrap();
    let mut st = ix.conn().prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").unwrap();
    let names: Vec<String> = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    drop(st);
    let tables: Vec<(String, Vec<String>)> = names
        .into_iter()
        .map(|t| {
            let mut s = ix.conn().prepare(&format!("SELECT name FROM pragma_table_info('{t}')")).unwrap();
            let cols = s.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
            (t, cols)
        })
        .collect();
    let before = dump(&ix, &tables);
    assert!(before.len() >= 9, "{before:?}");
    drop(ix);
    assert_eq!(SCHEMA, 18);
    let ix = Index::open(&p).unwrap();
    let v: i32 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 18);
    assert_eq!(dump(&ix, &tables), before, "every existing row and value unchanged");
    assert_eq!(ix.conn().query_row("SELECT COUNT(*) FROM faces WHERE fk IS NOT NULL", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    for t in ["decision_line", "decision_wait", "person_sid"] {
        assert_eq!(ix.conn().query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap(), 0, "{t}");
    }
    // Again, stepped down by hand with the new tables and a line in place: nothing lost.
    let l = note(ix.conn(), "name:ann:s", json!("Sam"), "ann").unwrap();
    face_fk(ix.conn(), 1).unwrap();
    ix.conn().execute_batch("PRAGMA user_version = 17;").unwrap();
    drop(ix);
    let ix = Index::open(&p).unwrap();
    let v: i32 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 18);
    assert_eq!(dump(&ix, &tables), before);
    assert_eq!(all_lines(&ix), vec![l]);
    assert!(stored(&ix, 1).is_some());
    drop(ix);
    let _ = std::fs::remove_dir_all(&d);
}

fn open(p: &std::path::Path) -> Decisions {
    match Decisions::open(p).unwrap() {
        Opened::Ready(d, _) => d,
        Opened::Newer(f) => panic!("newer {f}"),
    }
}

/// Must-fix (a): a file of blank lines reads as empty; the next append writes the header, so the
/// file reads back whole.
#[test]
fn decisions_blank_only_file_gets_a_header_on_append() {
    let p = dir().join("d.jsonl");
    std::fs::write(&p, "\n\n  \n").unwrap();
    assert_eq!(read(&p).unwrap(), Read::Missing);
    let mut d = open(&p);
    d.append(&[line("a", "k", &[], 1, json!(1))]).unwrap();
    match read(&p).unwrap() {
        Read::Lines { lines, skipped } => assert_eq!((lines.len(), skipped), (1, 0)),
        o => panic!("{o:?}"),
    }
    d.append(&[line("b", "k", &["a"], 2, json!(2))]).unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap().matches("format").count(), 1, "one header");
}

/// Must-fix (b): `changed` sees another writer's append or a restored file, not this writer's own
/// append; `reload_if_changed` rebuilds the id set.
#[test]
fn decisions_changed_check_and_reload() {
    let p = dir().join("d.jsonl");
    let mut d = open(&p);
    assert!(!d.changed().unwrap(), "missing and still missing");
    d.append(&[line("a", "k", &[], 1, json!(1))]).unwrap();
    assert!(!d.changed().unwrap(), "own append");
    assert_eq!(d.reload_if_changed().unwrap(), None);
    let snapshot = std::fs::read(&p).unwrap();
    let mut other = open(&p);
    other.append(&[line("b", "k", &["a"], 2, json!(2))]).unwrap();
    assert!(d.changed().unwrap(), "another writer appended");
    assert_eq!(d.reload_if_changed().unwrap().map(|l| l.len()), Some(2));
    assert!(d.has("b") && !d.changed().unwrap());
    // A restore to the older copy (a new file put in place).
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, &snapshot).unwrap();
    std::fs::rename(&tmp, &p).unwrap();
    assert!(d.changed().unwrap(), "restored");
    d.reload_if_changed().unwrap();
    assert!(!d.has("b"), "the id set follows the file");
    assert_eq!(d.append(&[line("b", "k", &["a"], 2, json!(2))]).unwrap(), 1, "b written again");
}

/// Must-fix (c): a line with invalid UTF-8 is skipped like a torn line, never decoded with
/// replacement characters.
#[test]
fn decisions_invalid_utf8_line_is_skipped() {
    let p = dir().join("d.jsonl");
    let mut d = open(&p);
    d.append(&[line("a", "k", &[], 1, json!(1))]).unwrap();
    let mut b = std::fs::read(&p).unwrap();
    b.extend_from_slice(b"\n{\"id\":\"c\",\"k\":\"name:u:s\",\"at\":3,\"by\":\"u\",\"v\":\"A\xff\"}\n");
    std::fs::write(&p, &b).unwrap();
    match read(&p).unwrap() {
        Read::Lines { lines, skipped } => {
            assert_eq!(skipped, 1);
            assert_eq!(lines.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), vec!["a"]);
        }
        o => panic!("{o:?}"),
    }
}

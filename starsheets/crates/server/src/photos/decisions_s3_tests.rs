//! Card 332 S3: every People change writes its decision line(s) in the same savepoint as the change
//! (lines stay in the index; S5 sends them to the NAS file). Through the router as family accounts:
//! T10 every People writer route (and the guard that fails on a new writer without a line), T11 a
//! merge moving two accounts' names (and its Undo), T9 "Delete all face data…" (Mine and Everyone),
//! a change whose line can't be written leaves the index as it was, an edited picture's face keeps
//! its decision through an `alias` line, and `faces.fk` is never held by two faces.
use super::people_merge_tests::{Ids, name, post, setup};
use super::*;
use crate::Shared;
use crate::photos::decisions::{Line, heads};
use crate::photos::decisions_ix;
use crate::photos::faces::{self, Found};
use std::collections::{HashMap, HashSet};

type Ph = std::sync::Arc<super::Photos>;

fn all(ph: &Ph) -> Vec<Line> {
    ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT line FROM decision_line ORDER BY id").unwrap();
        st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|s| serde_json::from_str(&s.unwrap()).unwrap()).collect::<Vec<Line>>()
    })
}
fn hd(ph: &Ph) -> HashMap<String, Line> {
    heads(&all(ph))
}
fn value(h: &HashMap<String, Line>, k: &str) -> Value {
    h.get(k).map_or(Value::Null, |l| l.v.clone())
}
fn sid(ph: &Ph, p: i64) -> String {
    ph.with_db(|ix| ix.conn().query_row("SELECT sid FROM person_sid WHERE person = ?1", [p], |r| r.get::<_, String>(0))).unwrap()
}
fn pid(key: &str) -> i64 {
    key[1..].parse().unwrap()
}
fn stored_fk(ph: &Ph, face: i64) -> Option<String> {
    ph.with_db(|ix| ix.conn().query_row("SELECT fk FROM faces WHERE id = ?1", [face], |r| r.get::<_, Option<String>>(0))).unwrap()
}
fn other_in_group(ph: &Ph, first: i64) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT id FROM faces WHERE grp = ?1 AND id != ?1", [first], |r| r.get::<_, i64>(0))).unwrap()
}

/// The index and its lines agree (an oracle written apart from the line makers): every name row is
/// its key's head and every name head has its row; each face's decision as the tables hold it is
/// what its lines say (`decisions_ix::face_value`, aliases included); no `fk` is held twice.
fn assert_agree(ph: &Ph, step: &str) {
    let h = hd(ph);
    ph.with_db(|ix| {
        let c = ix.conn();
        let sids: HashMap<i64, String> = c
            .prepare("SELECT person, sid FROM person_sid")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let names: Vec<(i64, String, String)> = c
            .prepare("SELECT person, user, name FROM person_names")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for (p, u, n) in &names {
            let s = sids.get(p).unwrap_or_else(|| panic!("{step}: person {p} named by {u} has no sid (no line)"));
            assert_eq!(value(&h, &format!("name:{u}:{s}")), json!(n), "{step}: {u}'s name for person {p}");
        }
        for (k, l) in h.iter().filter(|(k, l)| k.starts_with("name:") && !l.v.is_null()) {
            let s = &k[k.len() - 16..];
            let u = &k["name:".len()..k.len() - 17];
            let p = sids.iter().find(|(_, v)| v.as_str() == s).map(|(p, _)| *p);
            assert!(names.iter().any(|(q, uu, n)| Some(*q) == p && uu == u && json!(n) == l.v), "{step}: line {k} = {} has no row", l.v);
        }
        let nots: Vec<(i64, i64)> = c
            .prepare("SELECT face, person FROM face_not")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let has_ok: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'face_confirmed'", [], |r| r.get(0)).unwrap();
        let oks: HashSet<i64> = if has_ok > 0 {
            c.prepare("SELECT face FROM face_confirmed").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        } else {
            HashSet::new()
        };
        let rows: Vec<(i64, Option<i64>, i64, i64)> = c
            .prepare("SELECT id, person, auto, hidden FROM faces")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for (id, person, auto, hidden) in rows {
            let s =
                person.filter(|_| auto == 0).map(|p| sids.get(&p).cloned().unwrap_or_else(|| panic!("{step}: face {id}'s person {p} has no sid")));
            let mut not: Vec<String> = nots
                .iter()
                .filter(|(f, _)| *f == id)
                .map(|(_, p)| sids.get(p).cloned().unwrap_or_else(|| panic!("{step}: not-person {p} has no sid")))
                .collect();
            not.sort();
            let ok = oks.contains(&id);
            let want = if s.is_none() && not.is_empty() && hidden == 0 && !ok {
                Value::Null
            } else {
                json!({"sid": s, "not": not, "mark": hidden, "ok": ok})
            };
            let got = decisions_ix::face_value(c, id).unwrap().map_or(Value::Null, |l| l.v);
            assert_eq!(got, want, "{step}: face {id}");
        }
        let twice: i64 = c
            .query_row("SELECT COUNT(*) FROM (SELECT fk FROM faces WHERE fk IS NOT NULL GROUP BY fk HAVING COUNT(*) > 1)", [], |r| r.get(0))
            .unwrap();
        assert_eq!(twice, 0, "{step}: an fk held by two faces");
    });
}

/// After a change: its line(s) were written (more lines than before) and the index agrees.
fn step(ph: &Ph, n: &mut usize, what: &str) {
    let now = all(ph).len();
    assert!(now > *n, "{what}: no decision line written ({now} lines)");
    *n = now;
    assert_agree(ph, what);
}

async fn ok(app: &Shared, uri: &str, who: &str, body: Value) -> Value {
    let r = post(app, uri, who, body).await;
    assert_eq!(r.status, 200, "{uri} by {who}: {}", r.json);
    r.json
}

/// T10: every People writer, through its route, writes its line in the same change, and the
/// index agrees with the lines after each one.
#[tokio::test]
async fn decisions_s3_t10_every_people_route_writes_its_line() {
    let (app, ph, Ids { x1, y1, l, z }) = setup("s3-t10").await;
    let y2 = other_in_group(&ph, y1);
    let mut n = all(&ph).len();
    assert_eq!(n, 0, "no lines before any decision");
    let sam = name(&app, "ada", &format!("g{y1}"), "Sam").await;
    step(&ph, &mut n, "name a group");
    name(&app, "bob", &sam, "Samuel").await;
    step(&ph, &mut n, "a second account names it");
    ok(&app, &format!("/api/photos/people/{sam}/cover"), "ada", json!({"face": y1})).await;
    step(&ph, &mut n, "cover");
    let s = sid(&ph, pid(&sam));
    assert_eq!(value(&hd(&ph), &format!("cover:ada:{s}")), json!(stored_fk(&ph, y1).unwrap()), "the cover line names the face's stored fk");
    ok(&app, &format!("/api/photos/people/{sam}/confirm"), "ada", json!({"faces": [y1]})).await;
    step(&ph, &mut n, "confirm");
    ok(&app, &format!("/api/photos/people/{sam}/same"), "ada", json!({"face": z, "yes": false})).await;
    step(&ph, &mut n, "same? no");
    ok(&app, &format!("/api/photos/people/{sam}/remove"), "ada", json!({"faces": [y2], "send": "r1"})).await;
    step(&ph, &mut n, "remove");
    ok(&app, "/api/photos/people/undo", "ada", json!({"sends": ["r1"]})).await;
    step(&ph, &mut n, "undo remove");
    // While Bob calls her Samuel in his own pictures, Ada can't hide her (people_others_tests.rs): he has them no more.
    ph.with_db(|ix| ix.conn().execute("DELETE FROM photos WHERE path LIKE 'bob/%'", [])).unwrap();
    ok(&app, &format!("/api/photos/people/{sam}/ignore"), "ada", json!({"faces": [y2]})).await;
    step(&ph, &mut n, "ignore");
    ok(&app, "/api/photos/people/marked/unignore", "ada", json!({"faces": [y2]})).await;
    step(&ph, &mut n, "unignore");
    ok(&app, "/api/photos/people/faces/notface", "ada", json!({"faces": [l]})).await;
    step(&ph, &mut n, "not a face");
    ok(&app, "/api/photos/people/marked/assign", "ada", json!({"faces": [l], "into": sam})).await;
    step(&ph, &mut n, "assign");
    let m = ok(&app, "/api/photos/people/merge", "ada", json!({"ids": [format!("g{x1}")], "into": sam})).await["merge"].as_i64().unwrap();
    step(&ph, &mut n, "merge");
    ok(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await;
    step(&ph, &mut n, "undo");
    let theo = ok(&app, &format!("/api/photos/people/{sam}/remove"), "ada", json!({"faces": [l], "move_to_name": "Theo"})).await["moved_to"]
        .as_str()
        .unwrap()
        .to_string();
    step(&ph, &mut n, "remove and move to a new name");
    assert_eq!(value(&hd(&ph), &format!("name:ada:{}", sid(&ph, pid(&theo)))), json!("Theo"));
    // People asks about z (a yes is only taken for a face that is asked about).
    ph.with_db(|ix| ix.conn().execute("UPDATE faces SET suggest = ?1 WHERE id = ?2", [pid(&theo), z])).unwrap();
    ok(&app, &format!("/api/photos/people/{theo}/same"), "ada", json!({"face": z, "yes": true})).await;
    step(&ph, &mut n, "same? yes");
    // Every line waits for the NAS file (S5): none is marked as sent.
    let sent: i64 = ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE in_file != 0", [], |r| r.get(0))).unwrap();
    assert_eq!(sent, 0);
}

/// T11: a merge that moves two accounts' names notes both accounts' names, the faces and one
/// `merge:` line in the merge's own change; its Undo puts every line back to the names before.
#[tokio::test]
async fn decisions_s3_t11_merge_moving_two_accounts_names() {
    let (app, ph, ids) = setup("s3-t11").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    name(&app, "bob", &sam, "Samuel").await;
    let xan = name(&app, "ada", &format!("g{}", ids.x1), "Xan").await;
    let m = ok(&app, "/api/photos/people/merge", "ada", json!({"ids": [sam], "into": xan})).await["merge"].as_i64().unwrap();
    let (ss, sx) = (sid(&ph, pid(&sam)), sid(&ph, pid(&xan)));
    let h = hd(&ph);
    assert_eq!(value(&h, &format!("name:bob:{sx}")), json!("Samuel"), "Bob's name moved with the faces");
    assert_eq!(value(&h, &format!("name:bob:{ss}")), Value::Null);
    assert_eq!(value(&h, &format!("name:ada:{ss}")), Value::Null);
    assert_eq!(value(&h, &format!("name:ada:{sx}")), json!("Xan"));
    let merges: Vec<&Line> = h.values().filter(|l| l.k.starts_with("merge:")).collect();
    assert_eq!(merges.len(), 1, "one merge line");
    let v = &merges[0].v;
    assert_eq!(v["into"], json!(sx));
    let mut accounts: Vec<&str> = v["names"].as_array().unwrap().iter().map(|x| x[0].as_str().unwrap()).collect();
    accounts.sort_unstable();
    assert_eq!(accounts, ["ada", "bob"], "both accounts' names are in the merge line");
    assert_eq!(v["faces"].as_array().unwrap().len(), 2, "each moved face with its value before");
    assert_agree(&ph, "after the merge");
    ok(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await;
    let h = hd(&ph);
    assert_eq!(value(&h, &format!("name:bob:{ss}")), json!("Samuel"));
    assert_eq!(value(&h, &format!("name:ada:{ss}")), json!("Sam"));
    assert_eq!(value(&h, &format!("name:bob:{sx}")), Value::Null);
    assert_eq!(value(&h, &merges[0].k), json!({"undone": true}));
    assert_agree(&ph, "after the undo");
}

/// T9: "Delete all face data…" Mine takes only that account's names; Everyone clears every face,
/// name, cover and merge line, so an older copy of the lines put back (union by id) brings
/// nothing back.
#[tokio::test]
async fn decisions_s3_t9_delete_all_face_data_mine_then_everyone() {
    let (app, ph, ids) = setup("s3-t9").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    name(&app, "bob", &sam, "Samuel").await;
    ok(&app, &format!("/api/photos/people/{sam}/cover"), "ada", json!({"face": ids.y1})).await;
    ok(&app, "/api/photos/people/merge", "ada", json!({"ids": [format!("g{}", ids.x1)], "into": sam})).await;
    let s = sid(&ph, pid(&sam));
    ok(&app, "/api/photos/faces/delete", "ada", json!({})).await;
    let h = hd(&ph);
    assert_eq!(value(&h, &format!("name:ada:{s}")), Value::Null, "Ada's name went");
    assert_eq!(value(&h, &format!("name:bob:{s}")), json!("Samuel"), "Bob's stays");
    assert_agree(&ph, "after Mine");
    let older = all(&ph);
    assert!(heads(&older).iter().any(|(k, l)| k.starts_with("face:") && !l.v.is_null()), "the older copy holds face decisions");
    ok(&app, "/api/photos/faces/delete", "boss", json!({"everyone": true})).await;
    let now = all(&ph);
    let have: HashSet<&str> = now.iter().map(|l| l.id.as_str()).collect();
    assert!(older.iter().all(|l| have.contains(l.id.as_str())), "lines are never deleted");
    let mut union = older.clone();
    union.extend(now.iter().filter(|l| !older.iter().any(|o| o.id == l.id)).cloned());
    let back: Vec<String> = heads(&union)
        .into_iter()
        .filter(|(k, l)| ["face:", "name:", "cover:", "merge:"].iter().any(|p| k.starts_with(p)) && !l.v.is_null())
        .map(|(k, _)| k)
        .collect();
    assert!(back.is_empty(), "came back after Everyone: {back:?}");
}

/// The decision tables as a test compares them (regroup's automatic `auto = 1` people and groups
/// left out: the worker may run meanwhile).
fn dump(ph: &Ph) -> Vec<String> {
    ph.with_db(|ix| {
        let c = ix.conn();
        let mut sqls = vec![
            "SELECT id, CASE WHEN auto = 0 THEN person END, hidden, fk FROM faces ORDER BY id",
            "SELECT face, person FROM face_not ORDER BY 1, 2",
            "SELECT person, user, name FROM person_names ORDER BY 1, 2",
            "SELECT id, name FROM people ORDER BY id",
            "SELECT id, user, person, undone, kept FROM merges ORDER BY id",
            "SELECT k, v FROM settings WHERE k LIKE 'cover:%' OR k = 'faces' ORDER BY k",
            "SELECT person, sid FROM person_sid ORDER BY person",
            "SELECT id FROM decision_line ORDER BY id",
        ];
        let has_ok: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'face_confirmed'", [], |r| r.get(0)).unwrap();
        if has_ok > 0 {
            sqls.push("SELECT face FROM face_confirmed ORDER BY face");
        }
        let mut out = Vec::new();
        for sql in sqls {
            let mut st = c.prepare(sql).unwrap();
            let n = st.column_count();
            let rows = st.query_map([], |r| Ok((0..n).map(|i| format!("{:?}", r.get_ref(i).unwrap())).collect::<Vec<_>>().join("|"))).unwrap();
            for row in rows {
                out.push(format!("{sql}: {}", row.unwrap()));
            }
        }
        out
    })
}

/// Data safety: when a change's line can't be written, the change is not kept either (each
/// writer family through its route; the index is compared table by table).
#[tokio::test]
async fn decisions_s3_a_change_whose_line_fails_leaves_the_index_unchanged() {
    let (app, ph, ids) = setup("s3-nolines").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    ph.with_db(|ix| {
        ix.conn()
            .execute_batch("CREATE TEMP TRIGGER s3_no_lines BEFORE INSERT ON decision_line BEGIN SELECT RAISE(ABORT, 's3 test: line refused'); END;")
    })
    .unwrap();
    let before = dump(&ph);
    let calls: Vec<(String, &str, Value)> = vec![
        (format!("/api/photos/people/g{}/name", ids.x1), "ada", json!({"name": "Xan"})),
        (format!("/api/photos/people/{sam}/name"), "bob", json!({"name": "Samuel"})),
        ("/api/photos/people/merge".into(), "ada", json!({"ids": [format!("g{}", ids.x1)], "into": sam})),
        (format!("/api/photos/people/{sam}/cover"), "ada", json!({"face": ids.y1})),
        (format!("/api/photos/people/{sam}/confirm"), "ada", json!({"faces": [ids.y1]})),
        (format!("/api/photos/people/{sam}/same"), "ada", json!({"face": ids.z, "yes": false})),
        (format!("/api/photos/people/{sam}/remove"), "ada", json!({"faces": [ids.y1]})),
        (format!("/api/photos/people/{sam}/remove"), "ada", json!({"faces": [ids.y1], "move_to_name": "Theo"})),
        (format!("/api/photos/people/{sam}/ignore"), "ada", json!({"faces": [ids.y1]})),
        ("/api/photos/people/faces/notface".into(), "ada", json!({"faces": [ids.l]})),
        ("/api/photos/faces/delete".into(), "ada", json!({})),
        ("/api/photos/faces/delete".into(), "boss", json!({"everyone": true})),
    ];
    for (uri, who, body) in calls {
        let r = post(&app, &uri, who, body.clone()).await;
        assert_ne!(r.status, 200, "{uri} {body} by {who} went through without its line: {}", r.json);
        assert_eq!(dump(&ph), before, "{uri} {body} by {who} changed the index without its line");
    }
}

/// `faces::keep` after an edit: the face found under the picture's new thumbnail key takes the
/// old face's person and writes `alias:<old fk> → <new fk>`, so the old key's lines mean it.
#[tokio::test]
async fn decisions_s3_an_edited_picture_keeps_its_decision_through_an_alias() {
    let (app, ph, ids) = setup("s3-alias").await;
    let zed = name(&app, "ada", &format!("f{}", ids.z), "Zed").await;
    let model = ph.face_model().to_string();
    let (thumb, fk0): (String, String) =
        ph.with_db(|ix| ix.conn().query_row("SELECT thumb, fk FROM faces WHERE id = ?1", [ids.z], |r| Ok((r.get(0)?, r.get(1)?)))).unwrap();
    // The picture was edited since: its face and the face's lines were under another key.
    let old = fk0.replacen(&format!("|{thumb}|"), "|s3-old-key|", 1);
    assert_ne!(old, fk0);
    ph.with_db(|ix| {
        let c = ix.conn();
        c.execute("UPDATE faces SET thumb = 's3-old-key', fk = ?1 WHERE id = ?2", rusqlite::params![old, ids.z])?;
        c.execute("UPDATE decision_line SET k = 'face:' || ?1, line = replace(line, ?2, ?1) WHERE k = 'face:' || ?2", rusqlite::params![old, fk0])
    })
    .unwrap();
    let found = Found { x: 0.0, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: vec![0.0, 0.4, 0.9165, 0.0] };
    ph.with_db(|ix| faces::keep(ix, &thumb, &model, std::slice::from_ref(&found))).unwrap();
    let (id, person): (i64, Option<i64>) =
        ph.with_db(|ix| ix.conn().query_row("SELECT id, person FROM faces WHERE thumb = ?1", [&thumb], |r| Ok((r.get(0)?, r.get(1)?)))).unwrap();
    assert_eq!(person, Some(pid(&zed)), "the face kept its person");
    let new = decisions_ix::fk(&model, &thumb, [0.0, 0.1, 0.2, 0.2]);
    assert_eq!(stored_fk(&ph, id).as_deref(), Some(new.as_str()));
    assert_eq!(value(&hd(&ph), &format!("alias:{old}")), json!(new), "the alias line");
    let v = ph.with_db(|ix| decisions_ix::face_value(ix.conn(), id)).unwrap().map(|l| l.v);
    assert_eq!(v.map(|v| v["sid"].clone()), Some(json!(sid(&ph, pid(&zed)))), "the old key's line means the new face");
    assert_agree(&ph, "after the edit");
}

// ---- The guard: a new writer of a decision table without a line fails this test. ----

/// The tables whose rows are People decisions (`settings` only for `cover:` keys).
const TABLES: [&str; 8] = ["faces", "face_not", "face_confirmed", "person_names", "people", "merges", "lookalike_dismissed", "settings"];

/// Reviewed writers that write no line themselves: (file, function, why).
const ALLOWED: [(&str, &str, &str); 16] = [
    ("same_faces.rs", "regather", "keeps an open question one group: grp and suggest are no decisions"),
    ("faces.rs", "new_person", "makes an empty person; its callers note its faces and names"),
    ("faces.rs", "add_new", "the face finder's new faces: nothing decided"),
    ("faces.rs", "apply_chunk", "regroup's automatic auto = 1 writes: not decisions"),
    ("faces.rs", "name_in", "inner of name and the merges, which note the whole change"),
    ("faces.rs", "remove_in", "inner of remove_many and people_page::remove_and_move, which note"),
    ("faces.rs", "move_faces", "inner of merge_many / same_faces::answer_shown: record_noted notes"),
    ("faces.rs", "merge_step", "inner of merge_many: record_noted notes"),
    ("faces.rs", "record", "inner of record_noted"),
    ("faces.rs", "confirmed_table", "drops who an old Yes was about when its face is with nobody: no decision changes"),
    ("faces.rs", "unconfirm", "inner of mark and remove_in, whose callers note"),
    ("people_record.rs", "undo_sent", "an undone record without faces, or people_record::undo, which notes"),
    ("people_record.rs", "put_back", "inner of people_record::undo, which notes"),
    ("people_record.rs", "mark_asked", "marks the record itself: people_record::undo and faces::undo_told note the faces"),
    ("people_record.rs", "keep_up", "the records follow a face whose photo was edited: no decision changes"),
    ("people_record.rs", "drop_made", "inner of people_record::undo, which notes the person's names"),
];

/// Does this function body write one of [`TABLES`]?
fn writes(body: &str) -> bool {
    for kw in ["INTO ", "UPDATE ", "DELETE FROM "] {
        for (i, _) in body.match_indices(kw) {
            let mut w = body[i + kw.len()..].split_whitespace();
            let mut t = w.next().unwrap_or("");
            if t == "OR" {
                w.next();
                t = w.next().unwrap_or("");
            }
            let t: String = t.chars().take_while(|ch| ch.is_ascii_lowercase() || *ch == '_').collect();
            if TABLES.contains(&t.as_str()) && (t != "settings" || body.contains("cover")) {
                return true; // guard-hit
            }
        }
    }
    false
}

/// Every function of `files` (name, source) that writes a decision table, as "file fn", and
/// those of them with no `decisions_ix::` call that are not in [`ALLOWED`].
fn scan(files: &[(String, String)]) -> (Vec<String>, Vec<String>) {
    let (mut writers, mut missing) = (Vec::new(), Vec::new());
    for (file, src) in files {
        let mut done = |cur: &Option<String>, body: &str| {
            if let Some(f) = cur
                && writes(body)
            {
                writers.push(format!("{file} {f}"));
                if !body.contains("decisions_ix::") && !ALLOWED.iter().any(|a| a.0 == file.as_str() && a.1 == f.as_str()) {
                    missing.push(format!("{file} {f}"));
                }
            }
        };
        let (mut cur, mut body): (Option<String>, String) = (None, String::new());
        for line in src.lines() {
            if line.starts_with("mod tests") {
                break;
            }
            let t = line.trim_start();
            let t = ["pub(super) ", "pub(crate) ", "pub "].iter().find_map(|p| t.strip_prefix(p)).unwrap_or(t);
            let t = t.strip_prefix("async ").unwrap_or(t);
            if let Some(rest) = t.strip_prefix("fn ") {
                done(&cur, &body);
                cur = Some(rest.chars().take_while(|ch| ch.is_alphanumeric() || *ch == '_').collect());
                body = line.to_string();
                continue;
            }
            if !line.is_empty() && !line.starts_with(char::is_whitespace) && !line.starts_with('}') && !line.starts_with(')') {
                done(&cur, &body);
                cur = None;
                body.clear();
                continue;
            }
            body.push('\n');
            body.push_str(line);
        }
        done(&cur, &body);
    }
    (writers, missing)
}

fn photos_sources() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/photos");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().to_string();
        if name.ends_with(".rs") && !name.ends_with("_tests.rs") && name != "tests.rs" && !name.starts_with("decisions") {
            out.push((name.clone(), std::fs::read_to_string(dir.join(&name)).unwrap()));
        }
    }
    out
}

/// T10 guard: every function in the photos sources that writes a decision table notes its line
/// (or is on the short reviewed list), and every listed one is still a writer.
#[test]
fn decisions_s3_guard_every_writer_notes_its_line() {
    let (writers, missing) = scan(&photos_sources());
    assert!(writers.len() >= 20, "the scan found too few writers to be working: {writers:?}");
    assert!(missing.is_empty(), "writers of People decision tables without a decisions_ix line: {missing:?}");
    for (f, func, _) in ALLOWED {
        assert!(writers.contains(&format!("{f} {func}")), "{f} {func} is allowed but writes nothing now: take it off the list");
    }
}

/// The guard itself catches a writer without a line (each statement form).
#[test]
fn decisions_s3_guard_catches_an_unwired_writer() {
    let src = "pub fn sneaky(c: &Connection) {\n    c.execute(\"UPDATE faces SET person = 1 WHERE id = 2\", []);\n}\n\
               fn fine(c: &Connection) {\n    c.execute(\"INSERT INTO person_names(person) VALUES(1)\", []);\n    decisions_ix::note_names(c, 1, \"\");\n}\n\
               pub(super) fn other(c: &Connection) {\n    c.execute(\"UPDATE OR IGNORE face_not SET person = 1\", []);\n}\n\
               fn cover(c: &Connection) {\n    c.execute(\"INSERT OR REPLACE INTO settings(k, v) VALUES(?1, ?2)\", params![cover_key(1, \"u\"), \"2\"]);\n}\n\
               fn reader(c: &Connection) {\n    c.query_row(\"SELECT id FROM faces\", [], |r| r.get::<_, i64>(0));\n}\n";
    let (writers, missing) = scan(&[("x.rs".into(), src.into())]);
    assert_eq!(writers, ["x.rs sneaky", "x.rs fine", "x.rs other", "x.rs cover"]);
    assert_eq!(missing, ["x.rs sneaky", "x.rs other", "x.rs cover"]);
}

// ---- A person's id is never used twice (review r1 of #1088). ----

fn persons(ph: &Ph) -> Vec<(i64, String)> {
    ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT person, sid FROM person_sid ORDER BY person").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect::<Vec<_>>()
    })
}

/// (a) After a merge deletes the person with the highest id, the next new person gets a new id
/// and a new sid (never the merged-away person's, whose lines are permanent).
#[tokio::test]
async fn decisions_s3_ids_a_new_person_after_a_merge_never_reuses_an_id() {
    let (app, ph, ids) = setup("s3-ids-merge").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    let xan = name(&app, "ada", &format!("g{}", ids.x1), "Xan").await;
    assert!(pid(&xan) > pid(&sam));
    let old_sid = sid(&ph, pid(&xan));
    ok(&app, "/api/photos/people/merge", "ada", json!({"ids": [xan], "into": sam})).await;
    let zed = name(&app, "ada", &format!("f{}", ids.z), "Zed").await;
    assert!(pid(&zed) > pid(&xan), "new person {zed} reuses an id at or below the merged-away {xan}");
    assert_ne!(sid(&ph, pid(&zed)), old_sid, "the new person took the old person's sid");
    assert_agree(&ph, "after the new person");
}

/// (b) "Delete all face data… Everyone" empties `people`; a person made afterwards still gets an
/// id no earlier person had, so a new sid.
#[tokio::test]
async fn decisions_s3_ids_a_new_person_after_delete_everyone_gets_a_new_sid() {
    let (app, ph, ids) = setup("s3-ids-everyone").await;
    name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    name(&app, "ada", &format!("g{}", ids.x1), "Xan").await;
    let before = persons(&ph);
    assert!(!before.is_empty());
    ok(&app, "/api/photos/faces/delete", "boss", json!({"everyone": true})).await;
    let model = ph.face_model().to_string();
    let thumb: String = ph.with_db(faces::thumb_paths).unwrap().into_iter().map(|(t, _)| t).next().unwrap();
    let found = Found { x: 0.0, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: vec![0.0, 0.4, 0.9165, 0.0] };
    let p = ph
        .with_db(|ix| {
            faces::keep(ix, &thumb, &model, std::slice::from_ref(&found))?;
            let id: i64 = ix.conn().query_row("SELECT id FROM faces WHERE thumb = ?1", [&thumb], |r| r.get(0))?;
            faces::name(ix, faces::Who::Loose(id), "ada", "New")
        })
        .unwrap();
    assert!(before.iter().all(|(q, _)| *q < p), "new person {p} reuses an id of {before:?}");
    let s = sid(&ph, p);
    assert!(before.iter().all(|(_, o)| *o != s), "new person {p} took an old sid");
}

/// (c) Undo of a merge whose deleted person's id is someone else's now (an older build reused
/// it) never joins the two: it is refused and nothing changes.
#[tokio::test]
async fn decisions_s3_ids_undo_never_lands_on_a_person_who_reused_the_id() {
    let (app, ph, ids) = setup("s3-ids-undo").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    let xan = name(&app, "ada", &format!("g{}", ids.x1), "Xan").await;
    let m = ok(&app, "/api/photos/people/merge", "ada", json!({"ids": [xan], "into": sam})).await["merge"].as_i64().unwrap();
    let p2 = pid(&xan);
    ph.with_db(|ix| {
        let c = ix.conn();
        c.execute("INSERT INTO people(id, name, created) VALUES(?1, '', 0)", [p2])?;
        c.execute("INSERT INTO person_names(person, user, name) VALUES(?1, 'bob', 'Other')", [p2])?;
        c.execute("UPDATE faces SET person = ?1, auto = 0, grp = NULL, suggest = NULL WHERE id = ?2", [p2, ids.z])
    })
    .unwrap();
    let before = dump(&ph);
    let r = post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await;
    assert_ne!(r.status, 200, "Undo went through onto a different person: {}", r.json);
    // The merge's own record says that its Undo was asked for (card 666), and nothing else changed.
    let noted =
        ph.with_db(|ix| ix.conn().execute("UPDATE merges SET kept = json_remove(kept, '$.stayed') WHERE id = ?1 AND kept LIKE '%stayed%'", [m]));
    assert_eq!(noted.unwrap(), 1);
    assert_eq!(dump(&ph), before, "a refused Undo changed the index");
}

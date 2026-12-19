//! Card 332 slice S6c: while choices taken in from the decisions file still wait to be applied
//! (`decision_line.applied = 0`), the People, Look-alikes and Exact copies replies carry
//! `"restoring": true`; the flag is false when nothing waits, and false again once they are applied.
//! A read only: nothing is stored for it.
use super::decisions_s6b1_tests::{moved, now_s, sid_of};
use super::http::get;
use super::*;
use crate::photos::decisions::{Line, new_id};
use crate::photos::{decisions_apply, decisions_ix};

const PAGES: [&str; 3] = ["/api/photos/people", "/api/photos/lookalikes", "/api/photos/duplicates"];

async fn flags(app: &crate::Shared) -> Vec<(String, Option<bool>)> {
    let mut out = Vec::new();
    for uri in PAGES {
        let g = get(app, uri, Some("ada"), &[]).await;
        assert_eq!(g.status, 200, "{uri}: {}", g.json);
        out.push((uri.to_string(), g.json["restoring"].as_bool()));
    }
    out
}

fn all(v: bool) -> Vec<(String, Option<bool>)> {
    PAGES.iter().map(|u| (u.to_string(), Some(v))).collect()
}

/// A choice from the file (a newer "not a face" for the face) taken in and not applied yet; the flag
/// is true on all three pages while it waits, false before it came and false after it is applied.
#[tokio::test]
async fn decisions_s6c_flag_is_true_with_a_waiting_choice_and_false_after_apply() {
    let l = moved("s6c-flag").await;
    let ph = l.ph.clone();
    assert_eq!(flags(&l.app).await, all(false), "nothing waits: no notice");
    let k = format!("face:{}", ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), l.face)).unwrap());
    let mut theirs = Line {
        id: new_id(),
        k: k.clone(),
        prev: Vec::new(),
        at: now_s(),
        by: String::new(),
        v: json!({"sid": sid_of(&ph, l.xan), "not": [], "mark": 3, "ok": false}),
    };
    theirs.prev = ph.with_db(|ix| decisions_ix::lines(ix.conn(), &k)).unwrap().into_iter().map(|x| x.id).collect();
    assert_eq!(ph.with_db(|ix| decisions_apply::take_in(ix.conn(), std::slice::from_ref(&theirs))).unwrap(), 1);
    assert_eq!(flags(&l.app).await, all(true), "a choice waits: every page says so");
    // Another account sees the same notice (it is about the server, not a person's data).
    let bob = get(&l.app, "/api/photos/people", Some("bob"), &[]).await;
    assert_eq!(bob.json["restoring"].as_bool(), Some(true), "{}", bob.json);
    ph.with_db(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true)).unwrap();
    assert_eq!(flags(&l.app).await, all(false), "applied: the notice is gone");
}

/// A line whose face is not here waits (kept for when the face comes back) but no longer holds the
/// flag up once tried; and the flag is read-only (asking for it changes no line).
#[tokio::test]
async fn decisions_s6c_a_choice_waiting_for_a_missing_face_does_not_hold_the_flag_and_reads_write_nothing() {
    let l = moved("s6c-wait").await;
    let ph = l.ph.clone();
    let k = "face:ffffffffffffffff".to_string();
    let theirs =
        Line { id: new_id(), k, prev: Vec::new(), at: now_s(), by: String::new(), v: json!({"sid": null, "not": [], "mark": 3, "ok": false}) };
    ph.with_db(|ix| decisions_apply::take_in(ix.conn(), std::slice::from_ref(&theirs))).unwrap();
    let count = || -> i64 { ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line", [], |r| r.get(0))).unwrap() };
    let before = count();
    assert_eq!(flags(&l.app).await, all(true));
    ph.with_db(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true)).unwrap();
    assert_eq!(flags(&l.app).await, all(false), "its face is not here: it waits for the face, the notice is gone");
    assert_eq!(count(), before, "reading the flag writes no line");
}

fn gone_line(k: &str, v: Value) -> Line {
    Line { id: new_id(), k: k.into(), prev: Vec::new(), at: now_s(), by: String::new(), v }
}

fn take_and_apply(ph: &std::sync::Arc<super::Photos>, lines: &[Line]) {
    ph.with_db(|ix| decisions_apply::take_in(ix.conn(), lines)).unwrap();
    ph.with_db(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true)).unwrap();
}

const GONE: &str = "ffffffffffffffff";
const SID: &str = "00000000000000aa";

/// (a) A cover line whose face is gone waits for the face and holds nothing up.
#[tokio::test]
async fn decisions_s6c_a_cover_line_whose_face_is_gone_does_not_hold_the_flag() {
    let l = moved("s6c-cover").await;
    let cover = gone_line(&format!("cover:ada:{SID}"), json!(GONE));
    take_and_apply(&l.ph, &[cover]);
    assert_eq!(
        l.ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE applied = 0", [], |r| r.get::<_, i64>(0))).unwrap(),
        1,
        "control: it still waits"
    );
    assert_eq!(flags(&l.app).await, all(false));
}

/// (b) An `alias:X` line whose `face:X` is parked does not count either.
#[tokio::test]
async fn decisions_s6c_an_alias_line_whose_face_is_parked_does_not_hold_the_flag() {
    let l = moved("s6c-alias").await;
    let face = gone_line(&format!("face:{GONE}"), json!({"sid": null, "not": [], "mark": 3, "ok": false}));
    let alias = gone_line(&format!("alias:{GONE}"), json!(GONE));
    take_and_apply(&l.ph, &[face, alias]);
    assert_eq!(
        l.ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE applied = 0", [], |r| r.get::<_, i64>(0))).unwrap(),
        2,
        "control: both still wait"
    );
    assert_eq!(flags(&l.app).await, all(false));
}

/// (c) A `reset:faces` line that clears a name line AND a parked face (a real "Delete all face data
/// for everyone") waits for the parked face and does not count.
#[tokio::test]
async fn decisions_s6c_a_reset_that_clears_a_parked_face_does_not_hold_the_flag() {
    let l = moved("s6c-reset").await;
    let face = gone_line(&format!("face:{GONE}"), json!({"sid": null, "not": [], "mark": 3, "ok": false}));
    let name = gone_line(&format!("name:ada:{SID}"), json!("Xan"));
    let mut reset = gone_line("reset:faces", json!({"clears": [name.id.clone(), face.id.clone()]}));
    reset.at += 1;
    take_and_apply(&l.ph, &[name, face, reset]);
    let waiting: i64 =
        l.ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE applied = 0 AND k = 'reset:faces'", [], |r| r.get(0)))
            .unwrap();
    assert_eq!(waiting, 1, "control: the reset still waits (its parked face)");
    assert_eq!(flags(&l.app).await, all(false));
}

/// The lookup the flag does on every reply has its index, and it is made on every open.
#[tokio::test]
async fn decisions_s6c_decision_wait_has_an_index_on_k() {
    let l = moved("s6c-index").await;
    let n: i64 = l
        .ph
        .with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM pragma_index_list('decision_wait') WHERE name = 'decision_wait_k'", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(n, 1);
}

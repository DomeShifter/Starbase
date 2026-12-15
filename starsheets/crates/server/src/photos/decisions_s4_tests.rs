//! Card 332 S4: "Not duplicates" and "Keep all" write their decision lines in the same change
//! (`apart:<account>:<a>:<b>`, `keepall:<account>:<x|r>:<group key>`), a change whose line can't
//! be written is not kept, and the Keep-all cap counts only groups there now (T15). T3 (marks stay
//! through full scans) is in lookalike_sweep_tests.rs and dups_page_tests.rs.
use super::dups_keep::{KeptBy, MAX_KEPT_ROWS, write_kept};
use super::http::send;
use super::lookalike_route_tests::group_with;
use super::lookalike_sweep_tests::{USER, apart, keep_all, kept, library, not_dups};
use super::*;
use crate::Shared;
use crate::photos::decisions::{Line, heads};
use serde_json::json;
use std::collections::HashMap;

fn hd(app: &Shared) -> HashMap<String, Line> {
    let all: Vec<Line> = service(&app.store).unwrap().with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT line FROM decision_line").unwrap();
        st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|s| serde_json::from_str(&s.unwrap()).unwrap()).collect()
    });
    heads(&all)
}

/// Every mark row of `USER` and the line heads agree: each pair row is a `true` apart line, each
/// group's file ids are its keepall line, and every non-null head has its rows.
fn assert_agree(app: &Shared, step: &str) {
    let h = hd(app);
    let rows = apart(app);
    let mut groups: HashMap<String, Vec<String>> = HashMap::new();
    for (a, b) in &rows {
        if a.starts_with("x:") || a.starts_with("r:") {
            groups.entry(a.clone()).or_default().push(b.clone());
        } else {
            assert_eq!(h.get(&format!("apart:{USER}:{a}:{b}")).map(|l| l.v.clone()), Some(json!(true)), "{step}: pair {a} {b}");
        }
    }
    for (g, ids) in &mut groups {
        ids.sort();
        assert_eq!(h.get(&format!("keepall:{USER}:{g}")).map(|l| l.v.clone()), Some(json!(ids)), "{step}: group {g}");
    }
    for (k, _) in h.iter().filter(|(_, l)| !l.v.is_null()) {
        if let Some(rest) = k.strip_prefix(&format!("apart:{USER}:")) {
            let (a, b) = rest.split_once(':').unwrap();
            assert!(rows.contains(&(a.to_string(), b.to_string())), "{step}: line {k} has no row");
        } else if let Some(g) = k.strip_prefix(&format!("keepall:{USER}:")) {
            assert!(groups.contains_key(g), "{step}: line {k} has no rows");
        }
    }
}

async fn dismiss(app: &Shared, pairs: &Value, on: bool) -> u16 {
    // Undo is its own route (`lookalikes/undismiss`, lookalike_route.rs:321); the body has no "on".
    let uri = if on { "/api/photos/lookalikes/dismiss" } else { "/api/photos/lookalikes/undismiss" };
    send(app, "POST", uri, Some(USER), &[], &json!({"pairs": pairs}).to_string()).await.status
}

/// "Not duplicates" and its undo, "Keep all" and its undo: each writes its line, rows and lines agree.
#[tokio::test]
async fn decisions_s4_marks_write_their_lines() {
    let (app, _t) = library("s4-lines").await;
    let g = group_with(&app, USER, &format!("{USER}/Ls"), "c.jpg").await;
    let pairs = g["pairs"].clone();
    assert_eq!(dismiss(&app, &pairs, true).await, 200);
    assert!(hd(&app).keys().any(|k| k.starts_with(&format!("apart:{USER}:"))), "no apart line");
    assert_agree(&app, "not duplicates");
    assert_eq!(dismiss(&app, &pairs, false).await, 200);
    assert!(hd(&app).iter().filter(|(k, _)| k.starts_with("apart:")).all(|(_, l)| l.v.is_null()), "undo left an apart line");
    assert_agree(&app, "not duplicates undone");
    let n = keep_all(&app, "a.jpg").await;
    assert_eq!(kept(&app), n);
    assert!(hd(&app).iter().any(|(k, l)| k.starts_with(&format!("keepall:{USER}:r:")) && !l.v.is_null()), "no keepall line");
    assert_agree(&app, "keep all");
    let key: String = apart(&app).into_iter().find(|(a, _)| a.starts_with("r:")).unwrap().0[2..].to_string();
    service(&app.store).unwrap().with_db(|ix| write_kept(ix, USER, KeptBy::Lookalike, &key, &[], false)).unwrap();
    assert_eq!(hd(&app)[&format!("keepall:{USER}:r:{key}")].v, Value::Null, "Show again left the keepall line");
    assert_agree(&app, "keep all undone");
    not_dups(&app, "e.jpg").await;
    assert_agree(&app, "second not duplicates");
}

/// A mark whose line can't be written is not kept (both routes; rows compared).
#[tokio::test]
async fn decisions_s4_a_mark_whose_line_fails_is_not_kept() {
    let (app, _t) = library("s4-nolines").await;
    let svc = service(&app.store).unwrap();
    let g = group_with(&app, USER, &format!("{USER}/Ls"), "c.jpg").await;
    let pairs = g["pairs"].clone();
    svc.with_db(|ix| {
        ix.conn()
            .execute_batch("CREATE TEMP TRIGGER s4_no_lines BEFORE INSERT ON decision_line BEGIN SELECT RAISE(ABORT, 's4 test: line refused'); END;")
    })
    .unwrap();
    let before = apart(&app);
    assert_ne!(dismiss(&app, &pairs, true).await, 200, "Not duplicates went through without its line");
    assert_eq!(apart(&app), before);
    let g = group_with(&app, USER, &format!("{USER}/Ls"), "a.jpg").await;
    let k = send(&app, "POST", "/api/photos/lookalikes/keepall", Some(USER), &[], &super::lookalike_route_tests::stamp_of(&g).to_string()).await;
    assert_ne!(k.status, 200, "Keep all went through without its line");
    assert_eq!(apart(&app), before);
}

/// T15: 20,000 Keep-all rows of groups no picture has now don't block a new Keep all.
#[tokio::test]
async fn decisions_s4_t15_stale_keepall_rows_do_not_count_against_the_cap() {
    let (app, _t) = library("s4-cap").await;
    service(&app.store)
        .unwrap()
        .with_db(|ix| {
            let tx = ix.conn().unchecked_transaction()?;
            for i in 0..MAX_KEPT_ROWS {
                tx.execute(
                    "INSERT INTO lookalike_dismissed(user, a, b) VALUES(?1, ?2, 'gone-id')",
                    rusqlite::params![USER, format!("x:dead{i:012}")],
                )?;
            }
            tx.commit()
        })
        .unwrap();
    let n = keep_all(&app, "a.jpg").await;
    assert!(n >= 2);
}

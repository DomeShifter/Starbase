//! Card 390 S4c: the POSTs that only read (`routes_readonly_tests::READS_ONLY`: the page's
//! "what would Keep do" preview and the descriptive search) never count as a change. Through the
//! real router, in their good and refused forms: the 'requests' part of the kept Look-alikes
//! answer's generation stays, the Drive's kept lists are not dated, and the photos index (every
//! table, decisions included) and the people's folders are byte for byte the same. Opening
//! Look-alikes again after the page's previews serves the kept answer (no new working-out); a
//! real change in between (a tag setting, a "Not duplicates" mark, a Keep) still makes one.

use super::http::{Got, get, send};
use super::lookalike_cache::{computes, requests_of};
use super::lookalike_cache_tests::{names, two};
use super::lookalike_keep::owner;
use super::*;
use crate::Shared;
use crate::listcache::changes_here;
use serde_json::{Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const LOOKS: &str = "/api/photos/lookalikes";
const PREVIEW: &str = "/api/photos/duplicates/preview";
const DESCRIBE: &str = "/api/photos/tags/describe";

/// Every table of the photos index (rows sorted, so a row's place never counts) and every file
/// under the people's folders (path, size, modified time): what a request could have written.
#[derive(Debug, PartialEq, Eq)]
struct Snap {
    rows: Vec<(String, usize)>,
    index: u64,
    files: Vec<(String, u64, u128)>,
}

fn snap(app: &Shared, people: &[&str]) -> Snap {
    let svc = service(&app.store).unwrap();
    let (rows, index) = svc
        .with_db(|ix| -> rusqlite::Result<(Vec<(String, usize)>, u64)> {
            let c = ix.conn();
            let mut st = c.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?;
            let tables: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let (mut rows, mut h) = (vec![], DefaultHasher::new());
            for t in tables {
                let mut st = c.prepare(&format!("SELECT * FROM \"{t}\""))?;
                let n = st.column_count();
                let mut all: Vec<String> = st
                    .query_map([], |r| Ok((0..n).map(|i| format!("{:?}", r.get::<_, rusqlite::types::Value>(i))).collect::<Vec<_>>().join("\u{1}")))?
                    .collect::<Result<_, _>>()?;
                all.sort();
                (&t, &all).hash(&mut h);
                rows.push((t, all.len()));
            }
            Ok((rows, h.finish()))
        })
        .expect("the index reads");
    let mut files = vec![];
    fn walk(dir: &std::path::Path, base: &std::path::Path, out: &mut Vec<(String, u64, u128)>) {
        for e in std::fs::read_dir(dir).expect("folder reads").map(|e| e.expect("entry reads")) {
            let m = std::fs::symlink_metadata(e.path()).expect("stat");
            if m.is_dir() {
                walk(&e.path(), base, out);
            } else {
                let t = m.modified().expect("mtime").duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
                out.push((e.path().strip_prefix(base).unwrap().display().to_string(), m.len(), t));
            }
        }
    }
    for u in people {
        walk(&app.store.full(u), &app.store.root, &mut files);
    }
    files.sort();
    assert!(rows.len() > 5 && !files.is_empty(), "the snapshot reads nothing: {rows:?} {files:?}");
    Snap { rows, index, files }
}

/// Everything a request that only reads must leave alone.
fn state(app: &Shared) -> (u64, u64, Snap) {
    (requests_of(&app.store.root), changes_here(), snap(app, &["ada", "ben", "cy"]))
}

/// The page's preview body for each group on screen (keepui.rs `ask_previews`: the best copy as
/// `keep`, the copies to bin as `others`, the page's key and stamp).
fn page_previews(page: &Value, ids: &HashMap<String, String>) -> Vec<Value> {
    let mut out = vec![];
    for g in page["groups"].as_array().cloned().unwrap_or_default() {
        let ps = g["photos"].as_array().cloned().unwrap_or_default();
        let id = |p: &Value| p["id"].as_str().map(str::to_string).or_else(|| ids.get(&format!("ben/T/{}", p["name"].as_str()?)).cloned());
        let Some(best) = ps.iter().find(|p| p["best"] == true).or(ps.first()).and_then(id) else { continue };
        let others: Vec<String> = ps.iter().filter_map(id).filter(|i| *i != best).collect();
        out.push(json!({"keep": best, "others": others, "choose": {}, "lookalike": {"key": g["key"], "stamp": g["stamp"]}}));
    }
    out
}

fn ids_of(app: &Shared) -> HashMap<String, String> {
    app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect()
}

async fn post(app: &Shared, uri: &str, who: Option<&str>, body: &Value) -> Got {
    send(app, "POST", uri, who, &[], &body.to_string()).await
}

/// Opens Look-alikes, sends the page's previews, opens again: true when the second open used the
/// kept answer. A background write may date the answer between two opens (the close check under
/// load, see `second_lookalikes_request_is_served_without_recomputing`), so up to 5 tries.
async fn previews_keep_the_answer(app: &Shared) -> bool {
    let me = owner(&app.store.root, "ben");
    let ids = ids_of(app);
    for _ in 0..5 {
        let page = get(app, LOOKS, Some("ben"), &[]).await;
        assert_eq!(page.status, 200, "{}", page.json);
        let asks = page_previews(&page.json, &ids);
        assert!(!asks.is_empty(), "no group on screen: {}", page.json);
        let n = computes(&me);
        for b in &asks {
            let r = post(app, PREVIEW, Some("ben"), b).await;
            assert_eq!(r.status, 200, "{b}: {}", r.json);
        }
        let again = get(app, LOOKS, Some("ben"), &[]).await;
        assert_eq!(again.json["groups"], page.json["groups"]);
        if computes(&me) == n {
            return true;
        }
    }
    false
}

/// (2) The counted acceptance, then a real change in between: a new working-out each time.
#[tokio::test]
async fn previews_keep_the_lookalikes_answer_and_a_real_change_does_not() {
    let (app, th) = two("ro-accept").await;
    let me = owner(&app.store.root, "ben");
    assert!(previews_keep_the_answer(&app).await, "the page's own previews made Look-alikes work its answer out again");
    // A real change made by someone else on the server dates it: the AI tag switch (the owner's), a
    // "Not duplicates" mark (Cy's), then Ben's own Keep. Each one: requests and the lists move.
    let ids = ids_of(&app);
    let (tc, td) = (th["cy/Q/c.jpg"].clone(), th["cy/Q/d.jpg"].clone());
    let changes: [(&str, &str, Value); 3] = [
        ("ada", "/api/photos/tags", json!({"describe": true})),
        ("cy", "/api/photos/lookalikes/dismiss", json!({"pairs": [[tc, td]]})),
        ("ben", "/api/photos/duplicates/keep", Value::Null),
    ];
    for (who, uri, body) in changes {
        let page = get(&app, LOOKS, Some("ben"), &[]).await.json;
        // The Keep is sent from the page as it is now (its key and stamp).
        let g = &page["groups"][0];
        let body = if body.is_null() {
            json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": [ids["ben/T/b.jpg"]], "chosen": []})
        } else {
            body
        };
        let (reqs, lists, before) = state(&app);
        let n = computes(&me);
        let r = post(&app, uri, Some(who), &body).await;
        assert_eq!(r.status, 200, "{uri}: {}", r.json);
        let (reqs2, lists2, after) = state(&app);
        assert!(reqs2 > reqs, "{uri}: a real change does not move 'requests'");
        assert!(lists2 > lists, "{uri}: a real change does not date the kept lists");
        assert_ne!(before, after, "{uri}: the snapshot does not see a real change (it would be blind)");
        let next = get(&app, LOOKS, Some("ben"), &[]).await;
        assert_eq!(next.status, 200, "{}", next.json);
        assert!(computes(&me) > n, "{uri}: the kept answer was served after a real change");
    }
    let last = get(&app, LOOKS, Some("ben"), &[]).await.json;
    assert!(names(&last, false).is_empty(), "the Keep shows: {last}");
}

/// (1) The preview in each of its forms changes nothing at all.
#[tokio::test]
async fn every_preview_form_changes_nothing() {
    let (app, _) = two("ro-preview").await;
    let ids = ids_of(&app);
    let page = get(&app, LOOKS, Some("ben"), &[]).await.json;
    let good = page_previews(&page, &ids).remove(0);
    let forms: [(Option<&str>, Value, u16); 6] = [
        (Some("ben"), good.clone(), 200),
        (Some("ben"), json!({}), 400),
        // No such picture: answered like one the person may not open.
        (Some("ben"), json!({"keep": "nosuchfileid", "others": []}), 403),
        // Cy can't open Ben's pictures.
        (Some("cy"), good.clone(), 403),
        (None, good.clone(), 401),
        (Some("ben"), Value::String("not json".into()), 400),
    ];
    let start = state(&app);
    for (who, body, want) in forms {
        let r = post(&app, PREVIEW, who, &body).await;
        assert_eq!(r.status, want, "{who:?} {body}: {}", r.json);
        assert_eq!(state(&app), start, "{who:?} {body} ({want}) changed something");
    }
    // Positive control in the same run: the same reads see a real change.
    let r = post(&app, "/api/photos/tags", Some("ada"), &json!({"describe": true})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let after = state(&app);
    assert!(after.0 > start.0 && after.1 > start.1 && after.2 != start.2, "the reads are blind to a real change");
}

/// (1) The descriptive search in each form a test server can give (no text model here, so never
/// 200: off 409, on but AI tags off 409, a bad body 400, signed out 401) changes nothing, and
/// Look-alikes keeps its answer after it.
#[tokio::test]
async fn every_describe_form_changes_nothing() {
    let (app, th) = two("ro-describe").await;
    let me = owner(&app.store.root, "ben");
    let ask = json!({"q": "red car at night", "v": [th["ben/T/a.jpg"], th["ben/T/b.jpg"]]});
    let forms: [(Option<&str>, Value, u16); 4] = [
        (Some("ben"), ask.clone(), 409),
        (Some("ben"), json!({"q": "x"}), 400),
        (Some("ben"), json!("not an object"), 400),
        (None, ask.clone(), 401),
    ];
    let mut tries = 0;
    loop {
        tries += 1;
        let _ = get(&app, LOOKS, Some("ben"), &[]).await;
        let (start, n) = (state(&app), computes(&me));
        for (who, body, want) in &forms {
            let r = post(&app, DESCRIBE, *who, body).await;
            assert_eq!(r.status, *want, "{who:?} {body}: {}", r.json);
            assert_eq!(state(&app), start, "{who:?} {body} ({want}) changed something");
        }
        let _ = get(&app, LOOKS, Some("ben"), &[]).await;
        if computes(&me) == n {
            break;
        }
        assert!(tries < 5, "Look-alikes worked its answer out again after only searches");
    }
    // Switched on (a real change, the owner's), the search is still refused: AI tags are off.
    let on = post(&app, "/api/photos/tags", Some("ada"), &json!({"describe": true})).await;
    assert_eq!(on.status, 200, "{}", on.json);
    let start = state(&app);
    let r = post(&app, DESCRIBE, Some("ben"), &ask).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert_eq!(state(&app), start, "a refused search changed something");
}

//! Card 346 slice 3: a change drops only the kept lists it can change. One person's star,
//! rename, save or open of their own file keeps everyone else's list; a change to a file someone
//! sees through a share (any folder above it) drops theirs; a share given or taken away and a
//! move between folders drop the lists on both sides. Through the real router.
//!
//! Other tests in this binary make changes that drop every kept list (that is the rule for most
//! requests), so a test that checks a list was KEPT runs in a process of its own
//! (`testapp::alone`) and tries again only because a list is kept for no more than a few seconds;
//! a check that one was DROPPED needs neither.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use serde_json::{Value, json};

use crate::listcache;
use crate::store::Store;

struct W {
    app: crate::Shared,
    root: PathBuf,
    tok: HashMap<String, String>,
}

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

impl W {
    /// A server folder owned by boss, with ada, bob and carol (none of them the owner) and `files`.
    fn new(tag: &str, files: &[&str]) -> W {
        let root = crate::testapp::temp_folder(tag);
        std::fs::create_dir_all(&root).unwrap();
        let s = Store { root: root.clone(), keep: 2, spaces: true };
        std::fs::create_dir_all(s.meta()).unwrap();
        let mut tok = HashMap::new();
        for u in ["boss", "ada", "bob", "carol"] {
            crate::auth::add(&s, u, u, &format!("{u}password1")).unwrap();
            std::fs::create_dir_all(s.full(u)).unwrap();
        }
        for f in files {
            let full = s.full(f);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, "a,b\n").unwrap();
        }
        for u in ["boss", "ada", "bob", "carol"] {
            tok.insert(u.to_string(), crate::auth::new_session(&s, u).unwrap());
        }
        let app: crate::Shared = Arc::new(crate::App::for_test(s).build());
        W { app, root, tok }
    }

    async fn ask(&self, who: &str, method: &str, uri: &str, body: Vec<u8>) -> (u16, Value) {
        use axum::http::header;
        use tower::ServiceExt;
        let mut req = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "192.168.1.5:8080")
            .header(header::ORIGIN, "http://192.168.1.5:8080")
            .header(header::IF_MATCH, "*")
            .header(header::COOKIE, format!("{}={}", crate::COOKIE, self.tok[who]))
            .body(Body::from(body))
            .unwrap();
        req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, 8, 7].into(), 50000)));
        let resp = crate::router(self.app.clone()).oneshot(req).await.unwrap();
        let status = resp.status().as_u16();
        let b = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    async fn ok(&self, who: &str, method: &str, uri: &str, body: Vec<u8>) -> Value {
        let (code, v) = self.ask(who, method, uri, body).await;
        assert!(code < 300, "{who} {method} {uri}: {code} {v}");
        v
    }

    /// `who`'s whole file list (now kept for them).
    async fn list(&self, who: &str) -> Value {
        self.ok(who, "GET", "/api/files", vec![]).await
    }

    fn key(&self, who: &str, what: &str) -> String {
        listcache::key(&self.root, who, "GET", &[what.to_string()], &HashMap::new()).unwrap()
    }

    /// Whether a new request of `who` for the list would be given the kept answer.
    fn kept(&self, who: &str) -> bool {
        listcache::get(&self.key(who, "files")).is_some()
    }

    /// Whether `who`'s kept list was carried past count `g0` (read just before a change): a change
    /// that drops it leaves it at `g0` or below for good, whatever other tests change meanwhile.
    fn carried(&self, who: &str, g0: u64) -> bool {
        super::CACHE.lock().unwrap().get(&self.key(who, "files")).is_some_and(|e| e.0 > g0)
    }

    async fn id(&self, who: &str, name: &str) -> String {
        let v = self.list(who).await;
        let row = v["files"].as_array().unwrap().iter().find(|f| f["name"] == json!(name));
        row.and_then(|f| f["id"].as_str()).unwrap_or_else(|| panic!("{name} in {who}'s list: {v}")).to_string()
    }

    async fn share(&self, owner: &str, folder: &str, people: Value) {
        self.ok(owner, "POST", &format!("/api/folders/sharing?path={}", enc(folder)), serde_json::to_vec(&json!({ "people": people })).unwrap())
            .await;
    }

    /// A change by `who` to file `id` (the `n`th try picks a new name or content).
    async fn act(&self, who: &str, what: &str, id: &str, n: usize) {
        match what {
            "star" => {
                self.ok(who, "POST", &format!("/api/files/{id}/star"), serde_json::to_vec(&json!({ "on": n.is_multiple_of(2) })).unwrap()).await
            }
            "rename" => self.ok(who, "POST", &format!("/api/files/{id}/rename?name=Own{n}.csv"), vec![]).await,
            "save" => self.ok(who, "PUT", &format!("/api/files/{id}"), format!("a,b,{n}\n").into_bytes()).await,
            "open" => self.ok(who, "GET", &format!("/api/files/{id}"), vec![]).await,
            _ => unreachable!(),
        };
    }
}

/// Between tries of a KEPT check: lets a burst of other tests' changes pass.
async fn pause() {
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
}

fn names(v: &Value) -> Vec<String> {
    v["files"].as_array().unwrap().iter().filter_map(|f| f["name"].as_str().map(str::to_string)).collect()
}

fn row<'a>(v: &'a Value, id: &str) -> Option<&'a Value> {
    v["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(id))
}

/// (a) bob stars, renames, saves or opens a file in his own folder: ada (who can't see it) keeps
/// her list; bob's own is dropped (the same read sees a drop when there is one).
#[tokio::test]
async fn bobs_change_to_his_own_file_keeps_adas_unrelated_list() {
    if !crate::testapp::alone(module_path!(), "bobs_change_to_his_own_file_keeps_adas_unrelated_list") {
        return;
    }
    let w = W::new("s346d-a", &["ada/Mine.csv", "bob/Own.csv"]);
    let own = w.id("bob", "Own.csv").await;
    let mut kept = Vec::new();
    for what in ["star", "rename", "save", "open"] {
        for n in 0..400 {
            w.list("ada").await;
            w.list("bob").await;
            let g0 = listcache::start();
            if !(w.kept("ada") && w.kept("bob")) {
                pause().await;
                continue; // another test's change dropped them meanwhile
            }
            w.act("bob", what, &own, n).await;
            // kept() alone is "dropped": carried() is re-stamped by other tests' touched().
            assert!(!w.kept("bob"), "{what}: bob's own list is dropped");
            if w.carried("ada", g0) {
                kept.push(what);
                break;
            }
            pause().await;
        }
    }
    assert_eq!(kept, ["star", "rename", "save", "open"], "ada's list was kept through each of bob's own changes");
    // bob sees his own change at once.
    w.act("bob", "rename", &own, 77).await;
    assert!(names(&w.list("bob").await).contains(&"Own77.csv".to_string()));
    w.act("bob", "star", &own, 0).await;
    assert_eq!(row(&w.list("bob").await, &own).unwrap()["starred"], json!(true));
}

/// (b) bob renames or saves a file deep in a folder he shares with ada: ada's list is dropped and
/// her next one shows the change; bob's star (his own mark) leaves hers.
#[tokio::test]
async fn a_change_in_a_folder_ada_sees_through_a_share_drops_her_list() {
    let w = W::new("s346d-b", &["bob/Work/Deep/Plan.csv"]);
    let plan = w.id("bob", "Plan.csv").await;
    w.share("bob", "bob/Work", json!({"ada": "view"})).await;
    assert!(row(&w.list("ada").await, &plan).is_some(), "ada sees the plan through the share");
    w.list("bob").await;
    w.act("bob", "rename", &plan, 1).await;
    assert!(!w.kept("ada"), "rename: ada's list is dropped");
    assert_eq!(row(&w.list("ada").await, &plan).unwrap()["name"], json!("Own1.csv"));
    w.list("bob").await;
    w.act("bob", "save", &plan, 123456).await;
    assert!(!w.kept("ada"), "save: ada's list is dropped");
    assert_eq!(row(&w.list("ada").await, &plan).unwrap()["size"], json!("a,b,123456\n".len()));
}

/// (c) a share given drops the grantee's list (the folder shows), a share taken away drops it
/// again (the folder goes).
#[tokio::test]
async fn a_share_given_or_taken_away_drops_the_grantees_list() {
    let w = W::new("s346d-c", &["bob/Work/Plan.csv"]);
    let plan = w.id("bob", "Plan.csv").await;
    assert!(row(&w.list("ada").await, &plan).is_none());
    w.share("bob", "bob/Work", json!({"ada": "view"})).await;
    assert!(!w.kept("ada"), "given: ada's list is dropped");
    assert!(row(&w.list("ada").await, &plan).is_some(), "the shared file shows");
    w.share("bob", "bob/Work", json!({"ada": "remove"})).await;
    assert!(!w.kept("ada"), "taken away: ada's list is dropped");
    assert!(row(&w.list("ada").await, &plan).is_none(), "the file is gone from ada's list");
}

/// (d) bob moves a file from a folder ada sees to one carol sees: both lists are dropped.
#[tokio::test]
async fn a_move_between_two_folders_drops_both_sides() {
    let w = W::new("s346d-d", &["bob/A/Plan.csv", "bob/B/Other.csv"]);
    let plan = w.id("bob", "Plan.csv").await;
    w.share("bob", "bob/A", json!({"ada": "view"})).await;
    w.share("bob", "bob/B", json!({"carol": "view"})).await;
    assert!(row(&w.list("ada").await, &plan).is_some());
    assert!(row(&w.list("carol").await, &plan).is_none());
    w.ok("bob", "POST", &format!("/api/files/{plan}/move?folder={}", enc("bob/B")), vec![]).await;
    assert!(!w.kept("ada") && !w.kept("carol"), "both sides are dropped");
    assert!(row(&w.list("ada").await, &plan).is_none());
    assert!(row(&w.list("carol").await, &plan).is_some());
}

/// A save changes the storage total: every kept total goes, even with the file's lists kept.
#[tokio::test]
async fn a_save_drops_the_kept_storage_total() {
    if !crate::testapp::alone(module_path!(), "a_save_drops_the_kept_storage_total") {
        return;
    }
    let w = W::new("s346d-e", &["bob/Own.csv"]);
    let own = w.id("bob", "Own.csv").await;
    for n in 0..400 {
        w.list("bob").await;
        w.ok("bob", "GET", "/api/usage", vec![]).await;
        if listcache::get(&w.key("bob", "usage")).is_none() || !w.kept("bob") {
            pause().await;
            continue; // another test's change dropped them meanwhile
        }
        w.act("bob", "save", &own, n).await;
        // kept() alone is "dropped": a stamp past g0 can come from another test's touched().
        assert!(listcache::get(&w.key("bob", "usage")).is_none(), "the storage total is dropped");
        return;
    }
    panic!("positive control: the storage total was never kept");
}

/// A list already out of date (a change that drops everything) is never brought back by a later
/// change that leaves it alone.
#[tokio::test]
async fn a_list_already_stale_is_not_brought_back() {
    let w = W::new("s346d-f", &["ada/Mine.csv", "bob/Own.csv"]);
    let own = w.id("bob", "Own.csv").await;
    w.list("ada").await;
    w.ok("carol", "POST", &format!("/api/folders?path=carol&name={}", enc("New")), vec![]).await;
    assert!(!w.kept("ada"), "a new folder drops every list (positive control)");
    w.act("bob", "star", &own, 0).await;
    // kept() alone is "dropped": carried() is re-stamped by other tests' touched().
    assert!(!w.kept("ada"), "bob's star did not bring ada's old list back");
}

/// A change to a file no kept list holds (nobody can tell who sees it) drops every list.
#[tokio::test]
async fn a_change_to_a_file_no_kept_list_holds_drops_every_list() {
    if !crate::testapp::alone(module_path!(), "a_change_to_a_file_no_kept_list_holds_drops_every_list") {
        return;
    }
    let w = W::new("s346d-g", &["bob/Own.csv", "bob/Two.csv"]);
    let own = w.id("bob", "Own.csv").await;
    let two = w.id("bob", "Two.csv").await;
    for n in 0..400 {
        w.list("carol").await;
        w.list("bob").await;
        // bob's own mark drops his own list: no kept list holds `own` now.
        w.act("bob", "star", &two, n).await;
        assert!(!w.kept("bob"));
        if !w.kept("carol") {
            pause().await;
            continue; // positive control: carol's list must be kept before the rename
        }
        w.act("bob", "rename", &own, n).await;
        // kept() alone is "dropped": carried() is re-stamped by other tests' touched().
        assert!(!w.kept("carol"), "carol's list is dropped");
        return;
    }
    panic!("positive control: carol's list was never kept");
}

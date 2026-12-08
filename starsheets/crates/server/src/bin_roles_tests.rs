//! Card 148 step 1 through the real router (gate, locks, blocking wrappers): who sees, puts back
//! and deletes forever in a Bin (acceptance 25-27, 30), the new listing fields, paging, search,
//! batch and the confirm's count + size, and a privacy sweep.
use serde_json::{Value, json};

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

const MARK: &str = "ZZPRIVATEPARENT";
const OTHER: &str = "ZZANNONLYITEM";

struct W {
    app: Shared,
    ip: String,
    boss: String,
    ann: String,
    ben: String,
    cat: String,
    dan: String,
}

impl W {
    async fn go(&self, who: &str, m: &str, uri: &str) -> Got {
        send(&self.app, &self.ip, m, uri, who, &[], vec![]).await
    }
    async fn upload(&self, who: &str, folder: &str, name: &str, body: &[u8]) -> String {
        let r = send(&self.app, &self.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), who, &[], body.to_vec()).await;
        r.json["id"].as_str().unwrap_or_else(|| panic!("upload {name}: {}", r.json)).to_string()
    }
}

/// ann owns ann/ZZPRIVATEPARENT/Shared (ben: edit, cat: view) and ann/Own (nobody).
async fn world() -> W {
    let (app, ip, boss) = owned().await;
    let mut cookies = Vec::new();
    for u in ["ann", "ben", "cat", "dan"] {
        let pw = format!("{u}password");
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": pw})).await.status, 200);
        cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": pw})).await));
    }
    let w = W { app, ip, boss, ann: cookies[0].clone(), ben: cookies[1].clone(), cat: cookies[2].clone(), dan: cookies[3].clone() };
    for (path, name) in [("ann", MARK), (&format!("ann/{MARK}"), "Shared"), ("ann", "Own")] {
        assert!(w.go(&w.ann, "POST", &format!("/api/folders?path={}&name={name}", enc(path))).await.status < 300);
    }
    let shared = format!("ann/{MARK}/Shared");
    let g =
        post(&w.app, &w.ip, &format!("/api/folders/sharing?path={}", enc(&shared)), &w.ann, json!({"people": {"ben": "edit", "cat": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    w
}

fn names(g: &Got) -> Vec<String> {
    g.json.as_array().unwrap_or_else(|| panic!("not a list: {}", g.json)).iter().map(|r| r["name"].as_str().unwrap().to_string()).collect()
}

/// No byte of the answer (body or headers) shows `what`.
fn assert_hidden(g: &Got, what: &str, route: &str) {
    let body = String::from_utf8_lossy(&g.bytes);
    let heads = format!("{:?}", g.headers);
    assert!(!body.contains(what) && !heads.contains(what), "{route} shows {what}: {body}");
}

async fn bin_it(w: &W, who: &str, id: &str) -> Value {
    let r = w.go(who, "DELETE", &format!("/api/files/{id}")).await;
    assert_eq!(r.status, 200, "{}", r.json);
    r.json
}

/// 25: Ben (editor) deletes in Ann's shared folder: both Bins show it, Ben's Undo and Restore
/// work (no 404), his Delete forever is a 403 everywhere, Ann's works.
#[tokio::test]
async fn an_editor_delete_shows_in_both_bins_and_undo_works() {
    let w = world().await;
    let shared = format!("ann/{MARK}/Shared");
    let id = w.upload(&w.ann, &shared, "Plan.txt", b"plan").await;
    let reply = bin_it(&w, &w.ben, &id).await;
    assert_eq!(reply["space"], "ann");
    assert_hidden(
        &Got { status: 200, headers: Default::default(), json: reply.clone(), bytes: reply.to_string().into_bytes() },
        MARK,
        "delete reply",
    );

    // Ann's Bin: "Deleted by ben", 30 days left, the old fields all there.
    let g = w.go(&w.ann, "GET", "/api/bin").await;
    let row = &g.json[0];
    assert_eq!(
        (row["name"].as_str(), row["deleted_by"].as_str(), row["days_left"].as_i64(), row["space"].as_str()),
        (Some("Plan.txt"), Some("ben"), Some(30), Some("ann")),
        "{}",
        g.json
    );
    assert!(row["original"].is_string() && row["deleted"].as_i64().unwrap() > 0 && row["folder"] == json!(false), "{row}");
    assert_eq!(row["size"], 4);
    // Ben's own Bin call is unchanged (nothing of his own); `shared=1` adds "In Ann's Bin".
    assert_eq!(w.go(&w.ben, "GET", "/api/bin").await.json, json!([]));
    let g = w.go(&w.ben, "GET", "/api/bin?shared=1").await;
    assert_eq!(names(&g), ["Plan.txt"], "{}", g.json);
    // Card 252: the place is the same stand-in every other reply shows (`~id/Shared/Plan.txt`), never Ann's path.
    let shown = g.json[0]["original"].as_str().unwrap_or_default();
    assert!(
        g.json[0]["space"] == json!("ann") && shown.starts_with('~') && shown.ends_with("/Shared/Plan.txt") && !shown.contains("ann/"),
        "{}",
        g.json
    );
    assert_eq!(names(&w.go(&w.ben, "GET", "/api/bin?space=ann").await), ["Plan.txt"]);

    // Delete forever: never Ben (every route), Ann can.
    for uri in ["/api/bin?space=ann&name=Plan.txt", "/api/bin?space=ann", "/api/bin"] {
        let r = w.go(&w.ben, "DELETE", uri).await;
        assert!(r.status == 403 || uri == "/api/bin", "{uri}: {} {}", r.status, r.json);
    }
    let r = post(&w.app, &w.ip, "/api/bin/batch?space=ann", &w.ben, json!({"op": "forget", "names": ["Plan.txt"]})).await;
    assert_eq!(r.status, 403, "{}", r.json);
    assert_eq!(names(&w.go(&w.ann, "GET", "/api/bin").await), ["Plan.txt"], "still there");

    // Ben's Undo: exactly what the delete reply said, in Ann's space.
    let undo = format!("/api/bin/restore?space=ann&name=Plan.txt&expect={}&exact=1", enc(reply["original"].as_str().unwrap()));
    let r = w.go(&w.ben, "POST", &undo).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_hidden(&r, MARK, "restore");
    assert_eq!(std::fs::read(w.app.store.full(&format!("{shared}/Plan.txt"))).unwrap(), b"plan");
    assert_eq!(w.go(&w.ann, "GET", "/api/bin").await.json, json!([]));
}

/// A folder works the same, and Ben's delete reply never shows the folders above the shared one.
#[tokio::test]
async fn a_folder_an_editor_deletes_comes_back_too() {
    let w = world().await;
    let shared = format!("ann/{MARK}/Shared");
    assert!(w.go(&w.ann, "POST", &format!("/api/folders?path={}&name=Sub", enc(&shared))).await.status < 300);
    w.upload(&w.ann, &format!("{shared}/Sub"), "in.txt", b"x").await;
    let r = w.go(&w.ben, "DELETE", &format!("/api/folders?path={}", enc(&format!("{shared}/Sub")))).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_hidden(&r, MARK, "folder delete");
    let undo = format!("/api/bin/restore?space=ann&name=Sub&expect={}&exact=1", enc(r.json["original"].as_str().unwrap()));
    assert_eq!(w.go(&w.ben, "POST", &undo).await.status, 200);
    assert!(w.app.store.full(&format!("{shared}/Sub/in.txt")).is_file());
}

/// 26: Ben loses Edit: the row leaves his Bin and his restore is a 403; Ann can still restore.
#[tokio::test]
async fn losing_edit_takes_the_row_and_the_restore_away() {
    let w = world().await;
    let shared = format!("ann/{MARK}/Shared");
    let id = w.upload(&w.ann, &shared, "Plan.txt", b"plan").await;
    bin_it(&w, &w.ben, &id).await;
    assert_eq!(names(&w.go(&w.ben, "GET", "/api/bin?shared=1").await), ["Plan.txt"]);
    let g = post(&w.app, &w.ip, &format!("/api/folders/sharing?path={}", enc(&shared)), &w.ann, json!({"people": {"ben": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(w.go(&w.ben, "GET", "/api/bin?shared=1").await.json, json!([]));
    assert_eq!(w.go(&w.ben, "GET", "/api/bin?space=ann").await.json, json!([]));
    let r = w.go(&w.ben, "POST", "/api/bin/restore?space=ann&name=Plan.txt").await;
    assert_eq!(r.status, 403, "{}", r.json);
    assert!(!w.app.store.full(&format!("{shared}/Plan.txt")).exists());
    let r = post(&w.app, &w.ip, "/api/bin/batch?space=ann", &w.ben, json!({"op": "restore", "names": ["Plan.txt"]})).await;
    assert_eq!((r.status, r.json["results"][0]["code"].as_i64()), (200, Some(403)), "{}", r.json);
    // Ann can.
    assert_eq!(w.go(&w.ann, "POST", "/api/bin/restore?name=Plan.txt").await.status, 200);
    assert!(w.app.store.full(&format!("{shared}/Plan.txt")).is_file());
}

/// 27: a viewer can delete nothing and sees nothing; a stranger is told nothing.
#[tokio::test]
async fn a_viewer_deletes_nothing_and_sees_no_bin_rows() {
    let w = world().await;
    let shared = format!("ann/{MARK}/Shared");
    let id = w.upload(&w.ann, &shared, "Plan.txt", b"plan").await;
    let board = w.upload(&w.ann, &shared, "Board.kanban", b"{}").await;
    let notes = w.upload(&w.ann, &shared, "Ideas.notes", b"{}").await;
    assert!(w.go(&w.ann, "POST", &format!("/api/folders?path={}&name=Sub", enc(&shared))).await.status < 300);
    for who in [&w.cat, &w.dan] {
        assert_eq!(w.go(who, "DELETE", &format!("/api/files/{id}")).await.status, 403);
        assert_eq!(w.go(who, "DELETE", &format!("/api/folders?path={}", enc(&format!("{shared}/Sub")))).await.status, 403);
        // A note and a card are saved into their file: a viewer's save is refused.
        for f in [&board, &notes] {
            let r = send(&w.app, &w.ip, "PUT", &format!("/api/files/{f}"), who, &[("if-match", "*")], b"{\"x\":1}".to_vec()).await;
            assert_eq!(r.status, 403, "{}", r.json);
        }
    }
    assert!(w.app.store.full(&format!("{shared}/Plan.txt")).is_file());
    // Ben binned something; neither of them sees or restores it.
    let id2 = w.upload(&w.ann, &shared, "Two.txt", b"2").await;
    bin_it(&w, &w.ben, &id2).await;
    for who in [&w.cat, &w.dan] {
        assert_eq!(w.go(who, "GET", "/api/bin?space=ann").await.json, json!([]));
        assert_eq!(w.go(who, "GET", "/api/bin?shared=1").await.json, json!([]));
        let r = w.go(who, "POST", "/api/bin/restore?space=ann&name=Two.txt").await;
        assert_eq!(r.status, 404, "{}", r.json);
        assert_eq!(w.go(who, "DELETE", "/api/bin?space=ann&name=Two.txt").await.status, 403);
    }
    assert_eq!(names(&w.go(&w.ann, "GET", "/api/bin").await), ["Two.txt"]);
}

/// 30: two tabs restore the same item (one after the other, and at the same moment): one wins,
/// the other is told, nothing is duplicated.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_restores_of_one_item_make_one_file() {
    let w = world().await;
    let shared = format!("ann/{MARK}/Shared");
    let id = w.upload(&w.ann, &shared, "Plan.txt", b"plan").await;
    bin_it(&w, &w.ben, &id).await;
    let a = w.go(&w.ben, "POST", "/api/bin/restore?space=ann&name=Plan.txt&exact=1");
    let b = w.go(&w.ann, "POST", "/api/bin/restore?name=Plan.txt&exact=1");
    let (a, b) = tokio::join!(a, b);
    let mut codes = [a.status, b.status];
    codes.sort();
    assert_eq!(codes[0], 200, "{codes:?}");
    assert!(codes[1] == 404 || codes[1] == 409, "{codes:?}");
    let loser = if a.status == 200 { &b } else { &a };
    if loser.status == 404 {
        assert_eq!(loser.json["error"], "That isn't in the Bin any more.");
    }
    let r = w.go(&w.ben, "POST", "/api/bin/restore?space=ann&name=Plan.txt").await;
    assert_eq!((r.status, r.json["error"].as_str()), (404, Some("That isn't in the Bin any more.")));
    let n = std::fs::read_dir(w.app.store.full(&shared)).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("Plan")).count();
    assert_eq!(n, 1, "one file, no copy");
}

/// The server owner's Empty Bin empties only their own Bin; a co-editor's cannot touch someone
/// else's items by name tricks; a name with a slash or `..` moves nothing.
#[tokio::test]
async fn empty_bin_and_odd_names_stay_inside_the_callers_own_rows() {
    let w = world().await;
    let id = w.upload(&w.ann, "ann/Own", "Keep.txt", b"k").await;
    bin_it(&w, &w.ann, &id).await;
    let mine = w.upload(&w.boss, "boss", "Boss.txt", b"b").await;
    bin_it(&w, &w.boss, &mine).await;
    assert_eq!(w.go(&w.boss, "DELETE", "/api/bin").await.status, 200);
    assert_eq!(w.go(&w.boss, "GET", "/api/bin").await.json, json!([]));
    assert_eq!(names(&w.go(&w.ann, "GET", "/api/bin").await), ["Keep.txt"], "ann's Bin is untouched");
    // The boss naming Ann's space does not get her Bin (not his, not his delete).
    assert_eq!(w.go(&w.boss, "GET", "/api/bin?space=ann").await.json, json!([]));
    assert_eq!(w.go(&w.boss, "DELETE", "/api/bin?space=ann").await.status, 403);
    for bad in ["..%2Fann%2FKeep.txt", "a%2Fb", "..", "Keep.txt%00"] {
        let r = w.go(&w.ann, "POST", &format!("/api/bin/restore?name={bad}")).await;
        assert!(r.status == 404 || r.status == 400, "{bad}: {} {}", r.status, r.json);
    }
    let r = post(&w.app, &w.ip, "/api/bin/batch", &w.ann, json!({"op": "restore", "names": ["../x", "a/b", "Keep.txt", "Keep.txt"]})).await;
    let codes: Vec<(bool, i64)> =
        r.json["results"].as_array().unwrap().iter().map(|x| (x["ok"].as_bool().unwrap(), x["code"].as_i64().unwrap_or(0))).collect();
    assert_eq!(codes, [(false, 404), (false, 404), (true, 0), (false, 409)], "{}", r.json);
    for bad in [&json!({"op": "restore", "names": []}), &json!({"op": "nuke", "names": ["a"]})] {
        assert_eq!(post(&w.app, &w.ip, "/api/bin/batch", &w.ann, bad.clone()).await.status, 400);
    }
}

/// Paging, search, batch, days left from the server's dates, and the count + size of the confirm.
#[tokio::test]
async fn the_listing_pages_searches_batches_and_counts() {
    let w = world().await;
    for i in 0..7 {
        let id = w.upload(&w.ann, "ann/Own", &format!("File{i}.txt"), &vec![b'x'; 10 * (i + 1)]).await;
        bin_it(&w, &w.ann, &id).await;
    }
    assert!(w.go(&w.ann, "POST", "/api/folders?path=ann&name=Dir").await.status < 300);
    w.upload(&w.ann, "ann/Dir", "inner.txt", &[b'y'; 100]).await;
    assert_eq!(w.go(&w.ann, "DELETE", "/api/folders?path=ann%2FDir").await.status, 200);
    // Dates: file 0 binned 27 days ago, file 1 binned 40 days ago (the hourly job is not run here).
    let path = w.app.store.root.join(".starsheets/bin.json");
    let mut bins: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let now = store::now() as i64;
    bins["ann/File0.txt"]["deleted"] = json!(now - 27 * 86400 - 100);
    bins["ann/File1.txt"]["deleted"] = json!(now - 40 * 86400);
    std::fs::write(&path, bins.to_string()).unwrap();
    let all = w.go(&w.ann, "GET", "/api/bin").await;
    assert_eq!(all.json.as_array().unwrap().len(), 8);
    let find = |n: &str| all.json.as_array().unwrap().iter().find(|r| r["name"] == n).unwrap().clone();
    assert_eq!(find("File0.txt")["days_left"], 3);
    assert_eq!(find("File1.txt")["days_left"], 0, "overdue is 0, never negative");
    assert_eq!(find("File2.txt")["days_left"], 30);
    assert_eq!(find("Dir")["folder"], true);
    // Paging: stable, no repeats, no gaps.
    let mut seen = Vec::new();
    let mut after = String::new();
    loop {
        let g = w.go(&w.ann, "GET", &format!("/api/bin?limit=3&after={}", enc(&after))).await;
        let page = names(&g);
        if page.is_empty() {
            break;
        }
        after = g.json.as_array().unwrap().last().unwrap()["cursor"].as_str().unwrap().to_string();
        seen.extend(page);
    }
    let mut want = names(&all);
    assert_eq!(seen, want, "pages = the whole list, in order");
    want.sort();
    seen.sort();
    assert_eq!(seen, want);
    assert_eq!(names(&w.go(&w.ann, "GET", "/api/bin?limit=1").await).len(), 1);
    // A cursor that points nowhere (or into someone else's Bin) changes nothing and shows nothing.
    assert_eq!(w.go(&w.ann, "GET", "/api/bin?after=junk").await.json.as_array().unwrap().len(), 8);
    assert_eq!(w.go(&w.ben, "GET", "/api/bin?after=1:ann:File0.txt&space=ann").await.json, json!([]));
    // Search (name, any case).
    assert_eq!(names(&w.go(&w.ann, "GET", "/api/bin?search=file3").await), ["File3.txt"]);
    assert_eq!(names(&w.go(&w.ann, "GET", "/api/bin?search=INNER").await), Vec::<String>::new(), "names, not what is inside a folder");
    // Count + size for the confirm: everything, a search, chosen names.
    let s = w.go(&w.ann, "GET", "/api/bin/summary").await;
    assert_eq!(
        (s.json["count"].as_i64(), s.json["bytes"].as_u64(), s.json["complete"].as_bool()),
        (Some(8), Some(10 + 20 + 30 + 40 + 50 + 60 + 70 + 100), Some(true)),
        "{}",
        s.json
    );
    let s = w.go(&w.ann, "GET", "/api/bin/summary?search=File2").await;
    assert_eq!((s.json["count"].as_i64(), s.json["bytes"].as_u64()), (Some(1), Some(30)), "{}", s.json);
    let s = post(&w.app, &w.ip, "/api/bin/summary", &w.ann, json!({"names": ["Dir", "File6.txt", "Nope"]})).await;
    assert_eq!((s.json["count"].as_i64(), s.json["bytes"].as_u64()), (Some(2), Some(170)), "{}", s.json);
    // Batch restore: each answers on its own; forget is the owner's.
    let r = post(&w.app, &w.ip, "/api/bin/batch", &w.ann, json!({"op": "restore", "names": ["File3.txt", "Dir", "Gone.txt"]})).await;
    let ok: Vec<(String, bool)> =
        r.json["results"].as_array().unwrap().iter().map(|x| (x["name"].as_str().unwrap().into(), x["ok"].as_bool().unwrap())).collect();
    assert_eq!(ok, [("File3.txt".into(), true), ("Dir".into(), true), ("Gone.txt".into(), false)], "{}", r.json);
    assert!(w.app.store.full("ann/Own/File3.txt").is_file() && w.app.store.full("ann/Dir/inner.txt").is_file());
    let r = post(&w.app, &w.ip, "/api/bin/batch", &w.ann, json!({"op": "forget", "names": ["File4.txt", "File5.txt"]})).await;
    assert!(r.json["results"].as_array().unwrap().iter().all(|x| x["ok"] == true), "{}", r.json);
    assert_eq!(w.go(&w.ann, "GET", "/api/bin/summary").await.json["count"], 4);
    // Who deleted it, as the server stamped it.
    let g = w.go(&w.ann, "GET", "/api/bin?search=File6").await;
    assert_eq!(g.json[0]["deleted_by"], "ann");
}

/// Privacy sweep: Ben reaches every Bin route; no byte of any answer shows the folders above
/// his shared folder, Ann's other binned items, or her other space.
#[tokio::test]
async fn a_co_editor_never_sees_the_owners_other_bin_items_or_the_folders_above() {
    let w = world().await;
    let shared = format!("ann/{MARK}/Shared");
    let theirs = w.upload(&w.ann, &shared, "Theirs.txt", b"t").await;
    let secret = w.upload(&w.ann, "ann/Own", &format!("{OTHER}.txt"), b"s").await;
    let annshared = w.upload(&w.ann, &shared, "AnnBinned.txt", b"a").await;
    bin_it(&w, &w.ann, &secret).await;
    bin_it(&w, &w.ann, &annshared).await;
    let del = bin_it(&w, &w.ben, &theirs).await;
    let batch_id = w.upload(&w.ann, &shared, "Batch.txt", b"b").await;
    let started = post(&w.app, &w.ip, "/api/files/batch", &w.ben, json!({"op": "bin", "ids": [batch_id]})).await;
    assert_eq!(started.status, 202, "{}", started.json);
    let job = started.json["job"].as_str().unwrap().to_string();
    let mut status = Value::Null;
    for _ in 0..300 {
        let g = w.go(&w.ben, "GET", &format!("/api/files/batch/{job}")).await;
        status = g.json.clone();
        assert_hidden(&g, MARK, "batch status");
        if g.json["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(status["state"], "done", "{status}");
    let theirs_row = format!("/api/bin/restore?space=ann&name=Theirs.txt&expect={}", enc(del["original"].as_str().unwrap()));
    let routes: Vec<(&str, String)> = vec![
        ("GET", "/api/bin".into()),
        ("GET", "/api/bin?shared=1".into()),
        ("GET", "/api/bin?shared=1&search=a".into()),
        ("GET", "/api/bin?space=ann".into()),
        ("GET", "/api/bin?space=ann&search=ZZ".into()),
        ("GET", "/api/bin?space=ann&limit=1".into()),
        ("GET", "/api/bin/summary?space=ann".into()),
        ("GET", "/api/bin/summary?shared=1&space=ann&search=ZZ".into()),
        ("POST", "/api/bin/restore?space=ann&name=AnnBinned.txt".into()),
        ("POST", format!("/api/bin/restore?space=ann&name={OTHER}.txt")),
        ("POST", "/api/bin/restore?space=ann&name=Nope.txt".into()),
        ("DELETE", format!("/api/bin?space=ann&name={OTHER}.txt")),
        ("DELETE", "/api/bin?space=ann".into()),
        ("POST", theirs_row.clone()),
    ];
    for (m, uri) in &routes {
        let g = send(&w.app, &w.ip, m, uri, &w.ben, &[], vec![]).await;
        for secret in [MARK, OTHER, "AnnBinned", "ann/Own"] {
            if !(uri.contains(secret) && secret != MARK) {
                assert_hidden(&g, secret, &format!("{m} {uri}"));
            }
        }
        if uri.contains(OTHER) || uri.contains("AnnBinned") {
            assert!(g.status == 404 || g.status == 403, "{m} {uri}: {} {}", g.status, g.json);
        }
    }
    for (uri, body) in [
        ("/api/bin/batch?space=ann", json!({"op": "restore", "names": [format!("{OTHER}.txt"), "AnnBinned.txt"]})),
        ("/api/bin/summary?space=ann", json!({"names": [format!("{OTHER}.txt"), "AnnBinned.txt"]})),
    ] {
        let g = post(&w.app, &w.ip, uri, &w.ben, body).await;
        for secret in [MARK, "ann/Own"] {
            // the names the caller itself sent are echoed back
            assert_hidden(&g, secret, uri);
        }
        assert_eq!(g.status, 200, "{}", g.json);
        assert!(g.json["results"].as_array().is_none_or(|r| r.iter().all(|x| x["ok"] == false && x["code"] == 404)), "{}", g.json);
        assert!(g.json["count"].is_null() || g.json["count"] == 0, "{}", g.json);
    }
    // The items that were Ann's own are still in her Bin, untouched.
    let mut n = names(&w.go(&w.ann, "GET", "/api/bin").await);
    n.sort();
    let mut want = ["AnnBinned.txt", format!("{OTHER}.txt").as_str(), "Batch.txt"].map(String::from);
    want.sort();
    assert_eq!(n, want, "ann sees all");
    // Ben's own Undo of Theirs.txt (above, in the routes) put it back; only his batch delete is left to see.
    assert!(w.app.store.full(&format!("{shared}/Theirs.txt")).is_file(), "Ben's restore put it back");
    assert_eq!(names(&w.go(&w.ben, "GET", "/api/bin?space=ann").await), ["Batch.txt"]);
}

/// A removed account's name given to a new person: the new Ben sees and restores none of the old
/// Ben's deletes (the record names the account's stable id, not just the name).
#[tokio::test]
async fn a_reused_account_name_gets_none_of_the_old_accounts_deletes() {
    let w = world().await;
    let shared = format!("ann/{MARK}/Shared");
    let id = w.upload(&w.ann, &shared, "Old.txt", b"old").await;
    let reply = bin_it(&w, &w.ben, &id).await;
    assert_eq!(w.go(&w.boss, "DELETE", "/api/users?username=ben").await.status, 200);
    let pw = "ben2password";
    assert_eq!(post(&w.app, &w.ip, "/api/users", &w.boss, json!({"username": "ben", "name": "ben", "password": pw})).await.status, 200);
    let ben2 = cookie_of(&post(&w.app, &w.ip, "/api/login", "", json!({"username": "ben", "password": pw})).await);
    let g =
        post(&w.app, &w.ip, &format!("/api/folders/sharing?path={}", enc(&shared)), &w.ann, json!({"people": {"ben": "edit", "cat": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);

    for uri in ["/api/bin?space=ann", "/api/bin?shared=1"] {
        let g = w.go(&ben2, "GET", uri).await;
        assert!(names(&g).is_empty(), "{uri}: {}", g.json);
    }
    let undo = format!("/api/bin/restore?space=ann&name=Old.txt&expect={}&exact=1", enc(reply["original"].as_str().unwrap()));
    let r = w.go(&ben2, "POST", &undo).await;
    assert_eq!(r.status, 404, "{}", r.json);
    assert!(!w.app.store.full(&format!("{shared}/Old.txt")).exists(), "nothing was put back");
    // Ann still sees it, and the row says the deleter is gone.
    let g = w.go(&w.ann, "GET", "/api/bin").await;
    assert_eq!((g.json[0]["name"].as_str(), g.json[0]["deleted_by"].as_str()), (Some("Old.txt"), Some("a former user")), "{}", g.json);
}

/// Review B1: a batch putting back [an old item that is copied back from another disk, a plain
/// one] keeps the first one's "being put back" mark: while it copies, Delete forever, Empty Bin
/// and the 30-day clean-up leave it alone; at the end both are back exactly once, with no
/// placeholder or hidden copy left.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_batch_put_back_keeps_the_mark_of_an_item_still_copying() {
    use crate::store::job_test::{pause_next, resume_job};
    let w = world().await;
    let store = &w.app.store;
    let old = w.upload(&w.ann, "ann/Own", "Old.txt", b"old words").await;
    let new = w.upload(&w.ann, "ann/Own", "New.txt", b"new words").await;
    bin_it(&w, &w.ann, &old).await;
    bin_it(&w, &w.ann, &new).await;
    let mut binned = names(&w.go(&w.ann, "GET", "/api/bin").await);
    binned.sort();
    assert_eq!(binned, ["New.txt", "Old.txt"]);
    // Binned 40 days ago, before shares had their own Bin: it goes back by copying.
    store.test_old_cross_disk_bin_item("ann", "Old.txt", 40);
    pause_next(store);
    let r = post(&w.app, &w.ip, "/api/bin/batch", &w.ann, json!({"op": "restore", "names": ["Old.txt", "New.txt"]})).await;
    let res = r.json["results"].as_array().unwrap_or_else(|| panic!("{}", r.json)).clone();
    assert_eq!((res[0]["ok"].as_bool(), res[0]["copying"].as_bool(), res[1]["ok"].as_bool()), (Some(true), Some(true), Some(true)), "{}", r.json);
    assert!(res[1]["copying"].is_null(), "{}", r.json);
    let job = res[0]["job"].as_str().expect("a job id").to_string();
    // Mid-copy: the mark survived the plain put-back's save.
    assert!(store.test_bin_records()["ann/Old.txt"].get("restoring").is_some(), "{:?}", store.test_bin_records());
    let g = w.go(&w.ann, "GET", "/api/bin").await;
    assert_eq!((names(&g), g.json[0]["restoring"].as_bool()), (vec!["Old.txt".to_string()], Some(true)), "{}", g.json);
    let f = post(&w.app, &w.ip, "/api/bin/batch", &w.ann, json!({"op": "forget", "names": ["Old.txt"]})).await;
    assert_eq!((f.json["results"][0]["ok"].as_bool(), f.json["results"][0]["code"].as_u64()), (Some(false), Some(409)), "{}", f.json);
    assert_eq!(w.go(&w.ann, "DELETE", "/api/bin?name=Old.txt").await.status, 200);
    assert_eq!(w.go(&w.ann, "DELETE", "/api/bin").await.status, 200);
    let t = crate::store::now() as i64;
    store.purge_bins(t - 3600);
    let run = store.purge_bins(t);
    assert!(!run.purged.iter().any(|p| p.contains("Old.txt")), "{run:?}");
    assert_eq!(names(&w.go(&w.ann, "GET", "/api/bin").await), ["Old.txt"], "skipped, still there");
    resume_job(&job);
    // The job is Ann's: its status is asked through the route as her (the store-level helper has no "who").
    let t = std::time::Instant::now();
    loop {
        let g = w.go(&w.ann, "GET", &format!("/api/transfers/{job}")).await;
        if g.json["state"] == "done" {
            break;
        }
        assert!(t.elapsed().as_secs() < 60 && g.json["state"] != "failed", "put-back never finished: {}", g.json);
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // Both back exactly once; nothing left in the Bin, no placeholder, no hidden copy.
    let mut here: Vec<String> =
        std::fs::read_dir(store.full("ann/Own")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    here.sort();
    assert_eq!(here, ["New.txt", "Old.txt"], "no placeholder, '(restored)' copy or hidden copy");
    assert_eq!(std::fs::read(store.full("ann/Own/Old.txt")).unwrap(), b"old words");
    assert_eq!(std::fs::read(store.full("ann/Own/New.txt")).unwrap(), b"new words");
    assert_eq!(w.go(&w.ann, "GET", "/api/bin").await.json, json!([]));
    let recs = store.test_bin_records();
    assert!(!recs.contains_key("ann/Old.txt") && !recs.contains_key("ann/New.txt"), "{recs:?}");
}

/// Data review 2d98d652 (scratch, not pushed): an editor's batch put-back through the real router
/// shows no owner path; the owner's replies keep the real paths.
#[tokio::test]
async fn review_editor_batch_restore_hides_owner_path_owner_keeps_real() {
    let w = world().await;
    let shared = format!("ann/{MARK}/Shared");
    let a = w.upload(&w.ann, &shared, "A.txt", b"a").await;
    let b = w.upload(&w.ann, &shared, "B.txt", b"b").await;
    let c = w.upload(&w.ann, &shared, "C.txt", b"c").await;
    let ra = bin_it(&w, &w.ben, &a).await;
    let rb = bin_it(&w, &w.ben, &b).await;
    let rc = bin_it(&w, &w.ann, &c).await;
    assert!(!ra.to_string().contains(MARK) && !rb.to_string().contains(MARK), "{ra} {rb}");
    assert_eq!(rc["original"], json!(format!("{shared}/C.txt")), "{rc}");
    let own = w.go(&w.ann, "GET", "/api/bin").await;
    for r in own.json.as_array().unwrap() {
        let n = r["name"].as_str().unwrap();
        assert_eq!(r["original"], json!(format!("{shared}/{n}")), "owner listing: {}", own.json);
    }
    let names = json!([ra["bin"], rb["bin"]]);
    let r = post(&w.app, &w.ip, "/api/bin/batch?space=ann", &w.ben, json!({"op": "restore", "names": names})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_hidden(&r, MARK, "editor batch restore");
    assert_hidden(&r, "ann/", "editor batch restore");
    for (x, n) in r.json["results"].as_array().unwrap().iter().zip(["A.txt", "B.txt"]) {
        let p = x["path"].as_str().unwrap_or_default();
        assert!(x["ok"] == json!(true) && p.starts_with('~') && p.ends_with(&format!("/Shared/{n}")), "{}", r.json);
    }
    assert!(w.app.store.full(&format!("{shared}/A.txt")).is_file() && w.app.store.full(&format!("{shared}/B.txt")).is_file());
    let r = post(&w.app, &w.ip, "/api/bin/batch", &w.ann, json!({"op": "restore", "names": [rc["bin"]]})).await;
    assert_eq!(r.json["results"][0]["path"], json!(format!("{shared}/C.txt")), "owner batch: {}", r.json);
    let ra2 = bin_it(&w, &w.ben, &a).await;
    let r = w.go(&w.ann, "POST", &format!("/api/bin/restore?name={}", enc(ra2["bin"].as_str().unwrap()))).await;
    assert_eq!((r.status, r.json["path"].clone()), (200, json!(format!("{shared}/A.txt"))), "owner single: {}", r.json);
}

/// B1 (data review 2d98d652): the server owner works in a Bin inside another account's linked server
/// folder, in a subfolder Ann shared with them. No reply (delete, Bin listing, put-back) shows Ann's
/// folders above that subfolder: the old `shown_folder` rule holds for the owner too.
#[tokio::test]
async fn the_owner_in_anns_linked_folder_never_sees_the_folders_above_the_shared_one() {
    let w = world().await;
    let linked = format!("ann/starbase-mounts/{MARK}");
    let photos = format!("{linked}/Photos");
    w.app.store.root.join(&photos);
    std::fs::create_dir_all(w.app.store.full(&photos)).unwrap();
    let ann = crate::auth::users(&w.app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let key = crate::mounts::account_key(&w.app.store, &ann).unwrap();
    w.app.store.save_json(&w.app.store.meta().join("mounts.json"), &json!({ key: { "zz": linked } })).unwrap();
    crate::mounts::fake_mount(&w.app.store, &linked);
    let _ = w.go(&w.ann, "GET", &format!("/api/files?folder={}", enc(&linked))).await;
    let g = post(&w.app, &w.ip, &format!("/api/folders/sharing?path={}", enc(&photos)), &w.ann, json!({"people": {"boss": "edit"}})).await;
    assert_eq!(g.status, 200, "share inside the linked folder: {}", g.json);

    let id = w.upload(&w.boss, &photos, "Pic.txt", b"pic").await;
    let r = w.go(&w.boss, "DELETE", &format!("/api/files/{id}")).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let reply = Got { status: r.status, headers: r.headers.clone(), json: r.json.clone(), bytes: r.bytes.clone() };
    for what in [MARK, "starbase-mounts", "ann/"] {
        assert_hidden(&reply, what, "owner delete reply");
    }
    let l = w.go(&w.boss, "GET", "/api/bin?space=ann").await;
    assert_eq!(names(&l), ["Pic.txt"], "{}", l.json);
    for what in [MARK, "starbase-mounts", "ann/"] {
        assert_hidden(&l, what, "owner Bin listing");
    }
    let undo = format!("/api/bin/restore?space=ann&name=Pic.txt&expect={}&exact=1", enc(r.json["original"].as_str().unwrap()));
    let back = w.go(&w.boss, "POST", &undo).await;
    assert_eq!(back.status, 200, "{}", back.json);
    for what in [MARK, "starbase-mounts", "ann/"] {
        assert_hidden(&back, what, "owner restore reply");
    }
    assert!(w.app.store.full(&format!("{photos}/Pic.txt")).exists(), "the file is back");
}
